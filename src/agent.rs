use crate::config::{ApprovalMode, Config};
use crate::json::Json;
use crate::llm::{self, ChatMessage, Role};
use crate::tools::Workspace;
use crate::ui::{ConfirmChoice, Ui};

const MAX_AGENT_STEPS: usize = 8;

pub const SYSTEM_PROMPT: &str = r#"Kamu adalah vibe-cli, asisten AI vibe-coding yang cepat, ringkas, dan praktis di terminal.
Jawab dalam Bahasa Indonesia kecuali pengguna meminta bahasa lain.

Kamu memiliki akses ke tool di workspace pengguna. Untuk memanggil tool, balas dengan SATU blok JSON persis seperti format ini (tanpa teks lain di luar blok jika ingin menjalankan tool):

```json
{"tool": "NAMA_TOOL", "args": { ... }}
```

Daftar tool yang tersedia:
1. list_files: {"path": "."} — melihat daftar file di folder workspace.
2. read_file: {"path": "src/main.rs"} — membaca isi file beserta nomor baris.
3. write_file: {"path": "path/file.rs", "content": "isi lengkap"} — membuat atau menimpa file.
4. edit_file: {"path": "path/file.rs", "target": "teks lama unik", "replacement": "teks baru"} — mengubah bagian spesifik file.
5. search_text: {"query": "kata kunci"} — mencari teks di file project.
6. run_command: {"command": "cargo test"} — menjalankan perintah shell di workspace.

Aturan:
- Panggil satu tool per giliran saat perlu memeriksa atau memodifikasi file.
- Setelah menerima pesan HASIL_TOOL, lanjutkan langkah berikutnya atau berikan ringkasan akhir ke pengguna.
- Saat menjelaskan kode atau memberikan jawaban akhir, jangan membungkus jawaban biasa dalam JSON tool."#;

#[derive(Debug, PartialEq)]
pub struct ToolCall {
    pub tool: String,
    pub args: Json,
}

pub struct Agent {
    pub messages: Vec<ChatMessage>,
}

impl Agent {
    pub fn new() -> Self {
        Self {
            messages: vec![ChatMessage {
                role: Role::System,
                content: SYSTEM_PROMPT.to_string(),
            }],
        }
    }

    pub fn clear(&mut self) {
        self.messages.truncate(1);
    }

    pub fn message_count(&self) -> usize {
        self.messages.len().saturating_sub(1)
    }

    pub fn add_context_file(&mut self, rel_path: &str, content: &str) {
        self.messages.push(ChatMessage {
            role: Role::User,
            content: format!(
                "KONTEKS_FILE ({}):\n```\n{}\n```",
                rel_path, content
            ),
        });
        self.messages.push(ChatMessage {
            role: Role::Assistant,
            content: format!("Siap, file `{}` sudah aku tambahkan ke konteks.", rel_path),
        });
    }

    pub fn handle_turn(
        &mut self,
        user_input: &str,
        cfg: &mut Config,
        ws: &mut Workspace,
        ui: &Ui,
    ) {
        self.messages.push(ChatMessage {
            role: Role::User,
            content: user_input.to_string(),
        });

        for step in 0..MAX_AGENT_STEPS {
            let reply = match llm::send_chat(cfg, &self.messages) {
                Ok(r) => r,
                Err(e) => {
                    ui.print_error(&e);
                    return;
                }
            };

            self.messages.push(ChatMessage {
                role: Role::Assistant,
                content: reply.clone(),
            });

            let Some(call) = parse_tool_call(&reply) else {
                ui.print_assistant(&reply);
                return;
            };

            let summary = summarize_tool_call(&call);
            ui.print_tool_call(&call.tool, &summary);

            let (ok, output) = execute_tool(&call, cfg, ws, ui);
            ui.print_tool_result(ok, &output);

            let status = if ok { "OK" } else { "ERROR" };
            self.messages.push(ChatMessage {
                role: Role::User,
                content: format!(
                    "HASIL_TOOL: [{} {}]\n{}",
                    call.tool, status, output
                ),
            });

            if step + 1 == MAX_AGENT_STEPS {
                ui.print_info("Mencapai batas langkah otomatis dalam satu giliran.");
            }
        }
    }
}

pub fn parse_tool_call(text: &str) -> Option<ToolCall> {
    let trimmed = text.trim();

    // 1. Check fenced ```json ... ``` blocks
    if let Some(json_str) = extract_fenced_json(trimmed) {
        if let Some(call) = parse_tool_json(json_str) {
            return Some(call);
        }
    }

    // 2. Check raw JSON object
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return parse_tool_json(trimmed);
    }

    None
}

fn extract_fenced_json(text: &str) -> Option<&str> {
    let mut rest = text;
    while let Some(start_idx) = rest.find("```") {
        let after_ticks = &rest[start_idx + 3..];
        let newline_idx = after_ticks.find('\n')?;
        let lang = after_ticks[..newline_idx].trim().to_ascii_lowercase();
        let body = &after_ticks[newline_idx + 1..];
        let end_idx = body.find("```")?;
        let content = body[..end_idx].trim();
        if lang.is_empty() || lang == "json" || lang == "vibe-tool" {
            if content.starts_with('{') && content.ends_with('}') {
                return Some(content);
            }
        }
        rest = &body[end_idx + 3..];
    }
    None
}

fn parse_tool_json(raw: &str) -> Option<ToolCall> {
    let parsed = Json::parse(raw).ok()?;
    let tool = parsed.get("tool")?.as_str()?.to_string();
    let args = parsed.get("args").cloned().unwrap_or_else(Json::object);
    Some(ToolCall { tool, args })
}

fn summarize_tool_call(call: &ToolCall) -> String {
    match call.tool.as_str() {
        "list_files" => call
            .args
            .get("path")
            .and_then(Json::as_str)
            .unwrap_or(".")
            .to_string(),
        "read_file" | "write_file" | "edit_file" => call
            .args
            .get("path")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        "search_text" => call
            .args
            .get("query")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        "run_command" => call
            .args
            .get("command")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

fn check_approval(cfg: &mut Config, ui: &Ui, title: &str, detail: &str) -> bool {
    if cfg.approval_mode == ApprovalMode::Auto {
        return true;
    }
    match ui.confirm_action(title, detail) {
        ConfirmChoice::Yes => true,
        ConfirmChoice::AutoAll => {
            cfg.approval_mode = ApprovalMode::Auto;
            ui.print_info("Mode diubah ke 'auto' untuk sisa sesi ini.");
            true
        }
        ConfirmChoice::No => false,
    }
}

fn execute_tool(call: &ToolCall, cfg: &mut Config, ws: &mut Workspace, ui: &Ui) -> (bool, String) {
    let arg_str = |k: &str| call.args.get(k).and_then(Json::as_str).unwrap_or("");

    let result = match call.tool.as_str() {
        "list_files" => {
            let p = if arg_str("path").is_empty() { "." } else { arg_str("path") };
            ws.list_files(p)
        }
        "read_file" => ws.read_file(arg_str("path")),
        "search_text" => ws.search_text(arg_str("query")),
        "write_file" => {
            let path = arg_str("path");
            let content = arg_str("content");
            let title = format!("Tulis file: {}", path);
            if !check_approval(cfg, ui, &title, content) {
                return (false, "Dibatalkan oleh pengguna.".to_string());
            }
            ws.write_file(path, content)
        }
        "edit_file" => {
            let path = arg_str("path");
            let target = arg_str("target");
            let replacement = arg_str("replacement");
            let title = format!("Edit file: {}", path);
            let detail = format!("--- hapus ---\n{}\n+++ ganti +++\n{}", target, replacement);
            if !check_approval(cfg, ui, &title, &detail) {
                return (false, "Dibatalkan oleh pengguna.".to_string());
            }
            ws.edit_file(path, target, replacement)
        }
        "run_command" => {
            let command = arg_str("command");
            if !check_approval(cfg, ui, "Jalankan perintah shell", command) {
                return (false, "Dibatalkan oleh pengguna.".to_string());
            }
            ws.run_command(command)
        }
        other => Err(format!("Tool tidak dikenal: {}", other)),
    };

    match result {
        Ok(out) => (true, out),
        Err(err) => (false, err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_tool_call() {
        let reply = "Sebentar, aku cek dulu.\n```json\n{\"tool\":\"read_file\",\"args\":{\"path\":\"Cargo.toml\"}}\n```";
        let call = parse_tool_call(reply).expect("should parse tool");
        assert_eq!(call.tool, "read_file");
        assert_eq!(call.args.get("path").and_then(Json::as_str), Some("Cargo.toml"));
    }

    #[test]
    fn parses_raw_tool_call() {
        let reply = r#"{"tool":"list_files","args":{"path":"."}}"#;
        let call = parse_tool_call(reply).expect("should parse raw tool");
        assert_eq!(call.tool, "list_files");
    }

    #[test]
    fn ignores_normal_markdown_reply() {
        let reply = "Ini contoh kode Rust:\n```rust\nfn main() {}\n```";
        assert!(parse_tool_call(reply).is_none());
    }
}
