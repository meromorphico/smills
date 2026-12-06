

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};
use tokio::sync::Mutex;

const GROQ_API_BASE: &str = "https://api.groq.com/openai/v1";
const MODELS_CACHE_TTL_SECS: u64 = 1800;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroqAuthStatus {
    pub connected: bool,
    pub key_hint: Option<String>,
}

fn default_groq_modalities() -> Vec<String> {
    vec!["text".to_string()]
}

pub fn groq_modalities_for_id(id: &str) -> Vec<String> {
    let low = id.to_ascii_lowercase();
    if low.contains("qwen3.8-27b")
        || low.contains("muse-spark-open")
        || low.contains("llama-4")
        || low.contains("vision")
    {
        vec!["text".to_string(), "image".to_string()]
    } else {
        vec!["text".to_string()]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroqModel {
    pub id: String,
    pub author: String,
    pub display_name: String,
    pub context_length: u64,
    pub context_label: String,
    pub max_completion_tokens: Option<u64>,
    pub supports_thinking: bool,
    #[serde(default = "crate::harness::gguf_meta::ThinkingCapability::none")]
    pub thinking_capability: crate::harness::gguf_meta::ThinkingCapability,
    pub supports_tools: bool,
    #[serde(default = "default_groq_modalities")]
    pub input_modalities: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CachedModelsFile {
    fetched_at: u64,
    models: Vec<GroqModel>,
}

#[derive(Debug, Deserialize)]
struct GroqModelsResponse {
    data: Vec<GroqRawModel>,
}

#[derive(Debug, Deserialize)]
struct GroqRawModel {
    id: String,
    owned_by: Option<String>,
    active: Option<bool>,
    context_window: Option<u64>,
    max_completion_tokens: Option<u64>,
}

pub struct GroqState {
    cached_models: Mutex<Option<(u64, Vec<GroqModel>)>>,
}

impl Default for GroqState {
    fn default() -> Self {
        Self {
            cached_models: Mutex::new(None),
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn key_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?
        .join("secrets");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create secrets dir: {e}"))?;
    Ok(dir.join("groq.key"))
}

fn cache_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?
        .join("cache");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create cache dir: {e}"))?;
    Ok(dir.join("groq_models.json"))
}

pub fn groq_load_key_sync(app: &AppHandle) -> Option<String> {
    let path = key_path(app).ok()?;
    crate::secrets::read_secret_file(&path).ok().flatten()
}

fn save_key_sync(app: &AppHandle, key: &str) -> Result<(), String> {
    let path = key_path(app)?;
    crate::secrets::write_secret_file(&path, key)
}

fn mask_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 10 {
        return "gsk_••••".to_string();
    }
    let head: String = chars.iter().take(7).collect();
    let tail: String = chars.iter().rev().take(4).collect::<String>().chars().rev().collect();
    format!("{head}••••{tail}")
}

fn format_context(ctx: u64) -> String {
    if ctx >= 1_000_000 {
        format!("{}M", ctx / 1_000_000)
    } else if ctx >= 1000 {
        format!("{}K", ctx / 1000)
    } else {
        ctx.to_string()
    }
}

fn is_chat_model(raw: &GroqRawModel) -> bool {
    if raw.active == Some(false) {
        return false;
    }
    let id = raw.id.to_lowercase();
    let blocked = [
        "whisper",
        "tts",
        "playai",
        "orpheus",
        "guard",
        "safeguard",
        "prompt-guard",
    ];
    !blocked.iter().any(|b| id.contains(b))
}

fn normalize_model(raw: GroqRawModel) -> GroqModel {
    let display_name = raw
        .id
        .rsplit('/')
        .next()
        .unwrap_or(&raw.id)
        .to_string();
    let author = raw
        .owned_by
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Groq".to_string());
    let context_length = raw.context_window.unwrap_or(8192);
    let catalog = crate::harness::capabilities::load_models_dev_from_disk_sync();
    let thinking_capability =
        crate::harness::capabilities::resolve_groq_capability(&raw.id, catalog.as_ref());
    let supports_thinking =
        thinking_capability.kind != crate::harness::gguf_meta::ThinkingKind::None;

    let input_modalities = groq_modalities_for_id(&raw.id);

    GroqModel {
        id: raw.id,
        author,
        display_name,
        context_length,
        context_label: format_context(context_length),
        max_completion_tokens: raw.max_completion_tokens,
        supports_thinking,
        thinking_capability,
        supports_tools: true,
        input_modalities,
    }
}

async fn fetch_models_from_api(http: &reqwest::Client, api_key: &str) -> Result<Vec<GroqModel>, String> {
    let resp = http
        .get(format!("{GROQ_API_BASE}/models"))
        .bearer_auth(api_key)
        .send()
        .await
        .map_err(|e| format!("Groq request failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Groq API error ({status}): {body}"));
    }

    let parsed: GroqModelsResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Groq models: {e}"))?;

    let mut models: Vec<GroqModel> = parsed
        .data
        .into_iter()
        .filter(is_chat_model)
        .map(normalize_model)
        .collect();

    models.sort_by(|a, b| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()));
    Ok(models)
}

#[tauri::command]
pub async fn groq_get_auth_status(app: AppHandle) -> Result<GroqAuthStatus, String> {
    match groq_load_key_sync(&app) {
        Some(key) => Ok(GroqAuthStatus {
            connected: true,
            key_hint: Some(mask_key(&key)),
        }),
        None => Ok(GroqAuthStatus {
            connected: false,
            key_hint: None,
        }),
    }
}

#[tauri::command]
pub async fn groq_connect_with_api_key(
    app: AppHandle,
    state: State<'_, GroqState>,
    api_key: String,
) -> Result<GroqAuthStatus, String> {
    let trimmed = api_key.trim().to_string();
    if trimmed.is_empty() {
        return Err("API key cannot be empty".to_string());
    }
    if !trimmed.starts_with("gsk_") {
        return Err("Groq API key must start with 'gsk_'".to_string());
    }


    let http = crate::http_pool::rest_client();
    let models = fetch_models_from_api(http, &trimmed).await?;
    save_key_sync(&app, &trimmed)?;

    let ts = now_secs();
    *state.cached_models.lock().await = Some((ts, models.clone()));
    if let Ok(path) = cache_path(&app) {
        let payload = CachedModelsFile { fetched_at: ts, models };
        if let Ok(json) = serde_json::to_string(&payload) {
            let _ = tokio::fs::write(path, json).await;
        }
    }

    Ok(GroqAuthStatus {
        connected: true,
        key_hint: Some(mask_key(&trimmed)),
    })
}

#[tauri::command]
pub async fn groq_disconnect(
    app: AppHandle,
    state: State<'_, GroqState>,
) -> Result<(), String> {
    if let Ok(path) = key_path(&app) {
        let _ = tokio::fs::remove_file(path).await;
    }
    if let Ok(path) = cache_path(&app) {
        let _ = tokio::fs::remove_file(path).await;
    }
    *state.cached_models.lock().await = None;
    Ok(())
}

#[tauri::command]
pub async fn groq_list_models(
    app: AppHandle,
    state: State<'_, GroqState>,
    force_refresh: Option<bool>,
) -> Result<Vec<GroqModel>, String> {
    let force = force_refresh.unwrap_or(false);
    let now = now_secs();

    if !force {
        if let Some((ts, models)) = state.cached_models.lock().await.as_ref() {
            if now.saturating_sub(*ts) < MODELS_CACHE_TTL_SECS {
                return Ok(models.clone());
            }
        }
        if let Ok(path) = cache_path(&app) {
            if let Ok(raw) = tokio::fs::read_to_string(path).await {
                if let Ok(cached) = serde_json::from_str::<CachedModelsFile>(&raw) {
                    if now.saturating_sub(cached.fetched_at) < MODELS_CACHE_TTL_SECS {
                        *state.cached_models.lock().await =
                            Some((cached.fetched_at, cached.models.clone()));
                        return Ok(cached.models);
                    }
                }
            }
        }
    }

    let api_key = groq_load_key_sync(&app)
        .ok_or_else(|| "Groq API key is not configured".to_string())?;
    let http = crate::http_pool::rest_client();
    let models = fetch_models_from_api(http, &api_key).await?;

    *state.cached_models.lock().await = Some((now, models.clone()));
    if let Ok(path) = cache_path(&app) {
        let payload = CachedModelsFile {
            fetched_at: now,
            models: models.clone(),
        };
        if let Ok(json) = serde_json::to_string(&payload) {
            let _ = tokio::fs::write(path, json).await;
        }
    }

    Ok(models)
}
