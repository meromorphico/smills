
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

#[allow(unused_imports)]
pub use crate::harness::edit_engine::{
    compute_file_diff, patch_file_lines, write_file_structured_for_mode, DiffEntry, EditResult,
    WriteResult,
};
#[allow(unused_imports)]
pub use crate::harness::exec::strip_ansi;
#[allow(unused_imports)]
pub use crate::harness::file_state::{
    build_local_context_snapshot_for_mode, get_chat_files_dir, get_nest_dir, read_file,
    safe_resolve, safe_resolve_for_mode, short_line_hash,
};

pub fn edit_file_structured(
    project_root: Option<&str>,
    path: &str,
    old_str: &str,
    new_str: &str,
    replace_all: bool,
) -> EditResult {
    crate::harness::edit_engine::edit_file_structured(project_root, path, old_str, new_str, replace_all)
}

pub fn glob_files(
    project_root: Option<&str>,
    pattern: &str,
    sub_path: Option<&str>,
    max_results: Option<usize>,
) -> String {
    crate::harness::search::glob_files(project_root, pattern, sub_path, max_results)
}

pub fn grep_files(
    project_root: Option<&str>,
    pattern: &str,
    sub_path: Option<&str>,
    include: Option<&str>,
    case_insensitive: bool,
    context_lines: usize,
) -> String {
    crate::harness::search::grep_files(
        project_root,
        pattern,
        sub_path,
        include,
        case_insensitive,
        context_lines,
        None,
    )
}

pub fn search_in_files(project_root: Option<&str>, query: &str, sub_path: Option<&str>) -> String {
    crate::harness::search::grep_files(project_root, query, sub_path, None, true, 0, Some(60))
}

pub fn list_dir(project_root: Option<&str>, path: &str, depth: Option<usize>, show_hidden: bool) -> String {
    crate::harness::search::list_dir(project_root, path, depth, show_hidden)
}

pub fn run_command_streaming<F>(
    project_root: Option<&str>,
    command: &str,
    timeout_secs: Option<u64>,
    cancel: Option<&Arc<AtomicBool>>,
    on_chunk: F,
) -> String
where
    F: FnMut(&str),
{
    crate::harness::exec::run_command_foreground(project_root, command, timeout_secs, cancel, on_chunk)
}

pub fn run_command_background(project_root: Option<&str>, command: &str, wait_ms: u64) -> String {
    crate::harness::exec::global_process_manager().spawn_background(project_root, command, wait_ms)
}

pub fn read_process_output(process_id: &str, only_new: bool, tail_lines: Option<usize>) -> String {
    crate::harness::exec::global_process_manager().read_process(process_id, only_new, tail_lines)
}

pub fn stop_process(process_id: &str) -> String {
    crate::harness::exec::global_process_manager().stop_process(process_id)
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct WorkspaceFileInfo {
    pub path: String,
    pub name: String,
    pub content: String,
}

fn norm_auth_path(p: &Path) -> PathBuf {
    let raw = p.to_string_lossy().to_string();
    let stripped = if let Some(s) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{}", s)
    } else if let Some(s) = raw.strip_prefix(r"\\?\") {
        s.to_string()
    } else {
        raw
    };
    #[cfg(windows)]
    {
        PathBuf::from(stripped.replace('\\', "/").to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        PathBuf::from(stripped)
    }
}

pub struct AuthorizedWorkspaces {
    state: Mutex<(bool, HashSet<PathBuf>)>,
}

impl Default for AuthorizedWorkspaces {
    fn default() -> Self {
        Self {
            state: Mutex::new((false, HashSet::new())),
        }
    }
}

impl AuthorizedWorkspaces {
    fn persist_file(app: &tauri::AppHandle) -> Option<PathBuf> {
        app.path()
            .home_dir()
            .ok()
            .map(|h| h.join(".smills").join("authorized_workspaces.json"))
    }

    fn ensure_loaded_locked(app: &tauri::AppHandle, guard: &mut (bool, HashSet<PathBuf>)) {
        if guard.0 {
            return;
        }
        guard.0 = true;
        if let Some(cfg_path) = Self::persist_file(app) {
            if let Ok(raw) = fs::read_to_string(&cfg_path) {
                if let Ok(list) = serde_json::from_str::<Vec<String>>(&raw) {
                    for item in list {
                        let p = Path::new(&item);
                        if let Ok(c) = fs::canonicalize(p) {
                            guard.1.insert(norm_auth_path(&c));
                        } else if p.is_absolute() {
                            guard.1.insert(norm_auth_path(p));
                        }
                    }
                }
            }
        }
    }

    fn save_locked(app: &tauri::AppHandle, set: &HashSet<PathBuf>) {
        if let Some(cfg_path) = Self::persist_file(app) {
            if let Some(parent) = cfg_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let items: Vec<String> = set.iter().map(|p| p.to_string_lossy().to_string()).collect();
            if let Ok(json) = serde_json::to_string_pretty(&items) {
                let _ = fs::write(&cfg_path, json);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&cfg_path, fs::Permissions::from_mode(0o600));
                }
            }
        }
    }

    pub fn authorize_path(&self, app: &tauri::AppHandle, path: &Path) -> Result<PathBuf, String> {
        let canon = fs::canonicalize(path)
            .map_err(|e| format!("Cannot resolve workspace folder '{}': {}", path.display(), e))?;
        if !canon.is_dir() {
            return Err("Selected path is not a directory".into());
        }
        let norm = norm_auth_path(&canon);
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        Self::ensure_loaded_locked(app, &mut guard);
        guard.1.insert(norm);
        Self::save_locked(app, &guard.1);
        Ok(canon)
    }

    pub fn check_authorized(&self, app: &tauri::AppHandle, project_root: Option<&str>) -> Result<(), String> {
        let raw = match project_root.map(str::trim) {
            None | Some("") | Some(".") | Some("nest") => return Ok(()),
            Some(r) => r,
        };
        let req_path = Path::new(raw);
        let resolved = if let Ok(c) = fs::canonicalize(req_path) {
            norm_auth_path(&c)
        } else if req_path.is_absolute() {
            norm_auth_path(req_path)
        } else {
            return Err("Workspace path must be absolute or default nest".into());
        };

        let nest = norm_auth_path(&fs::canonicalize(get_nest_dir()).unwrap_or_else(|_| get_nest_dir()));
        let chat_files = norm_auth_path(
            &fs::canonicalize(get_chat_files_dir()).unwrap_or_else(|_| get_chat_files_dir()),
        );
        if resolved.starts_with(&nest) || resolved.starts_with(&chat_files) {
            return Ok(());
        }

        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        Self::ensure_loaded_locked(app, &mut guard);
        if guard.1.iter().any(|allowed| resolved.starts_with(allowed)) {
            Ok(())
        } else {
            Err("Workspace folder is not authorized. Please select it again using the folder picker.".into())
        }
    }
}

pub fn ensure_workspace_authorized(app: &tauri::AppHandle, project_root: Option<&str>) -> Result<(), String> {
    if let Some(auth) = app.try_state::<AuthorizedWorkspaces>() {
        auth.check_authorized(app, project_root)
    } else {
        Ok(())
    }
}

#[tauri::command]
pub async fn pick_workspace_folder(
    app: tauri::AppHandle,
    auth: tauri::State<'_, AuthorizedWorkspaces>,
) -> Result<Option<String>, String> {
    let app_dlg = app.clone();
    let picked = tokio::task::spawn_blocking(move || app_dlg.dialog().file().blocking_pick_folder())
        .await
        .map_err(|e| format!("Folder dialog failed: {}", e))?;

    let Some(folder) = picked else {
        return Ok(None);
    };
    let path_buf = folder
        .into_path()
        .map_err(|e| format!("Invalid folder selection: {}", e))?;
    let canon = auth.authorize_path(&app, &path_buf)?;
    let display = canon.to_string_lossy().to_string();
    #[cfg(windows)]
    let display = display.strip_prefix(r"\\?\").unwrap_or(&display).to_string();
    Ok(Some(display))
}

#[tauri::command]
pub fn list_workspace_files(
    app: tauri::AppHandle,
    project_root: Option<String>,
) -> Result<Vec<WorkspaceFileInfo>, String> {
    ensure_workspace_authorized(&app, project_root.as_deref())?;
    let root = safe_resolve(project_root.as_deref(), ".")?;
    let mut result = Vec::new();

    fn collect_files(dir: &Path, root_base: &Path, out: &mut Vec<WorkspaceFileInfo>) {
        let Ok(entries) = fs::read_dir(dir) else { return; };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with('.')
                || matches!(name, "node_modules" | "target" | "dist" | "build" | ".venv" | "__pycache__")
            {
                continue;
            }
            if path.is_dir() {
                collect_files(&path, root_base, out);
            } else if path.is_file() {
                if let Ok(meta) = entry.metadata() {
                    if meta.len() > 1_000_000 {
                        continue;
                    }
                }
                let rel = path
                    .strip_prefix(root_base)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let content = fs::read_to_string(&path).unwrap_or_default();
                out.push(WorkspaceFileInfo {
                    path: rel,
                    name: name.to_string(),
                    content,
                });
            }
        }
    }

    collect_files(&root, &root, &mut result);
    Ok(result)
}

#[derive(serde::Serialize, Clone, Debug)]
pub struct WorkspaceFileContent {
    pub path: String,
    pub name: String,
    pub content: String,
    pub is_binary: bool,
    pub size: u64,
}

#[tauri::command]
pub fn list_workspace_tree(
    app: tauri::AppHandle,
    project_root: Option<String>,
) -> Result<Vec<crate::harness::search::WorkspacePathEntry>, String> {
    ensure_workspace_authorized(&app, project_root.as_deref())?;
    crate::harness::search::list_workspace_tree(project_root.as_deref(), 4000)
}

#[tauri::command]
pub fn search_workspace_paths(
    app: tauri::AppHandle,
    project_root: Option<String>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<crate::harness::search::WorkspacePathEntry>, String> {
    ensure_workspace_authorized(&app, project_root.as_deref())?;
    crate::harness::search::search_workspace_paths(
        project_root.as_deref(),
        &query,
        limit.unwrap_or(10),
    )
}

#[tauri::command]
pub fn read_workspace_file(
    app: tauri::AppHandle,
    project_root: Option<String>,
    path: String,
) -> Result<WorkspaceFileContent, String> {
    ensure_workspace_authorized(&app, project_root.as_deref())?;
    const MAX_INSPECTOR_BYTES: u64 = 2 * 1024 * 1024;
    let resolved = safe_resolve(project_root.as_deref(), &path)?;
    let meta = fs::metadata(&resolved)
        .map_err(|e| format!("Cannot read '{}': {}", path, e))?;
    if meta.is_dir() {
        return Err(format!("'{}' is a directory.", path));
    }
    let clean_rel = path.replace('\\', "/");
    let name = resolved
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| clean_rel.clone());
    let size = meta.len();

    if size > MAX_INSPECTOR_BYTES {
        return Ok(WorkspaceFileContent {
            path: clean_rel,
            name,
            content: String::new(),
            is_binary: true,
            size,
        });
    }

    let bytes = fs::read(&resolved).map_err(|e| format!("Cannot read '{}': {}", path, e))?;
    if crate::harness::file_state::is_likely_binary(&bytes) {
        return Ok(WorkspaceFileContent {
            path: clean_rel,
            name,
            content: String::new(),
            is_binary: true,
            size,
        });
    }

    match String::from_utf8(bytes) {
        Ok(content) => Ok(WorkspaceFileContent {
            path: clean_rel,
            name,
            content,
            is_binary: false,
            size,
        }),
        Err(_) => Ok(WorkspaceFileContent {
            path: clean_rel,
            name,
            content: String::new(),
            is_binary: true,
            size,
        }),
    }
}

#[tauri::command]
pub fn list_background_processes() -> Vec<crate::harness::exec::BackgroundProcessInfo> {
    crate::harness::exec::global_process_manager().list_processes()
}

#[tauri::command]
pub fn kill_background_process(process_id: String) -> String {
    crate::harness::exec::global_process_manager().stop_process(&process_id)
}

#[tauri::command]
pub fn read_background_process_logs(process_id: String, tail_lines: Option<usize>) -> String {
    crate::harness::exec::global_process_manager().read_process(&process_id, false, tail_lines)
}
