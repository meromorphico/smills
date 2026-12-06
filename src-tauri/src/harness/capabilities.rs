use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::file_state::smills_home_dir;
use super::gguf_meta::{sort_efforts, ThinkingCapability, ThinkingKind};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ModelsDevDiskCache {
    pub fetched_at_secs: u64,
    pub by_provider: HashMap<String, HashMap<String, ThinkingCapability>>,
}

struct RegistryState {
    cache: Mutex<Option<ModelsDevDiskCache>>,
    overrides: Mutex<HashMap<String, ThinkingCapability>>,
}

static STATE: OnceLock<RegistryState> = OnceLock::new();

fn state() -> &'static RegistryState {
    STATE.get_or_init(|| RegistryState {
        cache: Mutex::new(None),
        overrides: Mutex::new(HashMap::new()),
    })
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn disk_cache_path() -> PathBuf {
    let dir = smills_home_dir();
    let _ = fs::create_dir_all(&dir);
    dir.join("models_dev_cache.json")
}

pub fn build_openrouter_capability(
    supported_params: &[String],
    mandatory: Option<bool>,
    default_enabled: Option<bool>,
    default_effort: Option<&str>,
    raw_efforts: Option<&[String]>,
    has_reasoning_obj: bool,
) -> ThinkingCapability {
    if has_reasoning_obj {
        let is_mandatory = mandatory.unwrap_or(false);
        let raw_list: Vec<String> = raw_efforts.map(|s| s.to_vec()).unwrap_or_default();
        let has_none = raw_list.iter().any(|e| e.eq_ignore_ascii_case("none"));
        let efforts = sort_efforts(raw_list);
        let def_effort = default_effort
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|e| efforts.iter().any(|x| x == e))
            .or_else(|| {
                if efforts.iter().any(|e| e == "medium") {
                    Some("medium".to_string())
                } else {
                    efforts.first().cloned()
                }
            })
            .unwrap_or_else(|| "medium".to_string());
        let def_enabled = if is_mandatory && !has_none {
            true
        } else {
            default_enabled.unwrap_or(true)
        };

        if efforts.len() >= 2 {
            return ThinkingCapability {
                kind: ThinkingKind::Effort,
                can_disable: !is_mandatory || has_none,
                efforts,
                default_enabled: def_enabled,
                default_effort: def_effort,
                template_var: None,
                budgets: Vec::new(),
                default_budget: -1,
                uses_budget: false,
            };
        }

        return ThinkingCapability {
            kind: ThinkingKind::Toggle,
            can_disable: !is_mandatory,
            efforts: Vec::new(),
            default_enabled: def_enabled,
            default_effort: def_effort,
            template_var: None,
            budgets: Vec::new(),
            default_budget: -1,
            uses_budget: false,
        };
    }

    let has_reasoning = supported_params
        .iter()
        .any(|p| p.eq_ignore_ascii_case("reasoning") || p.eq_ignore_ascii_case("include_reasoning"));
    let has_effort = supported_params
        .iter()
        .any(|p| p.eq_ignore_ascii_case("reasoning_effort"));

    if has_reasoning {
        if has_effort {
            return ThinkingCapability {
                kind: ThinkingKind::Effort,
                can_disable: true,
                efforts: vec!["low".to_string(), "medium".to_string(), "high".to_string()],
                default_enabled: true,
                default_effort: "medium".to_string(),
                template_var: None,
                budgets: Vec::new(),
                default_budget: -1,
                uses_budget: false,
            };
        }
        return ThinkingCapability {
            kind: ThinkingKind::Toggle,
            can_disable: true,
            efforts: Vec::new(),
            default_enabled: true,
            default_effort: "medium".to_string(),
            template_var: None,
            budgets: Vec::new(),
            default_budget: -1,
            uses_budget: false,
        };
    }

    ThinkingCapability::none()
}

pub fn resolve_gemini_capability(
    model_id: &str,
    catalog: Option<&HashMap<String, HashMap<String, ThinkingCapability>>>,
) -> ThinkingCapability {
    let id = model_id
        .trim()
        .strip_prefix("models/")
        .unwrap_or(model_id.trim())
        .to_ascii_lowercase();

    let from_catalog = catalog.and_then(|c| lookup_models_dev(c, "gemini", &id));

    if id.starts_with("gemini-4") {
        let is_high_tier = id.contains("neon") || id.contains("hydrogen");
        let efforts = if is_high_tier {
            vec!["low".into(), "medium".into(), "high".into(), "xhigh".into()]
        } else {
            vec!["low".into(), "medium".into(), "high".into()]
        };
        let default_effort = if is_high_tier { "high" } else { "medium" }.to_string();
        return ThinkingCapability {
            kind: ThinkingKind::Effort,
            can_disable: false,
            efforts,
            budgets: Vec::new(),
            default_enabled: true,
            default_effort,
            default_budget: -1,
            template_var: None,
            uses_budget: false,
        };
    }

    if id.starts_with("gemini-3") {
        let (efforts, default_effort) = if id.starts_with("gemini-3.8") {
            (vec!["low".into(), "medium".into(), "high".into()], "medium")
        } else if id.starts_with("gemini-3.1-pro") {
            (vec!["low".into(), "medium".into(), "high".into()], "high")
        } else if id.starts_with("gemini-3-pro") {
            (vec!["low".into(), "high".into()], "high")
        } else if id.starts_with("gemini-3.5-flash-lite") || id.starts_with("gemini-3.1-flash-lite") {
            (vec!["minimal".into(), "low".into(), "medium".into(), "high".into()], "minimal")
        } else if id.starts_with("gemini-3.6-flash") {
            (vec!["minimal".into(), "low".into(), "medium".into(), "high".into()], "medium")
        } else if id.contains("flash") {
            (vec!["minimal".into(), "low".into(), "medium".into(), "high".into()], "high")
        } else {
            (vec!["low".into(), "medium".into(), "high".into()], "medium")
        };
        return ThinkingCapability {
            kind: ThinkingKind::Effort,
            can_disable: false,
            efforts,
            budgets: Vec::new(),
            default_enabled: true,
            default_effort: default_effort.to_string(),
            default_budget: -1,
            template_var: None,
            uses_budget: false,
        };
    }

    if id.starts_with("gemini-2.5") {
        if id.contains("pro") {
            return ThinkingCapability {
                kind: ThinkingKind::Budget,
                can_disable: false,
                efforts: Vec::new(),
                budgets: vec![-1, 1024, 8192, 24576, 32768],
                default_enabled: true,
                default_effort: "medium".to_string(),
                default_budget: -1,
                template_var: None,
                uses_budget: true,
            };
        }
        let is_flash_lite = id.contains("flash-lite");
        return ThinkingCapability {
            kind: ThinkingKind::Budget,
            can_disable: true,
            efforts: Vec::new(),
            budgets: vec![-1, 1024, 8192, 24576],
            default_enabled: !is_flash_lite,
            default_effort: "medium".to_string(),
            default_budget: -1,
            template_var: None,
            uses_budget: true,
        };
    }

    if id.starts_with("gemma-4") {
        if let Some(cat) = from_catalog {
            if cat.kind != ThinkingKind::None {
                return cat;
            }
        }
        return ThinkingCapability {
            kind: ThinkingKind::Toggle,
            can_disable: true,
            efforts: Vec::new(),
            budgets: Vec::new(),
            default_enabled: true,
            default_effort: "medium".to_string(),
            default_budget: -1,
            template_var: None,
            uses_budget: false,
        };
    }

    if let Some(cat) = from_catalog {
        if cat.kind != ThinkingKind::None {
            return cat;
        }
    }

    if id.contains("thinking") {
        return ThinkingCapability {
            kind: ThinkingKind::Toggle,
            can_disable: false,
            efforts: Vec::new(),
            default_enabled: true,
            default_effort: "medium".to_string(),
            template_var: None,
            budgets: Vec::new(),
            default_budget: -1,
            uses_budget: false,
        };
    }

    ThinkingCapability::none()
}

pub fn resolve_groq_capability(
    model_id: &str,
    catalog: Option<&HashMap<String, HashMap<String, ThinkingCapability>>>,
) -> ThinkingCapability {
    let id = model_id.trim().to_ascii_lowercase();
    let from_catalog = catalog.and_then(|c| lookup_models_dev(c, "groq", &id));

    if id.contains("muse-spark") {
        return ThinkingCapability {
            kind: ThinkingKind::Effort,
            can_disable: false,
            efforts: vec![
                "low".into(),
                "medium".into(),
                "high".into(),
                "xhigh".into(),
            ],
            default_enabled: true,
            default_effort: "xhigh".to_string(),
            template_var: None,
            budgets: Vec::new(),
            default_budget: -1,
            uses_budget: false,
        };
    }

    if id.contains("gpt-oss") {
        return ThinkingCapability {
            kind: ThinkingKind::Effort,
            can_disable: false,
            efforts: vec!["low".into(), "medium".into(), "high".into()],
            default_enabled: true,
            default_effort: "medium".to_string(),
            template_var: None,
            budgets: Vec::new(),
            default_budget: -1,
            uses_budget: false,
        };
    }

    if id.contains("qwen3.8") {
        return ThinkingCapability {
            kind: ThinkingKind::Effort,
            can_disable: true,
            efforts: vec!["low".into(), "medium".into(), "high".into()],
            default_enabled: false,
            default_effort: "medium".to_string(),
            template_var: None,
            budgets: Vec::new(),
            default_budget: -1,
            uses_budget: false,
        };
    }

    if id.contains("qwen3") {
        return ThinkingCapability {
            kind: ThinkingKind::Toggle,
            can_disable: true,
            efforts: Vec::new(),
            default_enabled: true,
            default_effort: "medium".to_string(),
            template_var: None,
            budgets: Vec::new(),
            default_budget: -1,
            uses_budget: false,
        };
    }

    if let Some(cat) = from_catalog {
        if cat.kind != ThinkingKind::None {
            return cat;
        }
    }

    if id.contains("qwq")
        || id.contains("deepseek-r1")
        || id.contains("minimax-m2")
        || id.contains("reasoning")
    {
        return ThinkingCapability {
            kind: ThinkingKind::Toggle,
            can_disable: false,
            efforts: Vec::new(),
            default_enabled: true,
            default_effort: "medium".to_string(),
            template_var: None,
            budgets: Vec::new(),
            default_budget: -1,
            uses_budget: false,
        };
    }

    ThinkingCapability::none()
}

fn parse_models_dev_model(model_val: &serde_json::Value) -> ThinkingCapability {
    let reasoning_flag = model_val
        .get("reasoning")
        .and_then(|v| v.as_bool())
        .or_else(|| {
            model_val
                .pointer("/capabilities/reasoning/supported")
                .and_then(|v| v.as_bool())
        })
        .unwrap_or(false);

    let mut has_toggle = false;
    let mut has_budget = false;
    let mut raw_efforts: Vec<String> = Vec::new();
    let mut default_effort_opt: Option<String> = None;

    if let Some(opts) = model_val.get("reasoning_options").and_then(|v| v.as_array()) {
        for opt in opts {
            let kind = opt
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            match kind.as_str() {
                "toggle" => has_toggle = true,
                "budget" => has_budget = true,
                "effort" => {
                    if let Some(vals) = opt.get("values").and_then(|v| v.as_array()) {
                        for val in vals {
                            if let Some(s) = val.as_str() {
                                raw_efforts.push(s.to_string());
                            }
                        }
                    }
                    if let Some(d) = opt.get("default").and_then(|v| v.as_str()) {
                        default_effort_opt = Some(d.to_ascii_lowercase());
                    }
                }
                _ => {}
            }
        }
    }

    if raw_efforts.is_empty() {
        if let Some(vals) = model_val
            .pointer("/capabilities/reasoning/effort")
            .and_then(|v| v.as_array())
        {
            for val in vals {
                if let Some(s) = val.as_str() {
                    raw_efforts.push(s.to_string());
                }
            }
        }
    }
    if model_val
        .pointer("/capabilities/reasoning/toggle")
        .and_then(|v| v.as_bool())
        == Some(true)
    {
        has_toggle = true;
    }

    let has_none_val = raw_efforts.iter().any(|e| e.eq_ignore_ascii_case("none"));
    let efforts = sort_efforts(raw_efforts);

    if efforts.len() >= 2 {
        let default_effort = default_effort_opt
            .filter(|e| efforts.iter().any(|x| x == e))
            .or_else(|| {
                if efforts.iter().any(|e| e == "medium") {
                    Some("medium".to_string())
                } else {
                    efforts.first().cloned()
                }
            })
            .unwrap_or_else(|| "medium".to_string());
        return ThinkingCapability {
            kind: ThinkingKind::Effort,
            can_disable: has_toggle || has_none_val || has_budget,
            efforts,
            default_enabled: true,
            default_effort,
            template_var: None,
            budgets: Vec::new(),
            default_budget: -1,
            uses_budget: has_budget,
        };
    }

    if has_budget && reasoning_flag {
        return ThinkingCapability {
            kind: ThinkingKind::Effort,
            can_disable: true,
            efforts: vec!["low".to_string(), "medium".to_string(), "high".to_string()],
            default_enabled: true,
            default_effort: "medium".to_string(),
            template_var: None,
            budgets: Vec::new(),
            default_budget: -1,
            uses_budget: true,
        };
    }

    if reasoning_flag || has_toggle {
        return ThinkingCapability {
            kind: ThinkingKind::Toggle,
            can_disable: true,
            efforts: Vec::new(),
            default_enabled: true,
            default_effort: "medium".to_string(),
            template_var: None,
            budgets: Vec::new(),
            default_budget: -1,
            uses_budget: false,
        };
    }

    ThinkingCapability::none()
}

fn parse_models_dev_payload(
    root: &serde_json::Value,
) -> HashMap<String, HashMap<String, ThinkingCapability>> {
    let mut out: HashMap<String, HashMap<String, ThinkingCapability>> = HashMap::new();
    let Some(providers) = root.as_object() else {
        return out;
    };
    for (prov_id, prov_val) in providers {
        let Some(models_obj) = prov_val.get("models").and_then(|v| v.as_object()) else {
            continue;
        };
        let mut pmap = HashMap::new();
        for (model_id, model_val) in models_obj {
            let cap = parse_models_dev_model(model_val);
            pmap.insert(model_id.to_ascii_lowercase(), cap);
        }
        if !pmap.is_empty() {
            out.insert(prov_id.to_ascii_lowercase(), pmap);
        }
    }
    out
}

pub fn load_models_dev_from_disk_sync(
) -> Option<HashMap<String, HashMap<String, ThinkingCapability>>> {
    {
        let guard = state().cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref c) = *guard {
            return Some(c.by_provider.clone());
        }
    }
    let path = disk_cache_path();
    let raw = fs::read_to_string(&path).ok()?;
    let parsed: ModelsDevDiskCache = serde_json::from_str(&raw).ok()?;
    let by_provider = parsed.by_provider.clone();
    *state().cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(parsed);
    Some(by_provider)
}

pub async fn ensure_models_dev_catalog() -> HashMap<String, HashMap<String, ThinkingCapability>> {
    const TTL_SECS: u64 = 24 * 3600;
    let now = now_secs();

    {
        let guard = state().cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref c) = *guard {
            if now.saturating_sub(c.fetched_at_secs) < TTL_SECS && !c.by_provider.is_empty() {
                return c.by_provider.clone();
            }
        }
    }

    let path = disk_cache_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<ModelsDevDiskCache>(&raw) {
            if now.saturating_sub(parsed.fetched_at_secs) < TTL_SECS && !parsed.by_provider.is_empty()
            {
                let bp = parsed.by_provider.clone();
                *state().cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(parsed);
                return bp;
            }
        }
    }

    let resp = crate::http_pool::rest_client()
        .get("https://models.dev/api.json")
        .header("User-Agent", "Smills/0.1.0")
        .timeout(Duration::from_secs(15))
        .send()
        .await;

    if let Ok(r) = resp {
        if r.status().is_success() {
            if let Ok(json) = r.json::<serde_json::Value>().await {
                let by_provider = parse_models_dev_payload(&json);
                if !by_provider.is_empty() {
                    let disk = ModelsDevDiskCache {
                        fetched_at_secs: now,
                        by_provider: by_provider.clone(),
                    };
                    if let Ok(ser) = serde_json::to_string(&disk) {
                        let _ = fs::write(&path, ser);
                    }
                    *state().cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(disk);
                    return by_provider;
                }
            }
        }
    }

    load_models_dev_from_disk_sync().unwrap_or_default()
}

pub fn lookup_models_dev(
    by_provider: &HashMap<String, HashMap<String, ThinkingCapability>>,
    provider: &str,
    model_id: &str,
) -> Option<ThinkingCapability> {
    let norm_id = model_id
        .trim()
        .strip_prefix("models/")
        .unwrap_or(model_id.trim())
        .to_ascii_lowercase();
    let stripped_tag = norm_id.split(':').next().unwrap_or(&norm_id).to_string();
    let tail = stripped_tag.rsplit('/').next().unwrap_or(&stripped_tag).to_string();

    let prov_keys: Vec<&str> = match provider {
        "gemini" => vec!["google", "google-vertex", "openrouter"],
        "groq" => vec!["groq", "openrouter"],
        "openrouter" => vec!["openrouter"],
        _ => vec![provider],
    };

    for pk in prov_keys {
        if let Some(pmap) = by_provider.get(pk) {
            if let Some(c) = pmap.get(&norm_id) {
                return Some(c.clone());
            }
            if let Some(c) = pmap.get(&stripped_tag) {
                return Some(c.clone());
            }
            if let Some(c) = pmap.get(&tail) {
                return Some(c.clone());
            }
            for (k, v) in pmap {
                let k_tail = k.rsplit('/').next().unwrap_or(k);
                if k_tail == tail || k_tail == stripped_tag {
                    return Some(v.clone());
                }
            }
        }
    }
    None
}

pub fn set_runtime_override(model_key: &str, cap: ThinkingCapability) {
    state()
        .overrides
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(model_key.to_ascii_lowercase(), cap);
}

pub fn get_runtime_override(model_key: &str) -> Option<ThinkingCapability> {
    state()
        .overrides
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&model_key.to_ascii_lowercase())
        .cloned()
}
