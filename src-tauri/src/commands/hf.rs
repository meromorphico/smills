
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const HF_API: &str = "https://huggingface.co/api";
const LIMIT: u32 = 30;

static AVATAR_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

fn avatar_cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    AVATAR_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Debug, Clone, Serialize)]
pub struct HfModel {
    pub id: String,
    pub author: String,
    pub avatar_url: Option<String>,
    pub likes: u64,
    pub downloads: u64,
    pub last_modified: String,

    pub params_total: Option<u64>,
    pub source: String,
    pub is_official: bool,
    pub default_branch: String,
    pub web_url: String,
}

#[derive(Debug, Deserialize)]
struct HfGgufMeta {
    #[serde(default)]
    total: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct HfApiEntry {
    id: String,
    #[serde(default)]
    likes: u64,
    #[serde(default)]
    downloads: u64,
    #[serde(rename = "lastModified", default)]
    last_modified: String,
    #[serde(default)]
    gguf: Option<HfGgufMeta>,
    #[serde(default)]
    pipeline_tag: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HfModelDetails {
    pub id: String,
    pub author: String,

    pub params_total: Option<u64>,

    pub architecture: Option<String>,
    pub context_length: Option<u64>,
    pub downloads: u64,
    pub likes: u64,
    pub source: String,
    pub default_branch: String,
    pub web_url: String,
    pub avatar_url: Option<String>,
}

pub(crate) fn encode_query(q: &str) -> String {
    let mut out = String::with_capacity(q.len());
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn normalize_avatar(url: &str) -> String {
    if url.starts_with("http") {
        url.to_string()
    } else {
        format!("https://huggingface.co{url}")
    }
}

async fn resolve_avatar(client: &reqwest::Client, author: &str) -> Option<String> {
    let org_url = format!("{HF_API}/organizations/{author}/avatar?redirect=false");
    if let Ok(res) = client.get(&org_url).send().await {
        if let Some(loc) = res.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) {
            return Some(normalize_avatar(loc));
        }
        if res.status().is_success() {
            if let Ok(json) = res.json::<serde_json::Value>().await {
                if let Some(u) = json["avatarUrl"].as_str() {
                    if !u.is_empty() {
                        return Some(normalize_avatar(u));
                    }
                }
            }
        }
    }

    let user_url = format!("{HF_API}/users/{author}/avatar?redirect=false");
    if let Ok(res) = client.get(&user_url).send().await {
        if let Some(loc) = res.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) {
            return Some(normalize_avatar(loc));
        }
        if res.status().is_success() {
            if let Ok(json) = res.json::<serde_json::Value>().await {
                if let Some(u) = json["avatarUrl"].as_str() {
                    if !u.is_empty() {
                        return Some(normalize_avatar(u));
                    }
                }
            }
        }
    }

    None
}

pub(crate) async fn resolve_hf_avatar(author: &str) -> Option<String> {
    let key = author.trim().to_string();
    if key.is_empty() {
        return None;
    }
    if let Some(cached) = avatar_cache().lock().unwrap().get(&key).cloned() {
        return cached;
    }
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
        .timeout(Duration::from_millis(2500))
        .connect_timeout(Duration::from_millis(2000))
        .build()
        .unwrap_or_default();
    let url = resolve_avatar(&client, &key).await;
    avatar_cache().lock().unwrap().insert(key, url.clone());
    url
}

const OFFICIAL_AUTHOR: &str = "meromorphic";

async fn send_hf_request(url: &str) -> Result<reqwest::Response, String> {

    let standard = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(10))
        .tcp_nodelay(true)
        .build();

    if let Ok(client) = standard {
        match client.get(url).send().await {
            Ok(res) if res.status().is_success() => return Ok(res),
            Ok(res) => return Err(format!("Hugging Face API returned HTTP {}", res.status())),
            Err(_) => {

            }
        }
    }

    let direct = reqwest::Client::builder()
        .no_proxy()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(10))
        .tcp_nodelay(true)
        .build();

    if let Ok(client) = direct {
        match client.get(url).send().await {
            Ok(res) if res.status().is_success() => return Ok(res),
            Ok(res) => return Err(format!("Hugging Face API returned HTTP {}", res.status())),
            Err(e) => return Err(format!("Hugging Face unreachable: {e}")),
        }
    }

    Err("Hugging Face unreachable: connection failed".to_string())
}

fn is_llm_gguf_entry(entry: &HfApiEntry) -> bool {
    const BLOCKED_PIPELINES: &[&str] = &[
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
    if let Some(ref p) = entry.pipeline_tag {
        let p_low = p.to_ascii_lowercase();
        if BLOCKED_PIPELINES.iter().any(|b| p_low == *b) {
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
    let id_low = entry.id.to_ascii_lowercase();
    if BLOCKED_KEYWORDS.iter().any(|k| id_low.contains(k)) {
        return false;
    }
    for tag in &entry.tags {
        let t_low = tag.to_ascii_lowercase();
        if BLOCKED_KEYWORDS.iter().any(|k| t_low == *k || t_low.contains(k)) {
            return false;
        }
    }
    true
}

#[tauri::command]
pub async fn hf_search_models(
    query: String,
    sort: Option<String>,
    official: Option<bool>,
    source: Option<String>,
    base_url: Option<String>,
    token: Option<String>,
) -> Result<Vec<HfModel>, String> {
    if source.as_deref() == Some("modelscope") {
        return super::modelscope::ms_search_models(query, sort, official, base_url, token).await;
    }

    let sort = match sort.as_deref() {
        Some("likes") => "likes",
        Some("downloads") => "downloads",
        _ => "trendingScore",
    };
    let official_q = if official.unwrap_or(false) {
        format!("&author={OFFICIAL_AUTHOR}")
    } else {
        String::new()
    };

    let expand = "&expand[]=gguf&expand[]=likes&expand[]=downloads&expand[]=lastModified&expand[]=pipeline_tag&expand[]=tags";

    let url = if query.trim().is_empty() {
        format!("{HF_API}/models?filter=gguf{official_q}&sort={sort}&direction=-1&limit={LIMIT}{expand}")
    } else {
        format!(
            "{HF_API}/models?filter=gguf{official_q}&search={}&sort={sort}&direction=-1&limit={LIMIT}{expand}",
            encode_query(query.trim())
        )
    };

    let res = send_hf_request(&url).await?;

    let entries: Vec<HfApiEntry> = res
        .json()
        .await
        .map_err(|e| format!("Bad response from Hugging Face: {e}"))?;

    let entries: Vec<HfApiEntry> = entries
        .into_iter()
        .filter(|e| is_llm_gguf_entry(e))
        .collect();

    let authors: Vec<String> = {
        let mut seen = std::collections::HashSet::new();
        entries
            .iter()
            .map(|e| e.id.split('/').next().unwrap_or(&e.id).to_string())
            .filter(|a| seen.insert(a.clone()))
            .collect()
    };

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
        .timeout(Duration::from_millis(2500))
        .connect_timeout(Duration::from_millis(2000))
        .build()
        .unwrap_or_default();

    let resolved = futures_util::future::join_all(authors.into_iter().map(|a| {
        let c = client.clone();
        async move {
            let cached = avatar_cache().lock().unwrap().get(&a).cloned();
            let url = match cached {
                Some(v) => v,
                None => {
                    let v = resolve_avatar(&c, &a).await;
                    avatar_cache().lock().unwrap().insert(a.clone(), v.clone());
                    v
                }
            };
            (a, url)
        }
    }))
    .await;
    let avatar_map: HashMap<String, Option<String>> = resolved.into_iter().collect();

    Ok(entries
        .into_iter()
        .map(|e| {
            let author = e.id.split('/').next().unwrap_or(&e.id).to_string();
            let is_official = author == OFFICIAL_AUTHOR;
            let web_url = format!("https://huggingface.co/{}", e.id);
            HfModel {
                id: e.id,
                avatar_url: avatar_map.get(&author).cloned().flatten(),
                author,
                likes: e.likes,
                downloads: e.downloads,
                last_modified: e.last_modified,
                params_total: e.gguf.and_then(|g| g.total),
                source: "huggingface".to_string(),
                is_official,
                default_branch: "main".to_string(),
                web_url,
            }
        })
        .collect())
}

#[tauri::command]
pub async fn hf_model_details(
    model_id: String,
    source: Option<String>,
    base_url: Option<String>,
    token: Option<String>,
) -> Result<HfModelDetails, String> {
    if source.as_deref() == Some("modelscope") {
        return super::modelscope::ms_model_details(model_id, base_url, token).await;
    }

    let url = format!("{HF_API}/models/{}", encode_path(&model_id));
    let res = send_hf_request(&url).await?;

    let json = res
        .json::<serde_json::Value>()
        .await
        .map_err(|e| format!("Bad response from Hugging Face: {e}"))?;

    let gguf = &json["gguf"];
    let params_total = gguf["total"].as_u64();
    let architecture = gguf["architecture"]
        .as_str()
        .or(json["config"]["model_type"].as_str())
        .map(|s| s.to_string());
    let context_length = gguf["context_length"].as_u64();
    let id = json["id"].as_str().unwrap_or(&model_id).to_string();
    let author = json["author"].as_str().unwrap_or("").to_string();
    let web_url = format!("https://huggingface.co/{id}");

    Ok(HfModelDetails {
        id,
        author,
        params_total,
        architecture,
        context_length,
        downloads: json["downloads"].as_u64().unwrap_or(0),
        likes: json["likes"].as_u64().unwrap_or(0),
        source: "huggingface".to_string(),
        default_branch: "main".to_string(),
        web_url,
        avatar_url: None,
    })
}

#[tauri::command]
pub async fn hf_readme(
    model_id: String,
    source: Option<String>,
    revision: Option<String>,
    base_url: Option<String>,
    token: Option<String>,
) -> Result<String, String> {
    if source.as_deref() == Some("modelscope") {
        return super::modelscope::ms_readme(model_id, revision, base_url, token).await;
    }

    let url = format!(
        "https://huggingface.co/{}/raw/main/README.md",
        encode_path(&model_id)
    );
    let res = send_hf_request(&url).await?;

    res.text()
        .await
        .map_err(|e| format!("Bad response from Hugging Face: {e}"))
}

fn encode_path(id: &str) -> String {
    id.trim()
        .split('/')
        .map(encode_query)
        .collect::<Vec<_>>()
        .join("/")
}
