
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

use super::engine::models_dir;
use super::hf::encode_query;

const HF_HOST: &str = "https://huggingface.co";

fn validate_hf_model_id(id: &str) -> Result<String, String> {
    let trimmed = id.trim();
    let Some((owner, repo)) = trimmed.split_once('/') else {
        return Err("Invalid Hugging Face model ID (expected owner/repo)".into());
    };
    let valid_seg = |s: &str| {
        !s.is_empty()
            && s.len() <= 128
            && !s.contains("..")
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    if !valid_seg(owner) || !valid_seg(repo) || repo.contains('/') {
        return Err(format!("Invalid Hugging Face model ID: '{trimmed}'"));
    }
    Ok(format!("{owner}/{repo}"))
}

fn safe_gguf_part_filename(part: &str) -> Result<String, String> {
    if part.contains('\\') || part.contains("..") {
        return Err(format!("Invalid part path: '{part}'"));
    }
    let fname = part.rsplit('/').next().unwrap_or("");
    if fname.is_empty()
        || fname.contains('/')
        || fname.contains('\\')
        || fname.contains("..")
        || !fname.to_ascii_lowercase().ends_with(".gguf")
    {
        return Err(format!("Invalid GGUF filename: '{fname}'"));
    }
    Ok(fname.to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct HfQuant {

    pub label: String,

    pub size: u64,

    pub parts: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadInfo {
    pub id: u64,
    pub model_id: String,

    pub file_name: String,
    pub total: u64,
    pub downloaded: u64,

    pub status: String,
    pub error: Option<String>,
}

struct ActiveDownload {
    id: u64,
    model_id: String,
    parts: Vec<String>,
    file_name: String,
    total: u64,
    downloaded: AtomicU64,
    status: Mutex<String>,
    error: Mutex<Option<String>>,
    pause: AtomicBool,
    cancel: AtomicBool,
    notify: tokio::sync::Notify,
    target_dir: Option<std::path::PathBuf>,
}

static DOWNLOADS: OnceLock<Mutex<Vec<Arc<ActiveDownload>>>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn downloads() -> &'static Mutex<Vec<Arc<ActiveDownload>>> {
    DOWNLOADS.get_or_init(|| Mutex::new(Vec::new()))
}

fn info(d: &ActiveDownload) -> DownloadInfo {
    DownloadInfo {
        id: d.id,
        model_id: d.model_id.clone(),
        file_name: d.file_name.clone(),
        total: d.total,
        downloaded: d.downloaded.load(Ordering::Relaxed),
        status: d.status.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        error: d.error.lock().unwrap_or_else(|e| e.into_inner()).clone(),
    }
}

fn emit(app: &AppHandle, d: &ActiveDownload) {
    let _ = app.emit("hf-download", info(d));
}

fn mmproj_rank(path: &str) -> u8 {
    let low = path.to_ascii_lowercase();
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

#[tauri::command]
pub async fn hf_quants(model_id: String) -> Result<Vec<HfQuant>, String> {
    let valid_id = validate_hf_model_id(&model_id)?;
    let client = crate::http_pool::rest_client();

    let res = client
        .get(format!(
            "{HF_HOST}/api/models/{}/tree/main?recursive=true",
            encode_query(&valid_id).replace("%2F", "/")
        ))
        .send()
        .await
        .map_err(|e| format!("Hugging Face unreachable: {e}"))?;

    if !res.status().is_success() {
        return Err(format!("Hugging Face API returned HTTP {}", res.status()));
    }

    #[derive(Deserialize)]
    struct TreeEntry {
        #[serde(rename = "type")]
        kind: String,
        #[serde(default)]
        size: u64,
        path: String,
    }

    let entries: Vec<TreeEntry> = res
        .json()
        .await
        .map_err(|e| format!("Bad response from Hugging Face: {e}"))?;

    let mut groups: Vec<(String, u64, Vec<String>)> = Vec::new();
    let mut extras: Vec<(String, u64, Vec<String>)> = Vec::new();
    let mut mmproj_candidates: Vec<(u8, u64, String)> = Vec::new();
    for e in entries {
        if e.kind != "file" || !e.path.to_lowercase().ends_with(".gguf") {
            continue;
        }
        let lower = e.path.to_lowercase();
        if lower.contains("imatrix") {
            continue;
        }
        if lower.contains("mmproj") {
            mmproj_candidates.push((mmproj_rank(&e.path), e.size, e.path.clone()));
            continue;
        }
        let file = e.path.rsplit('/').next().unwrap_or(&e.path).to_string();
        let stem = file
            .trim_end_matches(".gguf")
            .split('-')
            .collect::<Vec<_>>();
        let mut stem_parts = stem.clone();
        if stem_parts.len() >= 4 {
            let n = stem_parts.len();
            if stem_parts[n - 3].chars().all(|c| c.is_ascii_digit())
                && stem_parts[n - 2].eq_ignore_ascii_case("of")
                && stem_parts[n - 1].chars().all(|c| c.is_ascii_digit())
            {
                stem_parts.truncate(n - 3);
            }
        }
        let full_stem = stem_parts.join("-");
        let last = full_stem
            .rsplit('-')
            .next()
            .unwrap_or(&full_stem)
            .to_uppercase();
        let looks_quant = last.starts_with('Q')
            || last.starts_with("IQ")
            || last == "BF16"
            || last == "F16"
            || last == "FP16"
            || last.starts_with("FP");
        let label = if looks_quant {
            full_stem.rsplit('-').next().unwrap_or(&full_stem).to_string()
        } else {
            full_stem.clone()
        };
        let bucket = if looks_quant { &mut groups } else { &mut extras };
        if let Some(g) = bucket.iter_mut().find(|g| g.0 == label) {
            g.1 += e.size;
            g.2.push(e.path.clone());
        } else {
            bucket.push((label, e.size, vec![e.path.clone()]));
        }
    }

    if groups.is_empty() {
        groups = extras;
    }

    mmproj_candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let best_mmproj = mmproj_candidates.into_iter().next().map(|(_, sz, p)| (sz, p));

    groups.sort_by_key(|g| g.1);
    Ok(groups
        .into_iter()
        .map(|(label, mut size, mut parts)| {
            parts.sort();
            if let Some((proj_size, ref proj_path)) = best_mmproj {
                if !parts.iter().any(|p| p == proj_path) {
                    parts.push(proj_path.clone());
                    size += proj_size;
                }
            }
            HfQuant { label, size, parts }
        })
        .collect())
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
struct SavedModelAuthor {
    author: String,
    avatar_url: String,
}

fn model_authors_path(models_dir: &std::path::Path) -> std::path::PathBuf {
    models_dir
        .parent()
        .unwrap_or(models_dir)
        .join("hub")
        .join("model_authors.json")
}

fn save_model_author_avatar(models_dir: &std::path::Path, file_name: &str, author: &str, avatar_url: &str) {
    let path = model_authors_path(models_dir);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut map: std::collections::HashMap<String, SavedModelAuthor> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let normalized = file_name.replace('\\', "/");
    map.insert(
        normalized,
        SavedModelAuthor {
            author: author.to_string(),
            avatar_url: avatar_url.to_string(),
        },
    );
    if let Ok(json) = serde_json::to_string_pretty(&map) {
        let _ = std::fs::write(path, json);
    }
}

pub(crate) fn load_model_author_avatars(models_dir: &std::path::Path) -> std::collections::HashMap<String, String> {
    let path = model_authors_path(models_dir);
    let map: std::collections::HashMap<String, SavedModelAuthor> = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    map.into_iter()
        .map(|(k, v)| (k.replace('\\', "/"), v.avatar_url))
        .collect()
}

#[tauri::command]
pub async fn hf_download_start(
    app: AppHandle,
    model_id: String,
    file_name: String,
    parts: Vec<String>,
    total: u64,
) -> Result<u64, String> {
    start_download_internal(app, model_id, file_name, parts, total, None).await
}

async fn start_download_internal(
    app: AppHandle,
    model_id: String,
    file_name: String,
    parts: Vec<String>,
    total: u64,
    target_dir: Option<std::path::PathBuf>,
) -> Result<u64, String> {
    if parts.is_empty() {
        return Err("No files to download.".into());
    }
    let valid_model_id = validate_hf_model_id(&model_id)?;
    for part in &parts {
        safe_gguf_part_filename(part)?;
    }

    let dir = models_dir(&app)?;

    if let Some(free) = free_space_for(&dir) {
        if free < total.saturating_add(100 * 1024 * 1024) {
            return Err(format!(
                "Not enough disk space: need {}, only {} free. Free up space first.",
                fmt_bytes(total),
                fmt_bytes(free),
            ));
        }
    }

    let d = Arc::new(ActiveDownload {
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        model_id: valid_model_id,
        parts,
        file_name,
        total,
        downloaded: AtomicU64::new(0),
        status: Mutex::new("running".into()),
        error: Mutex::new(None),
        pause: AtomicBool::new(false),
        cancel: AtomicBool::new(false),
        notify: tokio::sync::Notify::new(),
        target_dir,
    });
    {
        let mut list = downloads().lock().unwrap_or_else(|e| e.into_inner());
        if list.len() > 50 {
            list.retain(|item| {
                let st = item.status.lock().unwrap_or_else(|e| e.into_inner());
                matches!(st.as_str(), "running" | "paused")
            });
        }
        list.push(d.clone());
    }
    emit(&app, &d);

    let d_task = d.clone();
    if d.target_dir.is_none() {
        let dir_for_avatar = dir.clone();
        let fname_for_avatar = d.file_name.clone();
        let first_part_for_avatar = d.parts.first().cloned();
        let repo_folder_for_avatar = d.model_id.split('/').nth(1).map(|s| s.to_string());
        let author_for_avatar = d.model_id.split('/').next().unwrap_or("").to_string();
        if !author_for_avatar.is_empty() {
            tokio::spawn(async move {
                if let Some(avatar_url) = super::hf::resolve_hf_avatar(&author_for_avatar).await {
                    save_model_author_avatar(&dir_for_avatar, &fname_for_avatar, &author_for_avatar, &avatar_url);
                    if let Some(part0) = first_part_for_avatar {
                        if part0 != fname_for_avatar {
                            save_model_author_avatar(&dir_for_avatar, &part0, &author_for_avatar, &avatar_url);
                        }
                    }
                    if let Some(repo_folder) = repo_folder_for_avatar {
                        if !repo_folder.is_empty() {
                            save_model_author_avatar(&dir_for_avatar, &repo_folder, &author_for_avatar, &avatar_url);
                        }
                    }
                }
            });
        }
    }
    tokio::spawn(async move {
        run_download(app, d_task).await;
    });

    Ok(d.id)
}

#[tauri::command]
pub async fn hf_download_mmproj_for_local(
    app: AppHandle,
    state: tauri::State<'_, super::engine::EngineState>,
    file_name: String,
) -> Result<u64, String> {
    let base_dir = models_dir(&app)?;
    let model_path = super::engine::resolve_model_path(&app, &file_name)?;
    let base_stem = model_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&file_name);

    let clean_query: String = base_stem
        .split('-')
        .take_while(|tok| {
            let up = tok.to_ascii_uppercase();
            !up.starts_with('Q')
                && !up.starts_with("IQ")
                && up != "BF16"
                && up != "F16"
                && up != "FP16"
                && up != "F32"
        })
        .collect::<Vec<_>>()
        .join("-");
    let search_q = if clean_query.is_empty() {
        base_stem.to_string()
    } else {
        clean_query
    };

    let client = crate::http_pool::rest_client();
    let search_url = format!(
        "{HF_HOST}/api/models?search={}&filter=gguf&sort=downloads&direction=-1&limit=8",
        encode_query(&search_q)
    );
    let search_res = client
        .get(&search_url)
        .send()
        .await
        .map_err(|e| format!("Hugging Face search failed: {e}"))?;
    if !search_res.status().is_success() {
        return Err(format!("Hugging Face search returned HTTP {}", search_res.status()));
    }

    #[derive(Deserialize)]
    struct SearchHit {
        id: String,
    }
    #[derive(Deserialize)]
    struct TreeEntry {
        #[serde(rename = "type")]
        kind: String,
        #[serde(default)]
        size: u64,
        path: String,
    }

    let mut hits: Vec<SearchHit> = search_res
        .json()
        .await
        .map_err(|e| format!("Invalid Hugging Face search response: {e}"))?;
    let base_low = search_q.to_ascii_lowercase();
    let noisy_words = ["deepthought", "stem", "abliterated", "uncensored", "finetune", "lora", "prism", "heretic"];
    hits.sort_by_key(|h| {
        let low = h.id.to_ascii_lowercase();
        let (owner, repo) = low.split_once('/').unwrap_or(("", low.as_str()));
        let owner_rank: u8 = match owner {
            "unsloth" => 0,
            "qwen" => 1,
            "bartowski" => 2,
            "lmstudio-community" => 3,
            "ggml-org" => 4,
            _ => 10,
        };
        let has_noise = noisy_words.iter().any(|w| repo.contains(w) && !base_low.contains(w));
        let exact_match = repo == format!("{base_low}-gguf") || repo == base_low;
        (has_noise, owner_rank, !exact_match)
    });

    let mut found: Option<(String, u64, String)> = None;
    for hit in hits {
        let Ok(valid_id) = validate_hf_model_id(&hit.id) else {
            continue;
        };
        let tree_url = format!(
            "{HF_HOST}/api/models/{}/tree/main?recursive=true",
            encode_query(&valid_id).replace("%2F", "/")
        );
        let Ok(tr) = client.get(&tree_url).send().await else {
            continue;
        };
        if !tr.status().is_success() {
            continue;
        }
        let Ok(entries) = tr.json::<Vec<TreeEntry>>().await else {
            continue;
        };
        let mut mmproj_candidates: Vec<(u8, u64, String)> = entries
            .into_iter()
            .filter(|e| {
                e.kind == "file"
                    && e.path.to_ascii_lowercase().ends_with(".gguf")
                    && e.path.to_ascii_lowercase().contains("mmproj")
            })
            .map(|e| (mmproj_rank(&e.path), e.size, e.path))
            .collect();
        if mmproj_candidates.is_empty() {
            continue;
        }
        mmproj_candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        if let Some((_, sz, path)) = mmproj_candidates.into_iter().next() {
            found = Some((valid_id, sz, path));
            break;
        }
    }

    let (repo_id, proj_size, proj_path) = found.ok_or_else(|| {
        format!("No compatible mmproj-*.gguf found on Hugging Face for '{search_q}'.")
    })?;

    let target_dir = if model_path.parent() == Some(base_dir.as_path()) {
        let _ = super::engine::stop_engine(app.clone(), state).await;
        let repo_name = repo_id.rsplit('/').next().unwrap_or(&repo_id);
        let dir = base_dir.join(repo_name);
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| format!("Failed to create model folder: {e}"))?;
        if let Some(fname) = model_path.file_name() {
            let dest_model = dir.join(fname);
            if !dest_model.exists() {
                tokio::fs::rename(&model_path, &dest_model)
                    .await
                    .map_err(|e| format!("Failed to move model into subfolder: {e}"))?;
            }
        }
        dir
    } else {
        model_path.parent().unwrap_or(base_dir.as_path()).to_path_buf()
    };

    let proj_file = safe_gguf_part_filename(&proj_path)?;
    start_download_internal(app, repo_id, proj_file, vec![proj_path], proj_size, Some(target_dir)).await
}

#[tauri::command]
pub fn hf_download_pause(id: u64) -> Result<(), String> {
    if let Some(d) = find(id) {
        d.pause.store(true, Ordering::Relaxed);
        d.notify.notify_one();
    }
    Ok(())
}

#[tauri::command]
pub fn hf_download_resume(id: u64) -> Result<(), String> {
    if let Some(d) = find(id) {
        if d.status.lock().unwrap_or_else(|e| e.into_inner()).as_str() == "paused" {
            d.pause.store(false, Ordering::Relaxed);
            d.notify.notify_one();
        }
    }
    Ok(())
}

#[tauri::command]
pub fn hf_download_cancel(id: u64) -> Result<(), String> {
    if let Some(d) = find(id) {
        d.cancel.store(true, Ordering::Relaxed);
        d.notify.notify_one();

        d.notify.notify_one();
    }
    Ok(())
}

#[tauri::command]
pub fn hf_downloads_list() -> Vec<DownloadInfo> {
    downloads()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|d| info(d))
        .collect()
}

fn free_space_for(dir: &std::path::Path) -> Option<u64> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut best: Option<(usize, u64)> = None;
    for d in disks.iter() {
        let mp = d.mount_point();
        if dir.starts_with(mp) {
            let len = mp.as_os_str().len();
            if best.map(|(l, _)| len > l).unwrap_or(true) {
                best = Some((len, d.available_space()));
            }
        }
    }
    best.map(|(_, avail)| avail)
}

fn fmt_bytes(n: u64) -> String {
    if n >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", n as f64 / 1024.0 / 1024.0 / 1024.0)
    } else if n >= 1024 * 1024 {
        format!("{:.0} MB", n as f64 / 1024.0 / 1024.0)
    } else {
        format!("{n} B")
    }
}

fn find(id: u64) -> Option<Arc<ActiveDownload>> {
    downloads()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|d| d.id == id)
        .cloned()
}

fn set_status(d: &ActiveDownload, app: &AppHandle, s: &str) {
    *d.status.lock().unwrap_or_else(|e| e.into_inner()) = s.to_string();
    emit(app, d);
}

async fn run_download(app: AppHandle, d: Arc<ActiveDownload>) {
    let client = crate::http_pool::stream_client();

    let base_dir = match models_dir(&app) {
        Ok(p) => p,
        Err(e) => {
            *d.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
            set_status(&d, &app, "error");
            return;
        }
    };

    let dir = match &d.target_dir {
        Some(t) => t.clone(),
        None => {
            let repo_name = d.model_id.rsplit('/').next().unwrap_or(&d.model_id);
            base_dir.join(repo_name)
        }
    };
    if let Err(e) = tokio::fs::create_dir_all(&dir).await {
        *d.error.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(format!("Cannot create model subfolder: {e}"));
        set_status(&d, &app, "error");
        return;
    }

    let mut done_bytes: u64 = 0;

    'parts: for part in &d.parts {
        if d.cancel.load(Ordering::Relaxed) {
            break;
        }
        let part_file = match safe_gguf_part_filename(part) {
            Ok(f) => f,
            Err(e) => {
                *d.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                set_status(&d, &app, "error");
                return;
            }
        };
        let dest = dir.join(&part_file);
        let tmp = dir.join(format!("{part_file}.part"));

        let mut range_start = tokio::fs::metadata(&tmp).await.map(|m| m.len()).unwrap_or(0);
        done_bytes += range_start;
        d.downloaded.store(done_bytes, Ordering::Relaxed);

        let url = format!(
            "{HF_HOST}/{}/resolve/main/{}",
            d.model_id,
            encode_query(part).replace("%2F", "/")
        );

        let mut backoff_ms: u64 = 1000;

        loop {

            while d.pause.load(Ordering::Relaxed) && !d.cancel.load(Ordering::Relaxed) {
                if d.status.lock().unwrap_or_else(|e| e.into_inner()).as_str() != "paused" {
                    set_status(&d, &app, "paused");
                }
                d.notify.notified().await;
            }
            if d.cancel.load(Ordering::Relaxed) {
                break 'parts;
            }
            if d.status.lock().unwrap_or_else(|e| e.into_inner()).as_str() != "running" {
                set_status(&d, &app, "running");
            }

            let mut req = client.get(&url);
            if range_start > 0 {
                req = req.header("Range", format!("bytes={range_start}-"));
            }

            let res = match req.send().await {
                Ok(r) if r.status().as_u16() == 416 && range_start > 0 => {
                    if tokio::fs::rename(&tmp, &dest).await.is_err() {
                        *d.error.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some("Failed to finalize file.".into());
                        set_status(&d, &app, "error");
                        return;
                    }
                    continue 'parts;
                }
                Ok(r) if r.status().is_success() || r.status().as_u16() == 206 => r,
                Ok(r) => {
                    *d.error.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(format!("Hugging Face returned HTTP {}", r.status()));
                    set_status(&d, &app, "error");
                    return;
                }
                Err(_) => {
                    backoff_ms = (backoff_ms * 2).min(30_000);
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_millis(backoff_ms)) => {}
                        _ = d.notify.notified() => {}
                    }
                    continue;
                }
            };

            let status_u16 = res.status().as_u16();
            let mut open_opts = tokio::fs::OpenOptions::new();
            open_opts.create(true);
            if range_start > 0 && status_u16 == 200 {
                done_bytes = done_bytes.saturating_sub(range_start);
                range_start = 0;
                d.downloaded.store(done_bytes, Ordering::Relaxed);
                open_opts.write(true).truncate(true);
            } else {
                open_opts.append(true);
            }

            let file = match open_opts.open(&tmp).await {
                Ok(f) => f,
                Err(e) => {
                    *d.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("Disk: {e}"));
                    set_status(&d, &app, "error");
                    return;
                }
            };
            let mut writer = tokio::io::BufWriter::with_capacity(512 * 1024, file);

            use futures_util::StreamExt;
            let mut stream = res.bytes_stream();
            let mut last_emit = Instant::now();
            let mut paused = false;

            while let Some(chunk) = stream.next().await {
                if d.cancel.load(Ordering::Relaxed) {
                    break 'parts;
                }
                if d.pause.load(Ordering::Relaxed) {
                    paused = true;
                    let _ = writer.flush().await;
                    break;
                }
                match chunk {
                    Ok(bytes) => {
                        if writer.write_all(&bytes).await.is_err() {
                            *d.error.lock().unwrap_or_else(|e| e.into_inner()) =
                                Some("Failed to write to disk.".into());
                            set_status(&d, &app, "error");
                            return;
                        }
                        done_bytes += bytes.len() as u64;
                        d.downloaded.store(done_bytes, Ordering::Relaxed);
                        if last_emit.elapsed() >= Duration::from_millis(200) {
                            last_emit = Instant::now();
                            emit(&app, &d);
                        }
                    }
                    Err(_) => {
                        let _ = writer.flush().await;
                        backoff_ms = (backoff_ms * 2).min(30_000);
                        tokio::select! {
                            _ = tokio::time::sleep(Duration::from_millis(backoff_ms)) => {}
                            _ = d.notify.notified() => {}
                        }
                        paused = true;
                        break;
                    }
                }
            }
            if writer.flush().await.is_err() {
                *d.error.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some("Failed to flush file to disk.".into());
                set_status(&d, &app, "error");
                return;
            }
            drop(writer);

            if d.cancel.load(Ordering::Relaxed) {
                break 'parts;
            }
            if paused {
                range_start = tokio::fs::metadata(&tmp)
                    .await
                    .map(|m| m.len())
                    .unwrap_or(range_start);
                continue;
            }

            if tokio::fs::rename(&tmp, &dest).await.is_err() {
                *d.error.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some("Failed to finalize file.".into());
                set_status(&d, &app, "error");
                return;
            }
            continue 'parts;
        }
    }

    if d.cancel.load(Ordering::Relaxed) {
        for part in &d.parts {
            if let Ok(part_file) = safe_gguf_part_filename(part) {
                let _ = tokio::fs::remove_file(dir.join(format!("{part_file}.part"))).await;
            }
        }
        set_status(&d, &app, "cancelled");
        return;
    }

    emit(&app, &d);
    set_status(&d, &app, "done");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_hf_model_id_and_gguf_filenames() {
        assert!(validate_hf_model_id("bartowski/Qwen2.5-7B-Instruct-GGUF").is_ok());
        assert!(validate_hf_model_id("../../etc/passwd").is_err());
        assert!(validate_hf_model_id("onlyone").is_err());

        assert_eq!(
            safe_gguf_part_filename("sub/model-Q4_K_M.gguf").unwrap(),
            "model-Q4_K_M.gguf"
        );
        assert!(safe_gguf_part_filename(r"..\..\evil.exe").is_err());
        assert!(safe_gguf_part_filename("not_a_gguf.bin").is_err());
    }
}
