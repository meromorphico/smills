

use axum::{
    body::{Body, Bytes},
    extract::{Request, State as AxumState},
    http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode},
    response::Response,
    Router,
};
use futures_util::{stream, StreamExt};
use serde::{Deserialize, Serialize};
use std::net::UdpSocket;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex, OnceLock, RwLock,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

use super::engine::EngineState;

pub const DEFAULT_OPENAI_PORT: u16 = 1234;
const MAX_REQUEST_BODY_BYTES: usize = 64 * 1024 * 1024;
const MAX_CONCURRENT_PROXY_REQUESTS: usize = 8;
const INSPECTOR_PREVIEW_LIMIT: usize = 6_000;
const STREAM_TAIL_LIMIT: usize = 16_384;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenAiConfig {
    pub port: u16,
    pub bind_lan: bool,
    pub cors: bool,
    pub require_auth: bool,
    pub api_key: String,
    pub alias_fallback: bool,
    pub auto_start: bool,
    pub log_bodies: bool,
}

impl Default for OpenAiConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_OPENAI_PORT,
            bind_lan: false,
            cors: true,
            require_auth: false,
            api_key: String::new(),
            alias_fallback: true,
            auto_start: false,
            log_bodies: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenAiStatus {
    pub running: bool,
    pub port: Option<u16>,
    pub bind_lan: bool,
    pub lan_ip: Option<String>,
    pub target_port: Option<u16>,
    pub loaded_model: Option<String>,
    pub total_requests: u64,
    pub active_requests: u64,
    pub error_requests: u64,
    pub total_prompt_tokens: u64,
    pub total_completion_tokens: u64,
    pub avg_tok_per_sec: f64,
    pub engine_running: bool,
}


#[derive(Debug, Clone, Serialize)]
pub struct OpenAiLog {
    pub id: u64,
    pub kind: String,
    pub level: String,
    pub method: String,
    pub path: String,
    pub msg: String,
    pub status: Option<u16>,
    pub ms: Option<u64>,
    pub ttft_ms: Option<u64>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub tok_per_sec: Option<f64>,
    pub model: Option<String>,
    pub aliased_from: Option<String>,
    pub req_preview: Option<String>,
    pub resp_preview: Option<String>,
    pub ts: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PingResult {
    pub ok: bool,
    pub status: u16,
    pub latency_ms: u64,
    pub model: Option<String>,
    pub message: String,
}

pub struct OpenAiState {
    running: AtomicBool,
    port: Mutex<Option<u16>>,
    bind_lan_active: AtomicBool,
    server_gen: AtomicU64,
    concurrency: Arc<tokio::sync::Semaphore>,
    total: AtomicU64,
    active: AtomicU64,
    errors: AtomicU64,
    prompt_tokens: AtomicU64,
    completion_tokens: AtomicU64,

    tps_sum_x100: AtomicU64,
    tps_samples: AtomicU64,
    config: RwLock<OpenAiConfig>,
    config_loaded: AtomicBool,
    shutdown: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}

impl OpenAiState {
    pub fn new() -> Self {
        Self {
            running: AtomicBool::new(false),
            port: Mutex::new(None),
            bind_lan_active: AtomicBool::new(false),
            server_gen: AtomicU64::new(0),
            concurrency: Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_PROXY_REQUESTS)),
            total: AtomicU64::new(0),
            active: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            prompt_tokens: AtomicU64::new(0),
            completion_tokens: AtomicU64::new(0),
            tps_sum_x100: AtomicU64::new(0),
            tps_samples: AtomicU64::new(0),
            config: RwLock::new(OpenAiConfig::default()),
            config_loaded: AtomicBool::new(false),
            shutdown: Mutex::new(None),
        }
    }

    fn ensure_config_loaded(&self, app: &AppHandle) -> OpenAiConfig {
        if !self.config_loaded.swap(true, Ordering::SeqCst) {
            if let Some(disk_cfg) = load_config_from_disk(app) {
                let mut guard = self.config.write().unwrap_or_else(|e| e.into_inner());
                *guard = disk_cfg;
            }
        }
        self.config
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn record_completion(&self, status: u16, prompt: Option<u64>, completion: Option<u64>, tps: Option<f64>) {
        if status >= 400 {
            self.errors.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(p) = prompt {
            self.prompt_tokens.fetch_add(p, Ordering::Relaxed);
        }
        if let Some(c) = completion {
            self.completion_tokens.fetch_add(c, Ordering::Relaxed);
        }
        if let Some(v) = tps {
            if v.is_finite() && v > 0.0 && v < 100_000.0 {
                self.tps_sum_x100
                    .fetch_add((v * 100.0).round() as u64, Ordering::Relaxed);
                self.tps_samples.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

impl Default for OpenAiState {
    fn default() -> Self {
        Self::new()
    }
}


struct ActiveGuard {
    app: AppHandle,
}

impl ActiveGuard {
    fn acquire(app: &AppHandle) -> Self {
        app.state::<OpenAiState>()
            .active
            .fetch_add(1, Ordering::SeqCst);
        Self { app: app.clone() }
    }
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        let state = self.app.state::<OpenAiState>();
        let _ = state
            .active
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |v| Some(v.saturating_sub(1)));
    }
}

#[derive(Clone)]
struct ProxyCtx {
    app: AppHandle,
    client: reqwest::Client,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn config_file_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join("api_server.json"))
}

fn load_config_from_disk(app: &AppHandle) -> Option<OpenAiConfig> {
    let path = config_file_path(app)?;
    let raw = std::fs::read_to_string(&path).ok()?;
    let mut cfg: OpenAiConfig = serde_json::from_str(&raw).ok()?;
    if cfg.port < 1024 {
        cfg.port = DEFAULT_OPENAI_PORT;
    }
    if !cfg.api_key.trim().is_empty() {
        if let Ok((plain, needs_migration)) = crate::secrets::decode_secret(&cfg.api_key) {
            cfg.api_key = plain;
            if needs_migration {
                let _ = save_config_to_disk(app, &cfg);
            }
        }
    }
    Some(cfg)
}

fn save_config_to_disk(app: &AppHandle, cfg: &OpenAiConfig) -> Result<(), String> {
    let path = config_file_path(app).ok_or_else(|| "Cannot resolve app_data_dir".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    let mut disk_cfg = cfg.clone();
    if !disk_cfg.api_key.trim().is_empty() {
        disk_cfg.api_key = crate::secrets::encode_secret(&disk_cfg.api_key)?;
    }
    let json = serde_json::to_string_pretty(&disk_cfg)
        .map_err(|e| format!("Failed to serialize API config: {e}"))?;
    std::fs::write(&path, json).map_err(|e| format!("Failed to write API config: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}


pub fn detect_lan_ip() -> Option<String> {
    static LAN_CACHE: OnceLock<Mutex<Option<(Option<String>, Instant)>>> = OnceLock::new();
    let cache = LAN_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((ref ip, ts)) = *guard {
            if ts.elapsed() < Duration::from_secs(60) {
                return ip.clone();
            }
        }
    }
    let detected = (|| {
        let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
        sock.connect("8.8.8.8:80").ok()?;
        let addr = sock.local_addr().ok()?;
        match addr.ip() {
            std::net::IpAddr::V4(v4) if !v4.is_loopback() => Some(v4.to_string()),
            _ => None,
        }
    })();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((detected.clone(), Instant::now()));
    }
    detected
}


pub fn generate_api_key_value() -> String {
    let bytes = crate::secrets::secure_random_bytes(20).unwrap_or_else(|_| vec![0u8; 20]);
    let mut hex = String::with_capacity(40);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", b);
    }
    format!("sk-smills-{hex}")
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn server_line(app: &AppHandle, level: &str, msg: String) {
    let _ = app.emit(
        "openai-log",
        OpenAiLog {
            id: 0,
            kind: "server".into(),
            level: level.into(),
            method: String::new(),
            path: String::new(),
            msg,
            status: None,
            ms: None,
            ttft_ms: None,
            prompt_tokens: None,
            completion_tokens: None,
            tok_per_sec: None,
            model: None,
            aliased_from: None,
            req_preview: None,
            resp_preview: None,
            ts: now_ms(),
        },
    );
}

fn build_status(engine: &EngineState, api: &OpenAiState) -> OpenAiStatus {
    let (eng_running, loaded_model, eng_port) = engine.get_info();
    let samples = api.tps_samples.load(Ordering::Relaxed);
    let avg_tps = if samples > 0 {
        (api.tps_sum_x100.load(Ordering::Relaxed) as f64 / 100.0) / (samples as f64)
    } else {
        0.0
    };
    let bind_lan = api.bind_lan_active.load(Ordering::SeqCst);
    OpenAiStatus {
        running: api.running.load(Ordering::SeqCst),
        port: *api.port.lock().unwrap_or_else(|e| e.into_inner()),
        bind_lan,
        lan_ip: detect_lan_ip(),
        target_port: eng_port,
        loaded_model,
        total_requests: api.total.load(Ordering::SeqCst),
        active_requests: api.active.load(Ordering::SeqCst),
        error_requests: api.errors.load(Ordering::Relaxed),
        total_prompt_tokens: api.prompt_tokens.load(Ordering::Relaxed),
        total_completion_tokens: api.completion_tokens.load(Ordering::Relaxed),
        avg_tok_per_sec: (avg_tps * 10.0).round() / 10.0,
        engine_running: eng_running,
    }
}


pub fn maybe_auto_start(app: &AppHandle) {
    let api = app.state::<OpenAiState>();
    let cfg = api.ensure_config_loaded(app);
    if !cfg.auto_start || api.running.load(Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = start_server_internal(&handle, Some(cfg.port), None).await;
    });
}

async fn start_server_internal(
    app: &AppHandle,
    port_override: Option<u16>,
    config_override: Option<OpenAiConfig>,
) -> Result<OpenAiStatus, String> {
    let api = app.state::<OpenAiState>();
    let engine = app.state::<EngineState>();

    if api.running.load(Ordering::SeqCst) {
        return Err("API server is already running. Stop it first.".into());
    }

    let mut cfg = if let Some(c) = config_override {
        c
    } else {
        api.ensure_config_loaded(app)
    };

    if let Some(p) = port_override {
        cfg.port = p;
    }
    if cfg.port < 1024 {
        return Err("Port must be between 1024 and 65535.".into());
    }
    if cfg.require_auth && cfg.api_key.trim().is_empty() {
        cfg.api_key = generate_api_key_value();
    }

    {
        let mut guard = api.config.write().unwrap_or_else(|e| e.into_inner());
        *guard = cfg.clone();
    }
    let _ = save_config_to_disk(app, &cfg);

    let listen_port = cfg.port;
    let bind_host = if cfg.bind_lan { "0.0.0.0" } else { "127.0.0.1" };
    let bind_addr = format!("{bind_host}:{listen_port}");


    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .map_err(|e| format!("Failed to bind {bind_addr} — {e}"))?;

    let client = crate::http_pool::localhost_client().clone();

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let my_gen = api.server_gen.fetch_add(1, Ordering::SeqCst) + 1;
    *api.shutdown.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    *api.port.lock().unwrap_or_else(|e| e.into_inner()) = Some(listen_port);
    api.bind_lan_active.store(cfg.bind_lan, Ordering::SeqCst);
    api.running.store(true, Ordering::SeqCst);

    let (_, model, eng_port) = engine.get_info();
    let lan_ip = detect_lan_ip();

    server_line(
        app,
        "info",
        format!(
            "HTTP server listening on {bind_addr} (CORS: {}, Auth: {}, Alias Fallback: {})",
            if cfg.cors { "on" } else { "off" },
            if cfg.require_auth { "required" } else { "open" },
            if cfg.alias_fallback { "on" } else { "off" },
        ),
    );
    if cfg.bind_lan {
        if let Some(ip) = &lan_ip {
            server_line(app, "info", format!("LAN base URL -> http://{ip}:{listen_port}/v1"));
        }
    }
    server_line(app, "info", "Supported APIs:".into());
    server_line(app, "info", format!("  ->  OpenAI     http://127.0.0.1:{listen_port}/v1/chat/completions  |  /v1/responses  |  /v1/models"));
    server_line(app, "info", format!("  ->  Anthropic  http://127.0.0.1:{listen_port}/v1/messages  (Claude Code compatible)"));
    server_line(app, "info", format!("  ->  Health     http://127.0.0.1:{listen_port}/health"));

    match eng_port {
        Some(t) => {
            server_line(app, "info", format!("Upstream engine: llama-server on 127.0.0.1:{t}"));
            if let Some(m) = model {
                server_line(app, "info", format!("Loaded model: {m}"));
            }
        }
        None => {
            server_line(
                app,
                "info",
                "No model loaded yet — /v1/models & /health stay responsive; inference requests return 503 until you RUN a model in Model Hub.".into(),
            );
        }
    }

    let app_handle = app.clone();
    let ctx = Arc::new(ProxyCtx {
        app: app.clone(),
        client,
    });

    tauri::async_runtime::spawn(async move {
        let router = Router::new().fallback(proxy_handler).with_state(ctx);
        let serve_res = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = rx.await;
            })
            .await;

        if let Err(e) = serve_res {
            server_line(&app_handle, "error", format!("HTTP server error: {e}"));
        }

        let api_state = app_handle.state::<OpenAiState>();
        if api_state.server_gen.load(Ordering::SeqCst) == my_gen {
            api_state.running.store(false, Ordering::SeqCst);
            *api_state.port.lock().unwrap_or_else(|e| e.into_inner()) = None;
            api_state.bind_lan_active.store(false, Ordering::SeqCst);
        }
    });

    Ok(build_status(&engine, &api))
}

#[tauri::command]
pub async fn openai_start(
    app: AppHandle,
    port: Option<u16>,
    config: Option<OpenAiConfig>,
) -> Result<OpenAiStatus, String> {
    start_server_internal(&app, port, config).await
}

#[tauri::command]
pub async fn openai_stop(app: AppHandle, api: State<'_, OpenAiState>) -> Result<(), String> {
    if !api.running.load(Ordering::SeqCst) {
        return Ok(());
    }
    api.running.store(false, Ordering::SeqCst);
    *api.port.lock().unwrap_or_else(|e| e.into_inner()) = None;
    api.bind_lan_active.store(false, Ordering::SeqCst);

    if let Some(tx) = api.shutdown.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = tx.send(());
    }
    server_line(&app, "info", "Server stopped.".into());
    Ok(())
}

#[tauri::command]
pub fn openai_status(
    engine: State<'_, EngineState>,
    api: State<'_, OpenAiState>,
) -> OpenAiStatus {
    build_status(&engine, &api)
}

#[tauri::command]
pub fn openai_get_config(app: AppHandle, api: State<'_, OpenAiState>) -> OpenAiConfig {
    api.ensure_config_loaded(&app)
}

#[tauri::command]
pub fn openai_save_config(
    app: AppHandle,
    api: State<'_, OpenAiState>,
    mut config: OpenAiConfig,
) -> Result<OpenAiConfig, String> {
    if config.port < 1024 {
        return Err("Port must be between 1024 and 65535.".into());
    }
    if config.require_auth && config.api_key.trim().is_empty() {
        config.api_key = generate_api_key_value();
    }
    {
        let mut guard = api.config.write().unwrap_or_else(|e| e.into_inner());
        *guard = config.clone();
    }
    api.config_loaded.store(true, Ordering::SeqCst);
    save_config_to_disk(&app, &config)?;
    Ok(config)
}

#[tauri::command]
pub fn openai_generate_key() -> String {
    generate_api_key_value()
}

#[tauri::command]
pub async fn openai_test_ping(
    app: AppHandle,
    api: State<'_, OpenAiState>,
) -> Result<PingResult, String> {
    let running = api.running.load(Ordering::SeqCst);
    let port = *api.port.lock().unwrap_or_else(|e| e.into_inner());
    if !running || port.is_none() {
        return Err("Server is offline. Start it first.".into());
    }
    let port = port.unwrap();
    let cfg = api.ensure_config_loaded(&app);

    let client = crate::http_pool::localhost_client();

    let started = Instant::now();
    let url = format!("http://127.0.0.1:{port}/health");
    let mut req = client.get(&url);
    if cfg.require_auth && !cfg.api_key.is_empty() {
        req = req.bearer_auth(&cfg.api_key);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Failed to reach {url}: {e}"))?;
    let latency_ms = started.elapsed().as_millis() as u64;
    let status = resp.status().as_u16();
    let json: serde_json::Value = resp.json().await.unwrap_or_default();
    let model = json
        .get("model")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let ok = status == 200;
    let message = if ok {
        match &model {
            Some(m) => format!("Healthy ({m}) in {latency_ms} ms"),
            None => format!("Server online (no model loaded) in {latency_ms} ms"),
        }
    } else {
        json.get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("Unexpected status")
            .to_string()
    };

    Ok(PingResult {
        ok,
        status,
        latency_ms,
        model,
        message,
    })
}


fn is_hop_by_hop(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailers"
            | "transfer-encoding"
            | "upgrade"
            | "host"
            | "content-length"
    )
}

fn is_allowed_localhost_origin(origin: &str) -> bool {
    let lower = origin.trim().to_ascii_lowercase();
    lower.starts_with("http://localhost:")
        || lower == "http://localhost"
        || lower.starts_with("http://127.0.0.1:")
        || lower == "http://127.0.0.1"
        || lower.starts_with("https://localhost:")
        || lower == "https://localhost"
        || lower.starts_with("https://127.0.0.1:")
        || lower == "https://127.0.0.1"
        || lower == "tauri://localhost"
        || lower == "http://tauri.localhost"
        || lower == "https://tauri.localhost"
}

fn attach_cors_headers(
    headers: &mut HeaderMap,
    enabled: bool,
    require_auth: bool,
    req_origin: Option<&str>,
) {
    if !enabled {
        return;
    }
    if require_auth {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    } else if let Some(orig) = req_origin {
        if is_allowed_localhost_origin(orig) {
            if let Ok(hv) = HeaderValue::from_str(orig) {
                headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, hv);
                headers.insert(header::VARY, HeaderValue::from_static("Origin"));
            }
        }
    }
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, DELETE, PATCH, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(
            "Authorization, Content-Type, X-API-Key, x-api-key, anthropic-version, anthropic-beta, OpenAI-Organization, OpenAI-Beta",
        ),
    );
    headers.insert(
        header::ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static("86400"),
    );
}

fn json_response(
    status: StatusCode,
    body: serde_json::Value,
    cors: bool,
    require_auth: bool,
    req_origin: Option<&str>,
) -> Response {
    let bytes = serde_json::to_vec(&body).unwrap_or_else(|_| b"{}".to_vec());
    let mut resp = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(bytes))
        .unwrap_or_else(|_| Response::new(Body::empty()));
    attach_cors_headers(resp.headers_mut(), cors, require_auth, req_origin);
    resp
}

fn make_error_body(is_anthropic: bool, code: &str, message: &str) -> serde_json::Value {
    if is_anthropic {
        serde_json::json!({
            "type": "error",
            "error": {
                "type": code,
                "message": message,
            }
        })
    } else {
        serde_json::json!({
            "error": {
                "message": message,
                "type": "server_error",
                "code": code,
            }
        })
    }
}

fn check_auth(headers: &HeaderMap, expected_key: &str) -> bool {
    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(token) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
            if constant_time_eq(token.trim(), expected_key) {
                return true;
            }
        }
    }
    if let Some(xkey) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        if constant_time_eq(xkey.trim(), expected_key) {
            return true;
        }
    }
    false
}

fn sanitize_preview(raw: &[u8], limit: usize) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(raw);

    let compact = if text.contains("data:image/") && text.len() > 2000 {
        let mut out = String::with_capacity(limit.min(text.len()));
        for part in text.split("data:image/") {
            if out.is_empty() {
                out.push_str(part);
            } else {
                out.push_str("data:image/<base64_omitted>");
                if let Some(q) = part.find('"') {
                    out.push_str(&part[q..]);
                }
            }
            if out.len() >= limit {
                break;
            }
        }
        out
    } else {
        text.into_owned()
    };

    if compact.chars().count() > limit {
        let truncated: String = compact.chars().take(limit).collect();
        Some(format!("{truncated}\n... [truncated]"))
    } else {
        Some(compact)
    }
}

fn should_alias_model(path: &str) -> bool {
    matches!(
        path,
        "/v1/chat/completions"
            | "/v1/completions"
            | "/v1/responses"
            | "/v1/messages"
            | "/v1/messages/count_tokens"
            | "/v1/embeddings"
    )
}

#[derive(Default)]
struct ParsedMetrics {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    tok_per_sec: Option<f64>,
}

fn parse_metrics_from_json(v: &serde_json::Value, out: &mut ParsedMetrics) {

    if let Some(u) = v.get("usage") {
        if let Some(p) = u.get("prompt_tokens").or_else(|| u.get("input_tokens")).and_then(|x| x.as_u64()) {
            out.prompt_tokens = Some(p);
        }
        if let Some(c) = u.get("completion_tokens").or_else(|| u.get("output_tokens")).and_then(|x| x.as_u64()) {
            out.completion_tokens = Some(c);
        }
    }

    if let Some(u) = v.pointer("/message/usage") {
        if let Some(p) = u.get("input_tokens").and_then(|x| x.as_u64()) {
            out.prompt_tokens = Some(p);
        }
        if let Some(c) = u.get("output_tokens").and_then(|x| x.as_u64()) {
            if c > 0 {
                out.completion_tokens = Some(c);
            }
        }
    }

    if let Some(u) = v.pointer("/response/usage") {
        if let Some(p) = u.get("input_tokens").and_then(|x| x.as_u64()) {
            out.prompt_tokens = Some(p);
        }
        if let Some(c) = u.get("output_tokens").and_then(|x| x.as_u64()) {
            out.completion_tokens = Some(c);
        }
    }

    if let Some(t) = v.get("timings") {
        if out.prompt_tokens.is_none() {
            if let Some(p) = t.get("prompt_n").and_then(|x| x.as_u64()) {
                out.prompt_tokens = Some(p);
            }
        }
        if out.completion_tokens.is_none() {
            if let Some(c) = t.get("predicted_n").and_then(|x| x.as_u64()) {
                out.completion_tokens = Some(c);
            }
        }
        if let Some(tps) = t.get("predicted_per_second").and_then(|x| x.as_f64()) {
            if tps.is_finite() && tps > 0.0 {
                out.tok_per_sec = Some((tps * 10.0).round() / 10.0);
            }
        }
    }
}

fn extract_metrics_from_stream_chunks(head: &str, tail: &str, total_ms: u64, ttft_ms: Option<u64>) -> ParsedMetrics {
    let mut metrics = ParsedMetrics::default();

    for source in [head, tail] {

        if let Ok(v) = serde_json::from_str::<serde_json::Value>(source.trim()) {
            parse_metrics_from_json(&v, &mut metrics);
            continue;
        }

        for line in source.lines() {
            let trimmed = line.trim();
            if let Some(data) = trimmed.strip_prefix("data:") {
                let payload = data.trim();
                if payload.is_empty() || payload == "[DONE]" {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(payload) {
                    parse_metrics_from_json(&v, &mut metrics);
                }
            }
        }
    }

    if metrics.tok_per_sec.is_none() {
        if let Some(comp) = metrics.completion_tokens {
            if comp > 0 {
                let gen_ms = match ttft_ms {
                    Some(t) if total_ms > t => (total_ms - t).max(1),
                    _ => total_ms.max(1),
                };
                let tps = comp as f64 / (gen_ms as f64 / 1000.0);
                if tps.is_finite() && tps > 0.0 {
                    metrics.tok_per_sec = Some((tps * 10.0).round() / 10.0);
                }
            }
        }
    }

    metrics
}

async fn proxy_handler(AxumState(ctx): AxumState<Arc<ProxyCtx>>, req: Request) -> Response {
    let started = Instant::now();
    let api_state = ctx.app.state::<OpenAiState>();
    let cfg = api_state.ensure_config_loaded(&ctx.app);

    let req_origin = req
        .headers()
        .get(axum::http::header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let req_origin_ref = req_origin.as_deref();

    let method = req.method().clone();
    let uri = req.uri().clone();
    let path_only = uri.path().to_string();
    let path_and_query = uri
        .path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| path_only.clone());
    let is_anthropic = path_only.starts_with("/v1/messages");


    if method == axum::http::Method::OPTIONS && cfg.cors {
        let mut resp = Response::builder()
            .status(StatusCode::NO_CONTENT)
            .body(Body::empty())
            .unwrap_or_else(|_| Response::new(Body::empty()));
        attach_cors_headers(resp.headers_mut(), true, cfg.require_auth, req_origin_ref);
        return resp;
    }


    if method == axum::http::Method::GET && (path_only == "/health" || path_only == "/") {
        let (eng_running, loaded_model, _) = ctx.app.state::<EngineState>().get_info();
        return json_response(
            StatusCode::OK,
            serde_json::json!({
                "status": if eng_running { "ok" } else { "no_model_loaded" },
                "server": "smills-api",
                "engine_running": eng_running,
                "model": loaded_model,
            }),
            cfg.cors,
            cfg.require_auth,
            req_origin_ref,
        );
    }


    let active_guard = ActiveGuard::acquire(&ctx.app);
    let req_id = api_state.total.fetch_add(1, Ordering::SeqCst) + 1;


    if cfg.require_auth && !cfg.api_key.trim().is_empty() && !check_auth(req.headers(), cfg.api_key.trim()) {
        let elapsed = started.elapsed().as_millis() as u64;
        api_state.record_completion(401, None, None, None);
        let _ = ctx.app.emit(
            "openai-log",
            OpenAiLog {
                id: req_id,
                kind: "request".into(),
                level: "error".into(),
                method: method.as_str().to_string(),
                path: path_only.clone(),
                msg: "Unauthorized — invalid or missing API key".into(),
                status: Some(401),
                ms: Some(elapsed),
                ttft_ms: None,
                prompt_tokens: None,
                completion_tokens: None,
                tok_per_sec: None,
                model: None,
                aliased_from: None,
                req_preview: None,
                resp_preview: Some("401 Unauthorized: provide Authorization: Bearer <key> or x-api-key header.".into()),
                ts: now_ms(),
            },
        );
        return json_response(
            StatusCode::UNAUTHORIZED,
            make_error_body(
                is_anthropic,
                "authentication_error",
                "Invalid or missing API key for Smills API Server.",
            ),
            cfg.cors,
            cfg.require_auth,
            req_origin_ref,
        );
    }


    let (_, loaded_model, eng_port) = ctx.app.state::<EngineState>().get_info();


    if method == axum::http::Method::GET && path_only == "/v1/models" && eng_port.is_none() {
        let elapsed = started.elapsed().as_millis() as u64;
        let _ = ctx.app.emit(
            "openai-log",
            OpenAiLog {
                id: req_id,
                kind: "request".into(),
                level: "info".into(),
                method: "GET".into(),
                path: path_only,
                msg: String::new(),
                status: Some(200),
                ms: Some(elapsed),
                ttft_ms: None,
                prompt_tokens: None,
                completion_tokens: None,
                tok_per_sec: None,
                model: None,
                aliased_from: None,
                req_preview: None,
                resp_preview: if cfg.log_bodies {
                    Some(r#"{"object":"list","data":[]}"#.into())
                } else {
                    None
                },
                ts: now_ms(),
            },
        );
        return json_response(
            StatusCode::OK,
            serde_json::json!({ "object": "list", "data": [] }),
            cfg.cors,
            cfg.require_auth,
            req_origin_ref,
        );
    }

    let Some(target_port) = eng_port else {
        let elapsed = started.elapsed().as_millis() as u64;
        api_state.record_completion(503, None, None, None);
        let msg = "No model is loaded in Smills. Run a model in the Model Hub first.";
        let _ = ctx.app.emit(
            "openai-log",
            OpenAiLog {
                id: req_id,
                kind: "request".into(),
                level: "error".into(),
                method: method.as_str().to_string(),
                path: path_only,
                msg: msg.into(),
                status: Some(503),
                ms: Some(elapsed),
                ttft_ms: None,
                prompt_tokens: None,
                completion_tokens: None,
                tok_per_sec: None,
                model: None,
                aliased_from: None,
                req_preview: None,
                resp_preview: Some(msg.into()),
                ts: now_ms(),
            },
        );
        return json_response(
            StatusCode::SERVICE_UNAVAILABLE,
            make_error_body(is_anthropic, "model_not_loaded", msg),
            cfg.cors,
            cfg.require_auth,
            req_origin_ref,
        );
    };


    let (parts, body) = req.into_parts();
    let mut body_bytes = match axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES).await {
        Ok(b) => b.to_vec(),
        Err(e) => {
            let elapsed = started.elapsed().as_millis() as u64;
            api_state.record_completion(413, None, None, None);
            let msg = format!("Failed to read request body: {e}");
            let _ = ctx.app.emit(
                "openai-log",
                OpenAiLog {
                    id: req_id,
                    kind: "request".into(),
                    level: "error".into(),
                    method: method.as_str().to_string(),
                    path: path_only,
                    msg: msg.clone(),
                    status: Some(413),
                    ms: Some(elapsed),
                    ttft_ms: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                    tok_per_sec: None,
                    model: loaded_model,
                    aliased_from: None,
                    req_preview: None,
                    resp_preview: Some(msg.clone()),
                    ts: now_ms(),
                },
            );
            return json_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                make_error_body(is_anthropic, "invalid_request_error", &msg),
                cfg.cors,
                cfg.require_auth,
                req_origin_ref,
            );
        }
    };


    let mut reported_model = loaded_model.clone();
    let mut aliased_from: Option<String> = None;
    let body_len_for_estimate = body_bytes.len();

    if method == axum::http::Method::POST && !body_bytes.is_empty() {
        let is_messages = path_only == "/v1/messages";
        let need_alias = should_alias_model(&path_only);
        if is_messages || need_alias {
            if let Ok(mut json_val) = serde_json::from_slice::<serde_json::Value>(&body_bytes) {
                let mut modified = false;

                if is_messages {
                    if let Some(sys) = json_val.get_mut("system") {
                        if let Some(s) = sys.as_str() {
                            if s.contains("x-anthropic-billing-header:") {
                                let cleaned: Vec<&str> = s
                                    .lines()
                                    .filter(|l| !l.trim_start().starts_with("x-anthropic-billing-header:"))
                                    .collect();
                                *sys = serde_json::Value::String(cleaned.join("\n"));
                                modified = true;
                            }
                        } else if let Some(arr) = sys.as_array_mut() {
                            let before = arr.len();
                            arr.retain(|item| {
                                !item
                                    .get("text")
                                    .and_then(|t| t.as_str())
                                    .map(|t| t.trim_start().starts_with("x-anthropic-billing-header:"))
                                    .unwrap_or(false)
                            });
                            for item in arr.iter_mut() {
                                if let Some(t) = item.get("text").and_then(|v| v.as_str()).map(|s| s.to_string()) {
                                    if t.contains("x-anthropic-billing-header:") {
                                        let cleaned: Vec<&str> = t
                                            .lines()
                                            .filter(|l| !l.trim_start().starts_with("x-anthropic-billing-header:"))
                                            .collect();
                                        item["text"] = serde_json::Value::String(cleaned.join("\n"));
                                        modified = true;
                                    }
                                }
                            }
                            if arr.len() != before {
                                modified = true;
                            }
                        }
                    }
                }

                if need_alias {
                    if let Some(req_model) = json_val.get("model").and_then(|m| m.as_str()).map(|s| s.to_string()) {
                        if let Some(active) = &loaded_model {
                            if cfg.alias_fallback && !req_model.is_empty() && req_model != *active {
                                aliased_from = Some(req_model);
                                json_val["model"] = serde_json::Value::String(active.clone());
                                modified = true;
                            } else {
                                reported_model = Some(req_model);
                            }
                        } else {
                            reported_model = Some(req_model);
                        }
                    }
                }

                if modified {
                    if let Ok(rewritten) = serde_json::to_vec(&json_val) {
                        body_bytes = rewritten;
                    }
                }
            }
        }
    }

    let req_preview = if cfg.log_bodies {
        sanitize_preview(&body_bytes, INSPECTOR_PREVIEW_LIMIT)
    } else {
        None
    };


    let _ = ctx.app.emit(
        "openai-log",
        OpenAiLog {
            id: req_id,
            kind: "request".into(),
            level: "info".into(),
            method: method.as_str().to_string(),
            path: path_only.clone(),
            msg: String::new(),
            status: None,
            ms: None,
            ttft_ms: None,
            prompt_tokens: None,
            completion_tokens: None,
            tok_per_sec: None,
            model: reported_model.clone(),
            aliased_from: aliased_from.clone(),
            req_preview,
            resp_preview: None,
            ts: now_ms(),
        },
    );


    let permit = match tokio::time::timeout(
        Duration::from_secs(5),
        api_state.concurrency.clone().acquire_owned(),
    )
    .await
    {
        Ok(Ok(p)) => p,
        _ => {
            let elapsed = started.elapsed().as_millis() as u64;
            api_state.record_completion(503, None, None, None);
            let msg = "API server busy (concurrency limit reached).";
            let _ = ctx.app.emit(
                "openai-log",
                OpenAiLog {
                    id: req_id,
                    kind: "req-done".into(),
                    level: "error".into(),
                    method: method.as_str().to_string(),
                    path: path_only,
                    msg: msg.into(),
                    status: Some(503),
                    ms: Some(elapsed),
                    ttft_ms: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                    tok_per_sec: None,
                    model: reported_model,
                    aliased_from,
                    req_preview: None,
                    resp_preview: Some(msg.into()),
                    ts: now_ms(),
                },
            );
            return json_response(
                StatusCode::SERVICE_UNAVAILABLE,
                make_error_body(is_anthropic, "overloaded_error", msg),
                cfg.cors,
                cfg.require_auth,
                req_origin_ref,
            );
        }
    };


    let upstream_url = format!("http://127.0.0.1:{target_port}{path_and_query}");
    let req_method = match reqwest::Method::from_bytes(method.as_str().as_bytes()) {
        Ok(m) => m,
        Err(_) => reqwest::Method::GET,
    };

    let mut upstream_req = ctx.client.request(req_method, &upstream_url);
    for (name, val) in parts.headers.iter() {
        let lower = name.as_str().to_ascii_lowercase();
        if is_hop_by_hop(&lower) || lower == "authorization" || lower == "x-api-key" {
            continue;
        }
        if let (Ok(rn), Ok(rv)) = (
            reqwest::header::HeaderName::from_bytes(name.as_str().as_bytes()),
            reqwest::header::HeaderValue::from_bytes(val.as_bytes()),
        ) {
            upstream_req = upstream_req.header(rn, rv);
        }
    }
    if !body_bytes.is_empty() {
        upstream_req = upstream_req.body(body_bytes);
    }

    let upstream_resp = match upstream_req.send().await {
        Ok(r) => r,
        Err(e) => {
            let elapsed = started.elapsed().as_millis() as u64;
            api_state.record_completion(502, None, None, None);
            let msg = format!("Upstream llama-server (127.0.0.1:{target_port}) unreachable — {e}");
            let _ = ctx.app.emit(
                "openai-log",
                OpenAiLog {
                    id: req_id,
                    kind: "req-done".into(),
                    level: "error".into(),
                    method: method.as_str().to_string(),
                    path: path_only,
                    msg: msg.clone(),
                    status: Some(502),
                    ms: Some(elapsed),
                    ttft_ms: None,
                    prompt_tokens: None,
                    completion_tokens: None,
                    tok_per_sec: None,
                    model: reported_model,
                    aliased_from,
                    req_preview: None,
                    resp_preview: Some(msg.clone()),
                    ts: now_ms(),
                },
            );
            return json_response(
                StatusCode::BAD_GATEWAY,
                make_error_body(is_anthropic, "upstream_unreachable", &msg),
                cfg.cors,
                cfg.require_auth,
                req_origin_ref,
            );
        }
    };

    let status_u16 = upstream_resp.status().as_u16();
    if path_only == "/v1/messages/count_tokens" && matches!(status_u16, 404 | 405 | 501) {
        let estimated = (body_len_for_estimate / 4).max(1);
        let elapsed = started.elapsed().as_millis() as u64;
        api_state.record_completion(200, None, None, None);
        let _ = ctx.app.emit(
            "openai-log",
            OpenAiLog {
                id: req_id,
                kind: "req-done".into(),
                level: "info".into(),
                method: method.as_str().to_string(),
                path: path_only,
                msg: "count_tokens fallback".into(),
                status: Some(200),
                ms: Some(elapsed),
                ttft_ms: None,
                prompt_tokens: None,
                completion_tokens: None,
                tok_per_sec: None,
                model: reported_model,
                aliased_from,
                req_preview: None,
                resp_preview: None,
                ts: now_ms(),
            },
        );
        return json_response(
            StatusCode::OK,
            serde_json::json!({ "input_tokens": estimated }),
            cfg.cors,
            cfg.require_auth,
            req_origin_ref,
        );
    }
    let axum_status = StatusCode::from_u16(status_u16).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);

    let mut resp_builder = Response::builder().status(axum_status);
    let mut out_headers = HeaderMap::new();
    for (name, val) in upstream_resp.headers().iter() {
        let lower = name.as_str().to_ascii_lowercase();
        if is_hop_by_hop(&lower) || lower.starts_with("access-control-") {
            continue;
        }
        if let (Ok(hn), Ok(hv)) = (
            HeaderName::from_bytes(name.as_str().as_bytes()),
            HeaderValue::from_bytes(val.as_bytes()),
        ) {
            out_headers.append(hn, hv);
        }
    }
    attach_cors_headers(&mut out_headers, cfg.cors, cfg.require_auth, req_origin_ref);

    if let Some(h) = resp_builder.headers_mut() {
        *h = out_headers;
    }


    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(32);
    let app_clone = ctx.app.clone();
    let method_str = method.as_str().to_string();
    let path_clone = path_only.clone();
    let log_bodies = cfg.log_bodies;

    tokio::spawn(async move {
        let _active_guard = active_guard;
        let _permit = permit;
        let mut upstream_stream = upstream_resp.bytes_stream();
        let mut ttft_ms: Option<u64> = None;
        let mut head_buf: Vec<u8> = Vec::new();
        let mut tail_buf: Vec<u8> = Vec::new();

        while let Some(chunk_res) = upstream_stream.next().await {
            match chunk_res {
                Ok(chunk) => {
                    if ttft_ms.is_none() && !chunk.is_empty() {
                        ttft_ms = Some(started.elapsed().as_millis() as u64);
                    }


                    if head_buf.len() < INSPECTOR_PREVIEW_LIMIT {
                        let remain = INSPECTOR_PREVIEW_LIMIT - head_buf.len();
                        let take = remain.min(chunk.len());
                        head_buf.extend_from_slice(&chunk[..take]);
                    }


                    tail_buf.extend_from_slice(&chunk);
                    if tail_buf.len() > STREAM_TAIL_LIMIT {
                        let drop_n = tail_buf.len() - STREAM_TAIL_LIMIT;
                        tail_buf.drain(..drop_n);
                    }

                    if tx.send(Ok(chunk)).await.is_err() {

                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))).await;
                    break;
                }
            }
        }

        let total_ms = started.elapsed().as_millis() as u64;
        let head_str = String::from_utf8_lossy(&head_buf);
        let tail_str = String::from_utf8_lossy(&tail_buf);
        let metrics = extract_metrics_from_stream_chunks(&head_str, &tail_str, total_ms, ttft_ms);

        let api_ref = app_clone.state::<OpenAiState>();
        api_ref.record_completion(
            status_u16,
            metrics.prompt_tokens,
            metrics.completion_tokens,
            metrics.tok_per_sec,
        );

        let resp_preview = if log_bodies {
            sanitize_preview(&head_buf, INSPECTOR_PREVIEW_LIMIT)
        } else {
            None
        };

        let _ = app_clone.emit(
            "openai-log",
            OpenAiLog {
                id: req_id,
                kind: "req-done".into(),
                level: if status_u16 >= 400 { "error".into() } else { "info".into() },
                method: method_str,
                path: path_clone,
                msg: String::new(),
                status: Some(status_u16),
                ms: Some(total_ms),
                ttft_ms,
                prompt_tokens: metrics.prompt_tokens,
                completion_tokens: metrics.completion_tokens,
                tok_per_sec: metrics.tok_per_sec,
                model: reported_model,
                aliased_from,
                req_preview: None,
                resp_preview,
                ts: now_ms(),
            },
        );
    });

    let body_stream = stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    });

    resp_builder
        .body(Body::from_stream(body_stream))
        .unwrap_or_else(|_| Response::new(Body::empty()))
}
