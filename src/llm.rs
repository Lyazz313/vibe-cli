use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{Config, Provider};
use crate::json::Json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

pub fn send_chat(cfg: &Config, messages: &[ChatMessage]) -> Result<String, String> {
    match cfg.provider {
        Provider::Demo => Ok(demo_reply(messages)),
        Provider::Gemini => call_gemini(cfg, messages),
        Provider::OpenAi | Provider::Custom => call_openai_compatible(cfg, messages),
        Provider::Ollama => call_ollama(cfg, messages),
    }
}

fn call_gemini(cfg: &Config, messages: &[ChatMessage]) -> Result<String, String> {
    let api_key = cfg
        .api_key
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "GEMINI_API_KEY belum diatur. Tambahkan ke .env atau env var.".to_string())?;

    let base = cfg.base_url.trim_end_matches('/');
    let url = format!("{}/models/{}:generateContent", base, cfg.model);
    let body = build_gemini_body(messages);

    let headers = vec![format!("x-goog-api-key: {}", api_key)];
    let raw = curl_post_json(&url, &headers, &body.stringify())?;
    parse_gemini_response(&raw)
}

fn call_openai_compatible(cfg: &Config, messages: &[ChatMessage]) -> Result<String, String> {
    let api_key = cfg
        .api_key
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            format!(
                "API key belum diatur untuk provider '{}'. Set OPENAI_API_KEY atau VIBE_API_KEY.",
                cfg.provider.as_str()
            )
        })?;

    let base = cfg.base_url.trim_end_matches('/');
    let url = format!("{}/chat/completions", base);
    let body = build_openai_body(&cfg.model, messages);

    let headers = vec![format!("Authorization: Bearer {}", api_key)];
    let raw = curl_post_json(&url, &headers, &body.stringify())?;
    parse_openai_response(&raw)
}

fn call_ollama(cfg: &Config, messages: &[ChatMessage]) -> Result<String, String> {
    let base = cfg.base_url.trim_end_matches('/');
    let url = format!("{}/api/chat", base);
    let body = build_ollama_body(&cfg.model, messages);

    let raw = curl_post_json(&url, &[], &body.stringify())?;
    parse_ollama_response(&raw)
}

pub fn build_gemini_body(messages: &[ChatMessage]) -> Json {
    let mut system_parts = Vec::new();
    let mut contents = Vec::new();

    for msg in messages {
        match msg.role {
            Role::System => {
                let mut part = Json::object();
                part.insert("text", Json::String(msg.content.clone()));
                system_parts.push(part);
            }
            Role::User | Role::Assistant => {
                let role = match msg.role {
                    Role::User => "user",
                    Role::Assistant => "model",
                    Role::System => unreachable!(),
                };
                let mut part = Json::object();
                part.insert("text", Json::String(msg.content.clone()));
                let mut item = Json::object();
                item.insert("role", Json::String(role.to_string()));
                item.insert("parts", Json::Array(vec![part]));
                contents.push(item);
            }
        }
    }

    let mut body = Json::object();
    if !system_parts.is_empty() {
        let mut sys = Json::object();
        sys.insert("parts", Json::Array(system_parts));
        body.insert("system_instruction", sys);
    }
    body.insert("contents", Json::Array(contents));

    let mut gen_cfg = Json::object();
    gen_cfg.insert("temperature", Json::Number(0.2));
    body.insert("generationConfig", gen_cfg);
    body
}

pub fn parse_gemini_response(raw: &str) -> Result<String, String> {
    let json = Json::parse(raw).map_err(|e| format!("Respons Gemini bukan JSON valid: {}", e))?;
    if let Some(err_msg) = json.get_path(&["error", "message"]).and_then(Json::as_str) {
        return Err(format!("Gemini API error: {}", err_msg));
    }
    let parts = json
        .get("candidates")
        .and_then(Json::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get_path(&["content", "parts"]))
        .and_then(Json::as_array)
        .ok_or_else(|| "Respons Gemini tidak memiliki candidates[0].content.parts".to_string())?;

    let mut text = String::new();
    for p in parts {
        if let Some(t) = p.get("text").and_then(Json::as_str) {
            text.push_str(t);
        }
    }
    if text.is_empty() {
        return Err("Respons teks Gemini kosong.".to_string());
    }
    Ok(text)
}

pub fn build_openai_body(model: &str, messages: &[ChatMessage]) -> Json {
    let arr = messages
        .iter()
        .map(|m| {
            let role = match m.role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            let mut obj = Json::object();
            obj.insert("role", Json::String(role.to_string()));
            obj.insert("content", Json::String(m.content.clone()));
            obj
        })
        .collect();

    let mut body = Json::object();
    body.insert("model", Json::String(model.to_string()));
    body.insert("messages", Json::Array(arr));
    body.insert("temperature", Json::Number(0.2));
    body
}

pub fn parse_openai_response(raw: &str) -> Result<String, String> {
    let json = Json::parse(raw).map_err(|e| format!("Respons OpenAI bukan JSON valid: {}", e))?;
    if let Some(err_msg) = json.get_path(&["error", "message"]).and_then(Json::as_str) {
        return Err(format!("API error: {}", err_msg));
    }
    json.get("choices")
        .and_then(Json::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get_path(&["message", "content"]))
        .and_then(Json::as_str)
        .map(|s| s.to_string())
        .ok_or_else(|| "Respons tidak memiliki choices[0].message.content".to_string())
}

pub fn build_ollama_body(model: &str, messages: &[ChatMessage]) -> Json {
    let mut body = build_openai_body(model, messages);
    body.insert("stream", Json::Bool(false));
    body
}

pub fn parse_ollama_response(raw: &str) -> Result<String, String> {
    let json = Json::parse(raw).map_err(|e| format!("Respons Ollama bukan JSON valid: {}", e))?;
    if let Some(err_msg) = json.get("error").and_then(Json::as_str) {
        return Err(format!("Ollama error: {}", err_msg));
    }
    json.get_path(&["message", "content"])
        .and_then(Json::as_str)
        .map(|s| s.to_string())
        .ok_or_else(|| "Respons Ollama tidak memiliki message.content".to_string())
}

fn curl_post_json(url: &str, extra_headers: &[String], payload: &str) -> Result<String, String> {
    let tmp_path = temp_payload_path();
    fs::write(&tmp_path, payload)
        .map_err(|e| format!("Gagal menulis temp payload: {}", e))?;

    let curl_bin = if cfg!(windows) { "curl.exe" } else { "curl" };
    let data_arg = format!("@{}", tmp_path.display());

    let mut cmd = Command::new(curl_bin);
    cmd.args([
        "-sS",
        "--max-time",
        "90",
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
    ]);
    for header in extra_headers {
        cmd.arg("-H").arg(header);
    }
    cmd.arg("--data-binary").arg(&data_arg).arg(url);

    let output = cmd.output();
    let _ = fs::remove_file(&tmp_path);

    let output = output.map_err(|e| {
        format!(
            "Gagal menjalankan '{}': {}. Pastikan curl tersedia di sistem.",
            curl_bin, e
        )
    })?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("HTTP request gagal ({}): {}", url, err.trim()));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn temp_payload_path() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "vibe_cli_payload_{}_{}.json",
        std::process::id(),
        nanos
    ))
}

fn demo_reply(messages: &[ChatMessage]) -> String {
    let last = messages.last().map(|m| m.content.as_str()).unwrap_or("");
    let lower = last.to_ascii_lowercase();

    // If we just received a tool result, summarize it nicely and finish the turn.
    if last.starts_with("HASIL_TOOL:") {
        return format!(
            "Ini hasil eksekusi tool dari mode **demo offline**:\n\n```\n{}\n```\n\nUntuk respons AI generatif penuh, jalankan `/provider gemini` (set `GEMINI_API_KEY`), `/provider openai` (set `OPENAI_API_KEY`), atau `/provider ollama` (lokal).",
            last.trim_start_matches("HASIL_TOOL:").trim()
        );
    }

    if lower.contains("daftar file") || lower.contains("lihat file") || lower.contains("list file") || lower.trim() == "files" {
        return r#"```json
{"tool": "list_files", "args": {"path": "."}}
```"#.to_string();
    }

    if let Some(rest) = strip_prefix_ci(last.trim(), "baca ") {
        let target = rest.trim();
        if !target.is_empty() {
            let mut obj = Json::object();
            obj.insert("tool", Json::String("read_file".to_string()));
            let mut args = Json::object();
            args.insert("path", Json::String(target.to_string()));
            obj.insert("args", args);
            return format!("```json\n{}\n```", obj.stringify());
        }
    }

    if let Some(rest) = strip_prefix_ci(last.trim(), "cari ") {
        let query = rest.trim();
        if !query.is_empty() {
            let mut obj = Json::object();
            obj.insert("tool", Json::String("search_text".to_string()));
            let mut args = Json::object();
            args.insert("query", Json::String(query.to_string()));
            obj.insert("args", args);
            return format!("```json\n{}\n```", obj.stringify());
        }
    }

    if lower.contains("buat hello") || lower.contains("buat contoh") {
        let code = "fn main() {\n    println!(\"Halo dari vibe-cli! Selamat vibe coding di Rust 🦀\");\n}\n";
        let mut obj = Json::object();
        obj.insert("tool", Json::String("write_file".to_string()));
        let mut args = Json::object();
        args.insert("path", Json::String("hello_vibe.rs".to_string()));
        args.insert("content", Json::String(code.to_string()));
        obj.insert("args", args);
        return format!("```json\n{}\n```", obj.stringify());
    }

    "# Mode Demo Offline Aktif\n\n\
Aku siap bantu demo tool-calling lokal sekarang juga! Coba ketik salah satu:\n\
- `daftar file` — panggil tool `list_files`\n\
- `baca Cargo.toml` — panggil tool `read_file`\n\
- `cari main` — panggil tool `search_text`\n\
- `buat hello` — panggil tool `write_file` untuk membuat `hello_vibe.rs` (bisa di-`/undo`!)\n\n\
Untuk menghubungkan AI sungguhan:\n\
```text\n\
# Gemini\n\
set GEMINI_API_KEY=your_key  ->  /provider gemini\n\n\
# OpenAI / Groq / OpenRouter\n\
set OPENAI_API_KEY=your_key  ->  /provider openai\n\n\
# Ollama (lokal, gratis)\n\
ollama serve                 ->  /provider ollama\n\
```".to_string()
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gemini_response_json() {
        let raw = r#"{"candidates":[{"content":{"parts":[{"text":"Halo dari Gemini!"}]}}]}"#;
        assert_eq!(parse_gemini_response(raw).unwrap(), "Halo dari Gemini!");
    }

    #[test]
    fn parses_openai_response_json() {
        let raw = r#"{"choices":[{"message":{"content":"Halo dari OpenAI!"}}]}"#;
        assert_eq!(parse_openai_response(raw).unwrap(), "Halo dari OpenAI!");
    }

    #[test]
    fn parses_ollama_response_json() {
        let raw = r#"{"message":{"role":"assistant","content":"Halo dari Ollama!"}}"#;
        assert_eq!(parse_ollama_response(raw).unwrap(), "Halo dari Ollama!");
    }

    #[test]
    fn demo_triggers_list_files_tool() {
        let msgs = vec![ChatMessage {
            role: Role::User,
            content: "tolong daftar file".to_string(),
        }];
        let out = demo_reply(&msgs);
        assert!(out.contains("list_files"));
    }
}
