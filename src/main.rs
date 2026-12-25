mod agent;
mod config;
mod json;
mod llm;
mod tools;
mod ui;

use std::env;
use std::path::PathBuf;
use std::process;

use agent::Agent;
use config::{ApprovalMode, Config, Provider};
use tools::Workspace;
use ui::Ui;

struct CliArgs {
    provider: Option<String>,
    model: Option<String>,
    prompt: Option<String>,
    cwd: Option<PathBuf>,
    auto: bool,
    no_color: bool,
    show_help: bool,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = CliArgs {
        provider: None,
        model: None,
        prompt: None,
        cwd: None,
        auto: false,
        no_color: false,
        show_help: false,
    };

    let mut it = env::args().skip(1);
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "-h" | "--help" => args.show_help = true,
            "--demo" => args.provider = Some("demo".to_string()),
            "--auto" => args.auto = true,
            "--no-color" => args.no_color = true,
            "--provider" => {
                args.provider = Some(
                    it.next()
                        .ok_or_else(|| "Flag --provider membutuhkan nilai.".to_string())?,
                );
            }
            "--model" => {
                args.model = Some(
                    it.next()
                        .ok_or_else(|| "Flag --model membutuhkan nilai.".to_string())?,
                );
            }
            "--cwd" => {
                let p = it
                    .next()
                    .ok_or_else(|| "Flag --cwd membutuhkan path folder.".to_string())?;
                args.cwd = Some(PathBuf::from(p));
            }
            "-p" | "--prompt" => {
                args.prompt = Some(
                    it.next()
                        .ok_or_else(|| "Flag --prompt membutuhkan teks.".to_string())?,
                );
            }
            other => {
                return Err(format!("Argumen tidak dikenal: '{}'. Gunakan --help.", other));
            }
        }
    }

    Ok(args)
}

fn print_cli_help() {
    println!(
        r#"vibe-cli v0.1.0 — Lightweight AI Vibe-Coding CLI Assistant (Pure Rust std)

PENGGUNAAN:
  vibe [OPSI]

OPSI:
  --demo                 Jalankan dalam mode demo offline (tanpa API key)
  --provider <nama>      demo | gemini | openai | ollama | custom
  --model <nama>         Override nama model AI
  --cwd <path>           Set folder workspace (default: folder saat ini)
  --auto                 Auto-approve tool write/edit/run (hati-hati!)
  --no-color             Matikan warna ANSI terminal
  -p, --prompt <teks>    Kirim satu prompt langsung lalu keluar
  -h, --help             Tampilkan bantuan ini

CONTOH:
  vibe --demo
  vibe --provider gemini --model gemini-2.5-flash
  vibe --provider ollama --model qwen2.5-coder:7b
  vibe --demo -p "daftar file"
"#
    );
}

fn print_repl_help(ui: &Ui) {
    println!(
        "\n{}\n\
  /help                      Tampilkan daftar perintah ini\n\
  /status                    Lihat provider, model, mode, & workspace aktif\n\
  /provider <nama> [model]   Ganti provider (demo|gemini|openai|ollama|custom)\n\
  /model <nama>              Ganti model AI\n\
  /mode <ask|auto>           Atur konfirmasi sebelum write/edit/run\n\
  /files [subdir]            Lihat daftar file di workspace\n\
  /context <path>            Lampirkan isi file ke konteks percakapan\n\
  /undo                      Batalkan perubahan file terakhir dari AI\n\
  /clear                     Bersihkan riwayat percakapan\n\
  /exit | /quit              Keluar dari vibe-cli\n",
        ui.bold("Perintah Slash:")
    );
}

fn handle_slash(
    input: &str,
    cfg: &mut Config,
    ws: &mut Workspace,
    agent: &mut Agent,
    ui: &Ui,
) -> bool {
    let mut parts = input.split_whitespace();
    let cmd = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();

    match cmd {
        "/help" | "/h" | "/?" => print_repl_help(ui),
        "/exit" | "/quit" | "/q" => {
            ui.print_info("Sampai jumpa! Happy vibe coding!");
            return false;
        }
        "/clear" => {
            agent.clear();
            ui.print_info("Riwayat percakapan dibersihkan.");
        }
        "/status" => {
            println!(
                "  Provider : {}\n  Model    : {}\n  Base URL : {}\n  API Key  : {}\n  Mode     : {}\n  Workspace: {}\n  Pesan    : {}",
                cfg.provider.as_str(),
                cfg.model,
                cfg.base_url,
                if cfg.provider == Provider::Demo || cfg.provider == Provider::Ollama {
                    "tidak diperlukan"
                } else if cfg.has_key_if_needed() {
                    "tersedia"
                } else {
                    "BELUM DIATUR"
                },
                cfg.approval_mode.as_str(),
                ws.root.display(),
                agent.message_count()
            );
        }
        "/provider" => {
            let Some(raw) = rest.first() else {
                ui.print_error("Penggunaan: /provider <demo|gemini|openai|ollama|custom> [model]");
                return true;
            };
            let Some(provider) = Provider::from_str_lossy(raw) else {
                ui.print_error(&format!(
                    "Provider '{}' tidak dikenal. Pilih: demo, gemini, openai, ollama, custom.",
                    raw
                ));
                return true;
            };
            let custom_model = rest.get(1).map(|s| s.to_string());
            cfg.set_provider(provider, custom_model);
            ui.print_info(&format!(
                "Provider diganti ke '{}' (model: {}).",
                cfg.provider.as_str(),
                cfg.model
            ));
            if !cfg.has_key_if_needed() {
                ui.print_error("API key untuk provider ini belum diatur di env / .env.");
            }
        }
        "/model" => {
            let Some(model) = rest.first() else {
                ui.print_error("Penggunaan: /model <nama_model>");
                return true;
            };
            cfg.model = (*model).to_string();
            ui.print_info(&format!("Model aktif: {}", cfg.model));
        }
        "/mode" => match rest.first().copied() {
            Some("ask") => {
                cfg.approval_mode = ApprovalMode::Ask;
                ui.print_info("Mode diubah ke 'ask' (tanya konfirmasi sebelum ubah file / shell).");
            }
            Some("auto") => {
                cfg.approval_mode = ApprovalMode::Auto;
                ui.print_info("Mode diubah ke 'auto' (tool dijalankan otomatis tanpa konfirmasi).");
            }
            _ => ui.print_error("Penggunaan: /mode <ask|auto>"),
        },
        "/files" => {
            let subdir = rest.first().copied().unwrap_or(".");
            match ws.list_files(subdir) {
                Ok(list) => println!("\n{}\n", list),
                Err(e) => ui.print_error(&e),
            }
        }
        "/context" => {
            let Some(path) = rest.first() else {
                ui.print_error("Penggunaan: /context <path_file>");
                return true;
            };
            match ws.read_file_raw(path) {
                Ok((display, content)) => {
                    agent.add_context_file(&display, &content);
                    ui.print_info(&format!("File '{}' ditambahkan ke konteks AI.", display));
                }
                Err(e) => ui.print_error(&e),
            }
        }
        "/undo" => match ws.undo_last() {
            Ok(msg) => ui.print_info(&msg),
            Err(e) => ui.print_error(&e),
        },
        _ => ui.print_error(&format!(
            "Perintah '{}' tidak dikenal. Ketik /help untuk daftar perintah.",
            cmd
        )),
    }

    true
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[ERROR] {}", e);
            process::exit(1);
        }
    };

    if args.show_help {
        print_cli_help();
        return;
    }

    let cwd = match args.cwd {
        Some(path) => path,
        None => env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    };

    let mut cfg = Config::load(&cwd);
    if let Some(p) = args.provider {
        match Provider::from_str_lossy(&p) {
            Some(provider) => cfg.set_provider(provider, args.model.clone()),
            None => {
                eprintln!("[ERROR] Provider '{}' tidak dikenal.", p);
                process::exit(1);
            }
        }
    } else if let Some(m) = args.model {
        cfg.model = m;
    }

    if args.auto {
        cfg.approval_mode = ApprovalMode::Auto;
    }
    if args.no_color {
        cfg.use_color = false;
    }

    let mut ui = Ui::new(cfg.use_color);
    ui.set_color(cfg.use_color);
    let mut ws = Workspace::new(cwd);
    let mut agent = Agent::new();

    if let Some(prompt) = args.prompt {
        agent.handle_turn(&prompt, &mut cfg, &mut ws, &ui);
        return;
    }

    ui.print_banner(&cfg, &ws.root);

    loop {
        let line = match ui.prompt_user() {
            Ok(Some(l)) => l,
            Ok(None) => {
                println!();
                break;
            }
            Err(e) => {
                ui.print_error(&format!("Gagal membaca input: {}", e));
                break;
            }
        };

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if trimmed.starts_with('/') {
            if !handle_slash(trimmed, &mut cfg, &mut ws, &mut agent, &ui) {
                break;
            }
            continue;
        }

        agent.handle_turn(trimmed, &mut cfg, &mut ws, &ui);
    }
}
