

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};
use tokio::sync::Mutex;

const GEMINI_NATIVE_API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";
const MODELS_CACHE_TTL_SECS: u64 = 1800;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeminiAuthStatus {
    pub connected: bool,
    pub key_hint: Option<String>,
}

fn default_gemini_modalities() -> Vec<String> {
    vec![
        "text".to_string(),
        "image".to_string(),
        "audio".to_string(),
        "video".to_string(),
        "file".to_string(),
    ]
}

pub fn gemini_modalities_for_id(id: &str) -> Vec<String> {
    let low = id.to_ascii_lowercase();
    if low.contains("gemma-3n") {
        vec!["text".to_string(), "image".to_string(), "audio".to_string()]
    } else if low.contains("gemma-4") || low.contains("gemma-3") {
        vec!["text".to_string(), "image".to_string()]
    } else if low.contains("gemma") {
        vec!["text".to_string()]
    } else {
        default_gemini_modalities()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeminiModel {
    pub id: String,
    pub author: String,
    pub display_name: String,
    pub description: String,
    pub context_length: u64,
    pub context_label: String,
    pub max_completion_tokens: Option<u64>,
    pub supports_thinking: bool,
    #[serde(default = "crate::harness::gguf_meta::ThinkingCapability::none")]
    pub thinking_capability: crate::harness::gguf_meta::ThinkingCapability,
    pub supports_tools: bool,
    #[serde(default = "default_gemini_modalities")]
    pub input_modalities: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CachedModelsFile {
    fetched_at: u64,
    models: Vec<GeminiModel>,
}

#[derive(Debug, Deserialize)]
struct NativeModelsResponse {
    #[serde(default)]
    models: Vec<NativeRawModel>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeRawModel {
    name: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    input_token_limit: Option<u64>,
    #[serde(default)]
    output_token_limit: Option<u64>,
    #[serde(default)]
    supported_generation_methods: Vec<String>,
}

pub struct GeminiState {
    cached_models: Mutex<Option<(u64, Vec<GeminiModel>)>>,
}

impl Default for GeminiState {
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
    Ok(dir.join("gemini.key"))
}

fn cache_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?
        .join("cache");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create cache dir: {e}"))?;
    Ok(dir.join("gemini_models.json"))
}

pub fn gemini_load_key_sync(app: &AppHandle) -> Option<String> {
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
        return "AIza••••".to_string();
    }
    let head: String = chars.iter().take(7).collect();
    let tail: String = chars.iter().rev().take(4).collect::<String>().chars().rev().collect();
    format!("{head}••••{tail}")
}

fn format_context(ctx: u64) -> String {
    if ctx == 0 {
        "—".to_string()
    } else if ctx >= 1_000_000 {
        let m = ctx as f64 / 1_000_000.0;
        if (m - m.round()).abs() < 0.05 {
            format!("{}M", m.round() as u64)
        } else {
            format!("{m:.1}M")
        }
    } else if ctx >= 1000 {
        format!("{}K", ctx / 1000)
    } else {
        ctx.to_string()
    }
}

fn is_text_chat_model(raw: &NativeRawModel) -> bool {
    if !raw
        .supported_generation_methods
        .iter()
        .any(|m| m == "generateContent")
    {
        return false;
    }

    let id = raw
        .name
        .strip_prefix("models/")
        .unwrap_or(&raw.name)
        .to_lowercase();
    let display = raw
        .display_name
        .as_deref()
        .unwrap_or("")
        .to_lowercase();

    let blocked = [
        "tts",
        "image",
        "nano-banana",
        "imagen",
        "lyria",
        "veo",
        "genie",
        "live",
        "native-audio",
        "transcribe",
        "audio",
        "dialog",
        "embedding",
        "aqa",
        "bison",
        "gecko",
        "robotics",
        "computer-use",
        "deep-research",
        "decision",
        "antigravity",
        "omni",
    ];

    !blocked
        .iter()
        .any(|b| id.contains(b) || display.contains(b))
}

fn normalize_model(raw: NativeRawModel) -> GeminiModel {
    let id = raw
        .name
        .strip_prefix("models/")
        .unwrap_or(&raw.name)
        .to_string();
    let display_name = raw
        .display_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| id.clone());
    let context_length = raw.input_token_limit.unwrap_or(32768);
    let catalog = crate::harness::capabilities::load_models_dev_from_disk_sync();
    let thinking_capability =
        crate::harness::capabilities::resolve_gemini_capability(&id, catalog.as_ref());
    let supports_thinking =
        thinking_capability.kind != crate::harness::gguf_meta::ThinkingKind::None;

    let input_modalities = gemini_modalities_for_id(&id);

    GeminiModel {
        id,
        author: "Google".to_string(),
        display_name,
        description: raw.description.unwrap_or_default().trim().to_string(),
        context_length,
        context_label: format_context(context_length),
        max_completion_tokens: raw.output_token_limit,
        supports_thinking,
        thinking_capability,
        supports_tools: true,
        input_modalities,
    }
}

fn model_priority_key(m: &GeminiModel) -> (u8, u8, String) {
    let id = m.id.to_lowercase();

    let version_tier: u8 = if id.starts_with("gemini-4") {
        100
    } else if id.starts_with("gemini-3.8") {
        95
    } else if id.starts_with("gemini-3.6") {
        92
    } else if id.starts_with("gemini-3.5") {
        90
    } else if id.starts_with("gemini-3.1") {
        87
    } else if id.starts_with("gemini-3") {
        85
    } else if id.starts_with("gemini-2.5") {
        80
    } else if id.starts_with("gemini-2.0") {
        70
    } else if id.starts_with("gemma-4") {
        65
    } else if id.starts_with("gemini-flash-latest") || id.starts_with("gemini-pro-latest") {
        60
    } else if id.starts_with("gemini-") {
        50
    } else if id.starts_with("gemma-") {
        40
    } else {
        10
    };


    let is_snapshot = id.contains("-00") || id.contains("-202") || id.contains("-exp");
    let alias_rank: u8 = if is_snapshot { 1 } else { 0 };

    (255 - version_tier, alias_rank, m.display_name.to_lowercase())
}

async fn fetch_models_from_api(http: &reqwest::Client, api_key: &str) -> Result<Vec<GeminiModel>, String> {
    let resp = http
        .get(format!("{GEMINI_NATIVE_API_BASE}/models?pageSize=1000"))
        .header("x-goog-api-key", api_key)
        .send()
        .await
        .map_err(|e| format!("Gemini request failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        if status == 400 || status == 401 || status == 403 {
            return Err("Invalid or unauthorized Google AI Studio API key.".to_string());
        }
        return Err(format!("Gemini API error ({status}): {body}"));
    }

    let parsed: NativeModelsResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Gemini models: {e}"))?;

    let mut models: Vec<GeminiModel> = parsed
        .models
        .into_iter()
        .filter(is_text_chat_model)
        .map(normalize_model)
        .collect();

    models.sort_by_key(model_priority_key);
    Ok(models)
}

#[tauri::command]
pub async fn gemini_get_auth_status(app: AppHandle) -> Result<GeminiAuthStatus, String> {
    match gemini_load_key_sync(&app) {
        Some(key) => Ok(GeminiAuthStatus {
            connected: true,
            key_hint: Some(mask_key(&key)),
        }),
        None => Ok(GeminiAuthStatus {
            connected: false,
            key_hint: None,
        }),
    }
}

#[tauri::command]
pub async fn gemini_connect_with_api_key(
    app: AppHandle,
    state: State<'_, GeminiState>,
    api_key: String,
) -> Result<GeminiAuthStatus, String> {
    let trimmed = api_key.trim().to_string();
    if trimmed.is_empty() {
        return Err("API key cannot be empty".to_string());
    }
    if !trimmed.starts_with("AQ.") && !trimmed.starts_with("AIza") {
        return Err("Google AI Studio API key must start with 'AQ.' or 'AIza'".to_string());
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

    Ok(GeminiAuthStatus {
        connected: true,
        key_hint: Some(mask_key(&trimmed)),
    })
}

#[tauri::command]
pub async fn gemini_disconnect(
    app: AppHandle,
    state: State<'_, GeminiState>,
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
pub async fn gemini_list_models(
    app: AppHandle,
    state: State<'_, GeminiState>,
    force_refresh: Option<bool>,
) -> Result<Vec<GeminiModel>, String> {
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

    let api_key = gemini_load_key_sync(&app)
        .ok_or_else(|| "Google AI Studio API key is not configured".to_string())?;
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
