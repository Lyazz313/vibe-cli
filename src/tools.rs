use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

const MAX_OUTPUT_CHARS: usize = 12_000;
const MAX_LIST_ENTRIES: usize = 200;
const MAX_SEARCH_HITS: usize = 50;

#[derive(Debug, Clone)]
pub struct UndoEntry {
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub previous_content: Option<String>, // None means file did not exist before
}

pub struct Workspace {
    pub root: PathBuf,
    undo_stack: Vec<UndoEntry>,
}

impl Workspace {
    pub fn new(root: PathBuf) -> Self {
        let canonical = fs::canonicalize(&root).unwrap_or(root);
        Self {
            root: canonical,
            undo_stack: Vec::new(),
        }
    }

    pub fn resolve_safe(&self, rel: &str) -> Result<(PathBuf, String), String> {
        let trimmed = rel.trim();
        if trimmed.is_empty() || trimmed == "." {
            return Ok((self.root.clone(), ".".to_string()));
        }

        let input_path = Path::new(trimmed);
        if input_path.is_absolute() {
            return Err(format!(
                "Path absolut tidak diizinkan demi keamanan: {}",
                trimmed
            ));
        }

        let mut normalized = PathBuf::new();
        for comp in input_path.components() {
            match comp {
                Component::Normal(part) => normalized.push(part),
                Component::CurDir => {}
                Component::ParentDir => {
                    if !normalized.pop() {
                        return Err(format!(
                            "Akses keluar dari folder workspace ditolak: {}",
                            trimmed
                        ));
                    }
                }
                Component::Prefix(_) | Component::RootDir => {
                    return Err(format!("Path tidak valid: {}", trimmed));
                }
            }
        }

        let full = self.root.join(&normalized);
        if full.exists() {
            let canon = fs::canonicalize(&full).map_err(|e| format!("Gagal akses path: {}", e))?;
            if !canon.starts_with(&self.root) {
                return Err(format!(
                    "Symlink mengarah keluar workspace: {}",
                    trimmed
                ));
            }
            return Ok((canon, display_rel(&normalized)));
        }

        Ok((full, display_rel(&normalized)))
    }

    pub fn list_files(&self, subdir: &str) -> Result<String, String> {
        let (target, _) = self.resolve_safe(subdir)?;
        if !target.is_dir() {
            return Err(format!("Bukan direktori: {}", subdir));
        }
        let mut results = Vec::new();
        self.collect_files(&target, &mut results);
        results.sort();
        if results.is_empty() {
            return Ok("(folder kosong)".to_string());
        }
        let truncated = results.len() >= MAX_LIST_ENTRIES;
        let mut out = results.join("\n");
        if truncated {
            out.push_str(&format!("\n... (dibatasi {} file)", MAX_LIST_ENTRIES));
        }
        Ok(out)
    }

    fn collect_files(&self, dir: &Path, out: &mut Vec<String>) {
        if out.len() >= MAX_LIST_ENTRIES {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut list: Vec<_> = entries.flatten().collect();
        list.sort_by_key(|e| e.file_name());

        for entry in list {
            if out.len() >= MAX_LIST_ENTRIES {
                return;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let path = entry.path();
            if should_skip_dir(&name) {
                continue;
            }
            if path.is_dir() {
                self.collect_files(&path, out);
            } else if let Ok(rel) = path.strip_prefix(&self.root) {
                out.push(display_rel(rel));
            }
        }
    }

    pub fn read_file(&self, rel: &str) -> Result<String, String> {
        let (full, display) = self.resolve_safe(rel)?;
        if !full.is_file() {
            return Err(format!("File tidak ditemukan: {}", display));
        }
        let content = fs::read_to_string(&full)
            .map_err(|e| format!("Gagal membaca '{}': {}", display, e))?;
        let numbered: Vec<String> = content
            .lines()
            .enumerate()
            .map(|(i, line)| format!("{:>4} | {}", i + 1, line))
            .collect();
        let out = if numbered.is_empty() {
            "(file kosong)".to_string()
        } else {
            numbered.join("\n")
        };
        Ok(clip_output(&out))
    }

    pub fn read_file_raw(&self, rel: &str) -> Result<(String, String), String> {
        let (full, display) = self.resolve_safe(rel)?;
        if !full.is_file() {
            return Err(format!("File tidak ditemukan: {}", display));
        }
        let content = fs::read_to_string(&full)
            .map_err(|e| format!("Gagal membaca '{}': {}", display, e))?;
        Ok((display, clip_output(&content)))
    }

    pub fn write_file(&mut self, rel: &str, content: &str) -> Result<String, String> {
        let (full, display) = self.resolve_safe(rel)?;
        if display == "." {
            return Err("Path file tidak boleh '.'".to_string());
        }
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Gagal membuat folder untuk '{}': {}", display, e))?;
        }

        let previous_content = if full.is_file() {
            fs::read_to_string(&full).ok()
        } else {
            None
        };
        let existed = previous_content.is_some();

        fs::write(&full, content)
            .map_err(|e| format!("Gagal menulis '{}': {}", display, e))?;

        self.undo_stack.push(UndoEntry {
            rel_path: display.clone(),
            abs_path: full,
            previous_content,
        });

        let lines = content.lines().count();
        let action = if existed { "Diperbarui" } else { "Dibuat" };
        Ok(format!(
            "{} '{}' ({} baris, {} byte)",
            action,
            display,
            lines,
            content.len()
        ))
    }

    pub fn edit_file(&mut self, rel: &str, target: &str, replacement: &str) -> Result<String, String> {
        if target.is_empty() {
            return Err("Parameter 'target' tidak boleh kosong".to_string());
        }
        let (full, display) = self.resolve_safe(rel)?;
        if !full.is_file() {
            return Err(format!("File tidak ditemukan: {}", display));
        }
        let content = fs::read_to_string(&full)
            .map_err(|e| format!("Gagal membaca '{}': {}", display, e))?;
        let count = content.matches(target).count();
        if count == 0 {
            return Err(format!("Teks target tidak ditemukan di '{}'", display));
        }
        if count > 1 {
            return Err(format!(
                "Teks target muncul {} kali di '{}'. Berikan konteks lebih spesifik.",
                count, display
            ));
        }
        let updated = content.replacen(target, replacement, 1);
        fs::write(&full, &updated)
            .map_err(|e| format!("Gagal menyimpan '{}': {}", display, e))?;

        self.undo_stack.push(UndoEntry {
            rel_path: display.clone(),
            abs_path: full,
            previous_content: Some(content),
        });

        Ok(format!("Berhasil mengedit '{}' (1 penggantian diterapkan)", display))
    }

    pub fn search_text(&self, query: &str) -> Result<String, String> {
        let q = query.trim();
        if q.is_empty() {
            return Err("Query pencarian tidak boleh kosong".to_string());
        }
        let q_lower = q.to_ascii_lowercase();
        let mut files = Vec::new();
        self.collect_files(&self.root, &mut files);

        let mut hits = Vec::new();
        for rel in files {
            if hits.len() >= MAX_SEARCH_HITS {
                break;
            }
            let full = self.root.join(&rel);
            let Ok(content) = fs::read_to_string(&full) else {
                continue;
            };
            for (idx, line) in content.lines().enumerate() {
                if line.to_ascii_lowercase().contains(&q_lower) {
                    hits.push(format!("{}:{}: {}", rel, idx + 1, line.trim()));
                    if hits.len() >= MAX_SEARCH_HITS {
                        break;
                    }
                }
            }
        }
        if hits.is_empty() {
            return Ok(format!("Tidak ada kecocokan untuk '{}'", q));
        }
        Ok(clip_output(&hits.join("\n")))
    }

    pub fn run_command(&self, cmd: &str) -> Result<String, String> {
        let trimmed = cmd.trim();
        if trimmed.is_empty() {
            return Err("Perintah kosong".to_string());
        }
        let output = if cfg!(windows) {
            Command::new("powershell")
                .args(["-NoProfile", "-Command", trimmed])
                .current_dir(&self.root)
                .output()
        } else {
            Command::new("sh")
                .args(["-c", trimmed])
                .current_dir(&self.root)
                .output()
        }
        .map_err(|e| format!("Gagal menjalankan perintah: {}", e))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let code = output.status.code().unwrap_or(-1);

        let mut combined = format!("Exit code: {}\n", code);
        if !stdout.trim().is_empty() {
            combined.push_str("--- stdout ---\n");
            combined.push_str(&stdout);
            if !combined.ends_with('\n') {
                combined.push('\n');
            }
        }
        if !stderr.trim().is_empty() {
            combined.push_str("--- stderr ---\n");
            combined.push_str(&stderr);
        }
        if stdout.trim().is_empty() && stderr.trim().is_empty() {
            combined.push_str("(tanpa output)");
        }
        Ok(clip_output(&combined))
    }

    pub fn undo_last(&mut self) -> Result<String, String> {
        let entry = self
            .undo_stack
            .pop()
            .ok_or_else(|| "Tidak ada perubahan file untuk di-undo.".to_string())?;
        match entry.previous_content {
            Some(prev) => {
                fs::write(&entry.abs_path, prev)
                    .map_err(|e| format!("Gagal mengembalikan '{}': {}", entry.rel_path, e))?;
                Ok(format!("Berhasil mengembalikan '{}'", entry.rel_path))
            }
            None => {
                if entry.abs_path.exists() {
                    fs::remove_file(&entry.abs_path)
                        .map_err(|e| format!("Gagal menghapus '{}': {}", entry.rel_path, e))?;
                }
                Ok(format!("File baru '{}' dihapus (undo).", entry.rel_path))
            }
        }
    }
}

fn should_skip_dir(name: &str) -> bool {
    matches!(
        name,
        ".git" | "target" | "node_modules" | ".next" | "dist" | "__pycache__" | ".venv"
    )
}

fn display_rel(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    if s.is_empty() {
        ".".to_string()
    } else {
        s
    }
}

fn clip_output(s: &str) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(MAX_OUTPUT_CHARS).collect();
    if chars.next().is_some() {
        format!("{}\n... (output dipotong)", head)
    } else {
        head
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("vibe_cli_test_{}_{}", label, nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn blocks_path_traversal() {
        let dir = make_temp_dir("traversal");
        let ws = Workspace::new(dir.clone());
        assert!(ws.resolve_safe("../secret.txt").is_err());
        assert!(ws.resolve_safe("a/../../secret.txt").is_err());
        assert!(ws.resolve_safe("src/main.rs").is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_edit_read_and_undo() {
        let dir = make_temp_dir("undo");
        let mut ws = Workspace::new(dir.clone());

        ws.write_file("hello.txt", "halo dunia\n").unwrap();
        ws.edit_file("hello.txt", "dunia", "rust").unwrap();
        let read = ws.read_file("hello.txt").unwrap();
        assert!(read.contains("halo rust"));

        // First undo reverts edit
        ws.undo_last().unwrap();
        let read2 = ws.read_file("hello.txt").unwrap();
        assert!(read2.contains("halo dunia"));

        // Second undo removes created file
        ws.undo_last().unwrap();
        assert!(!dir.join("hello.txt").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
