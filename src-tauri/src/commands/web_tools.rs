use base64::{engine::general_purpose, Engine as _};
use regex::Regex;
use reqwest::{header, Client, Response, StatusCode};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};
use tokio::io::AsyncReadExt;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";
pub const MAX_SEARCH_RESULTS: usize = 40;
pub const SINGLE_SEARCH_CHAR_BUDGET: usize = 16_000;
const WEB_FETCH_MAX_CHARS: usize = 3500;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WebSearchProvider {
    Duckduckgo,
    Searxng,
    Tavily,
    Exa,
    Serper,
    Jina,
}

impl Default for WebSearchProvider {
    fn default() -> Self {
        Self::Duckduckgo
    }
}

impl WebSearchProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Duckduckgo => "duckduckgo",
            Self::Searxng => "searxng",
            Self::Tavily => "tavily",
            Self::Exa => "exa",
            Self::Serper => "serper",
            Self::Jina => "jina",
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSearchConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub provider: WebSearchProvider,
    #[serde(default)]
    pub searxng_url: String,
    #[serde(default)]
    pub searxng_token: String,
    #[serde(default)]
    pub api_keys: HashMap<String, String>,
}

impl Default for WebSearchConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: WebSearchProvider::Duckduckgo,
            searxng_url: String::new(),
            searxng_token: String::new(),
            api_keys: HashMap::new(),
        }
    }
}

pub struct WebSearchState {
    pub config: RwLock<WebSearchConfig>,
}

impl WebSearchState {
    pub fn new() -> Self {
        Self {
            config: RwLock::new(WebSearchConfig::default()),
        }
    }

    pub fn get_config(&self) -> WebSearchConfig {
        self.config
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn is_enabled(&self) -> bool {
        self.config.read().map(|g| g.enabled).unwrap_or(true)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSearchPublicConfig {
    pub enabled: bool,
    pub provider: WebSearchProvider,
    pub searxng_url: String,
    pub searxng_has_token: bool,
    pub searxng_token_hint: Option<String>,
    pub key_hints: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WebSearchConfigPatch {
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub provider: Option<WebSearchProvider>,
    #[serde(default)]
    pub searxng_url: Option<String>,
    #[serde(default)]
    pub searxng_token: Option<String>,
    #[serde(default)]
    pub api_key_provider: Option<String>,
    #[serde(default)]
    pub api_key_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSearchTestResult {
    pub ok: bool,
    pub provider: String,
    pub count: usize,
    pub latency_ms: u64,
    pub error: Option<String>,
}

fn mask_secret(secret: &str) -> String {
    let trimmed = secret.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 10 {
        return "••••••••".to_string();
    }
    let prefix: String = chars.iter().take(5).collect();
    let suffix: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{}••••{}", prefix, suffix)
}

fn to_public_config(cfg: &WebSearchConfig) -> WebSearchPublicConfig {
    let mut key_hints = HashMap::new();
    for (k, v) in &cfg.api_keys {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            key_hints.insert(k.clone(), mask_secret(trimmed));
        }
    }
    let token_trimmed = cfg.searxng_token.trim();
    let searxng_has_token = !token_trimmed.is_empty();
    let searxng_token_hint = if searxng_has_token {
        Some(mask_secret(token_trimmed))
    } else {
        None
    };

    WebSearchPublicConfig {
        enabled: cfg.enabled,
        provider: cfg.provider.clone(),
        searxng_url: cfg.searxng_url.clone(),
        searxng_has_token,
        searxng_token_hint,
        key_hints,
    }
}

fn config_file_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {e}"))?
        .join("config");
    Ok(dir.join("web_search.json"))
}

fn normalize_searxng_url(raw: &str) -> Result<String, String> {
    let mut u = raw.trim().trim_end_matches('/').to_string();
    if u.ends_with("/search") {
        u = u[..u.len() - 7].trim_end_matches('/').to_string();
    }
    if u.is_empty() {
        return Ok(String::new());
    }
    if !u.starts_with("http://") && !u.starts_with("https://") {
        return Err("SearXNG URL must start with http:// or https://".to_string());
    }
    Ok(u)
}

fn save_config_to_disk(app: &AppHandle, cfg: &WebSearchConfig) -> Result<(), String> {
    let path = config_file_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    let mut disk_cfg = cfg.clone();
    if !disk_cfg.searxng_token.trim().is_empty() {
        disk_cfg.searxng_token = crate::secrets::encode_secret(&disk_cfg.searxng_token)?;
    }
    for val in disk_cfg.api_keys.values_mut() {
        if !val.trim().is_empty() {
            *val = crate::secrets::encode_secret(val)?;
        }
    }
    let json = serde_json::to_string_pretty(&disk_cfg)
        .map_err(|e| format!("Failed to serialize web search config: {e}"))?;
    std::fs::write(&path, json.as_bytes())
        .map_err(|e| format!("Failed to write web search config: {e}"))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o600);
        let _ = std::fs::set_permissions(&path, perms);
    }
    Ok(())
}

pub fn load_config_into_state(app: &AppHandle) {
    let Ok(path) = config_file_path(app) else {
        return;
    };
    if !path.exists() {
        return;
    }
    if let Ok(content) = std::fs::read_to_string(&path) {
        if let Ok(mut parsed) = serde_json::from_str::<WebSearchConfig>(&content) {
            let mut needs_migration = false;
            if !parsed.searxng_token.trim().is_empty() {
                if let Ok((plain, legacy)) = crate::secrets::decode_secret(&parsed.searxng_token) {
                    parsed.searxng_token = plain;
                    needs_migration |= legacy;
                }
            }
            for val in parsed.api_keys.values_mut() {
                if !val.trim().is_empty() {
                    if let Ok((plain, legacy)) = crate::secrets::decode_secret(val) {
                        *val = plain;
                        needs_migration |= legacy;
                    }
                }
            }
            if let Ok(norm) = normalize_searxng_url(&parsed.searxng_url) {
                parsed.searxng_url = norm;
            }
            if needs_migration {
                let _ = save_config_to_disk(app, &parsed);
            }
            if let Some(state) = app.try_state::<WebSearchState>() {
                if let Ok(mut guard) = state.config.write() {
                    *guard = parsed;
                }
            }
        }
    }
}

#[tauri::command]
pub fn web_search_get_config(
    state: State<'_, WebSearchState>,
) -> Result<WebSearchPublicConfig, String> {
    let cfg = state.get_config();
    Ok(to_public_config(&cfg))
}

#[tauri::command]
pub fn web_search_save_config(
    app: AppHandle,
    state: State<'_, WebSearchState>,
    patch: WebSearchConfigPatch,
) -> Result<WebSearchPublicConfig, String> {
    let mut next = state.get_config();

    if let Some(enabled) = patch.enabled {
        next.enabled = enabled;
    }
    if let Some(provider) = patch.provider {
        next.provider = provider;
    }
    if let Some(raw_url) = patch.searxng_url {
        next.searxng_url = normalize_searxng_url(&raw_url)?;
    }
    if let Some(token) = patch.searxng_token {
        next.searxng_token = token.trim().to_string();
    }
    if let Some(key_provider) = patch.api_key_provider {
        let norm_p = key_provider.trim().to_ascii_lowercase();
        if !matches!(norm_p.as_str(), "tavily" | "exa" | "serper" | "jina") {
            return Err(format!("Unknown API key provider: {}", key_provider));
        }
        if let Some(val) = patch.api_key_value {
            let trimmed = val.trim().to_string();
            if trimmed.is_empty() {
                next.api_keys.remove(&norm_p);
            } else {
                next.api_keys.insert(norm_p, trimmed);
            }
        }
    }

    save_config_to_disk(&app, &next)?;
    if let Ok(mut guard) = state.config.write() {
        *guard = next.clone();
    }
    Ok(to_public_config(&next))
}

#[tauri::command]
pub fn web_search_clear_key(
    app: AppHandle,
    state: State<'_, WebSearchState>,
    provider: String,
) -> Result<WebSearchPublicConfig, String> {
    let mut next = state.get_config();
    let norm = provider.trim().to_ascii_lowercase();
    match norm.as_str() {
        "tavily" | "exa" | "serper" | "jina" => {
            next.api_keys.remove(&norm);
        }
        "searxng_token" => {
            next.searxng_token.clear();
        }
        "searxng_url" => {
            next.searxng_url.clear();
        }
        "searxng" => {
            next.searxng_url.clear();
            next.searxng_token.clear();
        }
        _ => return Err(format!("Unsupported key target: {}", provider)),
    }

    save_config_to_disk(&app, &next)?;
    if let Ok(mut guard) = state.config.write() {
        *guard = next.clone();
    }
    Ok(to_public_config(&next))
}

#[tauri::command]
pub async fn web_search_test(
    state: State<'_, WebSearchState>,
    query: Option<String>,
) -> Result<WebSearchTestResult, String> {
    let cfg = state.get_config();
    let q = query
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "latest AI news 2026".to_string());

    let provider_name = cfg.provider.as_str().to_string();
    let started = Instant::now();
    let res = run_provider_search(&q, &cfg).await;
    let latency_ms = started.elapsed().as_millis() as u64;

    match res {
        Ok(raw) => {
            let ranked = rank_and_deduplicate_sources(raw, &q, MAX_SEARCH_RESULTS);
            if ranked.is_empty() {
                Ok(WebSearchTestResult {
                    ok: false,
                    provider: provider_name,
                    count: 0,
                    latency_ms,
                    error: Some("Search returned 0 results.".to_string()),
                })
            } else {
                Ok(WebSearchTestResult {
                    ok: true,
                    provider: provider_name,
                    count: ranked.len(),
                    latency_ms,
                    error: None,
                })
            }
        }
        Err(err) => Ok(WebSearchTestResult {
            ok: false,
            provider: provider_name,
            count: 0,
            latency_ms,
            error: Some(err),
        }),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchSource {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub date: Option<String>,
    #[serde(skip_serializing)]
    pub provider_score: Option<f64>,
}

pub fn truncate_utf8_chars(s: &str, max_chars: usize) -> String {
    let mut it = s.chars();
    let taken: String = it.by_ref().take(max_chars).collect();
    if it.next().is_some() {
        format!("{}...", taken)
    } else {
        taken
    }
}

pub fn format_display_url(raw_url: &str) -> String {
    let without_scheme = raw_url
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.");
    truncate_utf8_chars(without_scheme, 75)
}

pub fn extract_json_string_field(raw_args: &str, field: &str) -> Option<String> {
    let trimmed = raw_args
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(s) = val.get(field).and_then(|v| v.as_str()) {
            if !s.trim().is_empty() {
                return Some(s.trim().to_string());
            }
        }
    }

    if field == "url" {
        static URL_FIELD_RE: OnceLock<Regex> = OnceLock::new();
        let re = URL_FIELD_RE.get_or_init(|| Regex::new(r#"https?://[^\s"'\}\]>]+"#).unwrap());
        if let Some(m) = re.find(trimmed) {
            return Some(m.as_str().to_string());
        }
    }

    let pattern = format!(r#""{}"\s*:\s*"([^"]+)""#, regex::escape(field));
    if let Ok(re) = Regex::new(&pattern) {
        if let Some(caps) = re.captures(trimmed) {
            if let Some(m) = caps.get(1) {
                return Some(m.as_str().trim().to_string());
            }
        }
    }

    None
}

fn has_cyrillic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
}

fn direct_no_proxy_client() -> &'static Client {
    static DIRECT_CLIENT: OnceLock<Client> = OnceLock::new();
    DIRECT_CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent(USER_AGENT)
            .no_proxy()
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(35))
            .tcp_nodelay(true)
            .build()
            .expect("Failed to build direct no-proxy HTTP client")
    })
}

async fn send_with_no_proxy_fallback<F>(make_req: F) -> Result<Response, reqwest::Error>
where
    F: Fn(&Client) -> reqwest::RequestBuilder,
{
    let primary = crate::http_pool::rest_client();
    match make_req(primary).send().await {
        Ok(resp) => Ok(resp),
        Err(err) => {
            if err.is_connect() || err.is_timeout() || err.is_request() {
                let direct = direct_no_proxy_client();
                make_req(direct).send().await
            } else {
                Err(err)
            }
        }
    }
}

async fn send_fetch_with_no_proxy_fallback<F>(make_req: F) -> Result<Response, reqwest::Error>
where
    F: Fn(&Client) -> reqwest::RequestBuilder,
{
    let primary = crate::http_pool::fetch_no_redirect_client();
    make_req(primary).send().await
}

fn decode_percent(raw: &str) -> String {
    let mut bytes = Vec::new();
    let mut chars = raw.bytes();
    while let Some(b) = chars.next() {
        if b == b'%' {
            let h1 = chars.next();
            let h2 = chars.next();
            if let (Some(h1), Some(h2)) = (h1, h2) {
                if let Ok(val) = u8::from_str_radix(&format!("{}{}", h1 as char, h2 as char), 16) {
                    bytes.push(val);
                    continue;
                }
            }
        } else if b == b'+' {
            bytes.push(b' ');
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn extract_host(url: &str) -> String {
    let without_proto = if let Some(pos) = url.find("://") {
        &url[pos + 3..]
    } else {
        url
    };
    let host_part = without_proto.split('/').next().unwrap_or(without_proto);
    let host_no_port = host_part.split(':').next().unwrap_or(host_part);
    host_no_port.trim_start_matches("www.").to_lowercase()
}

fn normalize_url_for_dedup(raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    if let Ok(mut parsed) = url::Url::parse(trimmed) {
        parsed.set_fragment(None);
        let filtered_pairs: Vec<(String, String)> = parsed
            .query_pairs()
            .filter(|(k, _)| {
                let kl = k.to_ascii_lowercase();
                !kl.starts_with("utm_") && kl != "fbclid" && kl != "gclid" && kl != "ref"
            })
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        if filtered_pairs.is_empty() {
            parsed.set_query(None);
        } else {
            let mut qp = parsed.query_pairs_mut();
            qp.clear();
            for (k, v) in filtered_pairs {
                qp.append_pair(&k, &v);
            }
        }
        let mut s = parsed.to_string();
        if s.ends_with('/') && parsed.path() != "/" {
            s.pop();
        } else if parsed.path() == "/" && parsed.query().is_none() && s.ends_with('/') {
            s.pop();
        }
        return s;
    }

    trimmed
        .split('#')
        .next()
        .unwrap_or(trimmed)
        .trim_end_matches('/')
        .to_string()
}

fn resolve_ddg_href(raw_href: &str) -> Option<String> {
    let href = raw_href.trim();
    if href.is_empty() {
        return None;
    }
    if href.contains("duckduckgo.com/y.js") || href.contains("ad_domain=") || href.contains("/y.js?") {
        return None;
    }

    let resolved = if let Some(pos) = href.find("uddg=") {
        let rest = &href[pos + 5..];
        let enc = rest.split('&').next().unwrap_or(rest);
        decode_percent(enc)
    } else if href.starts_with("//") {
        format!("https:{}", href)
    } else if href.starts_with("http://") || href.starts_with("https://") {
        href.to_string()
    } else {
        return None;
    };

    if resolved.contains("duckduckgo.com/y.js") || resolved.contains("ad_domain=") {
        return None;
    }
    if resolved.starts_with("http://") || resolved.starts_with("https://") {
        Some(resolved)
    } else {
        None
    }
}

fn clean_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn days_from_civil(y: i64, m: i64, d: i64) -> Option<i64> {
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

fn today_epoch_days() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    secs.div_euclid(86_400)
}

fn parse_month_name(m: &str) -> Option<i64> {
    match m.trim_end_matches('.').to_lowercase().as_str() {
        "jan" | "january" => Some(1),
        "feb" | "february" => Some(2),
        "mar" | "march" => Some(3),
        "apr" | "april" => Some(4),
        "may" => Some(5),
        "jun" | "june" => Some(6),
        "jul" | "july" => Some(7),
        "aug" | "august" => Some(8),
        "sep" | "sept" | "september" => Some(9),
        "oct" | "october" => Some(10),
        "nov" | "november" => Some(11),
        "dec" | "december" => Some(12),
        _ => None,
    }
}

pub fn estimate_age_days(date_str: &str) -> Option<i64> {
    static ISO_RE: OnceLock<Regex> = OnceLock::new();
    static REL_EN_RE: OnceLock<Regex> = OnceLock::new();
    static REL_RU_RE: OnceLock<Regex> = OnceLock::new();
    static MDY_RE: OnceLock<Regex> = OnceLock::new();
    static DMY_RE: OnceLock<Regex> = OnceLock::new();

    let s = date_str.trim();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_lowercase();
    let today = today_epoch_days();

    let iso_re = ISO_RE.get_or_init(|| Regex::new(r"\b(\d{4})-(\d{1,2})-(\d{1,2})\b").unwrap());
    if let Some(cap) = iso_re.captures(&lower) {
        if let (Ok(y), Ok(m), Ok(d)) = (
            cap[1].parse::<i64>(),
            cap[2].parse::<i64>(),
            cap[3].parse::<i64>(),
        ) {
            if let Some(days) = days_from_civil(y, m, d) {
                return Some((today - days).max(0));
            }
        }
    }

    if lower.contains("just now")
        || lower.contains("today")
    {
        return Some(0);
    }
    if lower.contains("yesterday") {
        return Some(1);
    }

    let rel_en = REL_EN_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(\d+)\s+(second|seconds|sec|minute|minutes|min|hour|hours|hr|hrs|day|days|week|weeks|wk|wks|month|months|mo|year|years|yr|yrs)\s+ago\b").unwrap()
    });
    if let Some(cap) = rel_en.captures(&lower) {
        if let Ok(n) = cap[1].parse::<i64>() {
            let unit = &cap[2];
            let days = if unit.starts_with("sec") || unit.starts_with("min") || unit.starts_with("hour") || unit.starts_with("hr") {
                0
            } else if unit.starts_with("day") {
                n
            } else if unit.starts_with("week") || unit.starts_with("wk") {
                n * 7
            } else if unit.starts_with("month") || unit == "mo" {
                n * 30
            } else {
                n * 365
            };
            return Some(days);
        }
    }

    let rel_ru = REL_RU_RE.get_or_init(|| {
        Regex::new(r"(?iu)\b(\d+)\s+(sec\w*|min\w*|hour\w*|day\w*|week\w*|month\w*|year\w*)\s+ago\b").unwrap()
    });
    if let Some(cap) = rel_ru.captures(&lower) {
        if let Ok(n) = cap[1].parse::<i64>() {
            let unit = &cap[2];
            let days = if unit.starts_with("sec") || unit.starts_with("min") || unit.starts_with("hour") {
                0
            } else if unit.starts_with("day") {
                n
            } else if unit.starts_with("week") {
                n * 7
            } else if unit.starts_with("month") {
                n * 30
            } else {
                n * 365
            };
            return Some(days);
        }
    }

    let mdy_re = MDY_RE.get_or_init(|| Regex::new(r"(?i)\b([a-z]+)\.?\s+(\d{1,2}),?\s+(\d{4})\b").unwrap());
    if let Some(cap) = mdy_re.captures(&lower) {
        if let (Some(m), Ok(d), Ok(y)) = (
            parse_month_name(&cap[1]),
            cap[2].parse::<i64>(),
            cap[3].parse::<i64>(),
        ) {
            if let Some(days) = days_from_civil(y, m, d) {
                return Some((today - days).max(0));
            }
        }
    }

    let dmy_re = DMY_RE.get_or_init(|| Regex::new(r"(?iu)\b(\d{1,2})\s+([a-z]+)\.?,?\s+(\d{4})\b").unwrap());
    if let Some(cap) = dmy_re.captures(&lower) {
        if let (Ok(d), Some(m), Ok(y)) = (
            cap[1].parse::<i64>(),
            parse_month_name(&cap[2]),
            cap[3].parse::<i64>(),
        ) {
            if let Some(days) = days_from_civil(y, m, d) {
                return Some((today - days).max(0));
            }
        }
    }

    None
}

fn extract_leading_date_from_snippet(snippet: &str) -> Option<String> {
    static LEAD_RES: OnceLock<[Regex; 5]> = OnceLock::new();
    let res = LEAD_RES.get_or_init(|| {
        [
            Regex::new(r"(?i)^\s*(\d{4}-\d{1,2}-\d{1,2})\b").unwrap(),
            Regex::new(r"(?i)^\s*([a-z]{3,9}\.?\s+\d{1,2},?\s+\d{4})\b").unwrap(),
            Regex::new(r"(?iu)^\s*(\d{1,2}\s+[a-z]{3,10}\.?,?\s+\d{4})\b").unwrap(),
            Regex::new(r"(?i)^\s*(\d+\s+(?:second|seconds|sec|minute|minutes|min|hour|hours|hr|hrs|day|days|week|weeks|wk|wks|month|months|mo|year|years|yr|yrs)\s+ago|yesterday|today)\b").unwrap(),
            Regex::new(r"(?iu)^\s*(\d+\s+(?:sec\w*|min\w*|hr\w*|day\w*|week\w*|mo\w*|yr\w*)\s+ago|yesterday|today)\b").unwrap(),
        ]
    });
    let head: String = snippet.chars().take(48).collect();
    for re in res {
        if let Some(cap) = re.captures(&head) {
            let raw_match = cap[1].trim().to_string();
            if estimate_age_days(&raw_match).is_some() {
                return Some(raw_match);
            }
        }
    }
    None
}

fn extract_quoted_phrases(query: &str) -> Vec<String> {
    static QUOTE_RE: OnceLock<Regex> = OnceLock::new();
    let re = QUOTE_RE.get_or_init(|| Regex::new(r#""([^"]{2,})""#).unwrap());
    let mut phrases = Vec::new();
    for cap in re.captures_iter(query) {
        let p = cap[1].trim().to_lowercase();
        if !p.is_empty() {
            phrases.push(p);
        }
    }
    phrases
}

fn text_contains_term(haystack: &str, term: &str) -> bool {
    if term.chars().count() <= 2 && term.chars().all(|c| c.is_ascii_digit()) {

        haystack
            .split(|c: char| !c.is_alphanumeric())
            .any(|tok| tok == term)
    } else if term.contains('-') {
        let spaced = term.replace('-', " ");
        haystack.contains(term) || haystack.contains(&spaced)
    } else {
        haystack.contains(term)
    }
}

pub fn rank_and_deduplicate_sources(
    raw: Vec<SearchSource>,
    query: &str,
    max_results: usize,
) -> Vec<SearchSource> {
    if raw.is_empty() {
        return raw;
    }

    let stopwords: HashSet<&str> = [
        "the", "a", "an", "and", "or", "in", "on", "at", "to", "for", "of", "with", "by", "is",
        "are", "was", "were", "be", "been", "being", "what", "how", "when", "where", "why",
        "who", "which", "about", "from", "that", "this", "these", "those", "it", "its", "as",
        "into", "do", "does", "did",
        "and", "but", "or", "yes", "in", "on", "about", "by", "with", "from", "until", "for",
        "out", "under", "over", "at", "without", "to", "near", "how", "what", "where", "when",
        "who", "so", "if", "not", "neither", "this", "these", "that", "those", "all", "which",
    ]
    .into_iter()
    .collect();

    let query_lower = query.to_lowercase();
    let quoted_phrases = extract_quoted_phrases(query);
    let mut seen_terms = HashSet::new();
    let mut query_terms: Vec<String> = Vec::new();
    for raw_tok in query_lower.split(|c: char| !c.is_alphanumeric() && c != '-' && c != '.') {
        let tok = raw_tok.trim_matches(|c: char| !c.is_alphanumeric());
        if tok.is_empty()
            || stopwords.contains(tok)
            || (tok.chars().count() <= 1 && !tok.chars().any(|c| c.is_ascii_digit()))
        {
            continue;
        }
        if seen_terms.insert(tok.to_string()) {
            query_terms.push(tok.to_string());
        }
    }

    let mut url_seen = HashSet::new();
    let mut deduped: Vec<SearchSource> = Vec::with_capacity(raw.len());
    for mut s in raw {
        let norm_url = normalize_url_for_dedup(&s.url);
        if norm_url.is_empty() || !url_seen.insert(norm_url) {
            continue;
        }
        if s.date.as_deref().map(|d| d.trim().is_empty()).unwrap_or(true) {
            if let Some(found_date) = extract_leading_date_from_snippet(&s.snippet) {
                s.date = Some(found_date);
            }
        } else if let Some(ref d) = s.date {
            s.date = Some(truncate_utf8_chars(d.trim(), 24));
        }
        deduped.push(s);
    }

    let total_terms = query_terms.len();

    struct ScoredItem {
        source: SearchSource,
        total_score: i32,
        matched_terms: usize,
    }

    let mut scored: Vec<ScoredItem> = deduped
        .into_iter()
        .map(|s| {
            let title_l = s.title.to_lowercase();
            let snippet_l = s.snippet.to_lowercase();
            let url_l = s.url.to_lowercase();

            let mut rel_score = 0i32;
            let mut matched_terms = 0usize;

            for term in &query_terms {
                let in_title = text_contains_term(&title_l, term);
                let in_snippet = text_contains_term(&snippet_l, term);
                let in_url = text_contains_term(&url_l, term);

                if in_title {
                    rel_score += 14;
                }
                if in_snippet {
                    rel_score += 6;
                }
                if in_url {
                    rel_score += 4;
                }
                if in_title || in_snippet || in_url {
                    matched_terms += 1;
                }
            }

            if total_terms > 0 {
                let coverage = matched_terms as f64 / total_terms as f64;
                rel_score += (coverage * 48.0).round() as i32;
                if total_terms >= 2 && matched_terms == total_terms {
                    rel_score += 16;
                }
            }

            if query_terms.len() >= 2 {
                for pair in query_terms.windows(2) {
                    let phrase = format!("{} {}", pair[0], pair[1]);
                    if title_l.contains(&phrase) {
                        rel_score += 18;
                    } else if snippet_l.contains(&phrase) {
                        rel_score += 10;
                    }
                }
            }

            for qp in &quoted_phrases {
                if title_l.contains(qp) || snippet_l.contains(qp) {
                    rel_score += 30;
                }
            }

            if let Some(ps) = s.provider_score {
                if ps.is_finite() && ps > 0.0 {
                    rel_score += (ps.clamp(0.0, 2.0) * 25.0) as i32;
                }
            }

            let freshness_boost = if rel_score > 0 {
                match s.date.as_deref().and_then(estimate_age_days) {
                    Some(days) if days <= 7 => 24,
                    Some(days) if days <= 30 => 16,
                    Some(days) if days <= 180 => 9,
                    Some(days) if days <= 365 => 4,
                    _ => 0,
                }
            } else {
                0
            };

            ScoredItem {
                source: s,
                total_score: rel_score + freshness_boost,
                matched_terms,
            }
        })
        .collect();

    if total_terms >= 2 {
        let min_hits = if total_terms >= 3 { 2 } else { 1 };
        scored.retain(|item| {
            item.matched_terms >= min_hits
                || (item.source.provider_score.unwrap_or(0.0) >= 0.5 && item.matched_terms >= 1)
        });
    } else if total_terms == 1 {
        scored.retain(|item| {
            item.matched_terms >= 1 || item.source.provider_score.unwrap_or(0.0) >= 0.3
        });
    }

    scored.sort_by(|a, b| b.total_score.cmp(&a.total_score));

    let mut domain_counts: HashMap<String, usize> = HashMap::new();
    let mut result = Vec::with_capacity(max_results.min(scored.len()));
    for item in scored {
        let host = extract_host(&item.source.url);
        let count = domain_counts.entry(host).or_insert(0);
        if *count >= 3 {
            continue;
        }
        *count += 1;
        result.push(item.source);
        if result.len() >= max_results {
            break;
        }
    }

    result
}

pub fn format_search_results_for_llm(
    query: &str,
    sources: &[SearchSource],
    char_budget: usize,
) -> String {
    if sources.is_empty() {
        return format!(
            "No relevant results found for \"{}\". Stop retrying this search and tell the user concisely that the information could not be found.",
            query
        );
    }

    let mut out = format!("Web search results for \"{}\":\n\n", query);
    let budget = char_budget.max(1500);

    for (i, s) in sources.iter().enumerate() {
        let mut entry = format!("[{}]: {}\n", i + 1, s.title);
        if let Some(ref d) = s.date {
            let dt = d.trim();
            if !dt.is_empty() {
                entry.push_str(&format!("Date: {}\n", dt));
            }
        }
        entry.push_str(&format!("URL: {}\nSnippet: {}\n\n", s.url, s.snippet));

        if i > 0 && out.chars().count() + entry.chars().count() > budget {
            break;
        }
        out.push_str(&entry);
    }

    out
}

fn is_ddg_captcha_or_blocked(status: StatusCode, body: &str) -> bool {
    if status == StatusCode::ACCEPTED
        || status == StatusCode::FORBIDDEN
        || status == StatusCode::TOO_MANY_REQUESTS
        || !status.is_success()
    {
        return true;
    }
    body.contains("anomaly-modal")
        || body.contains("bots use DuckDuckGo")
        || body.contains("cc=botnet")
}

fn parse_ddg_html_page(html_text: &str) -> (Vec<SearchSource>, Option<Vec<(String, String)>>) {
    let doc = Html::parse_document(html_text);
    let result_sel = Selector::parse(".result, .web-result").unwrap();
    let link_sel = Selector::parse("a.result__a").unwrap();
    let snippet_sel = Selector::parse(".result__snippet").unwrap();
    let timestamp_sel = Selector::parse(".result__timestamp").unwrap();

    let mut out = Vec::new();

    for el in doc.select(&result_sel) {
        let el_class = el.value().attr("class").unwrap_or("");
        if el_class.contains("result--ad") {
            continue;
        }

        let Some(link_el) = el.select(&link_sel).next() else {
            continue;
        };

        let title = clean_ws(&link_el.text().collect::<Vec<_>>().join(" "));
        let raw_href = link_el.value().attr("href").unwrap_or_default();
        let Some(target_url) = resolve_ddg_href(raw_href) else {
            continue;
        };

        if title.is_empty() {
            continue;
        }

        let snippet = el
            .select(&snippet_sel)
            .next()
            .map(|s| clean_ws(&s.text().collect::<Vec<_>>().join(" ")))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "No snippet available.".to_string());

        let date = el
            .select(&timestamp_sel)
            .next()
            .map(|d| clean_ws(&d.text().collect::<Vec<_>>().join(" ")))
            .filter(|d| !d.is_empty());

        out.push(SearchSource {
            title,
            url: target_url,
            snippet: truncate_utf8_chars(&snippet, 420),
            date,
            provider_score: None,
        });
    }

    let mut next_form: Option<Vec<(String, String)>> = None;
    if let (Ok(form_sel), Ok(input_sel)) = (Selector::parse("form"), Selector::parse("input")) {
        for form in doc.select(&form_sel) {
            let mut fields: Vec<(String, String)> = Vec::new();
            let mut has_s = false;
            let mut has_dc_or_next = false;
            for inp in form.select(&input_sel) {
                if let Some(name) = inp.value().attr("name") {
                    let val = inp.value().attr("value").unwrap_or("").to_string();
                    if name == "s" && !val.is_empty() {
                        has_s = true;
                    }
                    if name == "dc" || name == "nextParams" || name == "vqd" {
                        has_dc_or_next = true;
                    }
                    fields.push((name.to_string(), val));
                }
            }
            if has_s && has_dc_or_next {
                next_form = Some(fields);
                break;
            }
        }
    }

    (out, next_form)
}

static DDG_COOLDOWN_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
static HEADLESS_BROWSER_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
static BING_COOKIES: Mutex<Option<(String, Instant)>> = Mutex::new(None);
static PROFILE_SEQ: AtomicU64 = AtomicU64::new(1);

const BING_COOKIE_TTL: Duration = Duration::from_secs(20 * 60);

fn is_ddg_in_cooldown() -> bool {
    let Ok(mut guard) = DDG_COOLDOWN_UNTIL.lock() else {
        return false;
    };
    if let Some(until) = *guard {
        if Instant::now() < until {
            return true;
        }
        *guard = None;
    }
    false
}

fn trip_ddg_cooldown() {
    if let Ok(mut guard) = DDG_COOLDOWN_UNTIL.lock() {
        *guard = Some(Instant::now() + Duration::from_secs(90));
    }
}

fn resolve_headless_browser() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<PathBuf> = vec![
            PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
            PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
            PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
        ];
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let base = PathBuf::from(local_app);
            candidates.push(base.join(r"Google\Chrome\Application\chrome.exe"));
            candidates.push(base.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"));
        }
        for path in candidates {
            if path.is_file() {
                return Some(path);
            }
        }
        None
    }

    #[cfg(target_os = "macos")]
    {
        let candidates = [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ];
        for cand in candidates {
            let path = PathBuf::from(cand);
            if path.is_file() {
                return Some(path);
            }
        }
        None
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let bins = [
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
            "brave-browser",
        ];
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                for bin in &bins {
                    let cand = dir.join(bin);
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
        }
        for bin in &bins {
            let cand = PathBuf::from("/usr/bin").join(bin);
            if cand.is_file() {
                return Some(cand);
            }
        }
        None
    }
}

fn find_headless_browser() -> Option<&'static PathBuf> {
    HEADLESS_BROWSER_PATH
        .get_or_init(resolve_headless_browser)
        .as_ref()
}

struct TempProfileDir(PathBuf);

impl Drop for TempProfileDir {
    fn drop(&mut self) {
        for _ in 0..3 {
            if !self.0.exists() || std::fs::remove_dir_all(&self.0).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}

async fn run_headless_dump_dom(browser_path: &Path, target_url: &str) -> Result<String, String> {
    let seq = PROFILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let profile_path =
        std::env::temp_dir().join(format!("smills_headless_{}_{}", std::process::id(), seq));
    let _ = std::fs::create_dir_all(&profile_path);
    let _profile_guard = TempProfileDir(profile_path.clone());

    let mut cmd = tokio::process::Command::new(browser_path);
    cmd.arg("--headless=new")
        .arg("--dump-dom")
        .arg("--disable-gpu")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-extensions")
        .arg("--disable-background-networking")
        .arg("--disable-sync")
        .arg("--metrics-recording-only")
        .arg("--js-flags=--max-old-space-size=128")
        .arg("--virtual-time-budget=3500")
        .arg(format!("--user-data-dir={}", profile_path.display()))
        .arg(format!("--user-agent={}", USER_AGENT))
        .arg(target_url)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    #[cfg(windows)]
    cmd.creation_flags(0x08000000);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Headless browser spawn error: {e}"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Headless browser stdout missing".to_string())?;

    let io_fut = async {
        let mut buf = Vec::with_capacity(64 * 1024);
        let read_res = stdout.read_to_end(&mut buf).await;
        let wait_res = child.wait().await;
        (read_res, wait_res, buf)
    };

    match tokio::time::timeout(Duration::from_secs(9), io_fut).await {
        Ok((Ok(_), Ok(status), buf)) => {
            let html = String::from_utf8_lossy(&buf).into_owned();
            if html.trim().is_empty() && !status.success() {
                Err(format!("Headless browser exited with status {}", status))
            } else {
                Ok(html)
            }
        }
        Ok((Ok(_), Err(e), _)) => Err(format!("Headless browser wait error: {e}")),
        Ok((Err(e), _, _)) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err(format!("Headless browser read error: {e}"))
        }
        Err(_) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err("Headless browser timed out (9s)".to_string())
        }
    }
}

fn collect_cookie_header(headers: &header::HeaderMap) -> Option<String> {
    let mut pairs = Vec::new();
    for val in headers.get_all(header::SET_COOKIE) {
        if let Ok(s) = val.to_str() {
            if let Some(pair) = s.split(';').next() {
                let p = pair.trim();
                if p.contains('=') {
                    pairs.push(p.to_string());
                }
            }
        }
    }
    if pairs.is_empty() {
        None
    } else {
        Some(pairs.join("; "))
    }
}

fn get_cached_bing_cookies() -> Option<String> {
    let Ok(mut guard) = BING_COOKIES.lock() else {
        return None;
    };
    if let Some((ref cookies, ts)) = *guard {
        if ts.elapsed() < BING_COOKIE_TTL {
            return Some(cookies.clone());
        }
        *guard = None;
    }
    None
}

fn clear_bing_cookies() {
    if let Ok(mut guard) = BING_COOKIES.lock() {
        *guard = None;
    }
}

async fn bootstrap_bing_cookies(client: &Client, accept_lang: &str) -> Result<String, String> {
    let resp = client
        .get("https://www.bing.com/")
        .header(header::USER_AGENT, USER_AGENT)
        .header(
            header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8",
        )
        .header(header::ACCEPT_LANGUAGE, accept_lang)
        .header(header::UPGRADE_INSECURE_REQUESTS, "1")
        .header("Sec-Fetch-Dest", "document")
        .header("Sec-Fetch-Mode", "navigate")
        .header("Sec-Fetch-Site", "none")
        .header("Sec-Fetch-User", "?1")
        .send()
        .await
        .map_err(|e| format!("Bing cookie bootstrap error: {e}"))?;

    let cookie_str = collect_cookie_header(resp.headers()).unwrap_or_default();
    if !cookie_str.is_empty() {
        if let Ok(mut guard) = BING_COOKIES.lock() {
            *guard = Some((cookie_str.clone(), Instant::now()));
        }
    }
    Ok(cookie_str)
}

fn decode_bing_href(raw_href: &str) -> Option<String> {
    let href = raw_href.trim();
    if href.is_empty() || href.contains("bing.com/aclick") {
        return None;
    }

    if href.contains("bing.com/ck/a") {
        let full = if href.starts_with("//") {
            format!("https:{}", href)
        } else if href.starts_with('/') {
            format!("https://www.bing.com{}", href)
        } else {
            href.to_string()
        };

        if let Ok(parsed) = url::Url::parse(&full) {
            for (k, v) in parsed.query_pairs() {
                if k == "u" {
                    let encoded = v.trim();
                    let payload = encoded.strip_prefix("a1").unwrap_or(encoded);
                    let decoded_bytes = general_purpose::URL_SAFE_NO_PAD
                        .decode(payload)
                        .or_else(|_| general_purpose::URL_SAFE.decode(payload))
                        .ok()?;
                    let target = String::from_utf8(decoded_bytes).ok()?;
                    let target = target.trim().to_string();
                    if (target.starts_with("http://") || target.starts_with("https://"))
                        && !target.contains("bing.com/aclick")
                        && !target.contains("bing.com/ck/a")
                    {
                        return Some(target);
                    }
                    return None;
                }
            }
        }
        return None;
    }

    if (href.starts_with("http://") || href.starts_with("https://"))
        && !href.contains("bing.com/ck/a")
        && !href.contains("bing.com/aclick")
    {
        return Some(href.to_string());
    }

    None
}

fn parse_bing_html_page(html_text: &str) -> Vec<SearchSource> {
    let doc = Html::parse_document(html_text);
    let algo_sel = Selector::parse("li.b_algo").unwrap();
    let link_sel = Selector::parse("h2 a").unwrap();
    let snippet_sel =
        Selector::parse(".b_caption p, p.b_lineclamp2, p.b_lineclamp3, p.b_lineclamp4, .b_algoSlug")
            .unwrap();
    let date_sel = Selector::parse(".news_dt").unwrap();

    let mut out = Vec::new();
    for el in doc.select(&algo_sel) {
        let Some(link_el) = el.select(&link_sel).next() else {
            continue;
        };
        let title = clean_ws(&link_el.text().collect::<Vec<_>>().join(" "));
        let raw_href = link_el.value().attr("href").unwrap_or_default();
        let Some(url) = decode_bing_href(raw_href) else {
            continue;
        };
        if title.is_empty() {
            continue;
        }

        let snippet = el
            .select(&snippet_sel)
            .next()
            .map(|s| clean_ws(&s.text().collect::<Vec<_>>().join(" ")))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "No snippet available.".to_string());

        let date = el
            .select(&date_sel)
            .next()
            .map(|d| clean_ws(&d.text().collect::<Vec<_>>().join(" ")))
            .filter(|d| !d.is_empty());

        out.push(SearchSource {
            title,
            url,
            snippet: truncate_utf8_chars(&snippet, 420),
            date,
            provider_score: None,
        });
    }
    out
}

async fn send_bing_search_req(
    client: &Client,
    query: &str,
    cookie_header: &str,
    accept_lang: &str,
) -> Result<Vec<SearchSource>, String> {
    let mut req = client
        .get("https://www.bing.com/search")
        .query(&[("q", query), ("count", "30"), ("first", "1")])
        .header(header::USER_AGENT, USER_AGENT)
        .header(
            header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8",
        )
        .header(header::ACCEPT_LANGUAGE, accept_lang)
        .header(header::REFERER, "https://www.bing.com/")
        .header(header::UPGRADE_INSECURE_REQUESTS, "1")
        .header("Sec-Fetch-Dest", "document")
        .header("Sec-Fetch-Mode", "navigate")
        .header("Sec-Fetch-Site", "same-origin")
        .header("Sec-Fetch-User", "?1");
    if !cookie_header.trim().is_empty() {
        req = req.header(header::COOKIE, cookie_header.trim());
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Bing HTTP error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Bing HTTP {}", resp.status().as_u16()));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Bing read error: {e}"))?;
    Ok(parse_bing_html_page(&body))
}

async fn search_bing_with_cookies(query: &str, accept_lang: &str) -> Result<Vec<SearchSource>, String> {
    let run_with_client = |client: Client| async move {
        let cookies = match get_cached_bing_cookies() {
            Some(c) => c,
            None => bootstrap_bing_cookies(&client, accept_lang).await?,
        };

        let first_raw = send_bing_search_req(&client, query, &cookies, accept_lang).await?;
        let first_ranked = rank_and_deduplicate_sources(first_raw, query, MAX_SEARCH_RESULTS);
        if !first_ranked.is_empty() {
            return Ok(first_ranked);
        }

        clear_bing_cookies();
        let fresh_cookies = bootstrap_bing_cookies(&client, accept_lang).await?;
        let retry_raw = send_bing_search_req(&client, query, &fresh_cookies, accept_lang).await?;
        Ok(rank_and_deduplicate_sources(
            retry_raw,
            query,
            MAX_SEARCH_RESULTS,
        ))
    };

    match run_with_client(crate::http_pool::rest_client().clone()).await {
        Ok(res) => Ok(res),
        Err(first_err) => {

            match run_with_client(direct_no_proxy_client().clone()).await {
                Ok(res) => Ok(res),
                Err(_) => Err(first_err),
            }
        }
    }
}

async fn search_ddg_http_first(query: &str, accept_lang: &str) -> Result<Vec<SearchSource>, String> {
    let resp = send_with_no_proxy_fallback(|c| {
        c.post("https://html.duckduckgo.com/html/")
            .header(header::USER_AGENT, USER_AGENT)
            .header(header::ACCEPT, "text/html,application/xhtml+xml")
            .header(header::ACCEPT_LANGUAGE, accept_lang)
            .header(header::ORIGIN, "https://html.duckduckgo.com")
            .header(header::REFERER, "https://html.duckduckgo.com/")
            .form(&[("q", query), ("kl", "")])
    })
    .await
    .map_err(|e| format!("DDG HTTP error: {e}"))?;

    let status = resp.status();
    let body = read_limited_body_text(resp, MAX_FETCH_BODY_BYTES).await?;
    if is_ddg_captcha_or_blocked(status, &body) {
        return Err("DDG HTTP captcha/blocked".to_string());
    }
    let (raw_sources, _) = parse_ddg_html_page(&body);
    let ranked = rank_and_deduplicate_sources(raw_sources, query, MAX_SEARCH_RESULTS);
    if ranked.is_empty() {
        return Err("DDG HTTP: 0".to_string());
    }
    Ok(ranked)
}

async fn search_duckduckgo(query: &str) -> Result<Vec<SearchSource>, String> {
    let clean_query = query.trim();
    let accept_lang = if has_cyrillic(clean_query) {
        "ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7"
    } else {
        "en-US,en;q=0.9"
    };

    let mut notes = Vec::new();

    if !is_ddg_in_cooldown() {
        match search_ddg_http_first(clean_query, accept_lang).await {
            Ok(ranked) => return Ok(ranked),
            Err(e) => {
                if e.contains("captcha") {
                    trip_ddg_cooldown();
                }
                notes.push(e);
            }
        }
    }

    let browser_path = find_headless_browser();

    if let Some(browser) = browser_path {
        if !is_ddg_in_cooldown() {
            if let Ok(mut ddg_url) = url::Url::parse("https://html.duckduckgo.com/html/") {
                ddg_url.query_pairs_mut().append_pair("q", clean_query);
                match run_headless_dump_dom(browser, ddg_url.as_str()).await {
                    Ok(dom) => {
                        if is_ddg_captcha_or_blocked(StatusCode::OK, &dom) {
                            trip_ddg_cooldown();
                            notes.push("DDG headless captcha".to_string());
                        } else {
                            let (raw_sources, _) = parse_ddg_html_page(&dom);
                            let ranked = rank_and_deduplicate_sources(
                                raw_sources,
                                clean_query,
                                MAX_SEARCH_RESULTS,
                            );
                            if !ranked.is_empty() {
                                return Ok(ranked);
                            }
                            notes.push("DDG headless: 0".to_string());
                        }
                    }
                    Err(e) => notes.push(e),
                }
            }
        } else {
            notes.push("DDG cooldown active".to_string());
        }
    } else {
        notes.push("No system browser found".to_string());
    }

    match search_bing_with_cookies(clean_query, accept_lang).await {
        Ok(ranked) if !ranked.is_empty() => return Ok(ranked),
        Ok(_) => notes.push("Bing reqwest: 0".to_string()),
        Err(e) => notes.push(e),
    }

    if let Some(browser) = browser_path {
        if let Ok(mut bing_url) = url::Url::parse("https://www.bing.com/search") {
            bing_url
                .query_pairs_mut()
                .append_pair("q", clean_query)
                .append_pair("count", "30");
            match run_headless_dump_dom(browser, bing_url.as_str()).await {
                Ok(dom) => {
                    let raw = parse_bing_html_page(&dom);
                    let ranked =
                        rank_and_deduplicate_sources(raw, clean_query, MAX_SEARCH_RESULTS);
                    if !ranked.is_empty() {
                        return Ok(ranked);
                    }
                    notes.push("Bing headless: 0".to_string());
                }
                Err(e) => notes.push(e),
            }
        }
    }

    Err(format!("No relevant results found ({})", notes.join("; ")))
}

#[derive(Debug, Deserialize)]
struct SearxRawItem {
    title: Option<String>,
    url: Option<String>,
    content: Option<String>,
    #[serde(rename = "publishedDate")]
    published_date: Option<String>,
    pubdate: Option<String>,
    score: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct SearxRawResponse {
    results: Option<Vec<SearxRawItem>>,
}

async fn fetch_searxng_page(
    base_url: &str,
    token: &str,
    query: &str,
    pageno: u32,
) -> Result<Vec<SearchSource>, String> {
    let endpoint = format!("{}/search", base_url.trim_end_matches('/'));
    let page_str = pageno.to_string();

    let resp = send_with_no_proxy_fallback(|c| {
        let mut req = c
            .get(&endpoint)
            .query(&[
                ("q", query),
                ("format", "json"),
                ("categories", "general,news"),
                ("language", "all"),
                ("pageno", page_str.as_str()),
            ])
            .header(header::ACCEPT, "application/json")
            .header(header::USER_AGENT, "Smills/1.0");
        if !token.trim().is_empty() {
            req = req.bearer_auth(token.trim());
        }
        req
    })
    .await
    .map_err(|e| format!("Failed to reach SearXNG instance: {e}"))?;

    let status = resp.status();
    if status == StatusCode::FORBIDDEN {
        return Err(
            "SearXNG returned HTTP 403 Forbidden. JSON API (format=json) may be disabled on this instance."
                .to_string(),
        );
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(format!(
            "SearXNG returned HTTP {}: {}",
            status.as_u16(),
            truncate_utf8_chars(&body, 180)
        ));
    }

    let parsed: SearxRawResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid SearXNG JSON response: {e}"))?;

    let mut out = Vec::new();
    for item in parsed.results.unwrap_or_default() {
        let title = item.title.unwrap_or_default().trim().to_string();
        let url = item.url.unwrap_or_default().trim().to_string();
        let snippet = item.content.unwrap_or_default().trim().to_string();
        if title.is_empty() || (!url.starts_with("http://") && !url.starts_with("https://")) {
            continue;
        }
        let date = item
            .published_date
            .or(item.pubdate)
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());

        out.push(SearchSource {
            title,
            url,
            snippet: if snippet.is_empty() {
                "No snippet available.".to_string()
            } else {
                truncate_utf8_chars(&clean_ws(&snippet), 420)
            },
            date,
            provider_score: item.score,
        });
    }
    Ok(out)
}

async fn search_searxng(query: &str, cfg: &WebSearchConfig) -> Result<Vec<SearchSource>, String> {
    let base_url = cfg.searxng_url.trim();
    if base_url.is_empty() {
        return Err(
            "SearXNG URL is not configured. Add your instance URL in Settings -> General -> Web Search."
                .to_string(),
        );
    }

    let mut results = fetch_searxng_page(base_url, &cfg.searxng_token, query, 1).await?;
    if results.len() < 25 {
        if let Ok(page2) = fetch_searxng_page(base_url, &cfg.searxng_token, query, 2).await {
            results.extend(page2);
        }
    }
    Ok(results)
}

#[derive(Debug, Deserialize)]
struct TavilyItem {
    title: Option<String>,
    url: Option<String>,
    content: Option<String>,
    published_date: Option<String>,
    score: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct TavilyResponse {
    results: Option<Vec<TavilyItem>>,
}

async fn search_tavily(query: &str, cfg: &WebSearchConfig) -> Result<Vec<SearchSource>, String> {
    let api_key = cfg
        .api_keys
        .get("tavily")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "Tavily API key is missing. Add your key in Settings -> General -> Web Search."
                .to_string()
        })?;

    let payload = serde_json::json!({
        "query": query,
        "search_depth": "basic",
        "max_results": 20,
        "include_answer": false,
        "include_raw_content": false
    });

    let resp = send_with_no_proxy_fallback(|c| {
        c.post("https://api.tavily.com/search")
            .bearer_auth(api_key)
            .json(&payload)
    })
    .await
    .map_err(|e| format!("Tavily network error: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err("Tavily rejected your API key (401/403). Check your key in Settings -> General.".to_string());
        }
        return Err(format!(
            "Tavily API error ({}): {}",
            status.as_u16(),
            truncate_utf8_chars(&body, 200)
        ));
    }

    let parsed: TavilyResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Tavily response: {e}"))?;

    let mut out = Vec::new();
    for item in parsed.results.unwrap_or_default() {
        let title = item.title.unwrap_or_default().trim().to_string();
        let url = item.url.unwrap_or_default().trim().to_string();
        let snippet = item.content.unwrap_or_default().trim().to_string();
        if title.is_empty() || (!url.starts_with("http://") && !url.starts_with("https://")) {
            continue;
        }
        out.push(SearchSource {
            title,
            url,
            snippet: if snippet.is_empty() {
                "No snippet available.".to_string()
            } else {
                truncate_utf8_chars(&clean_ws(&snippet), 450)
            },
            date: item
                .published_date
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty()),
            provider_score: item.score,
        });
    }
    Ok(out)
}

#[derive(Debug, Deserialize)]
struct ExaItem {
    title: Option<String>,
    url: Option<String>,
    #[serde(rename = "publishedDate")]
    published_date: Option<String>,
    highlights: Option<Vec<String>>,
    summary: Option<String>,
    text: Option<String>,
    score: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct ExaResponse {
    results: Option<Vec<ExaItem>>,
}

async fn search_exa(query: &str, cfg: &WebSearchConfig) -> Result<Vec<SearchSource>, String> {
    let api_key = cfg
        .api_keys
        .get("exa")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "Exa API key is missing. Add your key in Settings -> General -> Web Search.".to_string()
        })?;

    let payload = serde_json::json!({
        "query": query,
        "type": "auto",
        "numResults": 40,
        "contents": {
            "highlights": {
                "maxCharacters": 500
            }
        }
    });

    let resp = send_with_no_proxy_fallback(|c| {
        c.post("https://api.exa.ai/search")
            .header("x-api-key", api_key)
            .json(&payload)
    })
    .await
    .map_err(|e| format!("Exa network error: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err("Exa rejected your API key (401/403). Check your key in Settings -> General.".to_string());
        }
        return Err(format!(
            "Exa API error ({}): {}",
            status.as_u16(),
            truncate_utf8_chars(&body, 200)
        ));
    }

    let parsed: ExaResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Exa response: {e}"))?;

    let mut out = Vec::new();
    for item in parsed.results.unwrap_or_default() {
        let url = item.url.unwrap_or_default().trim().to_string();
        if !url.starts_with("http://") && !url.starts_with("https://") {
            continue;
        }
        let title = item
            .title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| format_display_url(&url));

        let snippet_raw = if let Some(hs) = item.highlights {
            let joined = hs
                .into_iter()
                .map(|h| clean_ws(&h))
                .filter(|h| !h.is_empty())
                .collect::<Vec<_>>()
                .join(" ... ");
            if !joined.is_empty() {
                joined
            } else {
                item.summary.or(item.text).unwrap_or_default()
            }
        } else {
            item.summary.or(item.text).unwrap_or_default()
        };

        let snippet = clean_ws(&snippet_raw);
        out.push(SearchSource {
            title,
            url,
            snippet: if snippet.is_empty() {
                "No snippet available.".to_string()
            } else {
                truncate_utf8_chars(&snippet, 480)
            },
            date: item
                .published_date
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty()),
            provider_score: item.score,
        });
    }
    Ok(out)
}

#[derive(Debug, Deserialize)]
struct SerperAnswerBox {
    title: Option<String>,
    answer: Option<String>,
    snippet: Option<String>,
    link: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SerperKnowledgeGraph {
    title: Option<String>,
    description: Option<String>,
    website: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SerperOrganicItem {
    title: Option<String>,
    link: Option<String>,
    snippet: Option<String>,
    date: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SerperResponse {
    #[serde(rename = "answerBox")]
    answer_box: Option<SerperAnswerBox>,
    #[serde(rename = "knowledgeGraph")]
    knowledge_graph: Option<SerperKnowledgeGraph>,
    organic: Option<Vec<SerperOrganicItem>>,
}

async fn search_serper(query: &str, cfg: &WebSearchConfig) -> Result<Vec<SearchSource>, String> {
    let api_key = cfg
        .api_keys
        .get("serper")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "Serper API key is missing. Add your key in Settings -> General -> Web Search."
                .to_string()
        })?;

    let hl = if has_cyrillic(query) { "ru" } else { "en" };
    let payload = serde_json::json!({
        "q": query,
        "num": 40,
        "hl": hl
    });

    let resp = send_with_no_proxy_fallback(|c| {
        c.post("https://google.serper.dev/search")
            .header("X-API-KEY", api_key)
            .json(&payload)
    })
    .await
    .map_err(|e| format!("Serper network error: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err("Serper rejected your API key (401/403). Check your key in Settings -> General.".to_string());
        }
        return Err(format!(
            "Serper API error ({}): {}",
            status.as_u16(),
            truncate_utf8_chars(&body, 200)
        ));
    }

    let parsed: SerperResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Serper response: {e}"))?;

    let mut out = Vec::new();

    if let Some(ab) = parsed.answer_box {
        let link = ab.link.unwrap_or_default().trim().to_string();
        let text = ab.answer.or(ab.snippet).unwrap_or_default();
        let text = clean_ws(&text);
        if (link.starts_with("http://") || link.starts_with("https://")) && !text.is_empty() {
            out.push(SearchSource {
                title: ab
                    .title
                    .map(|t| t.trim().to_string())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| "Answer".to_string()),
                url: link,
                snippet: truncate_utf8_chars(&text, 450),
                date: None,
                provider_score: Some(1.0),
            });
        }
    }

    if let Some(kg) = parsed.knowledge_graph {
        let site = kg.website.unwrap_or_default().trim().to_string();
        let desc = clean_ws(&kg.description.unwrap_or_default());
        if (site.starts_with("http://") || site.starts_with("https://")) && !desc.is_empty() {
            out.push(SearchSource {
                title: kg
                    .title
                    .map(|t| t.trim().to_string())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| format_display_url(&site)),
                url: site,
                snippet: truncate_utf8_chars(&desc, 450),
                date: None,
                provider_score: Some(0.95),
            });
        }
    }

    for item in parsed.organic.unwrap_or_default() {
        let title = item.title.unwrap_or_default().trim().to_string();
        let url = item.link.unwrap_or_default().trim().to_string();
        let snippet = clean_ws(&item.snippet.unwrap_or_default());
        if title.is_empty() || (!url.starts_with("http://") && !url.starts_with("https://")) {
            continue;
        }
        out.push(SearchSource {
            title,
            url,
            snippet: if snippet.is_empty() {
                "No snippet available.".to_string()
            } else {
                truncate_utf8_chars(&snippet, 450)
            },
            date: item
                .date
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty()),
            provider_score: None,
        });
    }

    Ok(out)
}

#[derive(Debug, Deserialize)]
struct JinaItem {
    title: Option<String>,
    url: Option<String>,
    description: Option<String>,
    content: Option<String>,
    date: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JinaResponse {
    data: Option<Vec<JinaItem>>,
}

async fn search_jina(query: &str, cfg: &WebSearchConfig) -> Result<Vec<SearchSource>, String> {
    let api_key = cfg
        .api_keys
        .get("jina")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "Jina API key is missing. Add your key in Settings -> General -> Web Search."
                .to_string()
        })?;

    let payload = serde_json::json!({
        "q": query,
        "num": 40
    });

    let resp = send_with_no_proxy_fallback(|c| {
        c.post("https://s.jina.ai/")
            .bearer_auth(api_key)
            .header(header::ACCEPT, "application/json")
            .header("X-Respond-With", "no-content")
            .json(&payload)
    })
    .await
    .map_err(|e| format!("Jina search network error: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err("Jina rejected your API key (401/403). Check your key in Settings -> General.".to_string());
        }
        return Err(format!(
            "Jina API error ({}): {}",
            status.as_u16(),
            truncate_utf8_chars(&body, 200)
        ));
    }

    let parsed: JinaResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Jina response: {e}"))?;

    let mut out = Vec::new();
    for item in parsed.data.unwrap_or_default() {
        let title = item.title.unwrap_or_default().trim().to_string();
        let url = item.url.unwrap_or_default().trim().to_string();
        let snippet_raw = item.description.or(item.content).unwrap_or_default();
        let snippet = clean_ws(&snippet_raw);
        if title.is_empty() || (!url.starts_with("http://") && !url.starts_with("https://")) {
            continue;
        }
        out.push(SearchSource {
            title,
            url,
            snippet: if snippet.is_empty() {
                "No snippet available.".to_string()
            } else {
                truncate_utf8_chars(&snippet, 450)
            },
            date: item
                .date
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty()),
            provider_score: None,
        });
    }
    Ok(out)
}

async fn run_provider_search(
    query: &str,
    cfg: &WebSearchConfig,
) -> Result<Vec<SearchSource>, String> {
    match cfg.provider {
        WebSearchProvider::Duckduckgo => search_duckduckgo(query).await,
        WebSearchProvider::Searxng => search_searxng(query, cfg).await,
        WebSearchProvider::Tavily => search_tavily(query, cfg).await,
        WebSearchProvider::Exa => search_exa(query, cfg).await,
        WebSearchProvider::Serper => search_serper(query, cfg).await,
        WebSearchProvider::Jina => search_jina(query, cfg).await,
    }
}

pub async fn execute_web_search_with_config(
    raw_query: &str,
    cfg: &WebSearchConfig,
    char_budget: usize,
) -> (Vec<SearchSource>, String) {
    if !cfg.enabled {
        return (
            vec![],
            "Web search is disabled in Settings -> General.".to_string(),
        );
    }

    let clean_query = raw_query.trim();
    if clean_query.is_empty() {
        return (vec![], "Empty search query.".to_string());
    }

    match run_provider_search(clean_query, cfg).await {
        Ok(raw_sources) => {
            let sources = rank_and_deduplicate_sources(raw_sources, clean_query, MAX_SEARCH_RESULTS);
            let llm_text = format_search_results_for_llm(clean_query, &sources, char_budget);
            (sources, llm_text)
        }
        Err(err) => (
            vec![],
            format!(
                "Search returned no relevant results for \"{}\" ({}). Stop retrying this search and answer the user concisely.",
                clean_query,
                truncate_utf8_chars(&err, 120)
            ),
        ),
    }
}

#[allow(dead_code)]
pub async fn execute_web_search(raw_query: &str) -> (Vec<SearchSource>, String) {
    execute_web_search_with_config(
        raw_query,
        &WebSearchConfig::default(),
        SINGLE_SEARCH_CHAR_BUDGET,
    )
    .await
}

const MAX_FETCH_BODY_BYTES: usize = 3 * 1024 * 1024;
const MAX_FETCH_REDIRECTS: usize = 5;

fn is_non_public_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_unspecified()
                || (a == 100 && (64..=127).contains(&b))
                || a == 0
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_non_public_ip(std::net::IpAddr::V4(v4));
            }
            let seg0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00
                || (seg0 & 0xffc0) == 0xfe80
        }
    }
}

async fn validate_public_url(raw: &str) -> Result<url::Url, String> {
    let parsed = url::Url::parse(raw.trim()).map_err(|_| "Invalid URL".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http:// and https:// URLs are allowed.".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URLs containing credentials are not allowed.".into());
    }
    let host = parsed.host_str().ok_or("URL missing host")?.to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".local") || host.ends_with(".internal") {
        return Err("Access to local/internal hosts is blocked.".into());
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<std::net::IpAddr>() {
        if is_non_public_ip(ip) {
            return Err("Access to private, loopback, or link-local IP addresses is blocked.".into());
        }
        return Ok(parsed);
    }
    let port = parsed.port_or_known_default().unwrap_or(80);
    let addrs = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|e| format!("DNS resolution failed for {host}: {e}"))?;
    let mut resolved_any = false;
    for sa in addrs {
        resolved_any = true;
        if is_non_public_ip(sa.ip()) {
            return Err("Access to private, loopback, or link-local IP addresses is blocked.".into());
        }
    }
    if !resolved_any {
        return Err("DNS returned no addresses.".into());
    }
    Ok(parsed)
}

fn has_sensitive_query_params(parsed: &url::Url) -> bool {
    parsed.query_pairs().any(|(k, _)| {
        let low = k.to_ascii_lowercase();
        matches!(low.as_str(), "token" | "key" | "api_key" | "apikey" | "auth" | "secret" | "sig" | "password")
    })
}

async fn read_limited_body_text(resp: Response, max_bytes: usize) -> Result<String, String> {
    use futures_util::StreamExt;
    if let Some(len) = resp.content_length() {
        if len as usize > max_bytes {
            return Err("Response body exceeds 3 MB limit".into());
        }
    }
    let mut stream = resp.bytes_stream();
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("Stream read error: {e}"))?;
        if buf.len() + chunk.len() > max_bytes {
            let take = max_bytes.saturating_sub(buf.len());
            buf.extend_from_slice(&chunk[..take]);
            break;
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

async fn fetch_via_jina_reader(target_url: &str, cfg: &WebSearchConfig) -> Result<String, String> {
    let reader_url = format!("https://r.jina.ai/{}", target_url);
    let jina_key = cfg
        .api_keys
        .get("jina")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let resp = send_fetch_with_no_proxy_fallback(|c| {
        let mut req = c
            .get(&reader_url)
            .header(header::ACCEPT, "text/plain")
            .header(header::USER_AGENT, USER_AGENT);
        if let Some(ref key) = jina_key {
            req = req.bearer_auth(key);
        }
        req
    })
    .await
    .map_err(|e| format!("Jina Reader network error: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Jina Reader returned HTTP {}", resp.status().as_u16()));
    }

    let text = tokio::time::timeout(
        Duration::from_secs(25),
        read_limited_body_text(resp, MAX_FETCH_BODY_BYTES),
    )
    .await
    .map_err(|_| "Timed out reading Jina Reader response".to_string())??;

    let cleaned = text.trim();
    if cleaned.chars().count() < 40 {
        return Err("Jina Reader returned empty content".to_string());
    }

    let truncated = truncate_utf8_chars(cleaned, WEB_FETCH_MAX_CHARS);
    Ok(format!(
        "Content of page {} (up to {} chars):\n\n{}\n\n---\nUse these facts to answer the user's question in their language.",
        target_url, WEB_FETCH_MAX_CHARS, truncated
    ))
}

fn extract_clean_html_blocks(raw_html: &str) -> (String, usize) {
    static JUNK_RES: OnceLock<[Regex; 10]> = OnceLock::new();
    let junk_res = JUNK_RES.get_or_init(|| {
        [
            Regex::new(r"(?is)<script[^>]*>.*?</script>").unwrap(),
            Regex::new(r"(?is)<style[^>]*>.*?</style>").unwrap(),
            Regex::new(r"(?is)<noscript[^>]*>.*?</noscript>").unwrap(),
            Regex::new(r"(?is)<svg[^>]*>.*?</svg>").unwrap(),
            Regex::new(r"(?is)<nav[^>]*>.*?</nav>").unwrap(),
            Regex::new(r"(?is)<footer[^>]*>.*?</footer>").unwrap(),
            Regex::new(r"(?is)<header[^>]*>.*?</header>").unwrap(),
            Regex::new(r"(?is)<aside[^>]*>.*?</aside>").unwrap(),
            Regex::new(r"(?is)<form[^>]*>.*?</form>").unwrap(),
            Regex::new(r"(?is)<iframe[^>]*>.*?</iframe>").unwrap(),
        ]
    });

    let mut cleaned_html = raw_html.to_string();
    for re in junk_res {
        cleaned_html = re.replace_all(&cleaned_html, " ").into_owned();
    }

    let doc = Html::parse_document(&cleaned_html);
    let mut blocks: Vec<String> = Vec::new();
    let mut total_chars = 0usize;
    let mut body_chars = 0usize;

    if let Ok(title_sel) = Selector::parse("title") {
        if let Some(el) = doc.select(&title_sel).next() {
            let t = clean_ws(&el.text().collect::<Vec<_>>().join(" "));
            if !t.is_empty() {
                blocks.push(format!("Title: {}", t));
                total_chars += t.chars().count();
            }
        }
    }

    if let Ok(meta_sel) =
        Selector::parse(r#"meta[name="description"], meta[property="og:description"]"#)
    {
        for m in doc.select(&meta_sel) {
            if let Some(c) = m.value().attr("content") {
                let clean = clean_ws(c);
                if clean.chars().count() >= 20 && !blocks.contains(&clean) {
                    total_chars += clean.chars().count();
                    blocks.push(format!("Summary: {}", clean));
                    break;
                }
            }
        }
    }

    let root_sel = Selector::parse("article, main, [role='main'], body").unwrap();
    if let Some(root) = doc.select(&root_sel).next() {
        if let Ok(content_sel) = Selector::parse("h1, h2, h3, p, li, tr") {
            let mut seen_lines = HashSet::new();
            for el in root.select(&content_sel) {
                let val = el.value();
                if val.attr("hidden").is_some() || matches!(val.attr("aria-hidden"), Some("true")) {
                    continue;
                }
                let class_id = format!(
                    "{} {}",
                    val.attr("class").unwrap_or(""),
                    val.attr("id").unwrap_or("")
                )
                .to_lowercase();
                if class_id.contains("cookie")
                    || class_id.contains("banner")
                    || class_id.contains("advert")
                    || class_id.contains("promo")
                    || class_id.contains("popup")
                    || class_id.contains("subscribe")
                {
                    continue;
                }

                let text = clean_ws(&el.text().collect::<Vec<_>>().join(" "));
                if text.chars().count() < 25 || !seen_lines.insert(text.clone()) {
                    continue;
                }

                let formatted = match val.name() {
                    "h1" | "h2" | "h3" => format!("\n## {}", text),
                    "li" => format!("- {}", text),
                    _ => text,
                };

                let len = formatted.chars().count();
                body_chars += len;
                total_chars += len;
                blocks.push(formatted);

                if total_chars >= WEB_FETCH_MAX_CHARS {
                    break;
                }
            }
        }
    }

    (blocks.join("\n"), body_chars)
}

pub async fn execute_web_fetch_with_config(target_url: &str, cfg: &WebSearchConfig) -> String {
    if !cfg.enabled {
        return "Web search is disabled in Settings -> General.".to_string();
    }

    let url_trimmed = target_url.trim();
    let mut current_url = match validate_public_url(url_trimmed).await {
        Ok(u) => u,
        Err(e) => return format!("Blocked or invalid URL \"{}\": {}", url_trimmed, e),
    };
    let initial_url = current_url.clone();

    let mut direct_resp: Option<Response> = None;
    for _hop in 0..=MAX_FETCH_REDIRECTS {
        let resp = match send_fetch_with_no_proxy_fallback(|c| {
            c.get(current_url.as_str())
                .header(header::ACCEPT, "text/html,application/xhtml+xml,text/plain;q=0.9,*/*;q=0.8")
                .header(header::ACCEPT_LANGUAGE, "en-US,en;q=0.9,ru;q=0.8")
        })
        .await
        {
            Ok(r) => r,
            Err(e) => return format!("Failed to fetch page {}: {}", url_trimmed, e),
        };

        if resp.status().is_redirection() {
            let Some(loc) = resp.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()) else {
                return format!("Redirect without Location header from {}", current_url);
            };
            let next_raw = match current_url.join(loc) {
                Ok(u) => u.to_string(),
                Err(_) => return format!("Invalid redirect URL from {}", current_url),
            };
            current_url = match validate_public_url(&next_raw).await {
                Ok(u) => u,
                Err(e) => return format!("Blocked redirect target: {}", e),
            };
            continue;
        }

        direct_resp = Some(resp);
        break;
    }

    let Some(resp) = direct_resp else {
        return format!("Too many redirects while fetching {}", url_trimmed);
    };

    let need_jina_fallback: bool;
    let mut direct_err_msg: Option<String> = None;

    let status = resp.status();
    if status == StatusCode::FORBIDDEN
        || status == StatusCode::TOO_MANY_REQUESTS
        || status == StatusCode::SERVICE_UNAVAILABLE
    {
        need_jina_fallback = true;
        direct_err_msg = Some(format!("HTTP {}", status.as_u16()));
    } else if !status.is_success() {
        return format!("Failed to open page {}: HTTP {}", url_trimmed, status);
    } else {
        let raw_html = match tokio::time::timeout(
            Duration::from_secs(25),
            read_limited_body_text(resp, MAX_FETCH_BODY_BYTES),
        )
        .await
        {
            Ok(Ok(t)) => t,
            _ => return format!("Timed out reading body from {}", url_trimmed),
        };
        let (full_text, body_chars) = extract_clean_html_blocks(&raw_html);
        if body_chars < 120 {
            need_jina_fallback = true;
        } else if !full_text.trim().is_empty() {
            let truncated_content = truncate_utf8_chars(&full_text, WEB_FETCH_MAX_CHARS);
            return format!(
                "Content of page {} (up to {} chars):\n\n{}\n\n---\nUse these facts to answer the user's question in their language.",
                url_trimmed, WEB_FETCH_MAX_CHARS, truncated_content
            );
        } else {
            need_jina_fallback = true;
        }
    }

    if need_jina_fallback && !has_sensitive_query_params(&initial_url) && !has_sensitive_query_params(&current_url) {
        if let Ok(jina_text) = fetch_via_jina_reader(current_url.as_str(), cfg).await {
            return jina_text;
        }
        if let Some(code) = direct_err_msg {
            return format!("Failed to open page {}: {}", url_trimmed, code);
        }
    } else if let Some(code) = direct_err_msg {
        return format!("Failed to open page {}: {}", url_trimmed, code);
    }

    format!("Page {} returned no readable text content.", url_trimmed)
}

#[allow(dead_code)]
pub async fn execute_web_fetch(target_url: &str) -> String {
    execute_web_fetch_with_config(target_url, &WebSearchConfig::default()).await
}

#[tauri::command]
pub async fn web_search_tool(
    state: State<'_, WebSearchState>,
    query: String,
    _num_results: Option<usize>,
) -> Result<Vec<SearchSource>, String> {
    let cfg = state.get_config();
    let (sources, err) =
        execute_web_search_with_config(&query, &cfg, SINGLE_SEARCH_CHAR_BUDGET).await;
    if sources.is_empty() {
        Err(err)
    } else {
        Ok(sources)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddg_html_parser_extracts_a_result_a_and_skips_ads() {
        let html = r#"
        <html><body>
          <div class="result results_links result--ad">
            <h2 class="result__title"><a class="result__a" href="https://duckduckgo.com/y.js?ad_domain=spam.com">Ad Result</a></h2>
            <a class="result__snippet">Buy now</a>
          </div>
          <div class="result results_links web-result">
            <h2 class="result__title"><a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.org%2Fnews%3Fa%3D1&rut=123">Rust 2026 Release</a></h2>
            <a class="result__snippet">Nov 20, 2026 — Rust brings faster builds and async features.</a>
          </div>
        </body></html>
        "#;
        let (parsed, _) = parse_ddg_html_page(html);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Rust 2026 Release");
        assert_eq!(parsed[0].url, "https://example.org/news?a=1");
        assert!(parsed[0].snippet.contains("faster builds"));
    }

    #[test]
    fn ddg_detects_202_and_captcha_body() {
        assert!(is_ddg_captcha_or_blocked(StatusCode::ACCEPTED, "<html>ok</html>"));
        assert!(is_ddg_captcha_or_blocked(StatusCode::OK, "<div class='anomaly-modal'>bots use DuckDuckGo</div>"));
        assert!(!is_ddg_captcha_or_blocked(StatusCode::OK, "<div class='result'>ok</div>"));
    }

    #[test]
    fn cookie_header_collector_extracts_name_value_pairs() {
        let mut headers = header::HeaderMap::new();
        headers.append(
            header::SET_COOKIE,
            header::HeaderValue::from_static("MUID=123ABC; path=/; domain=.bing.com; HttpOnly"),
        );
        headers.append(
            header::SET_COOKIE,
            header::HeaderValue::from_static("SRCHHPGUSR=SRCHLANG=en; path=/; SameSite=None"),
        );
        assert_eq!(
            collect_cookie_header(&headers).as_deref(),
            Some("MUID=123ABC; SRCHHPGUSR=SRCHLANG=en")
        );
    }

    #[test]
    fn ranking_filters_offtopic_boosts_fresh_and_includes_date() {
        let raw = vec![
            SearchSource {
                title: "Unrelated Cooking Recipe".to_string(),
                url: "https://food.example/pasta".to_string(),
                snippet: "Boil water and add salt.".to_string(),
                date: Some("2 days ago".to_string()),
                provider_score: None,
            },
            SearchSource {
                title: "PostgreSQL Indexing Guide".to_string(),
                url: "https://docs.example.org/pg/old".to_string(),
                snippet: "Overview of PostgreSQL indexing tuning.".to_string(),
                date: Some("2022-01-10".to_string()),
                provider_score: None,
            },
            SearchSource {
                title: "PostgreSQL Indexing Guide 2026".to_string(),
                url: "https://blog.example.org/pg/2026".to_string(),
                snippet: "Updated PostgreSQL indexing tuning guide.".to_string(),
                date: Some("1 day ago".to_string()),
                provider_score: None,
            },
        ];

        let ranked = rank_and_deduplicate_sources(raw, "PostgreSQL indexing guide", 40);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].url, "https://blog.example.org/pg/2026");

        let formatted = format_search_results_for_llm("PostgreSQL indexing guide", &ranked, 16_000);
        assert!(formatted.contains("Date: 1 day ago"));
        assert!(!formatted.contains("Unrelated Cooking Recipe"));
    }

    #[test]
    fn bing_redirect_decoder_and_parser_work() {
        let encoded_u = format!(
            "a1{}",
            general_purpose::URL_SAFE_NO_PAD.encode("https://doc.rust-lang.org/cargo/")
        );
        let ck_url = format!("https://www.bing.com/ck/a?!&&p=123&u={}&ntb=1", encoded_u);
        assert_eq!(
            decode_bing_href(&ck_url).as_deref(),
            Some("https://doc.rust-lang.org/cargo/")
        );
        assert_eq!(decode_bing_href("https://www.bing.com/aclick?ld=xyz"), None);

        let html = format!(
            r#"<ol id="b_results"><li class="b_algo"><h2><a href="{}">Cargo Book</a></h2><div class="b_caption"><p>Official package manager guide for Rust.</p></div></li></ol>"#,
            ck_url
        );
        let parsed = parse_bing_html_page(&html);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Cargo Book");
        assert_eq!(parsed[0].url, "https://doc.rust-lang.org/cargo/");
        assert!(parsed[0].snippet.contains("package manager"));
    }

    #[test]
    fn universal_ranking_drops_single_term_noise_without_wordlists() {
        let raw = vec![
            SearchSource {
                title: "Encyclopedia entry".to_string(),
                url: "https://en.example.org/wiki/Rust".to_string(),
                snippet: "General overview containing only one matching word: rust.".to_string(),
                date: None,
                provider_score: None,
            },
            SearchSource {
                title: "Welcome Portal".to_string(),
                url: "https://tokio.rs/".to_string(),
                snippet: "Official project landing page with contributor links.".to_string(),
                date: None,
                provider_score: None,
            },
            SearchSource {
                title: "Tokio async tasks in Rust".to_string(),
                url: "https://tokio.rs/tokio/tutorial/spawning".to_string(),
                snippet: "Practical guide to spawning async tasks with Tokio in Rust.".to_string(),
                date: Some("Nov 12, 2026".to_string()),
                provider_score: None,
            },
        ];

        let ranked = rank_and_deduplicate_sources(raw, "Rust tokio async tasks", 40);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].url, "https://tokio.rs/tokio/tutorial/spawning");
    }

    #[test]
    fn ssrf_blocks_private_loopback_and_link_local_ips() {
        use std::net::IpAddr;
        assert!(is_non_public_ip("127.0.0.1".parse::<IpAddr>().unwrap()));
        assert!(is_non_public_ip("10.0.0.5".parse::<IpAddr>().unwrap()));
        assert!(is_non_public_ip("192.168.1.1".parse::<IpAddr>().unwrap()));
        assert!(is_non_public_ip("172.16.0.1".parse::<IpAddr>().unwrap()));
        assert!(is_non_public_ip("169.254.169.254".parse::<IpAddr>().unwrap()));
        assert!(is_non_public_ip("100.64.0.1".parse::<IpAddr>().unwrap()));
        assert!(is_non_public_ip("::1".parse::<IpAddr>().unwrap()));
        assert!(!is_non_public_ip("8.8.8.8".parse::<IpAddr>().unwrap()));
        assert!(!is_non_public_ip("1.1.1.1".parse::<IpAddr>().unwrap()));
    }
}
