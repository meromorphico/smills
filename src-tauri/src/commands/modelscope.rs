use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::hf::{encode_query, HfModel, HfModelDetails};
use super::hf_download::HfQuant;

pub const DEFAULT_MODELSCOPE_BASE_URL: &str = "https://www.modelscope.ai";
pub const MODELSCOPE_CN_BASE_URL: &str = "https://modelscope.cn";
pub const OFFICIAL_ORG_MODELSCOPE: &str = "faunix";

const SEARCH_LIMIT: usize = 30;
const FAUNIX_CACHE_TTL: Duration = Duration::from_secs(240);
const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MsRepoFile {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub sha256: Option<String>,
    pub revision: Option<String>,
    pub committed_date: Option<i64>,
    pub is_lfs: bool,
    pub in_check: bool,
    pub file_type: String,
}

#[derive(Debug, Clone, Default)]
pub struct GgufHeaderMeta {
    pub architecture: Option<String>,
    pub params_total: Option<u64>,
    pub context_length: Option<u64>,
}

#[derive(Debug, Clone)]
struct CachedDetailsMeta {
    architecture: Option<String>,
    params_total: Option<u64>,
    context_length: Option<u64>,
    cached_at: Instant,
}

static FAUNIX_GGUF_CACHE: OnceLock<Mutex<HashMap<String, (Instant, bool)>>> = OnceLock::new();
static DETAILS_META_CACHE: OnceLock<Mutex<HashMap<String, CachedDetailsMeta>>> = OnceLock::new();
static FILES_CACHE: OnceLock<Mutex<HashMap<String, (Instant, Vec<MsRepoFile>)>>> = OnceLock::new();
static README_CACHE: OnceLock<Mutex<HashMap<String, (Instant, String)>>> = OnceLock::new();
static MS_DIRECT_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static MS_STD_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn faunix_cache() -> &'static Mutex<HashMap<String, (Instant, bool)>> {
    FAUNIX_GGUF_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn details_meta_cache() -> &'static Mutex<HashMap<String, CachedDetailsMeta>> {
    DETAILS_META_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn files_cache() -> &'static Mutex<HashMap<String, (Instant, Vec<MsRepoFile>)>> {
    FILES_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn readme_cache() -> &'static Mutex<HashMap<String, (Instant, String)>> {
    README_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn std_client() -> &'static reqwest::Client {
    MS_STD_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(BROWSER_UA)
            .timeout(Duration::from_secs(12))
            .connect_timeout(Duration::from_secs(5))
            .tcp_nodelay(true)
            .build()
            .unwrap_or_default()
    })
}

fn direct_client() -> &'static reqwest::Client {
    MS_DIRECT_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .no_proxy()
            .user_agent(BROWSER_UA)
            .timeout(Duration::from_secs(12))
            .connect_timeout(Duration::from_secs(5))
            .tcp_nodelay(true)
            .build()
            .unwrap_or_default()
    })
}

pub fn normalize_base_url(raw: Option<&str>) -> String {
    let trimmed = raw.unwrap_or("").trim().trim_end_matches('/');
    if trimmed.eq_ignore_ascii_case("https://modelscope.cn")
        || trimmed.eq_ignore_ascii_case("https://www.modelscope.cn")
        || trimmed.eq_ignore_ascii_case("modelscope.cn")
    {
        MODELSCOPE_CN_BASE_URL.to_string()
    } else {
        DEFAULT_MODELSCOPE_BASE_URL.to_string()
    }
}

pub fn validate_ms_model_id(id: &str) -> Result<(String, String, String), String> {
    let trimmed = id.trim();
    let Some((owner, repo)) = trimmed.split_once('/') else {
        return Err("Invalid ModelScope model ID (expected owner/repo)".into());
    };
    let valid_seg = |s: &str| {
        !s.is_empty()
            && s.len() <= 128
            && !s.contains("..")
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    if !valid_seg(owner) || !valid_seg(repo) || repo.contains('/') {
        return Err(format!("Invalid ModelScope model ID: '{trimmed}'"));
    }
    Ok((owner.to_string(), repo.to_string(), format!("{owner}/{repo}")))
}

pub fn is_official_ms_org(owner: &str) -> bool {
    owner.eq_ignore_ascii_case(OFFICIAL_ORG_MODELSCOPE)
}

pub fn unix_to_iso8601(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let secs = if ts > 1_000_000_000_000 { ts / 1000 } else { ts };
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

fn parse_timestamp_value(v: &Value) -> String {
    if let Some(n) = v.as_i64() {
        return unix_to_iso8601(n);
    }
    if let Some(n) = v.as_u64() {
        return unix_to_iso8601(n as i64);
    }
    if let Some(s) = v.as_str() {
        let trimmed = s.trim();
        if let Ok(n) = trimmed.parse::<i64>() {
            return unix_to_iso8601(n);
        }
        return trimmed.to_string();
    }
    String::new()
}

fn normalize_ms_avatar(url: &str, base_url: &str) -> Option<String> {
    let u = url.trim();
    if u.is_empty() {
        return None;
    }
    if u.starts_with("http://") || u.starts_with("https://") {
        Some(u.to_string())
    } else if u.starts_with("//") {
        Some(format!("https:{u}"))
    } else if u.starts_with('/') {
        Some(format!("{base_url}{u}"))
    } else {
        Some(format!("{base_url}/{u}"))
    }
}

fn is_ms_host(url: &str) -> bool {
    url.starts_with("https://www.modelscope.ai/")
        || url.starts_with("https://modelscope.ai/")
        || url.starts_with("https://modelscope.cn/")
        || url.starts_with("https://www.modelscope.cn/")
}

async fn send_ms_request(
    method: reqwest::Method,
    url: &str,
    body: Option<&Value>,
    token: Option<&str>,
) -> Result<reqwest::Response, String> {
    let build_and_send = |client: &reqwest::Client| {
        let mut req = client.request(method.clone(), url);
        if let Some(b) = body {
            req = req
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .json(b);
        }
        if let Some(tok) = token.map(str::trim).filter(|s| !s.is_empty()) {
            if is_ms_host(url) {
                if url.contains("/openapi/v1/") {
                    req = req.bearer_auth(tok);
                } else {
                    req = req
                        .header(reqwest::header::COOKIE, format!("m_session_id={tok}"))
                        .bearer_auth(tok);
                }
            }
        }
        req.send()
    };

    match build_and_send(std_client()).await {
        Ok(res) if res.status().is_success() => return Ok(res),
        Ok(res) => return Err(format!("ModelScope API returned HTTP {}", res.status())),
        Err(_) => {}
    }

    match build_and_send(direct_client()).await {
        Ok(res) if res.status().is_success() => Ok(res),
        Ok(res) => Err(format!("ModelScope API returned HTTP {}", res.status())),
        Err(e) => Err(format!("ModelScope unreachable: {e}")),
    }
}

fn read_u64_field(obj: &Value, keys: &[&str]) -> u64 {
    for k in keys {
        if let Some(n) = obj.get(*k).and_then(|v| v.as_u64()) {
            return n;
        }
        if let Some(n) = obj.get(*k).and_then(|v| v.as_i64()) {
            if n >= 0 {
                return n as u64;
            }
        }
        if let Some(s) = obj.get(*k).and_then(|v| v.as_str()) {
            if let Ok(n) = s.trim().parse::<u64>() {
                return n;
            }
        }
    }
    0
}

fn read_str_vec(obj: &Value, keys: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for k in keys {
        if let Some(arr) = obj.get(*k).and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(s) = item.as_str() {
                    if !s.trim().is_empty() {
                        out.push(s.trim().to_string());
                    }
                } else if let Some(s) = item
                    .get("Name")
                    .or_else(|| item.get("name"))
                    .and_then(|v| v.as_str())
                {
                    if !s.trim().is_empty() {
                        out.push(s.trim().to_string());
                    }
                }
            }
        } else if let Some(s) = obj.get(*k).and_then(|v| v.as_str()) {
            for part in s.split(',') {
                let p = part.trim();
                if !p.is_empty() {
                    out.push(p.to_string());
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone)]
struct ParsedMsEntry {
    model: HfModel,
    libraries: Vec<String>,
    tags: Vec<String>,
    tasks: Vec<String>,
    description: String,
    revision: String,
}

fn parse_ms_entry(item: &Value, base_url: &str) -> Option<ParsedMsEntry> {
    let path_str = item
        .get("Path")
        .or_else(|| item.get("path"))
        .or_else(|| item.get("Owner"))
        .or_else(|| item.get("owner"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    let name_str = item
        .get("Name")
        .or_else(|| item.get("name"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");

    let id = if !path_str.is_empty() && !name_str.is_empty() {
        format!("{path_str}/{name_str}")
    } else if let Some(raw_id) = item
        .get("Id")
        .or_else(|| item.get("id"))
        .or_else(|| item.get("ModelId"))
        .and_then(|v| v.as_str())
    {
        raw_id.trim().to_string()
    } else {
        return None;
    };

    let (owner, _) = id.split_once('/')?;
    let owner = owner.to_string();

    let downloads = read_u64_field(item, &["Downloads", "downloads", "DownloadsCount"]);
    let likes = read_u64_field(item, &["Stars", "stars", "likes", "Likes", "StarsCount"]);

    let last_modified = {
        let v = item
            .get("LastUpdatedTime")
            .or_else(|| item.get("lastUpdatedTime"))
            .or_else(|| item.get("LastModified"))
            .or_else(|| item.get("last_modified"))
            .or_else(|| item.get("CreatedTime"))
            .or_else(|| item.get("created_at"));
        v.map(parse_timestamp_value).unwrap_or_default()
    };

    let org_avatar = item
        .get("Organization")
        .or_else(|| item.get("organization"))
        .and_then(|o| o.get("Avatar").or_else(|| o.get("avatar")))
        .and_then(|v| v.as_str())
        .and_then(|u| normalize_ms_avatar(u, base_url));
    let fallback_avatar = item
        .get("Avatar")
        .or_else(|| item.get("avatar"))
        .and_then(|v| v.as_str())
        .and_then(|u| normalize_ms_avatar(u, base_url));
    let avatar_url = org_avatar.or(fallback_avatar);

    let libraries = read_str_vec(item, &["Libraries", "libraries", "Library", "library"]);
    let tags = read_str_vec(item, &["Tags", "tags"]);
    let tasks = read_str_vec(item, &["Tasks", "tasks"]);
    let description = item
        .get("Description")
        .or_else(|| item.get("description"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let revision = item
        .get("Revision")
        .or_else(|| item.get("revision"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("master")
        .to_string();

    let params_from_api = read_u64_field(item, &["params", "Params"]);
    let params_total = if params_from_api > 0 {
        Some(params_from_api)
    } else {
        parse_params_from_text(&id)
    };

    let is_official = is_official_ms_org(&owner);

    Some(ParsedMsEntry {
        model: HfModel {
            id: id.clone(),
            avatar_url,
            likes,
            downloads,
            last_modified,
            params_total,
            source: "modelscope".to_string(),
            is_official,
            default_branch: revision.clone(),
            web_url: format!("{base_url}/models/{id}"),
            author: owner,
        },
        libraries,
        tags,
        tasks,
        description,
        revision,
    })
}

fn extract_models_array(json: &Value) -> Vec<&Value> {
    if let Some(arr) = json.pointer("/Data/Model/Models").and_then(|v| v.as_array()) {
        return arr.iter().collect();
    }
    if let Some(arr) = json.pointer("/Data/Models").and_then(|v| v.as_array()) {
        return arr.iter().collect();
    }
    if let Some(arr) = json.pointer("/data/models").and_then(|v| v.as_array()) {
        return arr.iter().collect();
    }
    if let Some(arr) = json.pointer("/Data/models").and_then(|v| v.as_array()) {
        return arr.iter().collect();
    }
    if let Some(arr) = json.get("models").and_then(|v| v.as_array()) {
        return arr.iter().collect();
    }
    if let Some(arr) = json.get("Models").and_then(|v| v.as_array()) {
        return arr.iter().collect();
    }
    if let Some(arr) = json.as_array() {
        return arr.iter().collect();
    }
    Vec::new()
}

fn is_llm_ms_entry(e: &ParsedMsEntry) -> bool {
    const BLOCKED_TASKS: &[&str] = &[
        "text-to-image",
        "image-to-image",
        "unconditional-image-generation",
        "text-to-video",
        "image-to-video",
        "text-to-audio",
        "text-to-speech",
        "automatic-speech-recognition",
        "image-segmentation",
        "object-detection",
        "depth-estimation",
        "feature-extraction",
        "sentence-similarity",
        "fill-mask",
    ];
    for t in &e.tasks {
        let t_low = t.to_ascii_lowercase();
        if BLOCKED_TASKS.iter().any(|b| t_low == *b) {
            return false;
        }
    }
    const BLOCKED_KEYWORDS: &[&str] = &[
        "diffusers",
        "stable-diffusion",
        "sdxl",
        "flux",
        "qwen-image",
        "wan2",
        "ltx-video",
        "comfyui",
        "lora",
    ];
    let id_low = e.model.id.to_ascii_lowercase();
    if BLOCKED_KEYWORDS.iter().any(|k| id_low.contains(k)) {
        return false;
    }
    for tag in &e.tags {
        let t_low = tag.to_ascii_lowercase();
        if BLOCKED_KEYWORDS.iter().any(|k| t_low == *k || t_low.contains(k)) {
            return false;
        }
    }
    true
}

fn has_gguf_hint(e: &ParsedMsEntry) -> bool {
    e.libraries.iter().any(|l| l.eq_ignore_ascii_case("gguf"))
        || e.tags
            .iter()
            .any(|t| t.eq_ignore_ascii_case("gguf") || t.eq_ignore_ascii_case("library:gguf"))
        || e.model.id.to_ascii_lowercase().ends_with("-gguf")
        || e.model.id.to_ascii_lowercase().contains("-gguf-")
}

async fn query_dolphin_models(
    base_url: &str,
    query: &str,
    sort_by: &str,
    page_size: usize,
    gguf_criterion: bool,
    token: Option<&str>,
) -> Result<Vec<ParsedMsEntry>, String> {
    let url = format!("{base_url}/api/v1/dolphin/models");
    let criterion = if gguf_criterion {
        json!([
            {
                "category": "libraries",
                "predicate": "contains",
                "values": ["gguf"]
            }
        ])
    } else {
        json!([])
    };
    let body = json!({
        "PageSize": page_size,
        "PageNumber": 1,
        "SortBy": sort_by,
        "Order": "desc",
        "Target": "",
        "Name": query,
        "SingleCriterion": [],
        "Criterion": criterion
    });

    let res = send_ms_request(reqwest::Method::PUT, &url, Some(&body), token).await?;
    let json: Value = res
        .json()
        .await
        .map_err(|e| format!("Bad response from ModelScope: {e}"))?;
    Ok(extract_models_array(&json)
        .into_iter()
        .filter_map(|v| parse_ms_entry(v, base_url))
        .collect())
}

async fn query_openapi_models(
    base_url: &str,
    search: Option<&str>,
    owner: Option<&str>,
    library: Option<&str>,
    sort: Option<&str>,
    page_size: usize,
    page_number: usize,
    token: Option<&str>,
) -> Result<(Vec<ParsedMsEntry>, usize), String> {
    let mut params = vec![
        format!("page_size={page_size}"),
        format!("page_number={page_number}"),
    ];
    if let Some(s) = search.map(str::trim).filter(|s| !s.is_empty()) {
        params.push(format!("search={}", encode_query(s)));
    }
    if let Some(o) = owner.map(str::trim).filter(|s| !s.is_empty()) {
        params.push(format!("owner={}", encode_query(o)));
    }
    if let Some(l) = library.map(str::trim).filter(|s| !s.is_empty()) {
        params.push(format!("library={}", encode_query(l)));
    }
    if let Some(st) = sort.map(str::trim).filter(|s| !s.is_empty()) {
        params.push(format!("sort={}", encode_query(st)));
    }

    let url = format!("{base_url}/openapi/v1/models?{}", params.join("&"));
    let res = send_ms_request(reqwest::Method::GET, &url, None, token).await?;
    let json: Value = res
        .json()
        .await
        .map_err(|e| format!("Bad response from ModelScope OpenAPI: {e}"))?;

    let total_count = json
        .pointer("/data/total_count")
        .or_else(|| json.pointer("/Data/TotalCount"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;

    let items = extract_models_array(&json)
        .into_iter()
        .filter_map(|v| parse_ms_entry(v, base_url))
        .collect();
    Ok((items, total_count))
}

async fn check_faunix_has_gguf(
    base_url: &str,
    entry: &ParsedMsEntry,
    token: Option<&str>,
) -> bool {
    if has_gguf_hint(entry) {
        return true;
    }
    let cache_key = format!("{base_url}::{}", entry.model.id.to_ascii_lowercase());
    if let Some((ts, cached)) = faunix_cache().lock().unwrap().get(&cache_key).cloned() {
        if ts.elapsed() < FAUNIX_CACHE_TTL {
            return cached;
        }
    }

    let rev = if entry.revision.is_empty() {
        "master"
    } else {
        entry.revision.as_str()
    };
    let has_gguf = match fetch_ms_repo_files(base_url, &entry.model.id, rev, token).await {
        Ok(files) => files
            .iter()
            .any(|f| f.file_type != "tree" && f.path.to_ascii_lowercase().ends_with(".gguf")),
        Err(_) => false,
    };

    faunix_cache()
        .lock()
        .unwrap()
        .insert(cache_key, (Instant::now(), has_gguf));
    has_gguf
}

async fn fetch_faunix_gguf_entries(
    base_url: &str,
    token: Option<&str>,
) -> Result<Vec<ParsedMsEntry>, String> {
    let mut raw: Vec<ParsedMsEntry> = Vec::new();
    let mut page = 1usize;
    let page_size = 50usize;

    let openapi_ok = loop {
        match query_openapi_models(
            base_url,
            None,
            Some(OFFICIAL_ORG_MODELSCOPE),
            None,
            None,
            page_size,
            page,
            token,
        )
        .await
        {
            Ok((items, total)) => {
                let count = items.len();
                raw.extend(items);
                if count < page_size || (total > 0 && raw.len() >= total) || page >= 4 {
                    break true;
                }
                page += 1;
            }
            Err(err) => {
                if page == 1 {
                    match query_dolphin_models(
                        base_url,
                        OFFICIAL_ORG_MODELSCOPE,
                        "DownloadsCount",
                        50,
                        false,
                        token,
                    )
                    .await
                    {
                        Ok(list) => {
                            raw = list
                                .into_iter()
                                .filter(|e| e.model.author.eq_ignore_ascii_case(OFFICIAL_ORG_MODELSCOPE))
                                .collect();
                            break true;
                        }
                        Err(_) => return Err(err),
                    }
                }
                break true;
            }
        }
    };

    let _ = openapi_ok;

    let checks = futures_util::future::join_all(raw.into_iter().map(|mut entry| async move {
        let ok = check_faunix_has_gguf(base_url, &entry, token).await;
        if ok {
            entry.model.is_official = true;
            Some(entry)
        } else {
            None
        }
    }))
    .await;

    let mut out: Vec<ParsedMsEntry> = checks.into_iter().flatten().collect();

    if let Some(first_missing) = out
        .iter()
        .find(|e| e.model.avatar_url.is_none())
        .map(|e| e.model.id.clone())
    {
        if let Ok(det) = ms_model_details(
            first_missing,
            Some(base_url.to_string()),
            token.map(|s| s.to_string()),
        )
        .await
        {
            if let Some(av) = det.avatar_url {
                for e in &mut out {
                    if e.model.avatar_url.is_none() {
                        e.model.avatar_url = Some(av.clone());
                    }
                }
            }
        }
    }

    Ok(out)
}

fn sort_models_in_place(models: &mut [HfModel], sort: Option<&str>) {
    match sort {
        Some("likes") => models.sort_by(|a, b| b.likes.cmp(&a.likes).then_with(|| b.downloads.cmp(&a.downloads))),
        Some("downloads") => models.sort_by(|a, b| b.downloads.cmp(&a.downloads).then_with(|| b.likes.cmp(&a.likes))),
        _ => {}
    }
}

pub async fn ms_search_models(
    query: String,
    sort: Option<String>,
    official: Option<bool>,
    base_url_opt: Option<String>,
    token: Option<String>,
) -> Result<Vec<HfModel>, String> {
    let base_url = normalize_base_url(base_url_opt.as_deref());
    let token_ref = token.as_deref();
    let trimmed_q = query.trim().to_string();
    let is_official_tab = official.unwrap_or(false);

    let dolphin_sort = match sort.as_deref() {
        Some("likes") => "StarsCount",
        Some("downloads") => "DownloadsCount",
        _ => "Default",
    };
    let openapi_sort = match sort.as_deref() {
        Some("likes") => Some("likes"),
        Some("downloads") => Some("downloads"),
        _ => None,
    };

    if is_official_tab {
        let faunix_entries = fetch_faunix_gguf_entries(&base_url, token_ref).await?;
        let q_low = trimmed_q.to_ascii_lowercase();
        let mut official_models: Vec<HfModel> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        for e in faunix_entries {
            if !is_llm_ms_entry(&e) {
                continue;
            }
            let matches_q = q_low.is_empty()
                || e.model.id.to_ascii_lowercase().contains(&q_low)
                || e.description.to_ascii_lowercase().contains(&q_low)
                || e.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q_low));
            if matches_q && seen.insert(e.model.id.to_ascii_lowercase()) {
                official_models.push(e.model);
            }
        }
        sort_models_in_place(&mut official_models, sort.as_deref());
        return Ok(official_models);
    }

    let mut entries = match query_dolphin_models(
        &base_url,
        &trimmed_q,
        dolphin_sort,
        SEARCH_LIMIT,
        true,
        token_ref,
    )
    .await
    {
        Ok(list) => list,
        Err(primary_err) => {
            let (list, _) = query_openapi_models(
                &base_url,
                Some(&trimmed_q),
                None,
                Some("gguf"),
                openapi_sort,
                SEARCH_LIMIT,
                1,
                token_ref,
            )
            .await
            .map_err(|_| primary_err)?;
            list
        }
    };

    if entries.is_empty() && !trimmed_q.is_empty() {
        if let Ok(fallback) = query_dolphin_models(
            &base_url,
            &trimmed_q,
            dolphin_sort,
            SEARCH_LIMIT,
            false,
            token_ref,
        )
        .await
        {
            entries = fallback;
        }
    }

    if entries.is_empty() && trimmed_q.contains('/') {
        if let Ok((_, _, valid_id)) = validate_ms_model_id(&trimmed_q) {
            if let Ok(det) = ms_model_details(valid_id.clone(), Some(base_url.clone()), token.clone()).await {
                return Ok(vec![HfModel {
                    id: det.id,
                    author: det.author.clone(),
                    avatar_url: det.avatar_url,
                    likes: det.likes,
                    downloads: det.downloads,
                    last_modified: String::new(),
                    params_total: det.params_total,
                    source: "modelscope".to_string(),
                    is_official: is_official_ms_org(&det.author),
                    default_branch: det.default_branch,
                    web_url: det.web_url,
                }]);
            }
        }
    }

    let mut seen = HashSet::new();
    let out: Vec<HfModel> = entries
        .into_iter()
        .filter(|e| is_llm_ms_entry(e))
        .filter_map(|e| {
            if seen.insert(e.model.id.to_ascii_lowercase()) {
                Some(e.model)
            } else {
                None
            }
        })
        .take(SEARCH_LIMIT)
        .collect();

    Ok(out)
}

pub async fn fetch_ms_repo_files(
    base_url: &str,
    model_id: &str,
    revision: &str,
    token: Option<&str>,
) -> Result<Vec<MsRepoFile>, String> {
    let (owner, name, valid_id) = validate_ms_model_id(model_id)?;
    let rev = if revision.trim().is_empty() {
        "master"
    } else {
        revision.trim()
    };

    let cache_key = format!("{base_url}::{}::{rev}", valid_id.to_ascii_lowercase());
    if let Some((ts, cached)) = files_cache().lock().unwrap().get(&cache_key).cloned() {
        if ts.elapsed() < Duration::from_secs(120) {
            return Ok(cached);
        }
    }

    let mut all_files: Vec<MsRepoFile> = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();
    let page_size = 1000usize;

    for page in 1..=4usize {
        let url = format!(
            "{base_url}/api/v1/models/{}/{}/repo/files?Revision={}&Recursive=True&PageNumber={page}&PageSize={page_size}",
            encode_query(&owner),
            encode_query(&name),
            encode_query(rev)
        );
        let res = send_ms_request(reqwest::Method::GET, &url, None, token).await?;
        let json: Value = res
            .json()
            .await
            .map_err(|e| format!("Bad files response from ModelScope: {e}"))?;

        let arr = json
            .pointer("/Data/Files")
            .or_else(|| json.pointer("/data/files"))
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        if arr.is_empty() {
            break;
        }

        let count_before = all_files.len();
        for item in &arr {
            let path = item
                .get("Path")
                .or_else(|| item.get("path"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if path.is_empty() || !seen_paths.insert(path.clone()) {
                continue;
            }
            let file_type = item
                .get("Type")
                .or_else(|| item.get("type"))
                .and_then(|v| v.as_str())
                .unwrap_or("blob")
                .to_string();
            let name_f = item
                .get("Name")
                .or_else(|| item.get("name"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(&path).to_string());
            let size = read_u64_field(item, &["Size", "size"]);
            let sha256 = item
                .get("Sha256")
                .or_else(|| item.get("sha256"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            let file_rev = item
                .get("Revision")
                .or_else(|| item.get("revision"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            let committed_date = item.get("CommittedDate").and_then(|v| v.as_i64());
            let is_lfs = item.get("IsLFS").and_then(|v| v.as_bool()).unwrap_or(false);
            let in_check = item.get("InCheck").and_then(|v| v.as_bool()).unwrap_or(false);

            all_files.push(MsRepoFile {
                name: name_f,
                path,
                size,
                sha256,
                revision: file_rev,
                committed_date,
                is_lfs,
                in_check,
                file_type,
            });
        }

        let total = json
            .pointer("/Data/TotalCount")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;
        if arr.len() < page_size || (total > 0 && all_files.len() >= total) || all_files.len() == count_before {
            break;
        }
    }

    files_cache()
        .lock()
        .unwrap()
        .insert(cache_key, (Instant::now(), all_files.clone()));
    Ok(all_files)
}

fn parse_params_from_text(text: &str) -> Option<u64> {
    static RE_PARAMS: OnceLock<Regex> = OnceLock::new();
    let re = RE_PARAMS.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[^a-z0-9])(\d+(?:\.\d+)?)\s*([bm])(?:[^a-z0-9]|$)").unwrap()
    });
    for cap in re.captures_iter(text) {
        if let Ok(num) = cap[1].parse::<f64>() {
            let unit = cap[2].to_ascii_uppercase();
            let mult = if unit == "B" { 1_000_000_000.0 } else { 1_000_000.0 };
            let total = (num * mult).round() as u64;
            if total >= 1_000_000 {
                return Some(total);
            }
        }
    }
    None
}

struct SliceCursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> SliceCursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn read_bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        if end > self.buf.len() {
            return None;
        }
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Some(s)
    }

    fn skip(&mut self, n: usize) -> Option<()> {
        let end = self.pos.checked_add(n)?;
        if end > self.buf.len() {
            return None;
        }
        self.pos = end;
        Some(())
    }

    fn read_u32(&mut self) -> Option<u32> {
        let b = self.read_bytes(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let b = self.read_bytes(4)?;
        Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_u64(&mut self) -> Option<u64> {
        let b = self.read_bytes(8)?;
        Some(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_i64(&mut self) -> Option<i64> {
        let b = self.read_bytes(8)?;
        Some(i64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_string(&mut self, max_len: usize) -> Option<Option<String>> {
        let len_u64 = self.read_u64()?;
        let len = usize::try_from(len_u64).ok()?;
        if len > max_len {
            self.skip(len)?;
            return Some(None);
        }
        let b = self.read_bytes(len)?;
        Some(Some(String::from_utf8_lossy(b).into_owned()))
    }
}

fn gguf_scalar_size(vtype: u32) -> Option<usize> {
    match vtype {
        0 | 1 | 7 => Some(1),
        2 | 3 => Some(2),
        4 | 5 | 6 => Some(4),
        10 | 11 | 12 => Some(8),
        _ => None,
    }
}

fn skip_gguf_value_slice(c: &mut SliceCursor<'_>, vtype: u32) -> Option<()> {
    if let Some(sz) = gguf_scalar_size(vtype) {
        return c.skip(sz);
    }
    match vtype {
        8 => {
            let len_u64 = c.read_u64()?;
            let len = usize::try_from(len_u64).ok()?;
            c.skip(len)
        }
        9 => {
            let elem_type = c.read_u32()?;
            let count_u64 = c.read_u64()?;
            let count = usize::try_from(count_u64).ok()?;
            if let Some(sz) = gguf_scalar_size(elem_type) {
                let total = count.checked_mul(sz)?;
                c.skip(total)
            } else {
                for _ in 0..count {
                    skip_gguf_value_slice(c, elem_type)?;
                }
                Some(())
            }
        }
        _ => None,
    }
}

fn read_gguf_uint(c: &mut SliceCursor<'_>, vtype: u32) -> Option<Option<u64>> {
    match vtype {
        4 => Some(Some(c.read_u32()? as u64)),
        5 => {
            let v = c.read_i32()?;
            Some(if v >= 0 { Some(v as u64) } else { None })
        }
        10 => Some(Some(c.read_u64()?)),
        11 => {
            let v = c.read_i64()?;
            Some(if v >= 0 { Some(v as u64) } else { None })
        }
        _ => {
            skip_gguf_value_slice(c, vtype)?;
            Some(None)
        }
    }
}

pub fn parse_gguf_header_bytes(buf: &[u8]) -> GgufHeaderMeta {
    let mut meta = GgufHeaderMeta::default();
    let mut c = SliceCursor::new(buf);

    let Some(magic) = c.read_bytes(4) else {
        return meta;
    };
    if magic != b"GGUF" {
        return meta;
    }
    let Some(version) = c.read_u32() else {
        return meta;
    };
    if version < 2 || version > 3 {
        return meta;
    }
    let Some(_tensor_count) = c.read_u64() else {
        return meta;
    };
    let Some(kv_count) = c.read_u64() else {
        return meta;
    };

    let limit = kv_count.min(4096);
    for _ in 0..limit {
        let Some(key_opt) = c.read_string(4096) else {
            break;
        };
        let Some(vtype) = c.read_u32() else {
            break;
        };

        let Some(key) = key_opt else {
            if skip_gguf_value_slice(&mut c, vtype).is_none() {
                break;
            }
            continue;
        };

        if key == "general.architecture" && vtype == 8 {
            if let Some(val_opt) = c.read_string(1024) {
                meta.architecture = val_opt;
            } else {
                break;
            }
        } else if key == "general.parameter_count" {
            match read_gguf_uint(&mut c, vtype) {
                Some(Some(n)) if n > 0 => meta.params_total = Some(n),
                Some(_) => {}
                None => break,
            }
        } else if key == "general.size_label" && vtype == 8 {
            if let Some(Some(lbl)) = c.read_string(256) {
                if meta.params_total.is_none() {
                    meta.params_total = parse_params_from_text(&lbl);
                }
            } else {
                break;
            }
        } else if key.ends_with(".context_length") {
            match read_gguf_uint(&mut c, vtype) {
                Some(Some(n)) if n > 0 => meta.context_length = Some(n),
                Some(_) => {}
                None => break,
            }
        } else if skip_gguf_value_slice(&mut c, vtype).is_none() {
            break;
        }

        if meta.architecture.is_some()
            && meta.params_total.is_some()
            && meta.context_length.is_some()
        {
            break;
        }
    }

    meta
}

async fn fetch_ms_range_bytes(
    base_url: &str,
    owner: &str,
    name: &str,
    revision: &str,
    file_path: &str,
    range_header: &str,
    token: Option<&str>,
) -> Result<Vec<u8>, String> {
    let url = format!(
        "{base_url}/api/v1/models/{}/{}/repo?Revision={}&FilePath={}",
        encode_query(owner),
        encode_query(name),
        encode_query(revision),
        encode_query(file_path)
    );

    let no_redir = crate::http_pool::fetch_no_redirect_client();
    let mut req = no_redir
        .get(&url)
        .header(reqwest::header::RANGE, range_header);
    if let Some(tok) = token.map(str::trim).filter(|s| !s.is_empty()) {
        req = req
            .header(reqwest::header::COOKIE, format!("m_session_id={tok}"))
            .bearer_auth(tok);
    }

    let res = req
        .send()
        .await
        .map_err(|e| format!("ModelScope range request failed: {e}"))?;

    if res.status().is_redirection() {
        let loc = res
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| "ModelScope redirect missing Location header".to_string())?
            .to_string();
        let target_url = if loc.starts_with("http://") || loc.starts_with("https://") {
            loc
        } else if loc.starts_with('/') {
            format!("{base_url}{loc}")
        } else {
            format!("{base_url}/{loc}")
        };

        let cdn_res = std_client()
            .get(&target_url)
            .header(reqwest::header::RANGE, range_header)
            .send()
            .await
            .map_err(|e| format!("ModelScope CDN range fetch failed: {e}"))?;
        if !cdn_res.status().is_success() && cdn_res.status().as_u16() != 206 {
            return Err(format!("ModelScope CDN returned HTTP {}", cdn_res.status()));
        }
        let bytes = cdn_res
            .bytes()
            .await
            .map_err(|e| format!("ModelScope CDN body error: {e}"))?;
        return Ok(bytes.to_vec());
    }

    if !res.status().is_success() && res.status().as_u16() != 206 {
        return Err(format!("ModelScope returned HTTP {}", res.status()));
    }
    let bytes = res
        .bytes()
        .await
        .map_err(|e| format!("ModelScope body error: {e}"))?;
    Ok(bytes.to_vec())
}

fn pick_probe_gguf_file(files: &[MsRepoFile]) -> Option<&MsRepoFile> {
    let mut ggufs: Vec<&MsRepoFile> = files
        .iter()
        .filter(|f| {
            if f.file_type == "tree" {
                return false;
            }
            let low = f.path.to_ascii_lowercase();
            low.ends_with(".gguf") && !low.contains("mmproj") && !low.contains("imatrix")
        })
        .collect();
    if ggufs.is_empty() {
        return None;
    }
    ggufs.sort_by_key(|f| {
        let low = f.path.to_ascii_lowercase();
        let is_first_shard = low.contains("-00001-of-") || !low.contains("-of-");
        (!is_first_shard, f.size)
    });
    ggufs.into_iter().next()
}

pub async fn ms_model_details(
    model_id: String,
    base_url_opt: Option<String>,
    token: Option<String>,
) -> Result<HfModelDetails, String> {
    let base_url = normalize_base_url(base_url_opt.as_deref());
    let token_ref = token.as_deref();
    let (owner, name, valid_id) = validate_ms_model_id(&model_id)?;

    let url = format!(
        "{base_url}/api/v1/models/{}/{}",
        encode_query(&owner),
        encode_query(&name)
    );
    let res = send_ms_request(reqwest::Method::GET, &url, None, token_ref).await?;
    let json: Value = res
        .json()
        .await
        .map_err(|e| format!("Bad details response from ModelScope: {e}"))?;

    let data = json.get("Data").unwrap_or(&json);
    let revision = data
        .get("Revision")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("master")
        .to_string();

    if let Some(readme) = data.get("ReadMeContent").and_then(|v| v.as_str()) {
        let rkey = format!("{base_url}::{}::{revision}", valid_id.to_ascii_lowercase());
        readme_cache()
            .lock()
            .unwrap()
            .insert(rkey, (Instant::now(), readme.to_string()));
    }

    let downloads = read_u64_field(data, &["Downloads", "downloads"]);
    let likes = read_u64_field(data, &["Stars", "stars", "likes"]);
    let avatar_url = data
        .pointer("/Organization/Avatar")
        .and_then(|v| v.as_str())
        .and_then(|u| normalize_ms_avatar(u, &base_url))
        .or_else(|| {
            data.get("Avatar")
                .and_then(|v| v.as_str())
                .and_then(|u| normalize_ms_avatar(u, &base_url))
        });

    let meta_cache_key = format!("{base_url}::{}::{revision}", valid_id.to_ascii_lowercase());
    let cached_meta = details_meta_cache()
        .lock()
        .unwrap()
        .get(&meta_cache_key)
        .filter(|c| c.cached_at.elapsed() < Duration::from_secs(600))
        .cloned();

    let (architecture, params_total, context_length) = if let Some(cm) = cached_meta {
        (cm.architecture, cm.params_total, cm.context_length)
    } else {
        let mut arch = data
            .get("ModelType")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .or_else(|| {
                data.get("Architectures")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.to_string())
            });
        let mut params = data
            .pointer("/ModelInfos/safetensor/model_size")
            .and_then(|v| v.as_u64())
            .filter(|n| *n > 0);
        let mut ctx_len: Option<u64> = None;

        if arch.is_none() || params.is_none() || ctx_len.is_none() {
            if let Ok(files) = fetch_ms_repo_files(&base_url, &valid_id, &revision, token_ref).await {
                if arch.is_none() {
                    if let Some(cfg_file) = files
                        .iter()
                        .find(|f| f.file_type != "tree" && f.path.eq_ignore_ascii_case("config.json"))
                    {
                        if let Ok(bytes) = fetch_ms_range_bytes(
                            &base_url,
                            &owner,
                            &name,
                            &revision,
                            &cfg_file.path,
                            "bytes=0-131071",
                            token_ref,
                        )
                        .await
                        {
                            if let Ok(cfg) = serde_json::from_slice::<Value>(&bytes) {
                                arch = cfg
                                    .get("model_type")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string())
                                    .or_else(|| {
                                        cfg.get("architectures")
                                            .and_then(|a| a.as_array())
                                            .and_then(|a| a.first())
                                            .and_then(|v| v.as_str())
                                            .map(|s| s.to_string())
                                    });
                                if ctx_len.is_none() {
                                    ctx_len = cfg.get("max_position_embeddings").and_then(|v| v.as_u64());
                                }
                            }
                        }
                    }
                }

                if arch.is_none() || params.is_none() || ctx_len.is_none() {
                    if let Some(probe_file) = pick_probe_gguf_file(&files) {
                        let probe_rev = probe_file.revision.as_deref().unwrap_or(&revision);
                        if let Ok(bytes) = fetch_ms_range_bytes(
                            &base_url,
                            &owner,
                            &name,
                            probe_rev,
                            &probe_file.path,
                            "bytes=0-524287",
                            token_ref,
                        )
                        .await
                        {
                            let parsed = parse_gguf_header_bytes(&bytes);
                            if parsed.architecture.is_some() {
                                arch = parsed.architecture;
                            }
                            if parsed.params_total.is_some() {
                                params = parsed.params_total;
                            }
                            if parsed.context_length.is_some() {
                                ctx_len = parsed.context_length;
                            }
                        }
                    }
                }
            }
        }

        if params.is_none() {
            params = parse_params_from_text(&valid_id).or_else(|| {
                data.get("BaseModel")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .and_then(parse_params_from_text)
            });
        }

        details_meta_cache().lock().unwrap().insert(
            meta_cache_key,
            CachedDetailsMeta {
                architecture: arch.clone(),
                params_total: params,
                context_length: ctx_len,
                cached_at: Instant::now(),
            },
        );

        (arch, params, ctx_len)
    };

    Ok(HfModelDetails {
        id: valid_id.clone(),
        author: owner,
        params_total,
        architecture,
        context_length,
        downloads,
        likes,
        source: "modelscope".to_string(),
        default_branch: revision,
        web_url: format!("{base_url}/models/{valid_id}"),
        avatar_url,
    })
}

pub async fn ms_readme(
    model_id: String,
    revision_opt: Option<String>,
    base_url_opt: Option<String>,
    token: Option<String>,
) -> Result<String, String> {
    let base_url = normalize_base_url(base_url_opt.as_deref());
    let token_ref = token.as_deref();
    let (owner, name, valid_id) = validate_ms_model_id(&model_id)?;

    let rev = revision_opt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("master");

    let rkey = format!("{base_url}::{}::{rev}", valid_id.to_ascii_lowercase());
    if let Some((ts, cached)) = readme_cache().lock().unwrap().get(&rkey).cloned() {
        if ts.elapsed() < Duration::from_secs(300) && !cached.is_empty() {
            return Ok(cached);
        }
    }

    let url = format!(
        "{base_url}/api/v1/models/{}/{}",
        encode_query(&owner),
        encode_query(&name)
    );
    if let Ok(res) = send_ms_request(reqwest::Method::GET, &url, None, token_ref).await {
        if let Ok(json) = res.json::<Value>().await {
            if let Some(readme) = json.pointer("/Data/ReadMeContent").and_then(|v| v.as_str()) {
                if !readme.trim().is_empty() {
                    readme_cache()
                        .lock()
                        .unwrap()
                        .insert(rkey, (Instant::now(), readme.to_string()));
                    return Ok(readme.to_string());
                }
            }
        }
    }

    let bytes = fetch_ms_range_bytes(
        &base_url,
        &owner,
        &name,
        rev,
        "README.md",
        "bytes=0-524287",
        token_ref,
    )
    .await?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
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

fn extract_quant_label(path: &str) -> (String, bool) {
    static RE_QUANT: OnceLock<Regex> = OnceLock::new();
    static RE_SPLIT: OnceLock<Regex> = OnceLock::new();

    let file = path.rsplit('/').next().unwrap_or(path);
    let no_ext = file
        .strip_suffix(".gguf")
        .or_else(|| file.strip_suffix(".GGUF"))
        .unwrap_or(file);
    let re_split = RE_SPLIT.get_or_init(|| Regex::new(r"(?i)^(.*)-(\d{5})-of-(\d{5})$").unwrap());
    let stem = if let Some(cap) = re_split.captures(no_ext) {
        cap[1].to_string()
    } else {
        no_ext.to_string()
    };

    let re_q = RE_QUANT.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[-_/])((?:UD-)?(?:I?Q\d+_[A-Z0-9_]+|BF16|F16|F32|FP16|Q\d+))$").unwrap()
    });
    if let Some(cap) = re_q.captures(&stem) {
        return (cap[1].to_string(), true);
    }

    let parent = path.rsplit('/').nth(1).unwrap_or("");
    if let Some(cap) = re_q.captures(parent) {
        return (cap[1].to_string(), true);
    }

    (stem, false)
}

pub async fn ms_quants(
    model_id: String,
    revision_opt: Option<String>,
    base_url_opt: Option<String>,
    token: Option<String>,
) -> Result<Vec<HfQuant>, String> {
    let base_url = normalize_base_url(base_url_opt.as_deref());
    let token_ref = token.as_deref();
    let (_, _, valid_id) = validate_ms_model_id(&model_id)?;

    let revision = match revision_opt.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(r) => r.to_string(),
        None => "master".to_string(),
    };

    let files = fetch_ms_repo_files(&base_url, &valid_id, &revision, token_ref).await?;

    static RE_SPLIT_FULL: OnceLock<Regex> = OnceLock::new();
    let re_split = RE_SPLIT_FULL
        .get_or_init(|| Regex::new(r"(?i)^(.*?)-(\d{5})-of-(\d{5})\.gguf$").unwrap());

    struct QuantAccum {
        label: String,
        size: u64,
        parts: Vec<(usize, String)>,
        expected_parts: Option<usize>,
        part_hashes: HashMap<String, String>,
        part_sizes: HashMap<String, u64>,
        commit_rev: Option<String>,
    }

    let mut groups: HashMap<String, QuantAccum> = HashMap::new();
    let mut extras: HashMap<String, QuantAccum> = HashMap::new();
    let mut mmproj_candidates: Vec<(u8, u64, String, Option<String>, Option<String>)> = Vec::new();

    for f in &files {
        if f.file_type == "tree" || !f.path.to_ascii_lowercase().ends_with(".gguf") {
            continue;
        }
        let lower = f.path.to_ascii_lowercase();
        if lower.contains("imatrix") {
            continue;
        }
        if lower.contains("mmproj") {
            mmproj_candidates.push((
                mmproj_rank(&f.path),
                f.size,
                f.path.clone(),
                f.sha256.clone(),
                f.revision.clone(),
            ));
            continue;
        }

        let (label, looks_quant) = extract_quant_label(&f.path);
        let (shard_idx, expected_parts, group_key) = if let Some(cap) = re_split.captures(&f.path) {
            let idx = cap[2].parse::<usize>().unwrap_or(1);
            let total = cap[3].parse::<usize>().unwrap_or(1);
            (idx, Some(total), format!("{}::{}", label, cap[1].to_ascii_lowercase()))
        } else {
            (1, None, label.clone())
        };

        let bucket = if looks_quant { &mut groups } else { &mut extras };
        let entry = bucket.entry(group_key).or_insert_with(|| QuantAccum {
            label: label.clone(),
            size: 0,
            parts: Vec::new(),
            expected_parts,
            part_hashes: HashMap::new(),
            part_sizes: HashMap::new(),
            commit_rev: f.revision.clone(),
        });
        entry.size = entry.size.saturating_add(f.size);
        entry.parts.push((shard_idx, f.path.clone()));
        entry.part_sizes.insert(f.path.clone(), f.size);
        if let Some(ref h) = f.sha256 {
            entry.part_hashes.insert(f.path.clone(), h.clone());
        }
        if entry.commit_rev.is_none() {
            entry.commit_rev = f.revision.clone();
        }
    }

    if groups.is_empty() {
        groups = extras;
    }

    mmproj_candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let best_mmproj = mmproj_candidates.into_iter().next();

    let mut out: Vec<HfQuant> = groups
        .into_values()
        .map(|mut g| {
            g.parts.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            let incomplete = if let Some(expected) = g.expected_parts {
                let present: HashSet<usize> = g.parts.iter().map(|(idx, _)| *idx).collect();
                !(1..=expected).all(|i| present.contains(&i))
            } else {
                false
            };

            let mut parts: Vec<String> = g.parts.into_iter().map(|(_, p)| p).collect();
            let mut size = g.size;
            if let Some((_, proj_size, ref proj_path, ref proj_hash, _)) = best_mmproj {
                if !parts.iter().any(|p| p == proj_path) {
                    parts.push(proj_path.clone());
                    size = size.saturating_add(proj_size);
                    g.part_sizes.insert(proj_path.clone(), proj_size);
                    if let Some(ref h) = proj_hash {
                        g.part_hashes.insert(proj_path.clone(), h.clone());
                    }
                }
            }

            HfQuant {
                label: g.label,
                size,
                parts,
                revision: g.commit_rev.or_else(|| Some(revision.clone())),
                part_hashes: g.part_hashes,
                part_sizes: g.part_sizes,
                incomplete,
            }
        })
        .collect();

    out.sort_by_key(|q| (q.incomplete, q.size));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gguf_header_v3() {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"GGUF");
        buf.extend_from_slice(&3u32.to_le_bytes());
        buf.extend_from_slice(&100u64.to_le_bytes());
        buf.extend_from_slice(&3u64.to_le_bytes());

        let k1 = b"general.architecture";
        buf.extend_from_slice(&(k1.len() as u64).to_le_bytes());
        buf.extend_from_slice(k1);
        buf.extend_from_slice(&8u32.to_le_bytes());
        let v1 = b"qwen4exp";
        buf.extend_from_slice(&(v1.len() as u64).to_le_bytes());
        buf.extend_from_slice(v1);

        let k2 = b"general.parameter_count";
        buf.extend_from_slice(&(k2.len() as u64).to_le_bytes());
        buf.extend_from_slice(k2);
        buf.extend_from_slice(&10u32.to_le_bytes());
        buf.extend_from_slice(&56_000_000_000u64.to_le_bytes());

        let k3 = b"qwen4exp.context_length";
        buf.extend_from_slice(&(k3.len() as u64).to_le_bytes());
        buf.extend_from_slice(k3);
        buf.extend_from_slice(&4u32.to_le_bytes());
        buf.extend_from_slice(&262144u32.to_le_bytes());

        let meta = parse_gguf_header_bytes(&buf);
        assert_eq!(meta.architecture.as_deref(), Some("qwen4exp"));
        assert_eq!(meta.params_total, Some(56_000_000_000));
        assert_eq!(meta.context_length, Some(262144));
    }

    #[test]
    fn converts_unix_timestamp_to_iso() {
        assert_eq!(unix_to_iso8601(0), "");
        assert_eq!(unix_to_iso8601(1700000000), "2023-11-14T22:13:20Z");
    }

    #[test]
    fn extracts_params_and_quant_labels() {
        assert_eq!(parse_params_from_text("unsloth/Qwen4-35B-A3B-GGUF"), Some(35_000_000_000));
        assert_eq!(parse_params_from_text("faunix/QwenSeek-2B-GGUF"), Some(2_000_000_000));
        assert_eq!(
            extract_quant_label("UD-Q4_K_XL/Qwen4-UD-Q4_K_XL-00001-of-00002.gguf"),
            ("UD-Q4_K_XL".to_string(), true)
        );
        assert_eq!(
            extract_quant_label("QwenSeek-2B-Q4_K_M.gguf"),
            ("Q4_K_M".to_string(), true)
        );
    }
}
