use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Demo,
    Gemini,
    OpenAi,
    Ollama,
    Custom,
}

impl Provider {
    pub fn from_str_lossy(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "demo" | "offline" | "mock" => Some(Self::Demo),
            "gemini" | "google" => Some(Self::Gemini),
            "openai" | "gpt" => Some(Self::OpenAi),
            "ollama" | "local" => Some(Self::Ollama),
            "custom" | "openai-compatible" | "openrouter" | "groq" | "deepseek" => {
                Some(Self::Custom)
            }
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Demo => "demo",
            Self::Gemini => "gemini",
            Self::OpenAi => "openai",
            Self::Ollama => "ollama",
            Self::Custom => "custom",
        }
    }

    pub fn default_model(&self) -> &'static str {
        match self {
            Self::Demo => "vibe-demo-offline",
            Self::Gemini => "gemini-2.5-flash",
            Self::OpenAi => "gpt-4o-mini",
            Self::Ollama => "qwen2.5-coder:7b",
            Self::Custom => "gpt-4o-mini",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalMode {
    Ask,
    Auto,
}

impl ApprovalMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Auto => "auto",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub provider: Provider,
    pub model: String,
    pub api_key: Option<String>,
    pub base_url: String,
    pub approval_mode: ApprovalMode,
    pub use_color: bool,
    env_map: HashMap<String, String>,
}

impl Config {
    pub fn load(cwd: &Path) -> Self {
        let env_map = load_dotenv(&cwd.join(".env"));
        let get = |key: &str| lookup_var(key, &env_map);

        let provider = match get("VIBE_PROVIDER") {
            Some(ref s) => Provider::from_str_lossy(s).unwrap_or(Provider::Demo),
            None => {
                if get("GEMINI_API_KEY").is_some() {
                    Provider::Gemini
                } else if get("OPENAI_API_KEY").is_some() {
                    Provider::OpenAi
                } else if get("VIBE_BASE_URL").is_some() {
                    Provider::Custom
                } else {
                    Provider::Demo
                }
            }
        };

        let model = get("VIBE_MODEL")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| provider.default_model().to_string());

        let no_color = env::var_os("NO_COLOR").is_some();

        let mut cfg = Self {
            provider,
            model,
            api_key: None,
            base_url: String::new(),
            approval_mode: ApprovalMode::Ask,
            use_color: !no_color,
            env_map,
        };
        cfg.refresh_provider_credentials(true);
        cfg
    }

    pub fn set_provider(&mut self, provider: Provider, custom_model: Option<String>) {
        self.provider = provider;
        if let Some(m) = custom_model {
            self.model = m;
        } else {
            self.model = provider.default_model().to_string();
        }
        self.refresh_provider_credentials(false);
    }

    fn refresh_provider_credentials(&mut self, keep_model: bool) {
        let get = |key: &str| lookup_var(key, &self.env_map);
        match self.provider {
            Provider::Demo => {
                self.api_key = None;
                self.base_url = "offline://demo".to_string();
            }
            Provider::Gemini => {
                self.api_key = get("GEMINI_API_KEY").or_else(|| get("VIBE_API_KEY"));
                self.base_url = get("GEMINI_BASE_URL")
                    .unwrap_or_else(|| "https://generativelanguage.googleapis.com/v1beta".to_string());
            }
            Provider::OpenAi => {
                self.api_key = get("OPENAI_API_KEY").or_else(|| get("VIBE_API_KEY"));
                self.base_url = get("VIBE_BASE_URL")
                    .unwrap_or_else(|| "https://api.openai.com/v1".to_string());
            }
            Provider::Ollama => {
                self.api_key = None;
                self.base_url = get("OLLAMA_HOST")
                    .unwrap_or_else(|| "http://127.0.0.1:11434".to_string());
            }
            Provider::Custom => {
                self.api_key = get("VIBE_API_KEY")
                    .or_else(|| get("OPENAI_API_KEY"))
                    .or_else(|| get("OPENROUTER_API_KEY"))
                    .or_else(|| get("GROQ_API_KEY"));
                self.base_url = get("VIBE_BASE_URL")
                    .unwrap_or_else(|| "https://api.openai.com/v1".to_string());
            }
        }
        if !keep_model && self.model.trim().is_empty() {
            self.model = self.provider.default_model().to_string();
        }
    }

    pub fn has_key_if_needed(&self) -> bool {
        match self.provider {
            Provider::Demo | Provider::Ollama => true,
            Provider::Gemini | Provider::OpenAi | Provider::Custom => {
                self.api_key.as_deref().is_some_and(|k| !k.trim().is_empty())
            }
        }
    }
}

fn lookup_var(key: &str, env_map: &HashMap<String, String>) -> Option<String> {
    env::var(key)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| env_map.get(key).cloned().filter(|v| !v.trim().is_empty()))
}

pub fn load_dotenv(path: &Path) -> HashMap<String, String> {
    let Ok(content) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    parse_dotenv(&content)
}

pub fn parse_dotenv(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim();
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let mut val = val.trim().to_string();
        if (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
            || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2)
        {
            val = val[1..val.len() - 1].to_string();
        }
        map.insert(key.to_string(), val);
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dotenv_lines() {
        let sample = r#"
# Komentar
VIBE_PROVIDER=gemini
export GEMINI_API_KEY="abc-123"
VIBE_MODEL='gemini-2.5-pro'
INVALID_LINE
EMPTY=
"#;
        let map = parse_dotenv(sample);
        assert_eq!(map.get("VIBE_PROVIDER").map(String::as_str), Some("gemini"));
        assert_eq!(map.get("GEMINI_API_KEY").map(String::as_str), Some("abc-123"));
        assert_eq!(map.get("VIBE_MODEL").map(String::as_str), Some("gemini-2.5-pro"));
        assert_eq!(map.get("EMPTY").map(String::as_str), Some(""));
        assert!(!map.contains_key("INVALID_LINE"));
    }
}
