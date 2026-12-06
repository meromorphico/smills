

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

use super::hardware::{self, HardwareInfo};

#[derive(Debug, Clone, Serialize)]
pub struct EngineStatus {
    pub binary_found: bool,
    pub binary_path: Option<String>,
    pub running: bool,
    pub running_model: Option<String>,
    pub port: Option<u16>,
    pub ctx: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct GgufModel {
    pub file_name: String,
    pub size_mb: u64,
    pub modified: String,
    pub quant: Option<String>,
    pub has_mmproj: bool,
    pub author_avatar: Option<String>,
    pub parts_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InitReport {
    pub engine: EngineStatus,
    pub models: Vec<GgufModel>,
    pub models_dir: String,
    pub hardware: HardwareInfo,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalModalities {
    pub vision: bool,
    pub audio: bool,
    pub has_mmproj: bool,
}

pub struct EngineState {
    pub child: Mutex<Option<Child>>,
    pub model: Mutex<Option<String>>,
    pub port: Mutex<Option<u16>>,
    pub ctx: Mutex<u32>,
    pub stream_counter: Mutex<u64>,
    pub cancel_flag: Arc<std::sync::atomic::AtomicBool>,
    pub active_cancel: std::sync::Mutex<Option<Arc<AtomicBool>>>,
    pub last_mode: std::sync::Mutex<Option<String>>,
    pub stop_generation: std::sync::atomic::AtomicU64,
    pub starting: std::sync::atomic::AtomicBool,
    pub active_pids: Mutex<Vec<u32>>,
    pub modalities_cache: Mutex<Option<(u16, String, LocalModalities)>>,
}

impl EngineState {
    pub fn new() -> Self {
        Self {
            child: Mutex::new(None),
            model: Mutex::new(None),
            port: Mutex::new(None),
            ctx: Mutex::new(8192),
            stream_counter: Mutex::new(0),
            cancel_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            active_cancel: Mutex::new(None),
            last_mode: Mutex::new(None),
            stop_generation: std::sync::atomic::AtomicU64::new(0),
            starting: std::sync::atomic::AtomicBool::new(false),
            active_pids: Mutex::new(Vec::new()),
            modalities_cache: Mutex::new(None),
        }
    }

    pub fn begin_stream_cancel(&self) -> Arc<AtomicBool> {
        self.cancel_flag.store(false, Ordering::SeqCst);
        let next = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.active_cancel.lock() {
            if let Some(prev) = guard.take() {
                prev.store(true, Ordering::SeqCst);
            }
            *guard = Some(Arc::clone(&next));
        }
        next
    }

    pub fn abort_active_stream(&self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
        if let Ok(guard) = self.active_cancel.lock() {
            if let Some(ref flag) = *guard {
                flag.store(true, Ordering::SeqCst);
            }
        }
    }

    pub fn swap_last_mode(&self, mode: &str) -> bool {
        if let Ok(mut guard) = self.last_mode.lock() {
            let changed = guard.as_deref().map(|prev| prev != mode).unwrap_or(false);
            *guard = Some(mode.to_string());
            changed
        } else {
            false
        }
    }

    pub fn next_stream_id(&self) -> u64 {
        let mut c = self.stream_counter.lock().unwrap_or_else(|e| e.into_inner());
        *c += 1;
        *c
    }

    pub fn get_ctx(&self) -> usize {
        *self.ctx.lock().unwrap_or_else(|e| e.into_inner()) as usize
    }

    pub fn get_info(&self) -> (bool, Option<String>, Option<u16>) {


        let alive = {
            let mut child_guard = self.child.lock().unwrap_or_else(|e| e.into_inner());
            let alive = match child_guard.as_mut() {
                Some(c) => c.try_wait().map(|s| s.is_none()).unwrap_or(false),
                None => false,
            };
            if !alive {
                *child_guard = None;
            }
            alive
        };

        if !alive {
            *self.model.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *self.port.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *self.ctx.lock().unwrap_or_else(|e| e.into_inner()) = 8192;
            (false, None, None)
        } else {
            let model = self.model.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let port = *self.port.lock().unwrap_or_else(|e| e.into_inner());
            if port.is_none() {
                (false, None, None)
            } else {
                (true, model, port)
            }
        }
    }


    pub fn take_engine_handles(&self) -> (Option<Child>, Option<u16>, Vec<u32>) {
        self.cancel_flag.store(true, std::sync::atomic::Ordering::SeqCst);
        self.stop_generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

        let child_opt = {
            let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
            child.take()
        };
        let prev_port = *self.port.lock().unwrap_or_else(|e| e.into_inner());
        let tracked_pids = {
            let mut pids = self.active_pids.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *pids)
        };
        *self.model.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.port.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.ctx.lock().unwrap_or_else(|e| e.into_inner()) = 8192;
        *self.modalities_cache.lock().unwrap_or_else(|e| e.into_inner()) = None;

        (child_opt, prev_port, tracked_pids)
    }
}

impl Default for EngineState {
    fn default() -> Self {
        Self::new()
    }
}


pub fn smills_root_dir(app: &AppHandle) -> PathBuf {
    if let Ok(home) = app.path().home_dir() {
        return home.join(".smills");
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        return PathBuf::from(profile).join(".smills");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".smills");
    }
    PathBuf::from(".smills")
}

pub fn models_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let root = smills_root_dir(app);
    let dir = root.join("models");
    fs::create_dir_all(&dir).map_err(|e| format!("Cannot create models dir: {}", e))?;
    Ok(dir)
}

pub fn bin_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let root = smills_root_dir(app);
    let dir = root.join("bin");
    fs::create_dir_all(&dir).map_err(|e| format!("Cannot create bin dir: {}", e))?;
    Ok(dir)
}

pub fn init_smills_structure(app: &AppHandle) {
    let root = smills_root_dir(app);
    let _ = fs::create_dir_all(root.join("models"));
    let _ = fs::create_dir_all(root.join("bin"));
    let _ = fs::create_dir_all(root.join("hub"));
    let _ = fs::create_dir_all(root.join("logs"));
    let _ = fs::create_dir_all(root.join("config"));
    super::runtime_manager::ensure_app_local_vc_dlls(app);


    if let Ok(app_data) = app.path().app_data_dir() {
        let legacy_models = app_data.join("models");
        let new_models = root.join("models");
        if legacy_models.is_dir() && legacy_models != new_models {
            if let Ok(entries) = fs::read_dir(&legacy_models) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file() {
                        if let Some(ext) = p.extension() {
                            if ext.eq_ignore_ascii_case("gguf") {
                                if let Some(name) = p.file_name() {
                                    let dest = new_models.join(name);
                                    if !dest.exists() {

                                        if fs::rename(&p, &dest).is_err() {
                                            if fs::copy(&p, &dest).is_ok() {
                                                let _ = fs::remove_file(&p);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn engine_binary(app: &AppHandle) -> Option<PathBuf> {

    if let Some(resolved) = super::runtime_manager::resolve_active_llama_binary(app) {
        if resolved.executable.is_file() {
            return Some(resolved.executable);
        }
    }

    let exe_name = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };


    let smills_bin = smills_root_dir(app).join("bin").join(exe_name);
    if smills_bin.is_file() {
        return Some(smills_bin);
    }


    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
            let candidate_bin = dir.join("bin").join(exe_name);
            if candidate_bin.is_file() {
                return Some(candidate_bin);
            }
        }
    }


    if let Ok(data) = app.path().app_data_dir() {
        let candidate = data.join("bin").join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }


    if let Ok(cwd) = std::env::current_dir() {
        let candidate = cwd.join("bin").join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
        let candidate_root = cwd.join(exe_name);
        if candidate_root.is_file() {
            return Some(candidate_root);
        }
    }


    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = std::process::Command::new("where.exe");
        cmd.arg(exe_name);
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(output) = cmd.output() {
            if output.status.success() {
                let out_str = String::from_utf8_lossy(&output.stdout);
                if let Some(first_line) = out_str.lines().next() {
                    let p = PathBuf::from(first_line.trim());
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
    }

    None
}


pub(crate) fn parse_split_gguf_name(rel_path: &str) -> Option<(String, usize, usize)> {
    if rel_path.len() < 20 {
        return None;
    }
    let split_at = rel_path.len() - 20;
    if !rel_path.is_char_boundary(split_at) {
        return None;
    }
    let (prefix, suffix) = rel_path.split_at(split_at);
    let bytes = suffix.as_bytes();
    if bytes[0] != b'-'
        || !suffix[6..10].eq_ignore_ascii_case("-of-")
        || !suffix[15..20].eq_ignore_ascii_case(".gguf")
    {
        return None;
    }
    if !bytes[1..6].iter().all(|b| b.is_ascii_digit())
        || !bytes[10..15].iter().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let part_index: usize = suffix[1..6].parse().ok()?;
    let total_parts: usize = suffix[10..15].parse().ok()?;
    if total_parts == 0 || part_index == 0 || part_index > total_parts {
        return None;
    }
    Some((prefix.to_string(), part_index, total_parts))
}

pub(crate) fn collect_split_shard_paths(first_shard_resolved: &Path) -> Vec<PathBuf> {
    let Some(file_name) = first_shard_resolved.file_name().and_then(|n| n.to_str()) else {
        return vec![first_shard_resolved.to_path_buf()];
    };
    let Some((prefix, part_index, total_parts)) = parse_split_gguf_name(file_name) else {
        return vec![first_shard_resolved.to_path_buf()];
    };
    if part_index != 1 || total_parts <= 1 {
        return vec![first_shard_resolved.to_path_buf()];
    }
    let Some(parent) = first_shard_resolved.parent() else {
        return vec![first_shard_resolved.to_path_buf()];
    };
    let mut paths = Vec::new();
    for i in 1..=total_parts {
        let candidate = parent.join(format!("{}-{:05}-of-{:05}.gguf", prefix, i, total_parts));
        if candidate.is_file() {
            paths.push(candidate);
        }
    }
    if paths.is_empty() {
        paths.push(first_shard_resolved.to_path_buf());
    }
    paths
}

fn scan_models(dir: &Path) -> Vec<GgufModel> {
    let mut out = Vec::new();
    let author_avatars = super::hf_download::load_model_author_avatars(dir);
    struct SplitGroup {
        total_bytes: u64,
        part1: Option<(PathBuf, String, fs::Metadata)>,
    }
    let mut split_groups: std::collections::HashMap<(String, usize), SplitGroup> =
        std::collections::HashMap::new();

    let mut collect_entry = |entry_path: &Path, file_name: &str| {
        if file_name.to_ascii_lowercase().contains("mmproj") {
            return;
        }
        if entry_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("gguf"))
            .unwrap_or(false)
        {
            if let Ok(meta) = fs::metadata(entry_path) {
                let normalized_name = file_name.replace('\\', "/");
                if let Some((prefix, part_idx, total_parts)) = parse_split_gguf_name(&normalized_name) {
                    if total_parts > 1 {
                        let group = split_groups
                            .entry((prefix, total_parts))
                            .or_insert_with(|| SplitGroup {
                                total_bytes: 0,
                                part1: None,
                            });
                        group.total_bytes = group.total_bytes.saturating_add(meta.len());
                        if part_idx == 1 {
                            group.part1 = Some((entry_path.to_path_buf(), file_name.to_string(), meta));
                        }
                        return;
                    }
                }
                let quant = parse_quant(file_name);
                let has_mmproj = find_matching_mmproj(dir, entry_path).is_some();
                let base_name = normalized_name.rsplit('/').next().unwrap_or(&normalized_name);
                let author_avatar = author_avatars
                    .get(&normalized_name)
                    .or_else(|| author_avatars.get(base_name))
                    .or_else(|| normalized_name.split('/').next().and_then(|folder| author_avatars.get(folder)))
                    .cloned();
                out.push(GgufModel {
                    quant,
                    size_mb: meta.len() / (1024 * 1024),
                    modified: {
                        let secs = meta
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        format_unix_time(secs)
                    },
                    file_name: file_name.to_string(),
                    has_mmproj,
                    author_avatar,
                    parts_count: None,
                });
            }
        }
    };

    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let file_name = entry.file_name().to_string_lossy().to_string();
                collect_entry(&path, &file_name);
            } else if path.is_dir() {
                let folder_name = entry.file_name().to_string_lossy().to_string();
                if let Ok(sub_entries) = fs::read_dir(&path) {
                    for sub in sub_entries.flatten() {
                        let sub_p = sub.path();
                        let sub_file = sub.file_name().to_string_lossy().to_string();
                        if sub_p.is_file() {
                            let rel_path = format!("{}/{}", folder_name, sub_file);
                            collect_entry(&sub_p, &rel_path);
                        } else if sub_p.is_dir() {
                            if let Ok(deep_entries) = fs::read_dir(&sub_p) {
                                for deep in deep_entries.flatten() {
                                    let deep_p = deep.path();
                                    if deep_p.is_file() {
                                        let deep_file = deep.file_name().to_string_lossy().to_string();
                                        let rel_path = format!("{}/{}/{}", folder_name, sub_file, deep_file);
                                        collect_entry(&deep_p, &rel_path);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for ((_, total_parts), group) in split_groups {
        if let Some((entry_path, file_name, meta)) = group.part1 {
            let quant = parse_quant(&file_name);
            let has_mmproj = find_matching_mmproj(dir, &entry_path).is_some();
            let normalized_name = file_name.replace('\\', "/");
            let base_name = normalized_name.rsplit('/').next().unwrap_or(&normalized_name);
            let author_avatar = author_avatars
                .get(&normalized_name)
                .or_else(|| author_avatars.get(base_name))
                .or_else(|| normalized_name.split('/').next().and_then(|folder| author_avatars.get(folder)))
                .cloned();
            out.push(GgufModel {
                quant,
                size_mb: group.total_bytes / (1024 * 1024),
                modified: {
                    let secs = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    format_unix_time(secs)
                },
                file_name,
                has_mmproj,
                author_avatar,
                parts_count: Some(total_parts),
            });
        }
    }

    out.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    out
}

fn parse_quant(file_name: &str) -> Option<String> {

    let lower = file_name.to_lowercase();
    let re_part = |name: &str| lower.contains(name);
    let quants = [
        "iq2_xs", "iq2_xxs", "iq3_xs", "iq4_xs", "q2_k", "q3_k_s", "q3_k_m", "q3_k_l",
        "q4_k_s", "q4_k_m", "q5_k_s", "q5_k_m", "q6_k", "q8_0", "f16", "f32", "bf16",
    ];
    for q in quants {
        if re_part(q) {
            return Some(q.to_uppercase());
        }
    }
    None
}

fn format_unix_time(secs: u64) -> String {

    let days = secs / 86400;
    let rem = secs % 86400;
    let (h, m) = (rem / 3600, (rem % 3600) / 60);
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02} {:02}:{:02}", year, month, d, h, m)
}


#[tauri::command]
pub async fn app_init(app: AppHandle, state: State<'_, EngineState>) -> Result<InitReport, String> {
    let (running, running_model, port) = state.get_info();
    let ctx = if running { state.get_ctx() as u32 } else { 8192 };
    let app_clone = app.clone();

    tokio::task::spawn_blocking(move || {
        init_smills_structure(&app_clone);
        let dir = models_dir(&app_clone).unwrap_or_else(|_| PathBuf::from("."));
        let binary = engine_binary(&app_clone);

        InitReport {
            engine: EngineStatus {
                binary_found: binary.is_some(),
                binary_path: binary.map(|p| p.to_string_lossy().to_string()),
                running,
                running_model,
                port,
                ctx,
            },
            models: scan_models(&dir),
            models_dir: dir.to_string_lossy().to_string(),
            hardware: hardware::collect_hardware_info(),
        }
    })
    .await
    .map_err(|e| format!("App init failed: {}", e))
}

pub(crate) fn resolve_model_path(app: &AppHandle, model_file_name: &str) -> Result<PathBuf, String> {
    if model_file_name.is_empty() || model_file_name.contains('\0') {
        return Err("Invalid model name".into());
    }
    let dir = models_dir(app)?;
    let canon_dir = fs::canonicalize(&dir)
        .map_err(|e| format!("Failed to resolve models directory: {}", e))?;

    let rel_norm = model_file_name.replace('\\', "/");
    let parts: Vec<&str> = rel_norm.split('/').collect();
    if parts.is_empty() || parts.len() > 3 {
        return Err("Invalid model name".into());
    }
    let mut joined = canon_dir.clone();
    for seg in &parts {
        if seg.is_empty()
            || *seg == "."
            || *seg == ".."
            || seg.contains(':')
            || seg.contains('\0')
        {
            return Err("Invalid model path segment".into());
        }
        joined.push(seg);
    }

    if !joined
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("gguf"))
        .unwrap_or(false)
    {
        return Err("Only .gguf model files are supported".into());
    }

    let canon_target = fs::canonicalize(&joined)
        .map_err(|e| format!("Model file not found: {}", e))?;
    if !canon_target.starts_with(&canon_dir) || !canon_target.is_file() {
        return Err("Invalid model path outside models directory".into());
    }
    Ok(canon_target)
}

#[tauri::command]
pub async fn list_models(app: AppHandle) -> Result<Vec<GgufModel>, String> {
    tokio::task::spawn_blocking(move || {
        let dir = models_dir(&app)?;
        Ok(scan_models(&dir))
    })
    .await
    .map_err(|e| format!("Model scan failed: {}", e))?
}


#[tauri::command]
pub async fn import_model(app: AppHandle, source_path: String) -> Result<GgufModel, String> {
    tokio::task::spawn_blocking(move || {
        let src = Path::new(&source_path);
        if !src.is_file() {
            return Err("File not found".into());
        }
        if src
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| !e.eq_ignore_ascii_case("gguf"))
            .unwrap_or(true)
        {
            return Err("Only .gguf files are supported".into());
        }

        let dir = models_dir(&app)?;
        let file_name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Invalid file name")?
            .to_string();
        let dest = dir.join(&file_name);

        if src != dest {
            fs::copy(src, &dest).map_err(|e| format!("Copy failed: {}", e))?;
        }

        let meta = fs::metadata(&dest).map_err(|e| format!("Copy failed: {}", e))?;
        let quant = parse_quant(&file_name);
        let has_mmproj = find_matching_mmproj(&dir, &dest).is_some();
        Ok(GgufModel {
            file_name,
            size_mb: meta.len() / (1024 * 1024),
            modified: format_unix_time(
                meta.modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
            ),
            quant,
            has_mmproj,
            author_avatar: None,
            parts_count: None,
        })
    })
    .await
    .map_err(|e| format!("Import failed: {}", e))?
}


#[tauri::command]
pub async fn delete_model(app: AppHandle, file_name: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let base_dir = models_dir(&app)?;
        let path = resolve_model_path(&app, &file_name)?;
        let shards = collect_split_shard_paths(&path);
        for shard in shards {
            fs::remove_file(&shard).map_err(|e| format!("Delete failed: {}", e))?;
        }

        if let Some(parent) = path.parent() {
            if parent != base_dir {
                let has_other_llm = fs::read_dir(parent)
                    .ok()
                    .map(|entries| {
                        entries.flatten().any(|e| {
                            let p = e.path();
                            p.is_file()
                                && p.extension()
                                    .and_then(|x| x.to_str())
                                    .map(|x| x.eq_ignore_ascii_case("gguf"))
                                    .unwrap_or(false)
                                && !is_mmproj_gguf(&p)
                        })
                    })
                    .unwrap_or(true);
                if !has_other_llm {
                    if let Ok(entries) = fs::read_dir(parent) {
                        for entry in entries.flatten() {
                            let p = entry.path();
                            if is_mmproj_gguf(&p) {
                                let _ = fs::remove_file(&p);
                            }
                        }
                    }
                    let _ = fs::remove_dir(parent);
                }
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Delete failed: {}", e))?
}


#[tauri::command]
pub fn reveal_models_dir(app: AppHandle) -> Result<(), String> {
    let dir = models_dir(&app)?;
    tauri_plugin_opener::open_path(dir, None::<&str>)
        .map_err(|e| format!("Open failed: {}", e))
}

struct StartingGuard<'a>(&'a std::sync::atomic::AtomicBool);

impl<'a> Drop for StartingGuard<'a> {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(windows)]
mod win_job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    static ENGINE_JOB: OnceLock<usize> = OnceLock::new();

    fn get_or_create_job() -> HANDLE {
        let raw = *ENGINE_JOB.get_or_init(|| unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return 0;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast::<c_void>(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                let _ = CloseHandle(job);
                return 0;
            }
            job as usize
        });
        raw as HANDLE
    }


    pub fn assign_child(child: &Child) {
        let job = get_or_create_job();
        if !job.is_null() {
            let proc_handle = child.as_raw_handle() as HANDLE;
            unsafe {
                let _ = AssignProcessToJobObject(job, proc_handle);
            }
        }
    }
}


fn mmproj_priority(name: &str) -> u8 {
    let low = name.to_ascii_lowercase();
    if low.contains("bf16") {
        4
    } else if low.contains("f16") || low.contains("fp16") {
        3
    } else if low.contains("q8_0") {
        2
    } else {
        1
    }
}

fn normalize_model_tokens(name: &str) -> Vec<String> {
    let stop = [
        "gguf", "mmproj", "bf16", "f16", "fp16", "f32", "q8", "q6", "q5", "q4", "q3", "q2",
        "iq2", "iq3", "iq4", "k", "m", "s", "l", "0", "xs", "xxs", "instruct", "chat", "it",
    ];
    name.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
        .filter(|t| !t.is_empty() && !stop.contains(t))
        .map(String::from)
        .collect()
}

fn is_mmproj_gguf(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let ext_ok = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("gguf"))
        .unwrap_or(false);
    if !ext_ok {
        return false;
    }
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.to_ascii_lowercase().contains("mmproj"))
        .unwrap_or(false)
}

pub fn find_matching_mmproj(models_dir: &Path, model_path: &Path) -> Option<PathBuf> {
    let parent = model_path.parent()?;
    if parent != models_dir {
        let mut candidates: Vec<(u8, PathBuf)> = Vec::new();
        if let Ok(entries) = fs::read_dir(parent) {
            for entry in entries.flatten() {
                let p = entry.path();
                if is_mmproj_gguf(&p) {
                    let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    candidates.push((mmproj_priority(fname), p));
                }
            }
        }
        candidates.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some((_, best)) = candidates.into_iter().next() {
            return Some(best);
        }
    }

    let model_name = model_path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let model_tokens = normalize_model_tokens(model_name);
    if model_tokens.is_empty() {
        return None;
    }

    let mut best_match: Option<(usize, u8, PathBuf)> = None;
    if let Ok(entries) = fs::read_dir(models_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !is_mmproj_gguf(&p) {
                continue;
            }
            let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let proj_tokens = normalize_model_tokens(fname);
            if proj_tokens.is_empty() {
                continue;
            }
            let overlap = proj_tokens
                .iter()
                .filter(|t| model_tokens.iter().any(|mt| mt == *t))
                .count();
            let enough = overlap >= 2 || (proj_tokens.len() == 1 && overlap == 1);
            if !enough {
                continue;
            }
            let prio = mmproj_priority(fname);
            let replace = match &best_match {
                None => true,
                Some((best_ov, best_pr, _)) => (overlap, prio) > (*best_ov, *best_pr),
            };
            if replace {
                best_match = Some((overlap, prio, p));
            }
        }
    }

    best_match.map(|(_, _, p)| p)
}

pub async fn fetch_local_modalities(state: &EngineState) -> LocalModalities {
    let (running, model_opt, port_opt) = state.get_info();
    let (Some(port), Some(model_name)) = (port_opt.filter(|_| running), model_opt) else {
        return LocalModalities {
            vision: false,
            audio: false,
            has_mmproj: false,
        };
    };

    {
        let guard = state.modalities_cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_port, cached_model, cached)) = guard.as_ref() {
            if *cached_port == port && *cached_model == model_name {
                return cached.clone();
            }
        }
    }

    let url = format!("http://127.0.0.1:{}/props", port);
    let client = crate::http_pool::localhost_client();
    let mut result = LocalModalities {
        vision: false,
        audio: false,
        has_mmproj: false,
    };

    if let Ok(resp) = client.get(&url).timeout(Duration::from_secs(3)).send().await {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<serde_json::Value>().await {
                let vision = json
                    .get("modalities")
                    .and_then(|m| m.get("vision"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let audio = json
                    .get("modalities")
                    .and_then(|m| m.get("audio"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                result = LocalModalities {
                    vision,
                    audio,
                    has_mmproj: vision || audio,
                };
            }
        }
    }

    *state.modalities_cache.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((port, model_name, result.clone()));
    result
}

#[tauri::command]
pub async fn get_local_modalities(
    state: State<'_, EngineState>,
) -> Result<LocalModalities, String> {
    Ok(fetch_local_modalities(&state).await)
}

#[tauri::command]
pub async fn start_engine(
    app: AppHandle,
    state: State<'_, EngineState>,
    model_file_name: String,
    port: u16,
    ctx: u32,
    batch: u32,
    gpu_layers: i32,
    threads: Option<u32>,
    temp: Option<f64>,
    gpu_indices: Option<Vec<usize>>,
    split_mode: Option<String>,
) -> Result<EngineStatus, String> {
    if state
        .starting
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        )
        .is_err()
    {
        return Err("Another model is currently loading. Wait or stop it first.".to_string());
    }
    let _starting_guard = StartingGuard(&state.starting);


    let my_stop_gen = state.stop_generation.load(std::sync::atomic::Ordering::SeqCst);

    if port < 1024 || ctx < 512 {
        return Err("Invalid engine parameters: port must be >= 1024 and context >= 512.".into());
    }


    let (running, current_model, _) = state.get_info();
    if running {
        return Err(format!(
            "Engine already running with '{}'. Stop it first.",
            current_model.unwrap_or_default()
        ));
    }


    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if let Some(mlx_name) = model_file_name.strip_prefix("mlx:") {
        let app_sweep = app.clone();
        let stale_pids = {
            let mut p = state.active_pids.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *p)
        };
        let _ = tokio::task::spawn_blocking(move || {
            terminate_smills_engines(&app_sweep, &stale_pids, Some(port));
        })
        .await;
        let child = super::mlx::spawn_mlx_server(&app, mlx_name, port)?;
        let pid = child.id();
        state.cancel_flag.store(false, std::sync::atomic::Ordering::SeqCst);
        {
            let mut guard = state.child.lock().unwrap_or_else(|e| e.into_inner());
            *guard = Some(child);
        }
        {
            let mut pids = state.active_pids.lock().unwrap_or_else(|e| e.into_inner());
            pids.push(pid);
        }
        {
            let mut m = state.model.lock().unwrap_or_else(|e| e.into_inner());
            *m = Some(model_file_name);
        }
        {
            let mut p = state.port.lock().unwrap_or_else(|e| e.into_inner());
            *p = Some(port);
        }
        {
            let mut c = state.ctx.lock().unwrap_or_else(|e| e.into_inner());
            *c = ctx;
        }
        let status = build_status_async(&app, &state).await;
        let _ = app.emit("engine-status-changed", &status);
        return Ok(status);
    }

    let model_path = resolve_model_path(&app, &model_file_name)?;


    let app_sweep = app.clone();
    let stale_pids = {
        let mut p = state.active_pids.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *p)
    };
    let _ = tokio::task::spawn_blocking(move || {
        terminate_smills_engines(&app_sweep, &stale_pids, Some(port));
    })
    .await;

    let app_clone = app.clone();
    let resolved = tokio::task::spawn_blocking(move || {
        super::runtime_manager::resolve_active_llama_binary(&app_clone)
    })
    .await
    .ok()
    .flatten()
    .ok_or_else(|| {
        "llama-server binary not found. Place llama-server(.exe) next to the app or install a runtime in Settings -> Dependencies.".to_string()
    })?;

    #[cfg(windows)]
    {
        super::runtime_manager::ensure_app_local_vc_dlls(&app);
        super::runtime_manager::ensure_app_local_vc_dlls_in_dir(&resolved.working_dir);
    }

    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let total_ram_mb = sys.total_memory() / (1024 * 1024);
    let available_ram_mb = sys.available_memory() / (1024 * 1024);
    let cache_ram_mb = if total_ram_mb >= 16_000 {
        "2048"
    } else if total_ram_mb >= 8_000 {
        "1024"
    } else {
        "512"
    };

    let m_dir = models_dir(&app)?;
    let mmproj_path = find_matching_mmproj(&m_dir, &model_path);

    let hw = hardware::collect_hardware_info();
    let active_gpus: Vec<hardware::GpuDeviceInfo> = if let Some(ref idxs) = gpu_indices {
        if !idxs.is_empty() {
            hw.gpus
                .iter()
                .filter(|g| idxs.contains(&g.index))
                .cloned()
                .collect()
        } else {
            Vec::new()
        }
    } else if hw.gpus.iter().any(|g| !g.is_integrated) {
        hw.gpus
            .iter()
            .filter(|g| !g.is_integrated)
            .cloned()
            .collect()
    } else {
        hw.gpus.clone()
    };
    let selected_vram_mb: u64 = if !active_gpus.is_empty() {
        active_gpus.iter().map(|g| g.vram_mb).sum()
    } else {
        hw.gpu_vram_mb
    };

    let (model_file_mb, _, estimated_kv_mb) = super::vram::estimate_vram_for_path(&model_path, ctx, batch);
    let usable_vram_mb = if hw.gpu_backend == "Metal" || !hw.has_usable_gpu {
        0.0
    } else {
        selected_vram_mb as f64
    };
    let os_headroom_mb: u64 = if total_ram_mb <= 6144 { 512 } else { 1024 };
    let effective_ram_budget_mb = available_ram_mb
        .saturating_sub(os_headroom_mb)
        .max((total_ram_mb * 80 / 100).saturating_sub(os_headroom_mb));
    let gguf_meta = super::vram::get_cached_gguf_meta(&model_path).ok();
    let is_engram = super::vram::is_engram_arch(gguf_meta.as_ref().and_then(|m| m.arch.as_deref()));
    let active_model_mb = if is_engram {
        let shards = collect_split_shard_paths(&model_path);
        if shards.len() >= 2 {
            let primary_mb = std::fs::metadata(&shards[0]).map(|m| m.len() / (1024 * 1024)).unwrap_or(0);
            let non_primary_mb = model_file_mb.saturating_sub(primary_mb);
            let engram_offload_mb = non_primary_mb.min(model_file_mb * 45 / 100);
            model_file_mb.saturating_sub(engram_offload_mb)
        } else {
            model_file_mb * 60 / 100
        }
    } else {
        model_file_mb
    };
    let total_budget_mb = (effective_ram_budget_mb as f64) + usable_vram_mb;
    let estimated_needed_mb = (active_model_mb as f64) + estimated_kv_mb;
    if total_ram_mb > 0 && estimated_needed_mb > total_budget_mb {
        return Err("This model is too large for your system's available RAM + VRAM and could freeze your PC. Pick a smaller quantization or lower Context Size.".to_string());
    }

    let caps = get_binary_cli_caps(&resolved.executable);
    let auto_fit = gpu_layers >= 99 && caps.fit;
    let effective_gpu_layers = if gpu_layers <= 0 {
        0
    } else if auto_fit {
        gpu_layers
    } else {
        compute_safe_gpu_layers(&model_path, ctx, batch, gpu_layers, selected_vram_mb)
    };

    let mut attempt_mmproj = mmproj_path.clone();
    let child = loop {
        let mut cmd = std::process::Command::new(&resolved.executable);
        cmd.current_dir(&resolved.working_dir);
        super::runtime_manager::apply_runtime_env(
            &mut cmd,
            Some(&resolved.working_dir),
            resolved.vendor_dir.as_deref(),
        );

        if effective_gpu_layers <= 0 {
            cmd.env("CUDA_VISIBLE_DEVICES", "")
                .env("GGML_VK_VISIBLE_DEVICES", "")
                .env("HIP_VISIBLE_DEVICES", "")
                .env("ROCR_VISIBLE_DEVICES", "");
        } else if !active_gpus.is_empty() && active_gpus.len() < hw.gpus.len() {
            let visible = active_gpus
                .iter()
                .map(|g| g.index.to_string())
                .collect::<Vec<_>>()
                .join(",");
            cmd.env("CUDA_VISIBLE_DEVICES", &visible)
                .env("GGML_VK_VISIBLE_DEVICES", &visible)
                .env("HIP_VISIBLE_DEVICES", &visible);
        }
        cmd.arg("-m").arg(&model_path)
            .arg("--host").arg("127.0.0.1")
            .arg("--port").arg(port.to_string())
            .arg("--no-webui")
            .arg("-np").arg("1")
            .arg("-fa").arg("auto")
            .arg("--cache-ram").arg(cache_ram_mb)
            .arg("-c").arg(ctx.to_string())
            .arg("-b").arg(batch.to_string());
        if auto_fit {
            cmd.arg("-ngl").arg("auto");
        } else {
            cmd.arg("-ngl").arg(effective_gpu_layers.to_string());
        }
        cmd.arg("-n").arg("-1")
            .arg("--jinja");

        if effective_gpu_layers > 0 && active_gpus.len() >= 2 {
            let mode = match split_mode.as_deref() {
                Some("row") => "row",
                Some("none") => "none",
                _ => "layer",
            };
            cmd.arg("--split-mode").arg(mode);
            let min_vram = active_gpus
                .iter()
                .map(|g| g.vram_mb)
                .filter(|v| *v > 0)
                .min()
                .unwrap_or(0);
            let all_equal = active_gpus.windows(2).all(|w| w[0].vram_mb == w[1].vram_mb);
            if min_vram > 0 && !all_equal {
                let split_str = active_gpus
                    .iter()
                    .map(|g| format!("{:.1}", (g.vram_mb.max(1) as f64) / (min_vram as f64)))
                    .collect::<Vec<_>>()
                    .join(",");
                cmd.arg("--tensor-split").arg(split_str);
            }
        }

        if auto_fit {
            cmd.arg("--fit").arg("on").arg("--fit-target").arg("1280");
        } else if caps.fit {
            cmd.arg("--fit").arg("off");
        }

        if caps.log_colors {
            cmd.arg("--log-colors").arg("off");
        }
        if caps.no_log_timestamps {
            cmd.arg("--no-log-timestamps");
        }
        if is_engram && caps.override_tensor && effective_gpu_layers > 0 {
            cmd.arg("-ot").arg("per_layer_token_embd=CPU");
        }
        if ctx >= 32_768 && caps.cache_type_k {
            cmd.arg("-ctk").arg("q8_0").arg("-ctv").arg("q8_0");
        }

        if let Some(ref proj) = attempt_mmproj {
            cmd.arg("--mmproj").arg(proj);
        }

        if let Some(t) = threads {
            cmd.arg("--threads").arg(t.to_string());
        }
        if let Some(t) = temp {
            cmd.arg("--temp").arg(format!("{t}"));
        }

        cmd.stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }

        let mut child = cmd.spawn().map_err(|e| format!("Failed to start engine: {}", e))?;
        let child_pid = child.id();

        #[cfg(windows)]
        win_job::assign_child(&child);

        {
            let mut pids = state.active_pids.lock().unwrap_or_else(|e| e.into_inner());
            if !pids.contains(&child_pid) {
                pids.push(child_pid);
            }
        }

        let stderr_tail: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        if let Some(stderr) = child.stderr.take() {
            let tail = Arc::clone(&stderr_tail);
            let app_for_logs = app.clone();
            std::thread::spawn(move || {
                use std::io::{BufRead, BufReader};
                let reader = BufReader::new(stderr);
                for line_res in reader.lines() {
                    let Ok(raw_line) = line_res else {
                        break;
                    };
                    {
                        let mut t = tail.lock().unwrap_or_else(|e| e.into_inner());
                        t.extend_from_slice(raw_line.as_bytes());
                        t.push(b'\n');
                        let len = t.len();
                        if len > 16 * 1024 {
                            t.drain(..len - 16 * 1024);
                        }
                    }
                    let cleaned = clean_ansi_escapes(&raw_line);
                    let trimmed = cleaned.trim();
                    if !trimmed.is_empty() {
                        let level = detect_llama_log_level(trimmed);
                        crate::commands::logs::push_log(
                            Some(&app_for_logs),
                            level,
                            "llama",
                            trimmed.to_string(),
                            None,
                        );
                    }
                }
            });
        }

        let untrack_pid = |state: &EngineState| {
            let mut pids = state.active_pids.lock().unwrap_or_else(|e| e.into_inner());
            pids.retain(|&id| id != child_pid);
        };

        let is_mmproj_err = |err_txt: &str| {
            let low = err_txt.to_ascii_lowercase();
            low.contains("mmproj")
                || low.contains("mtmd_init")
                || low.contains("projector")
                || low.contains("clip_model_load")
        };

        tokio::time::sleep(Duration::from_millis(700)).await;
        if state.stop_generation.load(std::sync::atomic::Ordering::SeqCst) != my_stop_gen {
            let _ = tokio::task::spawn_blocking(move || kill_child_bounded(child)).await;
            untrack_pid(&state);
            return Err("Engine stopped during startup.".to_string());
        }
        if let Some(status) = child.try_wait().ok().flatten() {
            untrack_pid(&state);
            let err_full = stderr_full_clean_string(&stderr_tail);
            if attempt_mmproj.is_some() && is_mmproj_err(&err_full) {
                attempt_mmproj = None;
                let _ = app.emit("engine-mmproj-warning", "Vision projector (mmproj) was incompatible and skipped.");
                continue;
            }
            return Err(format_friendly_engine_error(status, &err_full));
        }

        let health_url = format!("http://127.0.0.1:{}/health", port);
        let client = crate::http_pool::localhost_client();

        let started = std::time::Instant::now();
        let deadline = Duration::from_secs(600);
        let mut last_emit = 0u64;
        let mut retry_without_mmproj = false;

        loop {
            if state.stop_generation.load(std::sync::atomic::Ordering::SeqCst) != my_stop_gen {
                let _ = tokio::task::spawn_blocking(move || kill_child_bounded(child)).await;
                untrack_pid(&state);
                return Err("Engine stopped during startup.".to_string());
            }

            if let Some(status) = child.try_wait().ok().flatten() {
                untrack_pid(&state);
                let err_full = stderr_full_clean_string(&stderr_tail);
                if attempt_mmproj.is_some() && is_mmproj_err(&err_full) {
                    attempt_mmproj = None;
                    retry_without_mmproj = true;
                    let _ = app.emit("engine-mmproj-warning", "Vision projector (mmproj) was incompatible and skipped.");
                    break;
                }
                return Err(format_friendly_engine_error(status, &err_full));
            }

            let elapsed = started.elapsed();
            if elapsed > deadline {
                let _ = tokio::task::spawn_blocking(move || kill_child_bounded(child)).await;
                untrack_pid(&state);
                return Err("Loading timed out after 600s".to_string());
            }

            match client.get(&health_url).send().await {
                Ok(resp) if resp.status().is_success() => break,
                Ok(_) => {}
                Err(_) => {}
            }

            let secs = elapsed.as_secs();
            if secs >= last_emit + 1 {
                last_emit = secs;
                let _ = app.emit(
                    "engine-loading",
                    serde_json::json!({ "model": model_file_name, "elapsed_ms": elapsed.as_millis() as u64 }),
                );
            }

            tokio::time::sleep(Duration::from_millis(250)).await;
        }

        if retry_without_mmproj {
            continue;
        }

        if state.stop_generation.load(std::sync::atomic::Ordering::SeqCst) != my_stop_gen {
            let _ = tokio::task::spawn_blocking(move || kill_child_bounded(child)).await;
            untrack_pid(&state);
            return Err("Engine stopped during startup.".to_string());
        }

        break child;
    };

    state.cancel_flag.store(false, std::sync::atomic::Ordering::SeqCst);
    {
        *state.child.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
    }
    *state.model.lock().unwrap_or_else(|e| e.into_inner()) = Some(model_file_name);
    *state.port.lock().unwrap_or_else(|e| e.into_inner()) = Some(port);
    *state.ctx.lock().unwrap_or_else(|e| e.into_inner()) = ctx;

    let status = build_status_async(&app, &state).await;
    let _ = app.emit("engine-status-changed", &status);
    Ok(status)
}

#[derive(Clone, Copy, Default)]
struct BinaryCliCaps {
    fit: bool,
    log_colors: bool,
    no_log_timestamps: bool,
    override_tensor: bool,
    cache_type_k: bool,
}

fn get_binary_cli_caps(exe: &Path) -> BinaryCliCaps {
    static CACHE: std::sync::OnceLock<Mutex<std::collections::HashMap<PathBuf, BinaryCliCaps>>> =
        std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(&caps) = guard.get(exe) {
            return caps;
        }
    }

    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--help");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let caps = cmd
        .output()
        .map(|out| {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let has_flag = |flag: &str| stdout.contains(flag) || stderr.contains(flag);
            BinaryCliCaps {
                fit: has_flag("--fit"),
                log_colors: has_flag("--log-colors"),
                no_log_timestamps: has_flag("--no-log-timestamps"),
                override_tensor: has_flag("--override-tensor") || has_flag("-ot"),
                cache_type_k: has_flag("--cache-type-k") || has_flag("-ctk"),
            }
        })
        .unwrap_or_default();

    if let Ok(mut guard) = cache.lock() {
        guard.insert(exe.to_path_buf(), caps);
    }
    caps
}

fn detect_llama_log_level(line: &str) -> &'static str {
    static WARN_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static INFO_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static ERR_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

    let warn_re = WARN_RE.get_or_init(|| regex::Regex::new(r"(?:^W\s|\bW\s+[a-z_]+:)").unwrap());
    let info_re = INFO_RE.get_or_init(|| regex::Regex::new(r"(?:^I\s|\bI\s+[a-z_]+:)").unwrap());
    let err_re = ERR_RE.get_or_init(|| regex::Regex::new(r"(?:^E\s|\bE\s+[a-z_]+:)").unwrap());

    if err_re.is_match(line) {
        return "error";
    }
    if warn_re.is_match(line) {
        return "warn";
    }
    if info_re.is_match(line) {
        return "info";
    }

    let low = line.to_ascii_lowercase();
    if low.contains("fatal")
        || low.contains("error:")
        || low.contains("exception")
        || low.contains("out of memory")
    {
        "error"
    } else if low.contains("warn") {
        "warn"
    } else {
        "info"
    }
}

fn compute_safe_gpu_layers(model_path: &Path, ctx: u32, batch: u32, requested_gpu_layers: i32, vram_mb: u64) -> i32 {
    if requested_gpu_layers < 99 {
        return requested_gpu_layers;
    }
    let hw = hardware::collect_hardware_info();
    if hw.gpu_backend == "Metal" || vram_mb < 1000 {
        return requested_gpu_layers;
    }
    let (file_mb, n_layers_opt, kv_overhead_mb) = super::vram::estimate_vram_for_path(model_path, ctx, batch);
    let reserve_mb = if vram_mb >= 6000 { 1280.0 } else { 512.0 };
    let usable_vram = (vram_mb as f64 - reserve_mb).max(512.0);
    if (file_mb as f64) + kv_overhead_mb <= usable_vram {
        return requested_gpu_layers;
    }
    let Some(n_layers) = n_layers_opt.filter(|n| *n > 0) else {
        return requested_gpu_layers;
    };
    let avail_for_weights = (usable_vram - kv_overhead_mb).max(0.0);
    let ratio = (avail_for_weights / (file_mb.max(1) as f64)).clamp(0.0, 1.0);
    let fitted = ((n_layers as f64) * ratio).floor() as i32;
    fitted.clamp(0, n_layers as i32)
}

fn clean_ansi_escapes(s: &str) -> String {
    crate::harness::exec::strip_ansi(s)
}

fn stderr_full_clean_string(tail: &Arc<Mutex<Vec<u8>>>) -> String {
    let buf = tail.lock().unwrap_or_else(|e| e.into_inner());
    let raw = String::from_utf8_lossy(&buf);
    clean_ansi_escapes(&raw)
}

fn extract_concise_stderr_line(cleaned: &str) -> String {
    let lines: Vec<&str> = cleaned
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && *l != "[0m" && !l.starts_with("\x1B"))
        .collect();

    if lines.is_empty() {
        return "No diagnostic output captured from engine stderr.".to_string();
    }

    if let Some(err_line) = lines.iter().rev().find(|l| {
        let low = l.to_lowercase();
        low.contains("error")
            || low.contains("failed")
            || low.contains("unknown")
            || low.contains("fatal")
            || low.contains("invalid")
            || low.contains("exception")
            || low.contains("unsupported")
    }) {
        return err_line.chars().take(300).collect();
    }

    lines.last().unwrap_or(&"Unknown engine error").chars().take(300).collect()
}

pub fn format_friendly_engine_error_code(
    exit_code: Option<i32>,
    status_text: &str,
    stderr: &str,
) -> String {
    let cleaned = clean_ansi_escapes(stderr);
    let low = format!("{} {}", status_text, cleaned).to_ascii_lowercase();
    let code_u32 = exit_code.map(|c| c as u32);

    if code_u32 == Some(0xc000_0135)
        || low.contains("0xc0000135")
        || low.contains("3221225781")
        || low.contains("vcruntime140")
        || low.contains("msvcp140")
        || low.contains("status_dll_not_found")
    {
        return "Missing required Windows runtime DLL (Visual C++ Redistributable 2015-2022 x64 or CUDA libraries). Install Microsoft VC++ Redistributable x64 or switch to Vulkan in Settings -> Dependencies.".to_string();
    }

    if code_u32 == Some(0xc000_001d)
        || low.contains("0xc000001d")
        || low.contains("3221225501")
        || low.contains("illegal instruction")
    {
        return "Your CPU does not support instructions required by this build (such as AVX2). Try a compatible CPU/Vulkan runtime in Settings -> Dependencies.".to_string();
    }

    if low.contains("no kernel image")
        || low.contains("unsupported gpu architecture")
        || low.contains("cudaerrornokernelimagefordevice")
    {
        return "Your GPU architecture is not supported by this CUDA version (for example, GTX 10-series requires CUDA 12 or Vulkan). Switch to CUDA 12 or Vulkan in Settings -> Dependencies.".to_string();
    }

    if low.contains("driver version is insufficient") || low.contains("cuda driver version") {
        return "Your NVIDIA driver is too old for this CUDA runtime. Update your GPU driver or switch to CUDA 12 / Vulkan in Settings -> Dependencies.".to_string();
    }

    if low.contains("out of memory")
        || low.contains("cuda_error_out_of_memory")
        || low.contains("failed to allocate")
        || low.contains("vk::outofdevicememoryerror")
    {
        return "Not enough GPU VRAM to load this model with current settings. Lower Context Size or GPU Layers (or try a smaller quantization).".to_string();
    }

    let concise = extract_concise_stderr_line(&cleaned);
    if status_text.is_empty() {
        concise
    } else {
        format!("Engine exited ({}): {}", status_text, concise)
    }
}

pub fn format_friendly_engine_error(status: std::process::ExitStatus, stderr: &str) -> String {
    format_friendly_engine_error_code(status.code(), &status.to_string(), stderr)
}

fn kill_pid_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = std::process::Command::new("taskkill");
        cmd.args(["/F", "/T", "/PID", &pid.to_string()]);
        cmd.stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.status();
    }
    #[cfg(not(windows))]
    {
        let pgid = format!("-{pid}");
        let pid_str = pid.to_string();
        let term_ok = std::process::Command::new("kill")
            .args(["-TERM", &pgid])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !term_ok {
            let _ = std::process::Command::new("kill")
                .args(["-TERM", &pid_str])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
        std::thread::sleep(Duration::from_millis(180));
        let kill_ok = std::process::Command::new("kill")
            .args(["-KILL", &pgid])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !kill_ok {
            let _ = std::process::Command::new("kill")
                .args(["-KILL", &pid_str])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
}


fn kill_child_bounded(mut child: Child) -> Result<(), String> {
    let pid = child.id();
    if matches!(child.try_wait(), Ok(Some(_))) {
        return Ok(());
    }
    if let Err(e) = child.kill() {

        if !matches!(child.try_wait(), Ok(Some(_)))
            && e.kind() != std::io::ErrorKind::InvalidInput
        {
            return Err(format!("Stop failed: {}", e));
        }
    }

    let quick_deadline = std::time::Instant::now() + Duration::from_millis(150);
    while std::time::Instant::now() < quick_deadline {
        if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }


    kill_pid_tree(pid);

    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => break,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
    Ok(())
}


pub fn terminate_smills_engines(app: &AppHandle, tracked_pids: &[u32], target_port: Option<u16>) {
    let check_port = target_port.unwrap_or(8017);
    if tracked_pids.is_empty() && std::net::TcpListener::bind(("127.0.0.1", check_port)).is_ok() {
        return;
    }

    let expected_bin = engine_binary(app).map(|p| {
        p.canonicalize()
            .unwrap_or(p)
            .to_string_lossy()
            .to_lowercase()
    });
    let smills_root_str = smills_root_dir(app).to_string_lossy().to_lowercase();
    let port_str = target_port.unwrap_or(8017).to_string();

    let is_smills_engine = |pid: u32, name: &str, exe: Option<&Path>, cmd_parts: &[std::ffi::OsString]| -> bool {
        if tracked_pids.contains(&pid) {
            return true;
        }
        let lower_name = name.to_lowercase();
        if !lower_name.starts_with("llama-server") {
            return false;
        }
        if let (Some(ref expected), Some(exe_path)) = (&expected_bin, exe) {
            let norm = exe_path
                .canonicalize()
                .unwrap_or_else(|_| exe_path.to_path_buf())
                .to_string_lossy()
                .to_lowercase();
            if &norm == expected {
                return true;
            }
        }
        let cmd_joined = cmd_parts
            .iter()
            .map(|c| c.to_string_lossy().to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        if !smills_root_str.is_empty() && cmd_joined.contains(&smills_root_str) {
            return true;
        }

        for w in cmd_parts.windows(2) {
            if w[0].to_string_lossy() == "--port" && w[1].to_string_lossy() == port_str {
                return true;
            }
        }
        false
    };

    let mut sys = sysinfo::System::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut escalated = false;

    loop {
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let mut matched_pids = Vec::new();

        for (pid, proc_) in sys.processes() {
            let pid_u32 = pid.as_u32();
            let name = proc_.name().to_string_lossy();
            if is_smills_engine(pid_u32, &name, proc_.exe(), proc_.cmd()) {
                matched_pids.push(pid_u32);
                let _ = proc_.kill();
            }
        }

        if matched_pids.is_empty() {
            break;
        }

        if !escalated {
            escalated = true;
            for pid_u32 in &matched_pids {
                kill_pid_tree(*pid_u32);
            }
        }

        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}


pub fn shutdown_engines_sync(app: &AppHandle, state: &EngineState) {
    let (child_opt, prev_port, tracked_pids) = state.take_engine_handles();
    if let Some(child) = child_opt {
        let _ = kill_child_bounded(child);
    }
    terminate_smills_engines(app, &tracked_pids, prev_port);
}


#[tauri::command]
pub async fn stop_engine(app: AppHandle, state: State<'_, EngineState>) -> Result<(), String> {
    state.abort_active_stream();
    let (child_opt, prev_port, tracked_pids) = state.take_engine_handles();

    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let had_child = child_opt.is_some();
        let kill_res = if let Some(child) = child_opt {
            kill_child_bounded(child)
        } else {
            Ok(())
        };
        let port_busy = prev_port
            .map(|p| std::net::TcpListener::bind(("127.0.0.1", p)).is_err())
            .unwrap_or(false);
        if kill_res.is_err() || port_busy || (!had_child && !tracked_pids.is_empty()) {
            terminate_smills_engines(&app_clone, &tracked_pids, prev_port);
        }
        kill_res
    })
    .await
    .map_err(|e| format!("Stop task failed: {}", e))??;

    let status = build_status_async(&app, &state).await;
    let _ = app.emit("engine-status-changed", &status);
    Ok(())
}


#[tauri::command]
pub async fn engine_status(app: AppHandle, state: State<'_, EngineState>) -> Result<EngineStatus, String> {
    Ok(build_status_async(&app, &state).await)
}

async fn build_status_async(app: &AppHandle, state: &EngineState) -> EngineStatus {
    let (alive, model, port) = state.get_info();
    let ctx = if alive { state.get_ctx() as u32 } else { 8192 };
    let app_clone = app.clone();
    let binary = tokio::task::spawn_blocking(move || engine_binary(&app_clone))
        .await
        .ok()
        .flatten();
    let bin_path = binary.map(|p| p.to_string_lossy().to_string());

    EngineStatus {
        binary_found: bin_path.is_some(),
        binary_path: bin_path,
        running: alive,
        running_model: model,
        port,
        ctx,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_error_missing_dll() {
        let msg = format_friendly_engine_error_code(
            Some(-1073741515),
            "exit code: 0xc0000135",
            "",
        );
        assert!(msg.contains("Visual C++ Redistributable"));
    }

    #[test]
    fn friendly_error_illegal_instruction() {
        let msg = format_friendly_engine_error_code(
            Some(-1073741795),
            "exit code: 3221225501",
            "",
        );
        assert!(msg.contains("AVX2"));
    }

    #[test]
    fn friendly_error_no_kernel_image() {
        let msg = format_friendly_engine_error_code(
            Some(1),
            "exit code: 1",
            "CUDA error: no kernel image is available for execution on the device",
        );
        assert!(msg.contains("GTX 10-series"));
    }

    #[test]
    fn friendly_error_driver_insufficient() {
        let msg = format_friendly_engine_error_code(
            Some(1),
            "exit code: 1",
            "CUDA error: CUDA driver version is insufficient for CUDA runtime version",
        );
        assert!(msg.contains("driver is too old"));
    }

    #[test]
    fn friendly_error_out_of_memory() {
        let msg = format_friendly_engine_error_code(
            Some(1),
            "exit code: 1",
            "ggml_cuda_op_mul_mat: CUDA_ERROR_OUT_OF_MEMORY",
        );
        assert!(msg.contains("Not enough GPU VRAM"));
    }

    #[test]
    fn split_gguf_name_parsing() {
        assert_eq!(
            parse_split_gguf_name("Qwen4-35B-A3B-UD-IQ1_S-00001-of-00002.gguf"),
            Some(("Qwen4-35B-A3B-UD-IQ1_S".to_string(), 1, 2))
        );
        assert_eq!(
            parse_split_gguf_name("folder/Model-Q4_K_M-00003-of-00010.GGUF"),
            Some(("folder/Model-Q4_K_M".to_string(), 3, 10))
        );
        assert_eq!(parse_split_gguf_name("single-model-Q4_K_M.gguf"), None);
        assert_eq!(parse_split_gguf_name("bad-00000-of-00002.gguf"), None);
        assert_eq!(parse_split_gguf_name("bad-00003-of-00002.gguf"), None);
    }

    #[test]
    fn split_gguf_scan_sums_shards_and_hides_extra_parts() {
        let dir = std::env::temp_dir().join(format!(
            "smills_split_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let sub = dir.join("Qwen4-35B-A3B-GGUF");
        std::fs::create_dir_all(&sub).unwrap();
        let p1 = sub.join("Qwen4-35B-A3B-UD-IQ1_S-00001-of-00002.gguf");
        let p2 = sub.join("Qwen4-35B-A3B-UD-IQ1_S-00002-of-00002.gguf");
        std::fs::write(&p1, vec![0u8; 2 * 1024 * 1024]).unwrap();
        std::fs::write(&p2, vec![0u8; 3 * 1024 * 1024]).unwrap();

        let models = scan_models(&dir);
        assert_eq!(models.len(), 1);
        assert_eq!(
            models[0].file_name,
            "Qwen4-35B-A3B-GGUF/Qwen4-35B-A3B-UD-IQ1_S-00001-of-00002.gguf"
        );
        assert_eq!(models[0].size_mb, 5);
        assert_eq!(models[0].parts_count, Some(2));

        let shards = collect_split_shard_paths(&p1);
        assert_eq!(shards.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
