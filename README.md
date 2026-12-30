# `vibe-cli`

Asisten AI **vibe-coding** interaktif di terminal yang ditulis murni dengan **Rust standard library (`std`)** — ringan, cepat di-compile, dan **0 dependensi eksternal**.

Dilengkapi JSON parser buatan sendiri, dukungan multi-provider AI (Gemini, OpenAI/custom, Ollama, dan mode demo offline), loop tool-calling agentic, path safety guard, konfirmasi aksi, serta fitur `/undo`.

## Preview

Tampilan saat menjalankan `cargo run -- --demo`:

![Preview vibe-cli](assets/preview.png)

## Fitur Utama

- **0 dependensi eksternal** — dibangun murni dengan Rust `std` + `curl` bawaan sistem untuk request HTTPS API.
- **Multi-provider AI**:
  - `demo` — mode offline bawaan untuk langsung mencoba tool-calling tanpa API key.
  - `gemini` — Google Gemini API (`GEMINI_API_KEY`).
  - `openai` — OpenAI API (`OPENAI_API_KEY`).
  - `ollama` — model lokal gratis & offline (`http://127.0.0.1:11434`).
  - `custom` — endpoint OpenAI-compatible (Groq, OpenRouter, DeepSeek, LM Studio, dll.).
- **Agentic Tool-Calling Loop** (hingga 8 langkah otomatis per giliran):
  - `list_files` — daftar file workspace (otomatis melewati `.git`, `target`, `node_modules`, dll.).
  - `read_file` — membaca isi file lengkap dengan nomor baris.
  - `write_file` — membuat atau menimpa file.
  - `edit_file` — mengganti teks spesifik secara presisi.
  - `search_text` — mencari teks di seluruh file project.
  - `run_command` — menjalankan perintah shell di workspace.
- **Aman secara default**:
  - Mode `ask` meminta konfirmasi `[y = ya / a = auto sesi ini / N = batal]` sebelum menulis, mengedit, atau menjalankan perintah shell.
  - Path guard menolak path absolut dan traversal (`..`) keluar dari workspace.
  - `/undo` membatalkan perubahan file terakhir yang dibuat oleh AI.

## Prasyarat

- [Rust & Cargo](https://rustup.rs/) (edition 2024; diuji pada Rust `1.100.1`)
- `curl` (sudah tersedia secara bawaan di Windows 10/11, macOS, dan sebagian besar Linux)
- API key dari salah satu provider (opsional — tidak perlu untuk mode `demo` atau `ollama`)

## Instalasi & Build

```bash
git clone https://github.com/Lyazz313/vibe-cli.git
cd vibe-cli

# Jalankan unit test
cargo test

# (Opsional) Build binary release yang lebih cepat
cargo build --release
```

## Cara Menjalankan

### 1. Mode Demo Offline (Tanpa API Key)

```bash
cargo run -- --demo
```

Di dalam prompt `vibe>`, coba ketik:
- `daftar file` — memanggil tool `list_files`
- `baca Cargo.toml` — memanggil tool `read_file`
- `cari main` — memanggil tool `search_text`
- `buat hello` — membuat `hello_vibe.rs` (bisa dibatalkan dengan `/undo`)

### 2. Menggunakan AI Sungguhan (via `.env`)

Salin `.env.example` menjadi **`.env`**, lalu isi **hanya provider yang dipakai** (dan simpan dengan `Ctrl+S`):

```env
VIBE_PROVIDER=gemini
VIBE_MODEL=gemini-2.5-flash
GEMINI_API_KEY=YOUR_GEMINI_API_KEY
```

Kemudian jalankan:

```bash
cargo run
```

> **Catatan:** Jangan commit file `.env` ke GitHub atau membagikan API key secara publik. File `.env` sudah otomatis diabaikan oleh `.gitignore`.

### 3. Cara Set Environment Variable di Berbagai Terminal

Jika tidak ingin menggunakan file `.env`, set environment variable langsung di terminal **sebelum** menjalankan `cargo run` (bukan di dalam prompt `vibe>`).

#### Windows PowerShell

```powershell
# Gemini (dapatkan key di https://aistudio.google.com/apikey)
$env:GEMINI_API_KEY="YOUR_GEMINI_API_KEY"
$env:VIBE_PROVIDER="gemini"
cargo run

# OpenAI
$env:OPENAI_API_KEY="YOUR_OPENAI_API_KEY"
$env:VIBE_PROVIDER="openai"
cargo run

# Groq / OpenRouter / OpenAI-compatible (custom)
$env:VIBE_PROVIDER="custom"
$env:VIBE_BASE_URL="https://api.groq.com/openai/v1"
$env:VIBE_API_KEY="YOUR_API_KEY"
$env:VIBE_MODEL="llama-3.3-70b-versatile"
cargo run

# Ollama (lokal, gratis)
ollama run qwen2.5-coder:7b
cargo run -- --provider ollama --model qwen2.5-coder:7b
```

#### Windows Command Prompt (CMD)

```cmd
:: Gemini
set GEMINI_API_KEY=YOUR_GEMINI_API_KEY
set VIBE_PROVIDER=gemini
cargo run

:: OpenAI
set OPENAI_API_KEY=YOUR_OPENAI_API_KEY
set VIBE_PROVIDER=openai
cargo run

:: Custom OpenAI-compatible
set VIBE_PROVIDER=custom
set VIBE_BASE_URL=https://api.groq.com/openai/v1
set VIBE_API_KEY=YOUR_API_KEY
set VIBE_MODEL=llama-3.3-70b-versatile
cargo run
```

#### Linux / macOS / Git Bash / WSL (`bash` / `zsh`)

```bash
# Gemini
export GEMINI_API_KEY="YOUR_GEMINI_API_KEY"
export VIBE_PROVIDER="gemini"
cargo run

# OpenAI
export OPENAI_API_KEY="YOUR_OPENAI_API_KEY"
export VIBE_PROVIDER="openai"
cargo run

# Custom OpenAI-compatible
export VIBE_PROVIDER="custom"
export VIBE_BASE_URL="https://api.groq.com/openai/v1"
export VIBE_API_KEY="YOUR_API_KEY"
export VIBE_MODEL="llama-3.3-70b-versatile"
cargo run

# Ollama (lokal, gratis)
ollama run qwen2.5-coder:7b
cargo run -- --provider ollama --model qwen2.5-coder:7b
```

#### Fish Shell

```fish
set -x GEMINI_API_KEY "YOUR_GEMINI_API_KEY"
set -x VIBE_PROVIDER "gemini"
cargo run
```

### 4. Vibe Coding di Folder Project Lain (`--cwd`)

Arahkan `vibe-cli` ke folder project lain agar workspace tetap rapi:

```powershell
# PowerShell
$env:GEMINI_API_KEY="YOUR_GEMINI_API_KEY"
$env:VIBE_PROVIDER="gemini"
cargo run -- --cwd C:\path\ke\project-kamu
```

```bash
# Linux / macOS / Git Bash
GEMINI_API_KEY="YOUR_GEMINI_API_KEY" VIBE_PROVIDER="gemini" cargo run -- --cwd /path/ke/project-kamu
```

> Saat memakai `--cwd`, `vibe-cli` membaca `.env` dari folder yang ditunjuk `--cwd`. Menggunakan environment variable terminal membuat key tetap aktif di folder mana pun dalam sesi terminal tersebut.

## Opsi CLI

| Opsi | Fungsi |
|---|---|
| `--demo` | Jalankan mode demo offline tanpa API key |
| `--provider <nama>` | Pilih provider: `demo`, `gemini`, `openai`, `ollama`, `custom` |
| `--model <nama>` | Override nama model AI |
| `--cwd <path>` | Set folder workspace (default: folder saat ini) |
| `--auto` | Auto-approve tool write/edit/run (gunakan dengan hati-hati) |
| `--no-color` | Matikan warna ANSI di terminal |
| `-p, --prompt <teks>` | Kirim satu prompt langsung lalu keluar |
| `-h, --help` | Tampilkan bantuan CLI |

Contoh one-shot prompt:

```bash
cargo run -- --demo -p "daftar file"
```

## Perintah Slash di Dalam REPL (`vibe>`)

| Perintah | Fungsi |
|---|---|
| `/help` | Tampilkan daftar perintah |
| `/status` | Cek provider, model, base URL, status API key, mode, dan workspace |
| `/provider <nama> [model]` | Ganti provider saat sesi berjalan |
| `/model <nama>` | Ganti model AI |
| `/mode <ask\|auto>` | Atur konfirmasi sebelum tulis/edit/run |
| `/files [subdir]` | Lihat daftar file di workspace |
| `/context <path>` | Lampirkan isi file ke konteks percakapan |
| `/undo` | Kembalikan perubahan file terakhir dari AI |
| `/clear` | Bersihkan riwayat percakapan |
| `/exit` atau `/quit` | Keluar dari `vibe-cli` |

## Struktur Project

```text
vibe-cli/
├── assets/
│   └── preview.png    # Screenshot tampilan terminal
├── .env.example       # Template konfigurasi provider & API key
├── .gitignore
├── Cargo.toml
├── README.md
└── src/
    ├── main.rs        # CLI flags & interactive REPL
    ├── ui.rs          # Banner ASCII, warna ANSI, prompt, & konfirmasi
    ├── config.rs      # Config multi-provider & parser .env
    ├── json.rs        # Pure-std JSON parser & serializer
    ├── llm.rs         # Client Gemini / OpenAI / Ollama / Custom / Demo
    ├── agent.rs       # System prompt & loop tool-calling
    └── tools.rs       # Workspace tools aman + stack undo
```

## Troubleshooting

- **`API key untuk provider ini belum diatur di env / .env.`**
  - Pastikan nama file adalah **`.env`** (bukan `.env.example`) dan sudah di-save (`Ctrl+S`).
  - Hapus tanda `#` di depan `VIBE_PROVIDER` dan `GEMINI_API_KEY`.
  - Restart `vibe-cli` setelah mengubah `.env` (ketik `/exit`, lalu `cargo run`).
  - Cek status dengan perintah `/status` di dalam `vibe>`.
- **Error `model not found` saat pakai Gemini**
  - Pastikan di `.env` tidak ada dua baris `VIBE_MODEL=...` yang aktif sekaligus (misalnya `VIBE_MODEL=qwen2.5-coder:7b` di bagian Ollama yang menimpa `gemini-2.5-flash`).
- **Command `set` tidak bekerja di PowerShell**
  - Di Windows PowerShell gunakan `$env:GEMINI_API_KEY="..."`, bukan `set GEMINI_API_KEY=...`.
- **Menjalankan `/provider gemini ...` malah menampilkan `model: (set)`**
  - Argumen kedua setelah `/provider <nama>` adalah **nama model**, bukan API key. Set API key di PowerShell/terminal sebelum menjalankan `cargo run`.

## Credit

Dibuat oleh **[Lyazz313](https://github.com/Lyazz313)**.

[![GitHub](https://img.shields.io/badge/GitHub-Lyazz313-181717?style=flat&logo=github)](https://github.com/Lyazz313)

<!-- Pull Shark achievement mission -->
