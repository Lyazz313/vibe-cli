use std::io::{self, Write};
use std::path::Path;

use crate::config::Config;

#[derive(Clone, Copy)]
pub struct Ui {
    color: bool,
}

impl Ui {
    pub fn new(color: bool) -> Self {
        Self { color }
    }

    pub fn set_color(&mut self, color: bool) {
        self.color = color;
    }

    fn paint(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{}m{}\x1b[0m", code, text)
        } else {
            text.to_string()
        }
    }

    pub fn cyan(&self, text: &str) -> String {
        self.paint("36", text)
    }

    pub fn cyan_bold(&self, text: &str) -> String {
        self.paint("1;36", text)
    }

    pub fn green(&self, text: &str) -> String {
        self.paint("32", text)
    }

    pub fn yellow(&self, text: &str) -> String {
        self.paint("33", text)
    }

    pub fn red(&self, text: &str) -> String {
        self.paint("31", text)
    }

    pub fn magenta_bold(&self, text: &str) -> String {
        self.paint("1;35", text)
    }

    pub fn dim(&self, text: &str) -> String {
        self.paint("2", text)
    }

    pub fn bold(&self, text: &str) -> String {
        self.paint("1", text)
    }

    pub fn print_banner(&self, cfg: &Config, cwd: &Path) {
        let logo = [
            " ██╗   ██╗██╗██████╗ ███████╗",
            " ██║   ██║██║██╔══██╗██╔════╝",
            " ██║   ██║██║██████╔╝█████╗  ",
            " ╚██╗ ██╔╝██║██╔══██╗██╔══╝  ",
            "  ╚████╔╝ ██║██████╔╝███████╗",
            "   ╚═══╝  ╚═╝╚═════╝ ╚══════╝",
        ];
        println!();
        for line in logo {
            println!("{}", self.cyan_bold(line));
        }
        println!(
            "  {} {}",
            self.bold("vibe-cli v0.1.0"),
            self.dim("• Rust pure-std AI vibe-coding assistant")
        );
        println!(
            "  {} {}  |  {} {}  |  {} {}",
            self.dim("Provider:"),
            self.magenta_bold(cfg.provider.as_str()),
            self.dim("Model:"),
            self.green(&cfg.model),
            self.dim("Mode:"),
            self.yellow(cfg.approval_mode.as_str())
        );
        println!("  {} {}", self.dim("Workspace:"), cwd.display());
        if cfg.provider.as_str() == "demo" {
            println!(
                "  {}",
                self.yellow(
                    "Tips: mode demo offline aktif. Ketik /help atau set GEMINI_API_KEY / OPENAI_API_KEY / Ollama."
                )
            );
        } else if !cfg.has_key_if_needed() {
            println!(
                "  {}",
                self.red("Peringatan: API key belum diatur untuk provider ini. Cek .env.example!")
            );
        }
        println!(
            "  {}\n",
            self.dim("Ketik permintaan ngodingmu, atau /help untuk perintah, /exit untuk keluar.")
        );
    }

    pub fn prompt_user(&self) -> io::Result<Option<String>> {
        print!("{} ", self.cyan_bold("vibe>"));
        io::stdout().flush()?;
        let mut line = String::new();
        let n = io::stdin().read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        Ok(Some(line.trim_end_matches(&['\r', '\n'][..]).to_string()))
    }

    pub fn confirm_action(&self, title: &str, detail: &str) -> ConfirmChoice {
        println!();
        println!("{} {}", self.yellow("[KONFIRMASI]"), self.bold(title));
        for line in detail.lines().take(20) {
            println!("  {}", self.dim(line));
        }
        if detail.lines().count() > 20 {
            println!("  {}", self.dim("... (dipotong untuk ringkas)"));
        }
        print!(
            "{} ",
            self.yellow("Jalankan? [y = ya / a = auto sesi ini / N = batal]:")
        );
        let _ = io::stdout().flush();

        let mut line = String::new();
        if io::stdin().read_line(&mut line).is_err() {
            return ConfirmChoice::No;
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "y" | "ya" | "yes" => ConfirmChoice::Yes,
            "a" | "auto" | "all" => ConfirmChoice::AutoAll,
            _ => ConfirmChoice::No,
        }
    }

    pub fn print_assistant(&self, text: &str) {
        println!();
        println!("{}", self.magenta_bold("ai>"));
        let mut in_code = false;
        for line in text.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                in_code = !in_code;
                println!("  {}", self.dim(line));
                continue;
            }
            if in_code {
                println!("  {}", self.green(line));
            } else if trimmed.starts_with('#') {
                println!("  {}", self.bold(line));
            } else {
                println!("  {}", line);
            }
        }
        println!();
    }

    pub fn print_tool_call(&self, name: &str, summary: &str) {
        println!(
            "  {} {} {}",
            self.cyan("[TOOL]"),
            self.bold(name),
            self.dim(summary)
        );
    }

    pub fn print_tool_result(&self, ok: bool, preview: &str) {
        let tag = if ok {
            self.green("  [OK]")
        } else {
            self.red("  [ERR]")
        };
        let short = preview.lines().next().unwrap_or("");
        let display = if preview.lines().count() > 1 {
            format!("{} ({} baris)", truncate(short, 68), preview.lines().count())
        } else {
            truncate(short, 80)
        };
        println!("{} {}", tag, self.dim(&display));
    }

    pub fn print_info(&self, msg: &str) {
        println!("{}", self.cyan(msg));
    }

    pub fn print_error(&self, msg: &str) {
        eprintln!("{} {}", self.red("[ERROR]"), msg);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmChoice {
    Yes,
    AutoAll,
    No,
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}...", head)
    } else {
        head
    }
}
