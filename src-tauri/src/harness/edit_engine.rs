
use std::fs;

use super::file_state::{global_file_tracker, safe_resolve, safe_resolve_for_mode, short_line_hash};

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct DiffEntry {
    pub kind: String,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub text: String,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct WriteResult {
    pub success: bool,
    pub message: String,
    pub path: String,
    pub is_new: bool,
    pub start_line: usize,
    pub lines_total: usize,
    pub lines_added: usize,
    pub lines_removed: usize,
    pub diff_entries: Vec<DiffEntry>,
    pub final_content: String,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct EditResult {
    pub success: bool,
    pub message: String,
    pub path: String,
    pub start_line: usize,
    pub lines_added: usize,
    pub lines_removed: usize,
    pub diff_entries: Vec<DiffEntry>,
    pub final_content: String,
}

fn restore_file_format(norm_updated: &str, uses_crlf: bool, had_trailing_nl: bool) -> String {
    let mut s = norm_updated.to_string();
    if had_trailing_nl && !s.is_empty() && !s.ends_with('\n') {
        s.push('\n');
    } else if !had_trailing_nl && s.ends_with('\n') {
        s.pop();
    }
    if uses_crlf {
        s.replace('\n', "\r\n")
    } else {
        s
    }
}

pub fn compute_file_diff(
    old_content: &str,
    new_content: &str,
) -> (Vec<DiffEntry>, usize, usize, usize) {
    let norm_old = old_content.replace("\r\n", "\n");
    let norm_new = new_content.replace("\r\n", "\n");

    let old_lines: Vec<&str> = if norm_old.is_empty() { Vec::new() } else { norm_old.lines().collect() };
    let new_lines: Vec<&str> = if norm_new.is_empty() { Vec::new() } else { norm_new.lines().collect() };

    let n_old = old_lines.len();
    let n_new = new_lines.len();

    let mut head = 0;
    while head < n_old && head < n_new && old_lines[head] == new_lines[head] {
        head += 1;
    }

    let mut tail = 0;
    while head + tail < n_old
        && head + tail < n_new
        && old_lines[n_old - 1 - tail] == new_lines[n_new - 1 - tail]
    {
        tail += 1;
    }

    let mid_old = &old_lines[head..n_old - tail];
    let mid_new = &new_lines[head..n_new - tail];

    let mut entries = Vec::with_capacity(n_old + n_new);

    for i in 0..head {
        entries.push(DiffEntry {
            kind: "context".into(),
            old_line: Some(i + 1),
            new_line: Some(i + 1),
            text: old_lines[i].to_string(),
        });
    }

    let m = mid_old.len();
    let n = mid_new.len();

    if m == 0 {
        for (j, l) in mid_new.iter().enumerate() {
            entries.push(DiffEntry {
                kind: "add".into(),
                old_line: None,
                new_line: Some(head + 1 + j),
                text: (*l).to_string(),
            });
        }
    } else if n == 0 {
        for (i, l) in mid_old.iter().enumerate() {
            entries.push(DiffEntry {
                kind: "del".into(),
                old_line: Some(head + 1 + i),
                new_line: None,
                text: (*l).to_string(),
            });
        }
    } else if m.saturating_mul(n) <= 1_000_000 {
        let stride = n + 1;
        let mut dp = vec![0u32; (m + 1) * stride];
        for i in (0..m).rev() {
            for j in (0..n).rev() {
                dp[i * stride + j] = if mid_old[i] == mid_new[j] {
                    1 + dp[(i + 1) * stride + (j + 1)]
                } else {
                    dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
                };
            }
        }

        let mut i = 0;
        let mut j = 0;
        let mut cur_old = head + 1;
        let mut cur_new = head + 1;

        while i < m || j < n {
            if i < m && j < n && mid_old[i] == mid_new[j] {
                entries.push(DiffEntry {
                    kind: "context".into(),
                    old_line: Some(cur_old),
                    new_line: Some(cur_new),
                    text: mid_old[i].to_string(),
                });
                i += 1;
                j += 1;
                cur_old += 1;
                cur_new += 1;
            } else if i < m && (j == n || dp[i * stride + j] == dp[(i + 1) * stride + j]) {
                entries.push(DiffEntry {
                    kind: "del".into(),
                    old_line: Some(cur_old),
                    new_line: None,
                    text: mid_old[i].to_string(),
                });
                i += 1;
                cur_old += 1;
            } else if j < n {
                entries.push(DiffEntry {
                    kind: "add".into(),
                    old_line: None,
                    new_line: Some(cur_new),
                    text: mid_new[j].to_string(),
                });
                j += 1;
                cur_new += 1;
            }
        }
    } else {
        for (i, l) in mid_old.iter().enumerate() {
            entries.push(DiffEntry {
                kind: "del".into(),
                old_line: Some(head + 1 + i),
                new_line: None,
                text: (*l).to_string(),
            });
        }
        for (j, l) in mid_new.iter().enumerate() {
            entries.push(DiffEntry {
                kind: "add".into(),
                old_line: None,
                new_line: Some(head + 1 + j),
                text: (*l).to_string(),
            });
        }
    }

    let new_suffix_start = n_new - tail;
    let old_suffix_start = n_old - tail;
    for k in 0..tail {
        entries.push(DiffEntry {
            kind: "context".into(),
            old_line: Some(old_suffix_start + 1 + k),
            new_line: Some(new_suffix_start + 1 + k),
            text: old_lines[old_suffix_start + k].to_string(),
        });
    }

    let lines_added = entries.iter().filter(|e| e.kind == "add").count();
    let lines_removed = entries.iter().filter(|e| e.kind == "del").count();
    let start_line = entries
        .iter()
        .find(|e| e.kind == "del" || e.kind == "add")
        .and_then(|e| e.old_line.or(e.new_line))
        .unwrap_or(1);

    (entries, lines_added, lines_removed, start_line)
}

pub fn write_file_structured_for_mode(
    project_root: Option<&str>,
    path: &str,
    content: &str,
    append: bool,
    is_code: bool,
) -> WriteResult {
    let empty_res = |msg: String| WriteResult {
        success: false,
        message: msg,
        path: path.to_string(),
        is_new: false,
        start_line: 1,
        lines_total: 0,
        lines_added: 0,
        lines_removed: 0,
        diff_entries: Vec::new(),
        final_content: String::new(),
    };

    if path.trim().is_empty() {
        return empty_res("Error: 'path' parameter is empty.".into());
    }

    let resolved = match safe_resolve_for_mode(project_root, path, is_code) {
        Ok(p) => p,
        Err(e) => return empty_res(format!("Error: {}", e)),
    };

    if let Some(parent) = resolved.parent() {
        if !parent.exists() {
            if let Err(e) = fs::create_dir_all(parent) {
                return empty_res(format!("Error creating directories for '{}': {}", path, e));
            }
        }
    }

    let existed = resolved.exists();
    let old_content = if existed {
        fs::read_to_string(&resolved).unwrap_or_default()
    } else {
        String::new()
    };

    if existed && !append && is_code {
        if let Err(e) = global_file_tracker().check_can_overwrite(&resolved, path, &old_content) {
            return empty_res(e);
        }
    }

    let is_bat = is_batch_file(&resolved);
    let uses_crlf = is_bat || (existed && old_content.contains("\r\n"));
    let final_content = if existed && append {
        let sep = if old_content.ends_with('\n') || old_content.is_empty() { "" } else { if uses_crlf { "\r\n" } else { "\n" } };
        let body = if uses_crlf {
            content.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            content.to_string()
        };
        format!("{old_content}{sep}{body}")
    } else if uses_crlf {
        content.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        content.to_string()
    };
    let final_content = normalize_batch_output(&resolved, final_content);

    if let Err(e) = fs::write(&resolved, &final_content) {
        return empty_res(format!("Error writing '{}': {}", path, e));
    }

    global_file_tracker().record(&resolved, &final_content);

    let (diff_entries, lines_added, lines_removed, start_line) =
        compute_file_diff(&old_content, &final_content);
    let lines_total = final_content.lines().count();

    let message = if !existed {
        format!("Created '{}' ({} lines).", path, lines_total)
    } else if append {
        format!("Appended {} lines to '{}'.", lines_added, path)
    } else {
        format!("Updated '{}' (+{} -{} lines).", path, lines_added, lines_removed)
    };

    WriteResult {
        success: true,
        message,
        path: path.to_string(),
        is_new: !existed,
        start_line,
        lines_total,
        lines_added,
        lines_removed,
        diff_entries,
        final_content,
    }
}

fn min_indent_str<'a>(lines: &[&'a str]) -> &'a str {
    let mut best: Option<&'a str> = None;
    for l in lines {
        if l.trim().is_empty() {
            continue;
        }
        let ws_len = l.len() - l.trim_start().len();
        let ws = &l[..ws_len];
        match best {
            None => best = Some(ws),
            Some(cur) if ws.len() < cur.len() => best = Some(ws),
            _ => {}
        }
    }
    best.unwrap_or("")
}

fn dedent_lines(lines: &[&str]) -> (String, Vec<String>) {
    let indent = min_indent_str(lines).to_string();
    let out = lines
        .iter()
        .map(|l| {
            if l.trim().is_empty() {
                String::new()
            } else {
                l.strip_prefix(&indent).unwrap_or(l).to_string()
            }
        })
        .collect();
    (indent, out)
}

fn reindent_replacement(new_str: &str, target_indent: &str) -> Vec<String> {
    if new_str.is_empty() {
        return Vec::new();
    }
    let raw_lines: Vec<&str> = new_str.split('\n').collect();
    let (_, dedented) = dedent_lines(&raw_lines);
    dedented
        .into_iter()
        .map(|l| {
            if l.is_empty() {
                String::new()
            } else {
                format!("{target_indent}{l}")
            }
        })
        .collect()
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn unescape_common(s: &str) -> String {
    s.replace("\\n", "\n")
        .replace("\\t", "\t")
        .replace("\\\"", "\"")
        .replace("\\'", "'")
}

fn levenshtein_distance(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let m = ac.len();
    let n = bc.len();
    if m == 0 { return n; }
    if n == 0 { return m; }
    if m * n > 60_000 {
        return m.abs_diff(n) + 100;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = usize::from(ac[i - 1] != bc[j - 1]);
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

fn line_similarity(a: &str, b: &str) -> f64 {
    let ta = a.trim();
    let tb = b.trim();
    if ta == tb {
        return 1.0;
    }
    let max_len = ta.chars().count().max(tb.chars().count());
    if max_len == 0 {
        return 1.0;
    }
    let dist = levenshtein_distance(ta, tb);
    1.0 - (dist as f64 / max_len as f64)
}

fn replace_line_range(file_lines: &[&str], start: usize, end: usize, replacement: &[String]) -> String {
    let mut out = Vec::with_capacity(file_lines.len() + replacement.len());
    for l in &file_lines[..start] {
        out.push((*l).to_string());
    }
    out.extend(replacement.iter().cloned());
    for l in &file_lines[end..] {
        out.push((*l).to_string());
    }
    out.join("\n")
}

enum MatchOutcome {
    Replaced { updated: String, tier: &'static str, count: usize },
    Ambiguous { lines: Vec<usize>, tier: &'static str },
    NotFound,
}

fn find_exact_line_numbers(haystack: &str, needle: &str) -> Vec<usize> {
    let mut lines = Vec::new();
    let mut offset = 0;
    while let Some(pos) = haystack[offset..].find(needle) {
        let abs = offset + pos;
        let line_no = haystack[..abs].bytes().filter(|&b| b == b'\n').count() + 1;
        lines.push(line_no);
        offset = abs + needle.len().max(1);
    }
    lines
}

fn apply_resilient_edit(norm_raw: &str, norm_old: &str, norm_new: &str, replace_all: bool) -> MatchOutcome {

    if replace_all {
        let hits = find_exact_line_numbers(norm_raw, norm_old);
        if hits.is_empty() {
            return MatchOutcome::NotFound;
        }
        return MatchOutcome::Replaced {
            updated: norm_raw.replace(norm_old, norm_new),
            tier: "replace_all",
            count: hits.len(),
        };
    }

    let exact_hits = find_exact_line_numbers(norm_raw, norm_old);
    if exact_hits.len() == 1 {
        let pos = norm_raw.find(norm_old).unwrap();
        let updated = format!("{}{}{}", &norm_raw[..pos], norm_new, &norm_raw[pos + norm_old.len()..]);
        return MatchOutcome::Replaced { updated, tier: "exact", count: 1 };
    } else if exact_hits.len() > 1 {
        return MatchOutcome::Ambiguous { lines: exact_hits, tier: "exact" };
    }

    let file_lines: Vec<&str> = norm_raw.split('\n').collect();
    let old_lines: Vec<&str> = norm_old.split('\n').collect();
    let new_lines_owned: Vec<String> = if norm_new.is_empty() {
        Vec::new()
    } else {
        norm_new.split('\n').map(|s| s.to_string()).collect()
    };

    if old_lines.is_empty() || file_lines.len() < old_lines.len() {
        return MatchOutcome::NotFound;
    }

    let win = old_lines.len();

    let mut hits: Vec<usize> = Vec::new();
    for i in 0..=(file_lines.len() - win) {
        if (0..win).all(|j| file_lines[i + j].trim() == old_lines[j].trim()) {
            hits.push(i);
        }
    }
    if hits.len() == 1 {
        let start = hits[0];
        let target_indent = min_indent_str(&file_lines[start..start + win]);
        let rep = if min_indent_str(&old_lines) != target_indent {
            reindent_replacement(norm_new, target_indent)
        } else {
            new_lines_owned.clone()
        };
        return MatchOutcome::Replaced {
            updated: replace_line_range(&file_lines, start, start + win, &rep),
            tier: "line_trimmed",
            count: 1,
        };
    } else if hits.len() > 1 {
        return MatchOutcome::Ambiguous {
            lines: hits.into_iter().map(|i| i + 1).collect(),
            tier: "line_trimmed",
        };
    }

    let (_, old_dedented) = dedent_lines(&old_lines);
    let mut hits = Vec::new();
    for i in 0..=(file_lines.len() - win) {
        let (_, win_dedented) = dedent_lines(&file_lines[i..i + win]);
        if win_dedented == old_dedented {
            hits.push(i);
        }
    }
    if hits.len() == 1 {
        let start = hits[0];
        let target_indent = min_indent_str(&file_lines[start..start + win]);
        let rep = reindent_replacement(norm_new, target_indent);
        return MatchOutcome::Replaced {
            updated: replace_line_range(&file_lines, start, start + win, &rep),
            tier: "indentation_flexible",
            count: 1,
        };
    } else if hits.len() > 1 {
        return MatchOutcome::Ambiguous {
            lines: hits.into_iter().map(|i| i + 1).collect(),
            tier: "indentation_flexible",
        };
    }

    let old_ws: Vec<String> = old_lines.iter().map(|l| collapse_ws(l)).collect();
    let mut hits = Vec::new();
    for i in 0..=(file_lines.len() - win) {
        if (0..win).all(|j| collapse_ws(file_lines[i + j]) == old_ws[j]) {
            hits.push(i);
        }
    }
    if hits.len() == 1 {
        let start = hits[0];
        let target_indent = min_indent_str(&file_lines[start..start + win]);
        let rep = reindent_replacement(norm_new, target_indent);
        return MatchOutcome::Replaced {
            updated: replace_line_range(&file_lines, start, start + win, &rep),
            tier: "whitespace_normalized",
            count: 1,
        };
    } else if hits.len() > 1 {
        return MatchOutcome::Ambiguous {
            lines: hits.into_iter().map(|i| i + 1).collect(),
            tier: "whitespace_normalized",
        };
    }

    let trimmed_old = norm_old.trim_matches('\n');
    if !trimmed_old.is_empty() && trimmed_old != norm_old {
        let trimmed_new = norm_new.trim_matches('\n');
        let sub_hits = find_exact_line_numbers(norm_raw, trimmed_old);
        if sub_hits.len() == 1 {
            let pos = norm_raw.find(trimmed_old).unwrap();
            let updated = format!("{}{}{}", &norm_raw[..pos], trimmed_new, &norm_raw[pos + trimmed_old.len()..]);
            return MatchOutcome::Replaced { updated, tier: "trimmed_boundary", count: 1 };
        }
    }

    if norm_old.contains("\\n") || norm_old.contains("\\t") || norm_old.contains("\\\"") {
        let un_old = unescape_common(norm_old);
        let un_new = unescape_common(norm_new);
        if un_old != norm_old {
            let sub_hits = find_exact_line_numbers(norm_raw, &un_old);
            if sub_hits.len() == 1 {
                let pos = norm_raw.find(&un_old).unwrap();
                let updated = format!("{}{}{}", &norm_raw[..pos], un_new, &norm_raw[pos + un_old.len()..]);
                return MatchOutcome::Replaced { updated, tier: "escape_normalized", count: 1 };
            }
        }
    }

    if win >= 3 {
        let first_anchor = old_lines[0].trim();
        let last_anchor = old_lines[win - 1].trim();
        if !first_anchor.is_empty() && !last_anchor.is_empty() {
            let mut candidates: Vec<(usize, f64)> = Vec::new();
            for i in 0..=(file_lines.len() - win) {
                if file_lines[i].trim() == first_anchor && file_lines[i + win - 1].trim() == last_anchor {
                    let mut sim_sum = 0.0;
                    for j in 1..(win - 1) {
                        sim_sum += line_similarity(file_lines[i + j], old_lines[j]);
                    }
                    let avg = sim_sum / (win - 2) as f64;
                    if avg >= 0.72 {
                        candidates.push((i, avg));
                    }
                }
            }
            candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            let is_clear_winner = candidates.len() == 1
                || (candidates.len() > 1 && (candidates[0].1 - candidates[1].1) >= 0.12);
            if !candidates.is_empty() && is_clear_winner {
                let start = candidates[0].0;
                let target_indent = min_indent_str(&file_lines[start..start + win]);
                let rep = reindent_replacement(norm_new, target_indent);
                return MatchOutcome::Replaced {
                    updated: replace_line_range(&file_lines, start, start + win, &rep),
                    tier: "block_anchor",
                    count: 1,
                };
            }
        }
    }

    if win >= 4 && file_lines.len() <= 5000 {
        let mut candidates: Vec<(usize, f64)> = Vec::new();
        for i in 0..=(file_lines.len() - win) {
            let mut sim_sum = 0.0;
            for j in 0..win {
                sim_sum += line_similarity(file_lines[i + j], old_lines[j]);
            }
            let avg = sim_sum / win as f64;
            if avg >= 0.88 {
                candidates.push((i, avg));
            }
        }
        candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let is_clear_winner = candidates.len() == 1
            || (candidates.len() > 1 && (candidates[0].1 - candidates[1].1) >= 0.08);
        if !candidates.is_empty() && is_clear_winner {
            let start = candidates[0].0;
            let target_indent = min_indent_str(&file_lines[start..start + win]);
            let rep = reindent_replacement(norm_new, target_indent);
            return MatchOutcome::Replaced {
                updated: replace_line_range(&file_lines, start, start + win, &rep),
                tier: "context_fuzzy",
                count: 1,
            };
        }
    }

    MatchOutcome::NotFound
}

pub fn edit_file_structured(
    project_root: Option<&str>,
    path: &str,
    old_str: &str,
    new_str: &str,
    replace_all: bool,
) -> EditResult {
    let empty_res = |msg: String| EditResult {
        success: false,
        message: msg,
        path: path.to_string(),
        start_line: 1,
        lines_added: 0,
        lines_removed: 0,
        diff_entries: Vec::new(),
        final_content: String::new(),
    };

    if path.trim().is_empty() {
        return empty_res("Error: 'path' parameter is empty.".into());
    }
    if old_str.is_empty() {
        return empty_res(
            "Error: 'old_str' cannot be empty. Provide exact target lines to replace, or use `write_file` (with append: true) for appending.".into(),
        );
    }

    let resolved = match safe_resolve(project_root, path) {
        Ok(p) => p,
        Err(e) => return empty_res(format!("Error: {}", e)),
    };
    if !resolved.exists() {
        return empty_res(format!("Error: File '{}' does not exist. Use `write_file` to create it.", path));
    }

    let raw = match fs::read_to_string(&resolved) {
        Ok(c) => c,
        Err(e) => return empty_res(format!("Error reading '{}': {}", path, e)),
    };

    if let Err(e) = global_file_tracker().check_not_stale(&resolved, &raw) {
        return empty_res(e);
    }

    let uses_crlf = raw.contains("\r\n") || is_batch_file(&resolved);
    let had_trailing_nl = raw.ends_with('\n');
    let norm_raw = raw.replace("\r\n", "\n");
    let norm_old = old_str.replace("\r\n", "\n");
    let norm_new = new_str.replace("\r\n", "\n");

    if norm_old == norm_new {
        return empty_res(format!("Notice: 'old_str' and 'new_str' are identical for '{}'.", path));
    }

    let (norm_updated, tier, count) = match apply_resilient_edit(&norm_raw, &norm_old, &norm_new, replace_all) {
        MatchOutcome::Replaced { updated, tier, count } => (updated, tier, count),
        MatchOutcome::Ambiguous { lines, tier } => {
            let line_list: Vec<String> = lines.iter().take(10).map(|l| l.to_string()).collect();
            return empty_res(format!(
                "Error: 'old_str' matched {} places in '{}' (lines: {}, matcher: {}). Include 1–2 extra surrounding lines for uniqueness, or pass `replace_all: true`.",
                lines.len(),
                path,
                line_list.join(", "),
                tier
            ));
        }
        MatchOutcome::NotFound => {
            return empty_res(format!(
                "Error: 'old_str' was not found in '{}' (tried 9 matching tiers). Call `read_file` to check exact current lines, or use `patch_lines` with line numbers & hashes.",
                path
            ));
        }
    };

    let final_disk = normalize_batch_output(
        &resolved,
        restore_file_format(&norm_updated, uses_crlf, had_trailing_nl),
    );
    if let Err(e) = fs::write(&resolved, &final_disk) {
        return empty_res(format!("Error writing edits to '{}': {}", path, e));
    }

    global_file_tracker().record(&resolved, &final_disk);

    let (diff_entries, lines_added, lines_removed, start_line) =
        compute_file_diff(&norm_raw, &norm_updated);

    let note = if count > 1 {
        format!("Replaced {} occurrences in '{}' (+{} -{} lines).", count, path, lines_added, lines_removed)
    } else if tier == "exact" {
        format!("Edited '{}' (+{} -{} lines).", path, lines_added, lines_removed)
    } else {
        format!("Edited '{}' (+{} -{} lines, matched via {}).", path, lines_added, lines_removed, tier)
    };

    EditResult {
        success: true,
        message: note,
        path: path.to_string(),
        start_line,
        lines_added,
        lines_removed,
        diff_entries,
        final_content: norm_updated,
    }
}

pub fn patch_file_lines(
    project_root: Option<&str>,
    path: &str,
    start_line: usize,
    end_line: usize,
    start_hash: Option<&str>,
    end_hash: Option<&str>,
    new_content: &str,
) -> EditResult {
    let empty_res = |msg: String| EditResult {
        success: false,
        message: msg,
        path: path.to_string(),
        start_line: 1,
        lines_added: 0,
        lines_removed: 0,
        diff_entries: Vec::new(),
        final_content: String::new(),
    };

    let resolved = match safe_resolve(project_root, path) {
        Ok(p) => p,
        Err(e) => return empty_res(format!("Error: {}", e)),
    };

    if !resolved.exists() {
        return empty_res(format!("Error: File '{}' not found.", path));
    }

    let raw = match fs::read_to_string(&resolved) {
        Ok(c) => c,
        Err(e) => return empty_res(format!("Error reading '{}': {}", path, e)),
    };

    if let Err(e) = global_file_tracker().check_not_stale(&resolved, &raw) {
        return empty_res(e);
    }

    let uses_crlf = raw.contains("\r\n") || is_batch_file(&resolved);
    let had_trailing_nl = raw.ends_with('\n');
    let norm_raw = raw.replace("\r\n", "\n");
    let file_lines: Vec<&str> = norm_raw.lines().collect();
    let total = file_lines.len();

    if total == 0 {
        return empty_res(format!("Error: '{}' is empty; use `write_file` instead.", path));
    }

    let mut actual_start = start_line.max(1).min(total);
    let mut actual_end = end_line.max(actual_start).min(total);

    if let Some(target_sh) = start_hash.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
        let mut found = false;
        let center = actual_start.saturating_sub(1);
        for offset in 0..=6 {
            if center + offset < total && short_line_hash(file_lines[center + offset]) == target_sh {
                actual_start = center + offset + 1;
                found = true;
                break;
            }
            if center >= offset && short_line_hash(file_lines[center - offset]) == target_sh {
                actual_start = center - offset + 1;
                found = true;
                break;
            }
        }
        if !found {
            return empty_res(format!(
                "Hash mismatch around line {}: expected '{}'. Call `read_file` to get updated line hashes.",
                start_line, target_sh
            ));
        }
    }

    if let Some(target_eh) = end_hash.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
        let mut found = false;
        let center = actual_end.saturating_sub(1);
        for offset in 0..=6 {
            if center + offset < total && short_line_hash(file_lines[center + offset]) == target_eh {
                actual_end = center + offset + 1;
                found = true;
                break;
            }
            if center >= offset && short_line_hash(file_lines[center - offset]) == target_eh {
                actual_end = center - offset + 1;
                found = true;
                break;
            }
        }
        if !found {
            return empty_res(format!(
                "End hash mismatch around line {}: expected '{}'. Call `read_file` to get updated line hashes.",
                end_line, target_eh
            ));
        }
    }

    if actual_end < actual_start {
        actual_end = actual_start;
    }

    let mut new_lines_vec: Vec<String> = Vec::with_capacity(total + 16);
    let start_idx = actual_start.saturating_sub(1);
    let end_idx = actual_end.min(total);

    for l in &file_lines[..start_idx] {
        new_lines_vec.push((*l).to_string());
    }
    if !new_content.is_empty() {
        let norm_new = new_content.replace("\r\n", "\n");
        for l in norm_new.split('\n') {
            new_lines_vec.push(l.to_string());
        }
    }
    for l in &file_lines[end_idx..] {
        new_lines_vec.push((*l).to_string());
    }

    let norm_updated = new_lines_vec.join("\n");
    let final_disk = normalize_batch_output(
        &resolved,
        restore_file_format(&norm_updated, uses_crlf, had_trailing_nl),
    );

    if let Err(e) = fs::write(&resolved, &final_disk) {
        return empty_res(format!("Error writing patch to '{}': {}", path, e));
    }

    global_file_tracker().record(&resolved, &final_disk);

    let (diff_entries, lines_added, lines_removed, start_line) =
        compute_file_diff(&norm_raw, &norm_updated);

    EditResult {
        success: true,
        message: format!(
            "Patched '{}' lines {}-{} (+{} -{} lines).",
            path, actual_start, actual_end, lines_added, lines_removed
        ),
        path: path.to_string(),
        start_line,
        lines_added,
        lines_removed,
        diff_entries,
        final_content: norm_updated,
    }
}

fn is_batch_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("bat") || ext.eq_ignore_ascii_case("cmd"))
        .unwrap_or(false)
}

fn normalize_batch_output(path: &std::path::Path, content: String) -> String {
    if !is_batch_file(path) {
        return content;
    }
    let stripped = content.strip_prefix('\u{FEFF}').unwrap_or(&content);
    stripped.replace("\r\n", "\n").replace('\n', "\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_bat_preserves_crlf_and_strips_bom() {
        let dir = std::env::temp_dir().join(format!("smills_bat_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let root = dir.to_string_lossy().to_string();
        let initial = "\u{FEFF}@echo off\nchcp 65001 >nul\nping -n 4 ya.ru\necho Готово\n";
        let write_res = write_file_structured_for_mode(Some(&root), "test.bat", initial, false, true);
        assert!(write_res.success, "{}", write_res.message);

        let edit_res = edit_file_structured(Some(&root), "test.bat", "ya.ru", "google.com", false);
        assert!(edit_res.success, "{}", edit_res.message);

        let disk = fs::read_to_string(dir.join("test.bat")).unwrap();
        assert!(!disk.starts_with('\u{FEFF}'));
        assert!(disk.contains("ping -n 4 google.com\r\n"));
        assert!(disk.contains("echo Готово\r\n"));
        assert!(!disk.contains("\n\n"));
        let _ = fs::remove_dir_all(&dir);
    }
}
