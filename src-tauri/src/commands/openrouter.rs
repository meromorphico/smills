use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{ipc::Channel, AppHandle, Manager, Runtime, Window};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{watch, Mutex, RwLock};

const OPENROUTER_API_BASE: &str = "https://openrouter.ai/api/v1";
const OPENROUTER_AUTH_URL: &str = "https://openrouter.ai/auth";
const APP_TITLE: &str = "Smills";
const MODELS_CACHE_TTL_SECS: u64 = 1800;


#[derive(Clone)]
pub struct OpenRouterState {
    pub cached_models: Arc<RwLock<Option<CachedCatalog>>>,
    pub oauth_cancel: Arc<Mutex<Option<watch::Sender<bool>>>>,
    pub active_streams: Arc<Mutex<std::collections::HashMap<String, watch::Sender<bool>>>>,
}

impl Default for OpenRouterState {
    fn default() -> Self {
        Self {
            cached_models: Arc::new(RwLock::new(None)),
            oauth_cancel: Arc::new(Mutex::new(None)),
            active_streams: Arc::new(Mutex::new(std::collections::HashMap::new())),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedCatalog {
    pub fetched_at_unix: u64,
    pub models: Vec<OpenRouterModel>,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn secrets_path<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?
        .join("secrets");
    Ok(dir.join("openrouter.key"))
}

fn cache_path<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?
        .join("cache");
    Ok(dir.join("openrouter_models.json"))
}

async fn save_api_key<R: Runtime>(app: &AppHandle<R>, key: &str) -> Result<(), String> {
    let path = secrets_path(app)?;
    crate::secrets::write_secret_file(&path, key)
}

pub fn load_api_key_sync<R: Runtime>(app: &AppHandle<R>) -> Result<Option<String>, String> {
    let path = secrets_path(app)?;
    crate::secrets::read_secret_file(&path)
}

pub async fn load_api_key<R: Runtime>(app: &AppHandle<R>) -> Result<Option<String>, String> {
    let path = secrets_path(app)?;
    tokio::task::spawn_blocking(move || crate::secrets::read_secret_file(&path))
        .await
        .map_err(|e| format!("Failed to read API key: {e}"))?
}

async fn delete_api_key<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let path = secrets_path(app)?;
    match tokio::fs::remove_file(&path).await {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Failed to remove API key: {e}")),
    }
}

fn mask_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 14 {
        return "••••••••".to_string();
    }
    let prefix: String = chars.iter().take(9).collect();
    let suffix: String = chars.iter().skip(chars.len() - 5).collect();
    format!("{prefix}••••••{suffix}")
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreeDailyQuota {
    pub used: u64,
    pub limit: u64,
    pub remaining: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenRouterKeyInfo {
    pub label: Option<String>,
    pub limit: Option<f64>,
    pub limit_remaining: Option<f64>,
    pub is_free_tier: Option<bool>,
    pub usage: Option<f64>,
    pub usage_daily: Option<f64>,
    pub free_model_daily_requests: Option<FreeDailyQuota>,
}

#[derive(Debug, Deserialize)]
struct KeyApiWrapper {
    data: OpenRouterKeyInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenRouterAuthStatus {
    pub connected: bool,
    pub key_hint: Option<String>,
    pub key_info: Option<OpenRouterKeyInfo>,
}

async fn verify_key_with_api(http: &Client, api_key: &str) -> Result<OpenRouterKeyInfo, String> {
    let res = http
        .get(format!("{OPENROUTER_API_BASE}/key"))
        .bearer_auth(api_key.trim())
        .send()
        .await
        .map_err(|e| format!("Network error verifying OpenRouter key: {e}"))?;

    if !res.status().is_success() {
        let status = res.status().as_u16();
        let body = res.text().await.unwrap_or_default();
        if status == 401 || status == 403 {
            return Err("Invalid or revoked OpenRouter API key.".to_string());
        }
        return Err(format!("OpenRouter key check failed ({status}): {body}"));
    }

    let parsed: KeyApiWrapper = res
        .json()
        .await
        .map_err(|e| format!("Failed to parse OpenRouter key response: {e}"))?;
    Ok(parsed.data)
}

#[tauri::command]
pub async fn openrouter_get_auth_status<R: Runtime>(
    app: AppHandle<R>,
) -> Result<OpenRouterAuthStatus, String> {
    let Some(key) = load_api_key(&app).await? else {
        return Ok(OpenRouterAuthStatus {
            connected: false,
            key_hint: None,
            key_info: None,
        });
    };

    Ok(OpenRouterAuthStatus {
        connected: true,
        key_hint: Some(mask_key(&key)),
        key_info: None,
    })
}

#[tauri::command]
pub async fn openrouter_connect_with_api_key<R: Runtime>(
    app: AppHandle<R>,
    _state: tauri::State<'_, OpenRouterState>,
    api_key: String,
) -> Result<OpenRouterAuthStatus, String> {
    let trimmed = api_key.trim().to_string();
    if trimmed.is_empty() {
        return Err("Please enter your OpenRouter API key.".to_string());
    }
    if !trimmed.starts_with("sk-or-") {
        return Err("Key should start with \"sk-or-\" (e.g. sk-or-v1-...).".to_string());
    }

    let info = verify_key_with_api(crate::http_pool::rest_client(), &trimmed).await?;
    save_api_key(&app, &trimmed).await?;

    Ok(OpenRouterAuthStatus {
        connected: true,
        key_hint: Some(mask_key(&trimmed)),
        key_info: Some(info),
    })
}

#[tauri::command]
pub async fn openrouter_disconnect<R: Runtime>(
    app: AppHandle<R>,
    state: tauri::State<'_, OpenRouterState>,
) -> Result<(), String> {
    delete_api_key(&app).await?;
    let mut cache = state.cached_models.write().await;
    *cache = None;
    Ok(())
}


#[derive(Debug, Serialize)]
struct ExchangeCodeRequest<'a> {
    code: &'a str,
    code_verifier: &'a str,
    code_challenge_method: &'a str,
}

#[derive(Debug, Deserialize)]
struct ExchangeCodeResponse {
    key: String,
    #[allow(dead_code)]
    user_id: Option<String>,
}

fn random_base64url(num_bytes: usize) -> Result<String, String> {
    let buf = crate::secrets::secure_random_bytes(num_bytes)?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

fn s256_challenge(verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let digest = hasher.finalize();
    URL_SAFE_NO_PAD.encode(digest)
}

const CALLBACK_SUCCESS_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Connected to Smills</title>
<style>
  body { margin: 0; background: #000; color: #fff; font-family: -apple-system, BlinkMacSystemFont, "Inter", sans-serif; display: grid; place-items: center; min-height: 100vh; }
  .card { background: #141416; border-radius: 20px; padding: 32px 36px; text-align: center; max-width: 360px; box-shadow: 0 24px 60px rgba(0,0,0,0.6); }
  h1 { margin: 0 0 8px; font-size: 18px; font-weight: 600; }
  p { margin: 0; font-size: 14px; color: #9a9a9a; line-height: 1.5; }
</style>
</head>
<body>
  <div class="card">
    <h1>Connected to Smills</h1>
    <p>OpenRouter authorization succeeded. You can close this tab and return to Smills.</p>
  </div>
</body>
</html>"#;

const CALLBACK_ERROR_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>Authorization Cancelled</title>
<style>
  body { margin: 0; background: #000; color: #fff; font-family: -apple-system, BlinkMacSystemFont, "Inter", sans-serif; display: grid; place-items: center; min-height: 100vh; }
  .card { background: #141416; border-radius: 20px; padding: 32px 36px; text-align: center; max-width: 360px; }
  h1 { margin: 0 0 8px; font-size: 18px; font-weight: 600; }
  p { margin: 0; font-size: 14px; color: #9a9a9a; }
</style>
</head>
<body>
  <div class="card">
    <h1>Authorization not completed</h1>
    <p>You can close this tab and try again in Smills.</p>
  </div>
</body>
</html>"#;

async fn write_http_response(stream: &mut tokio::net::TcpStream, status: &str, content_type: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.flush().await;
}

#[tauri::command]
pub async fn openrouter_cancel_oauth(
    state: tauri::State<'_, OpenRouterState>,
) -> Result<(), String> {
    let mut lock = state.oauth_cancel.lock().await;
    if let Some(tx) = lock.take() {
        let _ = tx.send(true);
    }
    Ok(())
}

#[tauri::command]
pub async fn openrouter_start_oauth_pkce<R: Runtime>(
    app: AppHandle<R>,
    window: Window<R>,
    state: tauri::State<'_, OpenRouterState>,
    on_auth_url: Channel<String>,
) -> Result<OpenRouterAuthStatus, String> {
    {
        let mut lock = state.oauth_cancel.lock().await;
        if let Some(prev) = lock.take() {
            let _ = prev.send(true);
        }
    }

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed to bind local OAuth callback port: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Failed to read bound port: {e}"))?
        .port();

    let code_verifier = random_base64url(32)?;
    let code_challenge = s256_challenge(&code_verifier);
    let expected_state = random_base64url(16)?;
    let callback_url = format!("http://localhost:{port}/callback");

    let mut auth_url = url::Url::parse(OPENROUTER_AUTH_URL).expect("valid auth URL");
    auth_url
        .query_pairs_mut()
        .append_pair("callback_url", &callback_url)
        .append_pair("code_challenge", &code_challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("key_label", APP_TITLE)
        .append_pair("state", &expected_state);

    let (cancel_tx, mut cancel_rx) = watch::channel(false);
    {
        let mut lock = state.oauth_cancel.lock().await;
        *lock = Some(cancel_tx);
    }

    let _ = on_auth_url.send(auth_url.to_string());

    let deadline = tokio::time::sleep(Duration::from_secs(300));
    tokio::pin!(deadline);

    let auth_code: String = loop {
        tokio::select! {
            _ = &mut deadline => {
                let mut lock = state.oauth_cancel.lock().await;
                *lock = None;
                return Err("OpenRouter login timed out after 5 minutes.".to_string());
            }
            _ = cancel_rx.changed() => {
                if *cancel_rx.borrow() {
                    return Err("OpenRouter login cancelled.".to_string());
                }
            }
            accepted = listener.accept() => {
                let (mut socket, _) = accepted.map_err(|e| format!("Callback accept error: {e}"))?;
                let mut buf = [0u8; 4096];
                let n = match socket.read(&mut buf).await {
                    Ok(n) if n > 0 => n,
                    _ => continue,
                };
                let req_str = String::from_utf8_lossy(&buf[..n]);
                let first_line = req_str.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");

                if !target.starts_with("/callback") {
                    write_http_response(&mut socket, "204 No Content", "text/plain", "").await;
                    continue;
                }

                let parsed = match url::Url::parse(&format!("http://localhost{target}")) {
                    Ok(u) => u,
                    Err(_) => {
                        write_http_response(&mut socket, "400 Bad Request", "text/html; charset=utf-8", CALLBACK_ERROR_HTML).await;
                        return Err("Malformed OAuth callback URL.".to_string());
                    }
                };

                let mut code: Option<String> = None;
                let mut ret_state: Option<String> = None;
                let mut err_param: Option<String> = None;

                for (k, v) in parsed.query_pairs() {
                    match k.as_ref() {
                        "code" => code = Some(v.into_owned()),
                        "state" => ret_state = Some(v.into_owned()),
                        "error" => err_param = Some(v.into_owned()),
                        _ => {}
                    }
                }

                if let Some(err) = err_param {
                    write_http_response(&mut socket, "200 OK", "text/html; charset=utf-8", CALLBACK_ERROR_HTML).await;
                    let _ = window.set_focus();
                    return Err(format!("OpenRouter authorization failed: {err}"));
                }

                if ret_state.as_deref() != Some(expected_state.as_str()) {
                    write_http_response(&mut socket, "400 Bad Request", "text/html; charset=utf-8", CALLBACK_ERROR_HTML).await;
                    let _ = window.set_focus();
                    return Err("OAuth state mismatch (CSRF protection triggered).".to_string());
                }

                match code {
                    Some(c) if !c.is_empty() => {
                        write_http_response(&mut socket, "200 OK", "text/html; charset=utf-8", CALLBACK_SUCCESS_HTML).await;
                        break c;
                    }
                    _ => {
                        write_http_response(&mut socket, "400 Bad Request", "text/html; charset=utf-8", CALLBACK_ERROR_HTML).await;
                        let _ = window.set_focus();
                        return Err("OpenRouter did not return an authorization code.".to_string());
                    }
                }
            }
        }
    };

    {
        let mut lock = state.oauth_cancel.lock().await;
        *lock = None;
    }

    let http = crate::http_pool::rest_client();
    let exchange_res = http
        .post(format!("{OPENROUTER_API_BASE}/auth/keys"))
        .json(&ExchangeCodeRequest {
            code: &auth_code,
            code_verifier: &code_verifier,
            code_challenge_method: "S256",
        })
        .send()
        .await
        .map_err(|e| format!("Failed to exchange OAuth code: {e}"))?;

    if !exchange_res.status().is_success() {
        let status = exchange_res.status().as_u16();
        let body = exchange_res.text().await.unwrap_or_default();
        let _ = window.set_focus();
        return Err(format!("OAuth key exchange failed ({status}): {body}"));
    }

    let exchanged: ExchangeCodeResponse = exchange_res
        .json()
        .await
        .map_err(|e| format!("Failed to parse OAuth key response: {e}"))?;

    let info = verify_key_with_api(http, &exchanged.key).await?;
    save_api_key(&app, &exchanged.key).await?;
    let _ = window.set_focus();

    Ok(OpenRouterAuthStatus {
        connected: true,
        key_hint: Some(mask_key(&exchanged.key)),
        key_info: Some(info),
    })
}


#[derive(Debug, Deserialize)]
struct RawModelsResponse {
    data: Vec<RawModel>,
    #[serde(default)]
    links: Option<RawLinks>,
}

#[derive(Debug, Deserialize)]
struct RawLinks {
    next: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawModel {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    context_length: Option<u64>,
    #[serde(default)]
    pricing: Option<RawPricing>,
    #[serde(default)]
    architecture: Option<RawArchitecture>,
    #[serde(default)]
    supported_parameters: Option<Vec<String>>,
    #[serde(default)]
    reasoning: Option<RawReasoningInfo>,
    #[serde(default)]
    top_provider: Option<RawTopProvider>,
}

#[derive(Debug, Deserialize)]
struct RawPricing {
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    completion: Option<String>,
    #[serde(default)]
    request: Option<String>,
    #[serde(default)]
    image: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawArchitecture {
    #[serde(default)]
    modality: Option<String>,
    #[serde(default)]
    input_modalities: Option<Vec<String>>,
    #[serde(default)]
    output_modalities: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct RawReasoningInfo {
    #[serde(default)]
    mandatory: Option<bool>,
    #[serde(default)]
    default_enabled: Option<bool>,
    #[serde(default)]
    default_effort: Option<String>,
    #[serde(default)]
    supported_efforts: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct RawTopProvider {
    #[serde(default)]
    context_length: Option<u64>,
    #[serde(default)]
    max_completion_tokens: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenRouterModel {
    pub id: String,
    pub author: String,
    pub display_name: String,
    pub description: String,
    pub context_length: u64,
    pub context_label: String,
    pub is_free: bool,
    pub prompt_price_per_m: f64,
    pub completion_price_per_m: f64,
    pub pricing_label: String,
    pub supports_thinking: bool,
    pub reasoning_mandatory: bool,
    pub reasoning_default_enabled: bool,
    pub reasoning_efforts: Vec<String>,
    #[serde(default = "crate::harness::gguf_meta::ThinkingCapability::none")]
    pub thinking_capability: crate::harness::gguf_meta::ThinkingCapability,
    pub supports_tools: bool,
    pub input_modalities: Vec<String>,
    pub output_modalities: Vec<String>,
    pub max_completion_tokens: Option<u64>,
    #[serde(default)]
    pub supported_parameters: Option<Vec<String>>,
}

fn parse_price(s: Option<&str>) -> f64 {
    s.and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(0.0)
}

fn format_price_usd(per_m: f64) -> String {
    if per_m == 0.0 {
        "$0".to_string()
    } else if per_m < 0.01 {
        format!("${per_m:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    } else if per_m < 1.0 {
        format!("${per_m:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    } else {
        format!("${per_m:.2}")
    }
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
    } else if ctx >= 1_000 {
        format!("{}K", ctx / 1_000)
    } else {
        ctx.to_string()
    }
}

fn clean_display_name(raw_name: &str, id: &str) -> String {
    let base = if raw_name.trim().is_empty() {
        id.split('/').nth(1).unwrap_or(id)
    } else {
        raw_name.trim()
    };

    let without_prefix = if let Some((left, right)) = base.split_once(": ") {
        if !left.is_empty() && left.len() <= 32 && !right.is_empty() {
            right.trim()
        } else {
            base
        }
    } else {
        base
    };

    let stripped = without_prefix
        .strip_suffix("(free)")
        .or_else(|| without_prefix.strip_suffix("(Free)"))
        .or_else(|| without_prefix.strip_suffix(":free"))
        .unwrap_or(without_prefix)
        .trim();

    stripped.to_string()
}

fn normalize_model(raw: RawModel) -> OpenRouterModel {
    let author = raw
        .id
        .split('/')
        .next()
        .unwrap_or("unknown")
        .to_lowercase();

    let prompt_tok = parse_price(raw.pricing.as_ref().and_then(|p| p.prompt.as_deref()));
    let completion_tok = parse_price(raw.pricing.as_ref().and_then(|p| p.completion.as_deref()));
    let req_fee = parse_price(raw.pricing.as_ref().and_then(|p| p.request.as_deref()));
    let img_fee = parse_price(raw.pricing.as_ref().and_then(|p| p.image.as_deref()));

    let is_free = (prompt_tok == 0.0 && completion_tok == 0.0 && req_fee == 0.0 && img_fee == 0.0)
        || (raw.id.ends_with(":free") && prompt_tok == 0.0 && completion_tok == 0.0);

    let prompt_per_m = prompt_tok * 1_000_000.0;
    let completion_per_m = completion_tok * 1_000_000.0;

    let pricing_label = if is_free {
        "FREE".to_string()
    } else {
        format!(
            "{} / {} per 1M",
            format_price_usd(prompt_per_m),
            format_price_usd(completion_per_m)
        )
    };

    let ctx = raw
        .context_length
        .or_else(|| raw.top_provider.as_ref().and_then(|t| t.context_length))
        .unwrap_or(0);

    let params = raw.supported_parameters.unwrap_or_default();
    let supports_tools = params.iter().any(|p| p == "tools");
    let supports_thinking = raw.reasoning.is_some()
        || params
            .iter()
            .any(|p| p == "reasoning" || p == "include_reasoning");

    let has_reasoning_obj = raw.reasoning.is_some();
    let (reasoning_mandatory, reasoning_default_enabled, reasoning_default_effort, reasoning_efforts) =
        match raw.reasoning {
            Some(r) => (
                r.mandatory.unwrap_or(false),
                r.default_enabled.unwrap_or(false),
                r.default_effort,
                r.supported_efforts.unwrap_or_default(),
            ),
            None => (false, false, None, Vec::new()),
        };

    let thinking_capability = crate::harness::capabilities::build_openrouter_capability(
        &params,
        if has_reasoning_obj { Some(reasoning_mandatory) } else { None },
        if has_reasoning_obj { Some(reasoning_default_enabled) } else { None },
        reasoning_default_effort.as_deref(),
        if has_reasoning_obj { Some(&reasoning_efforts) } else { None },
        has_reasoning_obj,
    );

    let arch = raw.architecture.unwrap_or(RawArchitecture {
        modality: None,
        input_modalities: None,
        output_modalities: None,
    });

    let input_modalities = arch.input_modalities.unwrap_or_else(|| {
        arch.modality
            .as_deref()
            .and_then(|m| m.split("->").next())
            .map(|left| left.split('+').map(|s| s.trim().to_string()).collect())
            .unwrap_or_else(|| vec!["text".to_string()])
    });

    let output_modalities = arch
        .output_modalities
        .unwrap_or_else(|| vec!["text".to_string()]);

    let display_name = clean_display_name(&raw.name, &raw.id);

    OpenRouterModel {
        id: raw.id,
        author,
        display_name,
        description: raw.description.unwrap_or_default().trim().to_string(),
        context_length: ctx,
        context_label: format_context(ctx),
        is_free,
        prompt_price_per_m: prompt_per_m,
        completion_price_per_m: completion_per_m,
        pricing_label,
        supports_thinking: supports_thinking
            || thinking_capability.kind != crate::harness::gguf_meta::ThinkingKind::None,
        reasoning_mandatory,
        reasoning_default_enabled,
        reasoning_efforts,
        thinking_capability,
        supports_tools,
        input_modalities,
        output_modalities,
        max_completion_tokens: raw.top_provider.and_then(|t| t.max_completion_tokens),
        supported_parameters: if params.is_empty() { None } else { Some(params) },
    }
}

pub fn lookup_cached_openrouter_capability<R: Runtime>(
    app: &AppHandle<R>,
    state: &OpenRouterState,
    model_id: &str,
) -> Option<crate::harness::gguf_meta::ThinkingCapability> {
    use crate::harness::gguf_meta::ThinkingKind;
    let norm = model_id.trim().to_ascii_lowercase();
    let find_in = |models: &[OpenRouterModel]| -> Option<crate::harness::gguf_meta::ThinkingCapability> {
        let m = models.iter().find(|m| m.id.eq_ignore_ascii_case(&norm))?;
        if m.thinking_capability.kind != ThinkingKind::None {
            return Some(m.thinking_capability.clone());
        }
        if m.supports_thinking {
            let mut params = Vec::new();
            params.push("reasoning".to_string());
            let has_obj = m.reasoning_mandatory || m.reasoning_default_enabled || !m.reasoning_efforts.is_empty();
            return Some(crate::harness::capabilities::build_openrouter_capability(
                &params,
                if has_obj { Some(m.reasoning_mandatory) } else { None },
                if has_obj { Some(m.reasoning_default_enabled) } else { None },
                None,
                if has_obj { Some(&m.reasoning_efforts) } else { None },
                has_obj,
            ));
        }
        None
    };

    if let Ok(guard) = state.cached_models.try_read() {
        if let Some(ref cat) = *guard {
            if let Some(cap) = find_in(&cat.models) {
                return Some(cap);
            }
        }
    }
    if let Ok(path) = cache_path(app) {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(cat) = serde_json::from_str::<CachedCatalog>(&raw) {
                if let Some(cap) = find_in(&cat.models) {
                    return Some(cap);
                }
            }
        }
    }
    None
}

pub fn lookup_cached_openrouter_modalities<R: Runtime>(
    app: &AppHandle<R>,
    state: &OpenRouterState,
    model_id: &str,
) -> Option<Vec<String>> {
    let norm = model_id.trim().to_ascii_lowercase();
    let find_in = |models: &[OpenRouterModel]| -> Option<Vec<String>> {
        let m = models.iter().find(|m| m.id.eq_ignore_ascii_case(&norm))?;
        if m.input_modalities.is_empty() {
            None
        } else {
            Some(m.input_modalities.clone())
        }
    };

    if let Ok(guard) = state.cached_models.try_read() {
        if let Some(ref cat) = *guard {
            if let Some(mods) = find_in(&cat.models) {
                return Some(mods);
            }
        }
    }
    if let Ok(path) = cache_path(app) {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(cat) = serde_json::from_str::<CachedCatalog>(&raw) {
                if let Some(mods) = find_in(&cat.models) {
                    return Some(mods);
                }
            }
        }
    }
    None
}

#[tauri::command]
pub async fn openrouter_list_models<R: Runtime>(
    app: AppHandle<R>,
    state: tauri::State<'_, OpenRouterState>,
    force_refresh: Option<bool>,
) -> Result<Vec<OpenRouterModel>, String> {
    let force = force_refresh.unwrap_or(false);
    let now = now_unix();

    if !force {
        if let Some(cached) = state.cached_models.read().await.as_ref() {
            if now.saturating_sub(cached.fetched_at_unix) < MODELS_CACHE_TTL_SECS {
                return Ok(cached.models.clone());
            }
        }
        if let Ok(path) = cache_path(&app) {
            if let Ok(raw_json) = tokio::fs::read_to_string(&path).await {
                if let Ok(disk_cache) = serde_json::from_str::<CachedCatalog>(&raw_json) {
                    if now.saturating_sub(disk_cache.fetched_at_unix) < MODELS_CACHE_TTL_SECS {
                        let models = disk_cache.models.clone();
                        *state.cached_models.write().await = Some(disk_cache);
                        return Ok(models);
                    }
                }
            }
        }
    }

    let api_key = load_api_key(&app).await?;
    let mut all_models = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut next_url = Some(format!("{OPENROUTER_API_BASE}/models?output_modalities=text"));
    let mut page_guard = 0usize;

    while let Some(url) = next_url.take() {
        page_guard += 1;
        if page_guard > 12 {
            break;
        }

        let mut req = crate::http_pool::rest_client().get(&url);
        if let Some(ref key) = api_key {
            req = req.bearer_auth(key);
        }

        let res = req
            .send()
            .await
            .map_err(|e| format!("Failed to fetch OpenRouter models: {e}"))?;

        if !res.status().is_success() {
            let status = res.status().as_u16();
            let body = res.text().await.unwrap_or_default();
            return Err(format!("OpenRouter models API error ({status}): {body}"));
        }

        let page: RawModelsResponse = res
            .json()
            .await
            .map_err(|e| format!("Failed to decode OpenRouter models JSON: {e}"))?;

        for m in page.data {
            if seen_ids.insert(m.id.clone()) {
                let normalized = normalize_model(m);
                if normalized.output_modalities.iter().any(|o| o == "text") {
                    all_models.push(normalized);
                }
            }
        }

        if let Some(next_rel) = page.links.and_then(|l| l.next) {
            let candidate = if next_rel.starts_with("http") {
                next_rel
            } else {
                format!("https://openrouter.ai{next_rel}")
            };
            if let Ok(parsed) = url::Url::parse(&candidate) {
                if parsed.scheme() == "https" && parsed.host_str() == Some("openrouter.ai") {
                    next_url = Some(candidate);
                }
            }
        }
    }

    let catalog = CachedCatalog {
        fetched_at_unix: now,
        models: all_models.clone(),
    };

    if let Ok(path) = cache_path(&app) {
        if let Some(parent) = path.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }
        if let Ok(serialized) = serde_json::to_string(&catalog) {
            let _ = tokio::fs::write(&path, serialized).await;
        }
    }

    *state.cached_models.write().await = Some(catalog);
    Ok(all_models)
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessagePayload {
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_details: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReasoningConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OpenRouterChatRequest {
    pub stream_id: String,
    pub model: String,
    pub messages: Vec<ChatMessagePayload>,
    #[serde(default)]
    pub tools: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    pub tool_choice: Option<serde_json::Value>,
    #[serde(default)]
    pub temperature: Option<f64>,
    #[serde(default)]
    pub max_tokens: Option<u64>,
    #[serde(default)]
    pub reasoning: Option<ReasoningConfig>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OpenRouterStreamEvent {
    FirstToken {
        ttft_ms: u64,
    },
    TextDelta {
        text: String,
    },
    ReasoningDelta {
        text: String,
    },
    ReasoningDetail {
        detail: serde_json::Value,
    },
    ToolCallDelta {
        index: usize,
        id: Option<String>,
        name: Option<String>,
        arguments_delta: Option<String>,
    },
    Done {
        ttft_ms: Option<u64>,
        generation_ms: Option<u64>,
        total_ms: u64,
        prompt_tokens: Option<u64>,
        completion_tokens: Option<u64>,
        reasoning_tokens: Option<u64>,
        total_tokens: Option<u64>,
        tokens_per_sec: Option<f64>,
        cost_usd: Option<f64>,
        finish_reason: Option<String>,
        reasoning_details: Vec<serde_json::Value>,
    },
    Error {
        code: Option<i64>,
        message: String,
        limit_source: Option<String>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReasoningTextSource {
    Undecided,
    Plain,
    Details,
}


fn merge_reasoning_detail(acc: &mut Vec<serde_json::Value>, item: serde_json::Value) {
    let idx = item.get("index").and_then(|v| v.as_u64()).map(|v| v as usize);
    let item_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");

    if let Some(i) = idx {
        if let Some(existing) = acc.iter_mut().find(|e| {
            e.get("index").and_then(|v| v.as_u64()).map(|v| v as usize) == Some(i)
                && e.get("type").and_then(|v| v.as_str()).unwrap_or("") == item_type
        }) {
            if let (Some(e_obj), Some(n_obj)) = (existing.as_object_mut(), item.as_object()) {
                for (k, v) in n_obj {
                    if k == "text" || k == "summary" || k == "data" {
                        if let (Some(old_s), Some(new_s)) =
                            (e_obj.get(k).and_then(|x| x.as_str()), v.as_str())
                        {
                            let merged = format!("{old_s}{new_s}");
                            e_obj.insert(k.clone(), serde_json::Value::String(merged));
                            continue;
                        }
                    }
                    e_obj.insert(k.clone(), v.clone());
                }
                return;
            }
        }
    }
    acc.push(item);
}

struct ThinkTagParser {
    in_think: bool,
    pending: String,
}

impl ThinkTagParser {
    fn new() -> Self {
        Self {
            in_think: false,
            pending: String::new(),
        }
    }

    fn push(&mut self, chunk: &str) -> Vec<(bool, String)> {
        self.pending.push_str(chunk);
        let mut out = Vec::new();

        loop {
            let tag = if self.in_think { "</think>" } else { "<think>" };
            if let Some(pos) = self.pending.find(tag) {
                if pos > 0 {
                    out.push((self.in_think, self.pending[..pos].to_string()));
                }
                self.pending.drain(..pos + tag.len());
                self.in_think = !self.in_think;
                continue;
            }

            let max_tail = tag.len() - 1;
            let mut keep_from = self.pending.len();
            let start_check = self.pending.len().saturating_sub(max_tail);

            for idx in start_check..self.pending.len() {
                if self.pending.is_char_boundary(idx) && tag.starts_with(&self.pending[idx..]) {
                    keep_from = idx;
                    break;
                }
            }

            if keep_from > 0 {
                let emit = self.pending[..keep_from].to_string();
                self.pending.drain(..keep_from);
                if !emit.is_empty() {
                    out.push((self.in_think, emit));
                }
            }
            break;
        }
        out
    }

    fn flush(&mut self) -> Option<(bool, String)> {
        if self.pending.is_empty() {
            None
        } else {
            let s = std::mem::take(&mut self.pending);
            Some((self.in_think, s))
        }
    }
}

#[derive(Debug, Deserialize)]
struct SseChunk {
    #[serde(default)]
    choices: Vec<SseChoice>,
    #[serde(default)]
    usage: Option<SseUsage>,
    #[serde(default)]
    error: Option<SseError>,
}

#[derive(Debug, Deserialize)]
struct SseChoice {
    #[serde(default)]
    delta: Option<SseDelta>,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SseDelta {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    reasoning: Option<String>,
    #[serde(default)]
    reasoning_content: Option<String>,
    #[serde(default)]
    reasoning_details: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    tool_calls: Option<Vec<SseToolCallDelta>>,
}

#[derive(Debug, Deserialize)]
struct SseToolCallDelta {
    #[serde(default)]
    index: usize,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    function: Option<SseFunctionDelta>,
}

#[derive(Debug, Deserialize)]
struct SseFunctionDelta {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    arguments: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SseUsage {
    #[serde(default)]
    prompt_tokens: Option<u64>,
    #[serde(default)]
    completion_tokens: Option<u64>,
    #[serde(default)]
    total_tokens: Option<u64>,
    #[serde(default)]
    cost: Option<f64>,
    #[serde(default)]
    completion_tokens_details: Option<SseCompletionDetails>,
}

#[derive(Debug, Deserialize)]
struct SseCompletionDetails {
    #[serde(default)]
    reasoning_tokens: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct SseError {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    metadata: Option<SseErrorMetadata>,
}

#[derive(Debug, Deserialize)]
struct SseErrorMetadata {
    #[serde(default)]
    limit_source: Option<String>,
}

#[tauri::command]
pub async fn openrouter_abort_stream(
    state: tauri::State<'_, OpenRouterState>,
    stream_id: String,
) -> Result<(), String> {
    let mut map = state.active_streams.lock().await;
    if let Some(tx) = map.remove(&stream_id) {
        let _ = tx.send(true);
    }
    Ok(())
}

#[tauri::command]
pub async fn openrouter_stream_chat<R: Runtime>(
    app: AppHandle<R>,
    state: tauri::State<'_, OpenRouterState>,
    request: OpenRouterChatRequest,
    on_event: Channel<OpenRouterStreamEvent>,
) -> Result<(), String> {
    let api_key = load_api_key(&app)
        .await?
        .ok_or_else(|| "OpenRouter is not connected. Please connect your account first.".to_string())?;

    let (abort_tx, mut abort_rx) = watch::channel(false);
    {
        let mut map = state.active_streams.lock().await;
        map.insert(request.stream_id.clone(), abort_tx);
    }

    let mut body = serde_json::json!({
        "model": request.model,
        "messages": request.messages,
        "stream": true
    });

    if let Some(obj) = body.as_object_mut() {
        if let Some(tools) = request.tools {
            if !tools.is_empty() {
                obj.insert("tools".to_string(), serde_json::json!(tools));
            }
        }
        if let Some(tc) = request.tool_choice {
            obj.insert("tool_choice".to_string(), tc);
        }
        if let Some(temp) = request.temperature {
            obj.insert("temperature".to_string(), serde_json::json!(temp));
        }
        if let Some(max_tok) = request.max_tokens {
            obj.insert("max_tokens".to_string(), serde_json::json!(max_tok));
        }
        if let Some(reasoning) = request.reasoning {
            obj.insert("reasoning".to_string(), serde_json::json!(reasoning));
        }
    }

    let t_start = Instant::now();

    let response = crate::http_pool::stream_client()
        .post(format!("{OPENROUTER_API_BASE}/chat/completions"))
        .bearer_auth(&api_key)
        .header("X-OpenRouter-Title", APP_TITLE)
        .json(&body)
        .send()
        .await;

    let res = match response {
        Ok(r) => r,
        Err(e) => {
            state.active_streams.lock().await.remove(&request.stream_id);
            let _ = on_event.send(OpenRouterStreamEvent::Error {
                code: None,
                message: format!("Network error: {e}"),
                limit_source: None,
            });
            return Err(format!("Network error: {e}"));
        }
    };

    if !res.status().is_success() {
        let status = res.status().as_u16() as i64;
        let text = res.text().await.unwrap_or_default();
        state.active_streams.lock().await.remove(&request.stream_id);

        #[derive(Deserialize)]
        struct ErrWrap {
            error: Option<SseError>,
        }
        let parsed_err = serde_json::from_str::<ErrWrap>(&text)
            .ok()
            .and_then(|w| w.error);

        let message = parsed_err
            .as_ref()
            .and_then(|e| e.message.clone())
            .unwrap_or_else(|| format!("OpenRouter HTTP {status}: {text}"));
        let limit_source = parsed_err.and_then(|e| e.metadata.and_then(|m| m.limit_source));

        let _ = on_event.send(OpenRouterStreamEvent::Error {
            code: Some(status),
            message: message.clone(),
            limit_source,
        });
        return Err(message);
    }

    let mut byte_stream = res.bytes_stream();
    let mut sse_bytes: Vec<u8> = Vec::new();
    let mut think_parser = ThinkTagParser::new();

    let mut first_token_at: Option<Instant> = None;
    let mut ttft_ms: Option<u64> = None;
    let mut final_usage: Option<SseUsage> = None;
    let mut final_finish_reason: Option<String> = None;
    let mut accumulated_reasoning_details: Vec<serde_json::Value> = Vec::new();
    let mut midstream_error: Option<OpenRouterStreamEvent> = None;
    let mut reasoning_source = ReasoningTextSource::Undecided;

    let mark_first_token = |first_at: &mut Option<Instant>, ttft: &mut Option<u64>| {
        if first_at.is_none() {
            let now = Instant::now();
            let ms = now.duration_since(t_start).as_millis() as u64;
            *first_at = Some(now);
            *ttft = Some(ms);
            let _ = on_event.send(OpenRouterStreamEvent::FirstToken { ttft_ms: ms });
        }
    };

    loop {
        let next_bytes = tokio::select! {
            _ = abort_rx.changed() => {
                if *abort_rx.borrow() {
                    break;
                }
                continue;
            }
            item = byte_stream.next() => item,
        };

        let Some(chunk_res) = next_bytes else {
            break;
        };

        let bytes = match chunk_res {
            Ok(b) => b,
            Err(e) => {
                midstream_error = Some(OpenRouterStreamEvent::Error {
                    code: None,
                    message: format!("Stream read error: {e}"),
                    limit_source: None,
                });
                break;
            }
        };

        sse_bytes.extend_from_slice(&bytes);

        while let Some(newline_pos) = sse_bytes.iter().position(|&b| b == b'\n') {
            let mut raw_line: Vec<u8> = sse_bytes.drain(..=newline_pos).collect();
            if raw_line.last() == Some(&b'\n') {
                raw_line.pop();
            }
            if raw_line.last() == Some(&b'\r') {
                raw_line.pop();
            }
            let line = String::from_utf8_lossy(&raw_line);

            if line.is_empty() || line.starts_with(':') {
                continue;
            }

            let Some(data) = line.strip_prefix("data:").map(str::trim_start) else {
                continue;
            };

            if data.trim() == "[DONE]" {
                continue;
            }

            let Ok(parsed) = serde_json::from_str::<SseChunk>(data) else {
                continue;
            };

            if let Some(err) = parsed.error {
                midstream_error = Some(OpenRouterStreamEvent::Error {
                    code: err.code,
                    message: err
                        .message
                        .unwrap_or_else(|| "Mid-stream provider error".to_string()),
                    limit_source: err.metadata.and_then(|m| m.limit_source),
                });
                break;
            }

            if let Some(usage) = parsed.usage {
                final_usage = Some(usage);
            }

            for choice in parsed.choices {
                if let Some(fr) = choice.finish_reason {
                    if fr == "error" && midstream_error.is_none() {
                        midstream_error = Some(OpenRouterStreamEvent::Error {
                            code: None,
                            message: "Stream terminated with error finish_reason.".to_string(),
                            limit_source: None,
                        });
                    }
                    final_finish_reason = Some(fr);
                }

                let Some(delta) = choice.delta else {
                    continue;
                };


                let plain_reasoning = delta
                    .reasoning
                    .or(delta.reasoning_content)
                    .filter(|s| !s.is_empty());

                if let Some(ref r) = plain_reasoning {
                    if reasoning_source == ReasoningTextSource::Undecided {
                        reasoning_source = ReasoningTextSource::Plain;
                    }
                    if reasoning_source == ReasoningTextSource::Plain {
                        mark_first_token(&mut first_token_at, &mut ttft_ms);
                        let _ = on_event.send(OpenRouterStreamEvent::ReasoningDelta { text: r.clone() });
                    }
                }


                if let Some(details) = delta.reasoning_details {
                    for item in details {
                        if reasoning_source == ReasoningTextSource::Undecided && plain_reasoning.is_none() {
                            let has_visible = item.get("text").and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty())
                                || item.get("summary").and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty());
                            if has_visible {
                                reasoning_source = ReasoningTextSource::Details;
                            }
                        }

                        if reasoning_source == ReasoningTextSource::Details {
                            if let Some(t) = item.get("text").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                                mark_first_token(&mut first_token_at, &mut ttft_ms);
                                let _ = on_event.send(OpenRouterStreamEvent::ReasoningDelta {
                                    text: t.to_string(),
                                });
                            } else if let Some(s) = item.get("summary").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                                mark_first_token(&mut first_token_at, &mut ttft_ms);
                                let _ = on_event.send(OpenRouterStreamEvent::ReasoningDelta {
                                    text: s.to_string(),
                                });
                            }
                        }

                        merge_reasoning_detail(&mut accumulated_reasoning_details, item.clone());
                        let _ = on_event.send(OpenRouterStreamEvent::ReasoningDetail { detail: item });
                    }
                }

                if let Some(content) = delta.content {
                    if !content.is_empty() {
                        mark_first_token(&mut first_token_at, &mut ttft_ms);
                        for (is_think, segment) in think_parser.push(&content) {
                            if is_think {
                                let _ = on_event.send(OpenRouterStreamEvent::ReasoningDelta {
                                    text: segment,
                                });
                            } else {
                                let _ = on_event
                                    .send(OpenRouterStreamEvent::TextDelta { text: segment });
                            }
                        }
                    }
                }

                if let Some(tcs) = delta.tool_calls {
                    for tc in tcs {
                        mark_first_token(&mut first_token_at, &mut ttft_ms);
                        let _ = on_event.send(OpenRouterStreamEvent::ToolCallDelta {
                            index: tc.index,
                            id: tc.id,
                            name: tc.function.as_ref().and_then(|f| f.name.clone()),
                            arguments_delta: tc.function.and_then(|f| f.arguments),
                        });
                    }
                }
            }

            if midstream_error.is_some() {
                break;
            }
        }

        if midstream_error.is_some() {
            break;
        }
    }

    state.active_streams.lock().await.remove(&request.stream_id);

    if let Some((is_think, tail)) = think_parser.flush() {
        if is_think {
            let _ = on_event.send(OpenRouterStreamEvent::ReasoningDelta { text: tail });
        } else {
            let _ = on_event.send(OpenRouterStreamEvent::TextDelta { text: tail });
        }
    }

    if let Some(err_ev) = midstream_error {
        let _ = on_event.send(err_ev);
        return Ok(());
    }

    let now = Instant::now();
    let total_ms = now.duration_since(t_start).as_millis() as u64;
    let generation_ms = first_token_at.map(|ft| now.duration_since(ft).as_millis().max(1) as u64);

    let (prompt_tokens, completion_tokens, reasoning_tokens, total_tokens, cost_usd) =
        match final_usage {
            Some(u) => (
                u.prompt_tokens,
                u.completion_tokens,
                u.completion_tokens_details
                    .and_then(|d| d.reasoning_tokens),
                u.total_tokens,
                u.cost,
            ),
            None => (None, None, None, None, None),
        };

    let tokens_per_sec = match (completion_tokens, generation_ms) {
        (Some(comp), Some(gen_ms)) if comp > 0 && gen_ms > 0 => {
            Some(comp as f64 / (gen_ms as f64 / 1000.0))
        }
        _ => None,
    };

    let _ = on_event.send(OpenRouterStreamEvent::Done {
        ttft_ms,
        generation_ms,
        total_ms,
        prompt_tokens,
        completion_tokens,
        reasoning_tokens,
        total_tokens,
        tokens_per_sec,
        cost_usd,
        finish_reason: final_finish_reason,
        reasoning_details: accumulated_reasoning_details,
    });

    Ok(())
}
