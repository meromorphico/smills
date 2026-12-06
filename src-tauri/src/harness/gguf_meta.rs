use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThinkingKind {
    None,
    Toggle,
    Effort,
    Budget,
}

fn default_thinking_budget() -> i32 {
    -1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThinkingCapability {
    pub kind: ThinkingKind,
    pub can_disable: bool,
    pub efforts: Vec<String>,
    #[serde(default)]
    pub budgets: Vec<i32>,
    pub default_enabled: bool,
    pub default_effort: String,
    #[serde(default = "default_thinking_budget")]
    pub default_budget: i32,
    pub template_var: Option<String>,
    pub uses_budget: bool,
}

impl ThinkingCapability {
    pub fn none() -> Self {
        Self {
            kind: ThinkingKind::None,
            can_disable: true,
            efforts: Vec::new(),
            budgets: Vec::new(),
            default_enabled: false,
            default_effort: "medium".to_string(),
            default_budget: -1,
            template_var: None,
            uses_budget: false,
        }
    }
}

pub fn sort_efforts(raw: Vec<String>) -> Vec<String> {
    let order = ["minimal", "low", "medium", "high", "xhigh", "max"];
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in raw {
        let low = item.trim().to_ascii_lowercase();
        let canonical = match low.as_str() {
            "minimal" | "min" => "minimal",
            "low" => "low",
            "medium" | "med" => "medium",
            "high" => "high",
            "xhigh" => "xhigh",
            "max" => "max",
            _ => continue,
        };
        if seen.insert(canonical.to_string()) {
            out.push(canonical.to_string());
        }
    }
    out.sort_by_key(|e| order.iter().position(|o| *o == e.as_str()).unwrap_or(99));
    out
}

fn read_u32_le<R: Read>(r: &mut R) -> std::io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64_le<R: Read>(r: &mut R) -> std::io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_gguf_string<R: Read + Seek>(r: &mut R, max_bytes: u64) -> std::io::Result<Option<String>> {
    let len = read_u64_le(r)?;
    if len > max_bytes {
        r.seek(SeekFrom::Current(len as i64))?;
        return Ok(None);
    }
    let mut buf = vec![0u8; len as usize];
    r.read_exact(&mut buf)?;
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn scalar_size(vtype: u32) -> Option<u64> {
    match vtype {
        0 | 1 | 7 => Some(1),
        2 | 3 => Some(2),
        4 | 5 | 6 => Some(4),
        10 | 11 | 12 => Some(8),
        _ => None,
    }
}

fn skip_gguf_value<R: Read + Seek>(r: &mut R, vtype: u32) -> std::io::Result<()> {
    if let Some(sz) = scalar_size(vtype) {
        r.seek(SeekFrom::Current(sz as i64))?;
        return Ok(());
    }
    match vtype {
        8 => {
            let len = read_u64_le(r)?;
            r.seek(SeekFrom::Current(len as i64))?;
        }
        9 => {
            let elem_type = read_u32_le(r)?;
            let count = read_u64_le(r)?;
            if let Some(sz) = scalar_size(elem_type) {
                let total = count.saturating_mul(sz);
                r.seek(SeekFrom::Current(total as i64))?;
            } else {
                for _ in 0..count {
                    skip_gguf_value(r, elem_type)?;
                }
            }
        }
        _ => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "unknown gguf type",
            ));
        }
    }
    Ok(())
}

pub fn read_gguf_chat_template(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    let mut r = BufReader::with_capacity(65_536, file);
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic).ok()?;
    if &magic != b"GGUF" {
        return None;
    }
    let version = read_u32_le(&mut r).ok()?;
    if version < 2 || version > 3 {
        return None;
    }
    let _tensor_count = read_u64_le(&mut r).ok()?;
    let kv_count = read_u64_le(&mut r).ok()?;
    if kv_count > 100_000 {
        return None;
    }

    for _ in 0..kv_count {
        let key_opt = read_gguf_string(&mut r, 4096).ok()?;
        let vtype = read_u32_le(&mut r).ok()?;
        if let Some(key) = key_opt {
            if key == "tokenizer.chat_template" && vtype == 8 {
                return read_gguf_string(&mut r, 2 * 1024 * 1024).ok()?;
            }
        }
        skip_gguf_value(&mut r, vtype).ok()?;
    }
    None
}

pub fn parse_chat_template_thinking(tpl: &str) -> ThinkingCapability {
    if tpl.trim().is_empty() {
        return ThinkingCapability::none();
    }

    static RE_EFFORT_LIST: OnceLock<Regex> = OnceLock::new();
    static RE_EFFORT_EQ: OnceLock<Regex> = OnceLock::new();
    static RE_EFFORT_DEFAULT: OnceLock<Regex> = OnceLock::new();
    static RE_ENABLE_DEFAULT_FALSE: OnceLock<Regex> = OnceLock::new();
    static RE_THINKING_VAR: OnceLock<Regex> = OnceLock::new();

    let has_enable_thinking = tpl.contains("enable_thinking");
    let has_is_thinking = tpl.contains("is_thinking");
    let has_thinking_var = RE_THINKING_VAR
        .get_or_init(|| Regex::new(r"\b(?:thinking|think_mode)\b").unwrap())
        .is_match(tpl)
        && (tpl.contains("thinking is")
            || tpl.contains("if thinking")
            || tpl.contains("thinking|default")
            || tpl.contains("thinking | default")
            || tpl.contains("if think_mode"));
    let has_reasoning_effort = tpl.contains("reasoning_effort") || tpl.contains("thinking_effort");
    let has_think_tokens = tpl.contains("<think>")
        || tpl.contains("</think>")
        || tpl.contains("<|thought|>")
        || tpl.contains("<|channel>thought")
        || tpl.contains("<thought>")
        || tpl.contains("◁think▷");

    let template_var = if has_enable_thinking {
        Some("enable_thinking".to_string())
    } else if has_is_thinking {
        Some("is_thinking".to_string())
    } else if has_thinking_var {
        Some("thinking".to_string())
    } else {
        None
    };

    let default_disabled = RE_ENABLE_DEFAULT_FALSE
        .get_or_init(|| {
            Regex::new(r"(?i)(?:enable_thinking|thinking|is_thinking)\s*(?:\|\s*default\(\s*false\s*\)|is\s+defined\s+and\s+(?:enable_thinking|thinking|is_thinking)\s+is\s+true)").unwrap()
        })
        .is_match(tpl);
    let default_enabled = !default_disabled;

    if has_reasoning_effort {
        let mut collected: Vec<String> = Vec::new();
        let re_list = RE_EFFORT_LIST.get_or_init(|| {
            Regex::new(r"(?i)(?:reasoning_effort|thinking_effort)[^\n]{0,80}(?:not\s+in|in)\s*[\(\[]([^\)\]]+)[\)\]]").unwrap()
        });
        for cap in re_list.captures_iter(tpl) {
            for part in cap[1].split(',') {
                let cleaned = part.trim().trim_matches(['\'', '"', ' ']);
                if !cleaned.is_empty() {
                    collected.push(cleaned.to_string());
                }
            }
        }
        let re_eq = RE_EFFORT_EQ.get_or_init(|| {
            Regex::new(r#"(?i)(?:reasoning_effort|thinking_effort)\s*==\s*['"]([a-zA-Z]+)['"]"#).unwrap()
        });
        for cap in re_eq.captures_iter(tpl) {
            collected.push(cap[1].to_string());
        }
        let has_none_level = collected.iter().any(|c| c.eq_ignore_ascii_case("none"));
        let mut efforts = sort_efforts(collected);
        if efforts.len() < 2 {
            efforts = vec!["low".to_string(), "medium".to_string(), "high".to_string()];
        }
        let default_effort = RE_EFFORT_DEFAULT
            .get_or_init(|| {
                Regex::new(r#"(?i)(?:reasoning_effort|thinking_effort)\s*\|\s*default\(\s*['"]([a-zA-Z]+)['"]"#).unwrap()
            })
            .captures(tpl)
            .map(|c| c[1].to_ascii_lowercase())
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
            can_disable: template_var.is_some() || has_none_level,
            efforts,
            budgets: Vec::new(),
            default_enabled: if template_var.is_some() { default_enabled } else { true },
            default_effort,
            default_budget: -1,
            template_var,
            uses_budget: false,
        };
    }

    if template_var.is_some() || has_think_tokens {
        return ThinkingCapability {
            kind: ThinkingKind::Toggle,
            can_disable: template_var.is_some(),
            efforts: Vec::new(),
            budgets: Vec::new(),
            default_enabled: if template_var.is_some() { default_enabled } else { true },
            default_effort: "medium".to_string(),
            default_budget: -1,
            template_var,
            uses_budget: false,
        };
    }

    ThinkingCapability::none()
}

pub fn inspect_gguf_thinking(path: &Path) -> ThinkingCapability {
    match read_gguf_chat_template(path) {
        Some(tpl) => parse_chat_template_thinking(&tpl),
        None => ThinkingCapability::none(),
    }
}
