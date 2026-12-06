
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_READ_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct FileSnapshot {
    pub sha256: String,
    pub size: u64,
    pub mtime_ms: u128,
}

#[derive(Default)]
pub struct FileStateTracker {
    snapshots: Mutex<HashMap<PathBuf, FileSnapshot>>,
}

static GLOBAL_FILE_TRACKER: OnceLock<FileStateTracker> = OnceLock::new();

pub fn global_file_tracker() -> &'static FileStateTracker {
    GLOBAL_FILE_TRACKER.get_or_init(FileStateTracker::default)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:02x}", b);
    }
    out
}

fn file_mtime_ms(path: &Path) -> u128 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

impl FileStateTracker {
    pub fn record(&self, path: &Path, content: &str) {
        let key = normalize_tracker_key(path);
        let snap = FileSnapshot {
            sha256: sha256_hex(content.as_bytes()),
            size: content.len() as u64,
            mtime_ms: file_mtime_ms(path),
        };
        let mut guard = self.snapshots.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() > 2000 {
            guard.clear();
        }
        guard.insert(key, snap);
    }

    pub fn was_seen(&self, path: &Path) -> bool {
        let key = normalize_tracker_key(path);
        self.snapshots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&key)
    }

    pub fn check_not_stale(&self, path: &Path, current_content: &str) -> Result<(), String> {
        let key = normalize_tracker_key(path);
        let guard = self.snapshots.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.get(&key) {
            let cur_hash = sha256_hex(current_content.as_bytes());
            if cur_hash != prev.sha256 {
                return Err(format!(
                    "Stale-read protection: '{}' changed on disk since you last read it. Call `read_file` to inspect the latest version before editing.",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or("file")
                ));
            }
        }
        Ok(())
    }

    pub fn check_can_overwrite(&self, path: &Path, display_path: &str, current_content: &str) -> Result<(), String> {
        if current_content.trim().is_empty() {
            return Ok(());
        }
        if !self.was_seen(path) {
            return Err(format!(
                "Safety check: '{}' already exists ({} lines) and has not been read yet. Call `read_file` first, or use `edit_file` / `patch_lines` to avoid blindly overwriting existing code.",
                display_path,
                current_content.lines().count()
            ));
        }
        self.check_not_stale(path, current_content)
    }
}

fn normalize_tracker_key(p: &Path) -> PathBuf {
    let s = clean_path_str(p);
    #[cfg(windows)]
    {
        PathBuf::from(s.to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        PathBuf::from(s)
    }
}

pub fn clean_path_str(p: &Path) -> String {
    let s = p.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        s.to_string()
    }
}

pub(crate) fn smills_home_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        PathBuf::from(profile).join(".smills")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".smills")
    } else {
        PathBuf::from(".smills")
    }
}

pub fn get_nest_dir() -> PathBuf {
    let base = smills_home_dir().join("nest");
    if !base.exists() {
        let _ = fs::create_dir_all(&base);
    }
    base
}

pub fn get_chat_files_dir() -> PathBuf {
    let base = smills_home_dir().join("chat_files");
    if !base.exists() {
        let _ = fs::create_dir_all(&base);
    }
    base
}

pub fn get_artifacts_dir() -> PathBuf {
    let base = smills_home_dir().join("artifacts");
    if !base.exists() {
        let _ = fs::create_dir_all(&base);
    }
    base
}

pub fn save_artifact(prefix: &str, content: &str) -> Option<PathBuf> {
    let dir = get_artifacts_dir();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let safe_prefix: String = prefix
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .take(24)
        .collect();
    let file_path = dir.join(format!("{safe_prefix}_{ts}.log"));
    fs::write(&file_path, content).ok()?;
    Some(file_path)
}

pub fn safe_resolve_for_mode(project_root: Option<&str>, path: &str, is_code: bool) -> Result<PathBuf, String> {
    let fallback_holder;
    let root = if !is_code {
        let chat_dir = get_chat_files_dir();
        fallback_holder = chat_dir.to_string_lossy().to_string();
        &fallback_holder
    } else {
        match project_root.map(|s| s.trim()).filter(|s| !s.is_empty()) {
            Some(r) => r,
            None => {
                let nest = get_nest_dir();
                fallback_holder = nest.to_string_lossy().to_string();
                &fallback_holder
            }
        }
    };

    let is_explicit_code_root = is_code
        && project_root
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);

    let root_path = Path::new(root);
    if !root_path.exists() {
        if is_explicit_code_root {
            return Err(format!("Workspace folder '{}' does not exist.", root));
        }
        let _ = fs::create_dir_all(root_path);
    }
    let root_canonical = root_path
        .canonicalize()
        .map_err(|e| format!("Workspace folder '{}' not accessible: {}", root, e))?;

    let root_clean_str = clean_path_str(&root_canonical);
    let root_clean_path = PathBuf::from(&root_clean_str);

    #[cfg(windows)]
    let raw = path.trim().replace('/', "\\");
    #[cfg(not(windows))]
    let raw = path.trim().replace('\\', "/");

    let raw_clean = raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string();

    let sep = std::path::MAIN_SEPARATOR;
    let trimmed = {
        #[cfg(windows)]
        {
            let raw_low = raw_clean.to_ascii_lowercase();
            let root_clean_low = root_clean_str.to_ascii_lowercase();
            let root_low = root.to_ascii_lowercase();
            let strip_if_bounded = |s: &str, prefix_len: usize| -> Option<String> {
                let rest = &s[prefix_len..];
                if rest.is_empty() || rest.starts_with('\\') || rest.starts_with('/') {
                    Some(rest.trim_start_matches(['\\', '/']).to_string())
                } else {
                    None
                }
            };
            if raw_low.starts_with(&root_clean_low) {
                strip_if_bounded(&raw_clean, root_clean_str.len()).unwrap_or(raw_clean)
            } else if raw_low.starts_with(&root_low) {
                strip_if_bounded(&raw_clean, root.len()).unwrap_or(raw_clean)
            } else {
                raw_clean
            }
        }
        #[cfg(not(windows))]
        {
            let strip_if_bounded = |s: &str, prefix_len: usize| -> Option<String> {
                let rest = &s[prefix_len..];
                if rest.is_empty() || rest.starts_with(sep) {
                    Some(rest.trim_start_matches(sep).to_string())
                } else {
                    None
                }
            };
            if raw_clean.starts_with(&root_clean_str) {
                strip_if_bounded(&raw_clean, root_clean_str.len()).unwrap_or(raw_clean)
            } else if raw_clean.starts_with(root) {
                strip_if_bounded(&raw_clean, root.len()).unwrap_or(raw_clean)
            } else {
                raw_clean
            }
        }
    };
    let _ = sep;

    let trimmed = trimmed.as_str();
    if trimmed.is_empty() || trimmed == "." {
        return Ok(root_clean_path);
    }

    let p = Path::new(trimmed);
    for comp in p.components() {
        match comp {
            Component::ParentDir => return Err("Path traversal ('..') is not allowed.".into()),
            Component::Prefix(_) | Component::RootDir => {
                return Err("Absolute or drive-prefixed paths outside workspace are not allowed.".into());
            }
            _ => {}
        }
    }

    let full = root_clean_path.join(p);

    let is_within_root = |candidate: &Path| -> bool {
        #[cfg(windows)]
        {
            let r_low = clean_path_str(&root_clean_path).to_ascii_lowercase();
            let c_low = clean_path_str(candidate).to_ascii_lowercase();
            Path::new(&c_low).starts_with(Path::new(&r_low))
        }
        #[cfg(not(windows))]
        {
            candidate.starts_with(&root_clean_path)
        }
    };

    let mut existing_ancestor = full.as_path();
    while !existing_ancestor.exists() {
        match existing_ancestor.parent() {
            Some(par) => existing_ancestor = par,
            None => return Err("Path escapes the project root.".into()),
        }
    }

    let canon_ancestor = existing_ancestor
        .canonicalize()
        .map_err(|e| format!("Cannot resolve path ancestor: {}", e))?;
    let clean_ancestor = PathBuf::from(clean_path_str(&canon_ancestor));
    if !is_within_root(&clean_ancestor) {
        return Err("Path escapes the project root (symlink/junction blocked).".into());
    }

    let resolved = if full.exists() {
        clean_ancestor
    } else {
        let rel_tail = full
            .strip_prefix(existing_ancestor)
            .map_err(|_| "Path resolution error.".to_string())?;
        clean_ancestor.join(rel_tail)
    };

    if !is_within_root(&resolved) {
        return Err("Path escapes the project root.".into());
    }

    Ok(resolved)
}

pub fn safe_resolve(project_root: Option<&str>, path: &str) -> Result<PathBuf, String> {
    safe_resolve_for_mode(project_root, path, true)
}

fn resolve_readable(project_root: Option<&str>, path: &str) -> Result<PathBuf, String> {
    let trimmed = path.trim();
    if let Ok(art_root) = get_artifacts_dir().canonicalize() {
        let candidate = Path::new(trimmed);
        if candidate.is_absolute() && candidate.exists() {
            if let Ok(canon) = candidate.canonicalize() {
                let art_clean = PathBuf::from(clean_path_str(&art_root));
                let can_clean = PathBuf::from(clean_path_str(&canon));
                if can_clean.starts_with(&art_clean) {
                    return Ok(can_clean);
                }
            }
        }
    }
    safe_resolve(project_root, path)
}

pub fn short_line_hash(line: &str) -> String {
    let mut hash: u32 = 2166136261;
    for b in line.trim_end_matches(&['\r', '\n'][..]).as_bytes() {
        hash ^= *b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    format!("{:02x}", (hash ^ (hash >> 8)) & 0xFF)
}

pub fn is_likely_binary(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(8192)];
    sample.contains(&0u8)
}

pub fn read_file(
    project_root: Option<&str>,
    path: &str,
    start_line: Option<usize>,
    end_line: Option<usize>,
) -> String {
    let resolved = match resolve_readable(project_root, path) {
        Ok(p) => p,
        Err(e) => return format!("Error: {}", e),
    };

    let meta = match fs::metadata(&resolved) {
        Ok(m) => m,
        Err(e) => return format!("Error reading '{}': {}", path, e),
    };

    if meta.is_dir() {
        return format!("Error: '{}' is a directory. Use `list_dir` instead.", path);
    }

    if meta.len() > MAX_READ_BYTES {
        return format!(
            "Error: '{}' is {:.2} MB (exceeds 4 MB safe read limit). Use `grep` to search inside it or `run_command` to inspect specific slices.",
            path,
            meta.len() as f64 / (1024.0 * 1024.0)
        );
    }

    let raw_bytes = match fs::read(&resolved) {
        Ok(b) => b,
        Err(e) => return format!("Error reading '{}': {}", path, e),
    };

    if is_likely_binary(&raw_bytes) {
        return format!(
            "Binary file '{}' ({} bytes) cannot be displayed as UTF-8 text.",
            path,
            raw_bytes.len()
        );
    }

    let content = match String::from_utf8(raw_bytes) {
        Ok(s) => s,
        Err(_) => return format!("Error: '{}' is not valid UTF-8 text.", path),
    };

    global_file_tracker().record(&resolved, &content);

    let lines: Vec<&str> = content.lines().collect();
    let total = lines.len();
    if total == 0 {
        return format!("File '{}' is empty (0 lines).", path);
    }

    let file_name_low = resolved
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_lockfile = matches!(
        file_name_low.as_str(),
        "package-lock.json" | "cargo.lock" | "yarn.lock" | "pnpm-lock.yaml" | "bun.lockb"
    );
    if is_lockfile && start_line.is_none() && end_line.is_none() && total > 45 {
        let slice: Vec<String> = lines[..45]
            .iter()
            .enumerate()
            .map(|(i, l)| format!("{:>5}:{} | {}", i + 1, short_line_hash(l), l))
            .collect();
        return format!(
            "File: {} (lockfile — auto-truncated to first 45 of {} lines to save context)\n\n{}\n\n[Pass explicit start_line/end_line if you truly need deeper lines.]",
            path,
            total,
            slice.join("\n")
        );
    }

    let (s, e, capped) = match (start_line, end_line) {
        (Some(st), Some(en)) => {
            let s = st.max(1);
            let e = en.min(total).max(s);
            let cap = (e - s + 1) > 400;
            let e_capped = if cap { s + 399 } else { e };
            (s, e_capped, cap)
        }
        (Some(st), None) => {
            let s = st.max(1);
            let e = (s + 249).min(total);
            (s, e, e < total)
        }
        (None, Some(en)) => {
            let e = en.min(total).max(1);
            (1, e, false)
        }
        (None, None) => {
            if total > 300 {
                (1, 300, true)
            } else {
                (1, total, false)
            }
        }
    };

    if s > total {
        return format!("Error: start_line {} exceeds file length ({} lines).", s, total);
    }

    let slice: Vec<String> = lines[(s - 1)..e]
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let line_no = s + i;
            let h = short_line_hash(l);
            format!("{:>5}:{} | {}", line_no, h, l)
        })
        .collect();

    let mut out = format!(
        "File: {}\nLines {}-{} of {}\n\n{}",
        path,
        s,
        e,
        total,
        slice.join("\n")
    );

    if capped {
        out.push_str(&format!(
            "\n\n[Showing lines {}-{} of {}. Call `read_file` with start_line={} to read further.]",
            s,
            e,
            total,
            e + 1
        ));
    }

    out
}

pub fn detect_git_branch(root: &Path) -> Option<String> {
    let dot_git = root.join(".git");
    let head_path = if dot_git.is_dir() {
        dot_git.join("HEAD")
    } else if dot_git.is_file() {

        let txt = fs::read_to_string(&dot_git).ok()?;
        let gitdir = txt.trim().strip_prefix("gitdir:")?.trim();
        let dir_path = Path::new(gitdir);
        if dir_path.is_absolute() {
            dir_path.join("HEAD")
        } else {
            root.join(dir_path).join("HEAD")
        }
    } else {
        return None;
    };

    let head = fs::read_to_string(head_path).ok()?;
    let trimmed = head.trim();
    if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
        Some(branch.to_string())
    } else if trimmed.len() >= 7 {
        Some(format!("detached@{}", &trimmed[..7]))
    } else {
        None
    }
}

pub fn build_local_context_snapshot_for_mode(project_root: Option<&str>, is_code: bool) -> String {
    if !is_code {
        return String::new();
    }
    let Ok(root) = safe_resolve_for_mode(project_root, ".", true) else {
        return String::new();
    };
    let root_display = clean_path_str(&root).replace('\\', "/");

    let mut entries_list: Vec<String> = Vec::new();
    if let Ok(rd) = fs::read_dir(&root) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if matches!(
                name.as_str(),
                ".git" | "node_modules" | "target" | "dist" | "build" | ".venv" | "__pycache__" | ".next"
            ) {
                continue;
            }
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            entries_list.push(if is_dir { format!("{}/", name) } else { name });
        }
    }
    entries_list.sort();
    let total_entries = entries_list.len();
    if entries_list.len() > 40 {
        entries_list.truncate(40);
        entries_list.push(format!("... (+{} more)", total_entries - 40));
    }

    let mut stack_hints: Vec<String> = Vec::new();
    if root.join("Cargo.toml").exists() || root.join("src-tauri").join("Cargo.toml").exists() {
        stack_hints.push("Rust/Cargo (`cargo check`)".into());
    }
    if root.join("package.json").exists() {
        if let Ok(pkg) = fs::read_to_string(root.join("package.json")) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&pkg) {
                let scripts: Vec<String> = v
                    .get("scripts")
                    .and_then(|s| s.as_object())
                    .map(|m| m.keys().take(8).cloned().collect())
                    .unwrap_or_default();
                if !scripts.is_empty() {
                    stack_hints.push(format!("Node.js (scripts: {})", scripts.join(", ")));
                } else {
                    stack_hints.push("Node.js (package.json)".into());
                }
            } else {
                stack_hints.push("Node.js (package.json)".into());
            }
        }
    }
    if root.join("pyproject.toml").exists() || root.join("requirements.txt").exists() {
        stack_hints.push("Python".into());
    }
    if root.join("go.mod").exists() {
        stack_hints.push("Go".into());
    }

    let git_line = match detect_git_branch(&root) {
        Some(b) => format!("\nGit branch: {b}"),
        None => String::new(),
    };

    let folder_name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "workspace".into());

    let files_str = if entries_list.is_empty() {
        "(empty directory)".to_string()
    } else {
        entries_list.join(", ")
    };

    let stack_str = if stack_hints.is_empty() {
        String::new()
    } else {
        format!("\nDetected stack: {}", stack_hints.join(" | "))
    };

    let skills_hint = super::skills::build_skills_catalog_hint(project_root);
    let skills_block = if skills_hint.is_empty() {
        String::new()
    } else {
        format!("\n\n{}", skills_hint)
    };

    format!(
        "<environment_context>\nActive project root (cwd): {root_display} (folder: '{folder_name}'){git_line}\nRULE: You are ALREADY inside '{folder_name}'. Always use relative paths like 'src/app.ts' — NEVER prefix with '{folder_name}/'.\nTop-level entries: {files_str}{stack_str}\n</environment_context>{skills_block}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_resolve_blocks_traversal_and_absolute_escapes() {
        let tmp = std::env::temp_dir().join(format!("smills_fs_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let root_str = tmp.to_string_lossy().to_string();

        assert!(safe_resolve(Some(&root_str), "../outside.txt").is_err());
        assert!(safe_resolve(Some(&root_str), "sub/../../outside.txt").is_err());
        #[cfg(windows)]
        {
            assert!(safe_resolve(Some(&root_str), r"C:\Windows\System32\drivers\etc\hosts").is_err());
            assert!(safe_resolve(Some(&root_str), r"\Windows\win.ini").is_err());
        }
        assert!(safe_resolve(Some(&root_str), "nested/new_dir/file.txt").is_ok());

        let _ = fs::remove_dir_all(&tmp);
    }
}
