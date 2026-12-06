
use globset::{Glob, GlobMatcher};
use ignore::WalkBuilder;
use regex::RegexBuilder;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use super::file_state::{is_likely_binary, safe_resolve};

const MAX_GREP_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LINE_DISPLAY_CHARS: usize = 280;

fn is_skipped_dir_name(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "node_modules"
            | "target"
            | "dist"
            | "build"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".next"
            | ".nuxt"
            | ".svelte-kit"
            | "coverage"
    )
}

fn compile_glob(pattern: &str) -> Result<GlobMatcher, String> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return Err("Glob pattern cannot be empty.".into());
    }
    let normalized = trimmed.replace('\\', "/");
    Glob::new(&normalized)
        .map(|g| g.compile_matcher())
        .map_err(|e| format!("Invalid glob pattern '{}': {}", pattern, e))
}

fn matches_glob(matcher: &GlobMatcher, rel_path: &str, file_name: &str, pattern_has_slash: bool) -> bool {
    if matcher.is_match(rel_path) {
        return true;
    }
    if !pattern_has_slash && matcher.is_match(file_name) {
        return true;
    }
    false
}

pub fn glob_files(
    project_root: Option<&str>,
    pattern: &str,
    sub_path: Option<&str>,
    max_results: Option<usize>,
) -> String {
    let root_base = match safe_resolve(project_root, ".") {
        Ok(p) => p,
        Err(e) => return format!("Error: {}", e),
    };
    let search_root = match safe_resolve(project_root, sub_path.unwrap_or(".")) {
        Ok(p) => p,
        Err(e) => return format!("Error: {}", e),
    };

    let matcher = match compile_glob(pattern) {
        Ok(m) => m,
        Err(e) => return format!("Error: {}", e),
    };
    let has_slash = pattern.contains('/') || pattern.contains('\\');
    let cap = max_results.unwrap_or(100).clamp(1, 300);

    let mut walker = WalkBuilder::new(&search_root);
    walker
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                let name = entry.file_name().to_string_lossy();
                return !is_skipped_dir_name(&name);
            }
            true
        });

    let mut found: Vec<(String, u128)> = Vec::new();
    for entry in walker.build().flatten() {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let path = entry.path();
        let rel = path
            .strip_prefix(&root_base)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if matches_glob(&matcher, &rel, fname, has_slash) {
            let mtime = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis())
                .unwrap_or(0);
            found.push((rel, mtime));
        }
    }

    if found.is_empty() {
        return format!("No files matching '{}' found.", pattern);
    }

    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let total = found.len();
    let shown: Vec<String> = found.into_iter().take(cap).map(|(p, _)| p).collect();
    let mut out = format!("Found {} file(s) matching '{}':\n\n{}", total, pattern, shown.join("\n"));
    if total > cap {
        out.push_str(&format!(
            "\n\n... (+{} more files omitted; narrow your `pattern` or `sub_path`)",
            total - cap
        ));
    }
    out
}

fn truncate_line(line: &str) -> String {
    let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
    if trimmed.chars().count() <= MAX_LINE_DISPLAY_CHARS {
        trimmed.to_string()
    } else {
        let cut: String = trimmed.chars().take(MAX_LINE_DISPLAY_CHARS).collect();
        format!("{cut}… [line truncated]")
    }
}

pub fn grep_files(
    project_root: Option<&str>,
    pattern: &str,
    sub_path: Option<&str>,
    include: Option<&str>,
    case_insensitive: bool,
    context_lines: usize,
    max_matches: Option<usize>,
) -> String {
    if pattern.trim().is_empty() {
        return "Error: search pattern cannot be empty.".to_string();
    }

    let root_base = match safe_resolve(project_root, ".") {
        Ok(p) => p,
        Err(e) => return format!("Error: {}", e),
    };
    let search_root = match safe_resolve(project_root, sub_path.unwrap_or(".")) {
        Ok(p) => p,
        Err(e) => return format!("Error: {}", e),
    };

    let mut used_literal_fallback = false;
    let re = match RegexBuilder::new(pattern).case_insensitive(case_insensitive).build() {
        Ok(r) => r,
        Err(_) => {
            used_literal_fallback = true;
            match RegexBuilder::new(&regex::escape(pattern))
                .case_insensitive(case_insensitive)
                .build()
            {
                Ok(r) => r,
                Err(e) => return format!("Error compiling pattern: {}", e),
            }
        }
    };

    let include_matcher = match include.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(inc) => match compile_glob(inc) {
            Ok(m) => Some((m, inc.contains('/') || inc.contains('\\'))),
            Err(e) => return format!("Error: {}", e),
        },
        None => None,
    };

    let ctx_n = context_lines.min(3);
    let cap = max_matches.unwrap_or(60).clamp(1, 200);

    let mut walker = WalkBuilder::new(&search_root);
    walker
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                let name = entry.file_name().to_string_lossy();
                return !is_skipped_dir_name(&name);
            }
            true
        });

    let mut results: Vec<String> = Vec::new();
    let mut total_hits: usize = 0;
    let mut files_matched: usize = 0;
    let mut truncated = false;

    for entry in walker.build().flatten() {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let path = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.len() > MAX_GREP_FILE_BYTES {
                continue;
            }
        }

        let rel = path
            .strip_prefix(&root_base)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");

        if let Some((ref inc_m, has_slash)) = include_matcher {
            if !matches_glob(inc_m, &rel, fname, has_slash) {
                continue;
            }
        }

        let Ok(raw_bytes) = fs::read(path) else { continue; };
        if is_likely_binary(&raw_bytes) {
            continue;
        }
        let Ok(content) = String::from_utf8(raw_bytes) else { continue; };

        let lines: Vec<&str> = content.lines().collect();
        let mut file_had_hit = false;

        for (idx, line) in lines.iter().enumerate() {
            if re.is_match(line) {
                if !file_had_hit {
                    file_had_hit = true;
                    files_matched += 1;
                }
                total_hits += 1;
                if results.len() < cap {
                    if ctx_n == 0 {
                        results.push(format!("{}:{}: {}", rel, idx + 1, truncate_line(line)));
                    } else {
                        let start = idx.saturating_sub(ctx_n);
                        let end = (idx + ctx_n).min(lines.len().saturating_sub(1));
                        let mut block = Vec::new();
                        for j in start..=end {
                            let marker = if j == idx { ":" } else { "-" };
                            block.push(format!("{}{}{}: {}", rel, marker, j + 1, truncate_line(lines[j])));
                        }
                        results.push(block.join("\n"));
                    }
                } else {
                    truncated = true;
                    break;
                }
            }
        }

        if truncated {
            break;
        }
    }

    if results.is_empty() {
        return format!("No matches found for '{}'.", pattern);
    }

    let note = if used_literal_fallback { " [literal fallback]" } else { "" };
    let mut out = format!(
        "Found {} match(es) across {} file(s) for '{}'{}:\n\n{}",
        total_hits,
        files_matched,
        pattern,
        note,
        results.join(if ctx_n > 0 { "\n--\n" } else { "\n" })
    );
    if truncated {
        out.push_str(&format!(
            "\n\n... (capped at {} matches; narrow with `sub_path` or `include`)",
            cap
        ));
    }
    out
}

fn fmt_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

pub fn list_dir(project_root: Option<&str>, path: &str, depth: Option<usize>, show_hidden: bool) -> String {
    let resolved = match safe_resolve(project_root, path) {
        Ok(p) => p,
        Err(e) => return format!("Error: {}", e),
    };

    if !resolved.is_dir() {
        return format!("Error: '{}' is not a directory.", path);
    }

    let max_depth = depth.unwrap_or(1).clamp(1, 3);
    let mut lines: Vec<String> = Vec::new();
    let max_entries = 160;

    fn render_tree(
        dir: &Path,
        cur_depth: usize,
        max_depth: usize,
        show_hidden: bool,
        out: &mut Vec<String>,
        max_entries: usize,
    ) {
        if out.len() >= max_entries {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return; };
        let mut dirs = Vec::new();
        let mut files = Vec::new();

        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !show_hidden && (name.starts_with('.') || is_skipped_dir_name(&name)) {
                continue;
            }
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                dirs.push((name, entry.path()));
            } else {
                let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
                files.push((name, sz));
            }
        }

        dirs.sort_by(|a, b| a.0.cmp(&b.0));
        files.sort_by(|a, b| a.0.cmp(&b.0));

        let indent = "  ".repeat(cur_depth);

        for (name, p) in dirs {
            if out.len() >= max_entries {
                break;
            }
            out.push(format!("{indent}{name}/"));
            if cur_depth < max_depth {
                render_tree(&p, cur_depth + 1, max_depth, show_hidden, out, max_entries);
            }
        }

        for (name, sz) in files {
            if out.len() >= max_entries {
                break;
            }
            out.push(format!("{indent}{name}  ({})", fmt_size(sz)));
        }
    }

    render_tree(&resolved, 1, max_depth, show_hidden, &mut lines, max_entries);

    let display_path = if path.trim().is_empty() || path == "." {
        "project root".to_string()
    } else {
        path.to_string()
    };

    if lines.is_empty() {
        format!("Directory: {display_path}\n  (empty)\n")
    } else {
        let mut out = format!("Directory: {display_path} (depth {max_depth})\n{}\n", lines.join("\n"));
        if lines.len() >= max_entries {
            out.push_str("  ... (output capped; inspect a subdirectory or use `glob`)\n");
        }
        out
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct WorkspacePathEntry {
    pub path: String,
    pub name: String,
    pub dir: String,
    pub size: u64,
    pub is_dir: bool,
}

pub fn list_workspace_tree(project_root: Option<&str>, max_entries: usize) -> Result<Vec<WorkspacePathEntry>, String> {
    let root = safe_resolve(project_root, ".")?;
    let mut walker = WalkBuilder::new(&root);
    walker
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                let name = entry.file_name().to_string_lossy();
                return !is_skipped_dir_name(&name);
            }
            true
        });

    let cap = max_entries.clamp(50, 5000);
    let mut out = Vec::new();
    for entry in walker.build().flatten() {
        if entry.depth() == 0 {
            continue;
        }
        let path = entry.path();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            continue;
        }
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let (dir, name) = match rel.rsplit_once('/') {
            Some((d, n)) => (d.to_string(), n.to_string()),
            None => (String::new(), rel.clone()),
        };
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        out.push(WorkspacePathEntry {
            path: rel,
            name,
            dir,
            size,
            is_dir: false,
        });
        if out.len() >= cap {
            break;
        }
    }

    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

pub fn search_workspace_paths(
    project_root: Option<&str>,
    query: &str,
    limit: usize,
) -> Result<Vec<WorkspacePathEntry>, String> {
    let all = list_workspace_tree(project_root, 3000)?;
    let q = query.trim().to_ascii_lowercase();
    let cap = limit.clamp(1, 30);

    if q.is_empty() {
        return Ok(all.into_iter().take(cap).collect());
    }

    let mut scored: Vec<(i32, WorkspacePathEntry)> = Vec::new();
    for item in all {
        let name_low = item.name.to_ascii_lowercase();
        let path_low = item.path.to_ascii_lowercase();

        let score = if name_low == q {
            1000
        } else if name_low.starts_with(&q) {
            800 - (name_low.len() as i32)
        } else if name_low.contains(&q) {
            600 - (name_low.find(&q).unwrap_or(0) as i32) * 3 - (name_low.len() as i32)
        } else if path_low.contains(&q) {
            400 - (path_low.len() as i32)
        } else if is_subsequence(&q, &name_low) {
            250 - (name_low.len() as i32)
        } else if is_subsequence(&q, &path_low) {
            120 - (path_low.len() as i32)
        } else {
            continue;
        };
        scored.push((score, item));
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
    Ok(scored.into_iter().take(cap).map(|(_, it)| it).collect())
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut n_chars = needle.chars();
    let mut cur = match n_chars.next() {
        Some(c) => c,
        None => return true,
    };
    for hc in haystack.chars() {
        if hc == cur {
            cur = match n_chars.next() {
                Some(c) => c,
                None => return true,
            };
        }
    }
    false
}
