use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeepLinkTarget {
    pub raw_url: String,
    pub provider: String,
    pub owner: String,
    pub model: String,
    pub model_id: String,
    pub file: Option<String>,
    pub quant: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PendingDeepLinksPayload {
    pub targets: Vec<DeepLinkTarget>,
    pub errors: Vec<String>,
}

#[derive(Default)]
pub struct DeepLinkState {
    pending: Mutex<Vec<DeepLinkTarget>>,
    errors: Mutex<Vec<String>>,
    frontend_ready: AtomicBool,
}

fn is_valid_segment(seg: &str) -> bool {
    !seg.is_empty()
        && seg.len() <= 128
        && seg != "."
        && seg != ".."
        && !seg.contains("..")
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn sanitize_query_param(val: &str) -> Option<String> {
    let trimmed = val.trim();
    if trimmed.is_empty()
        || trimmed.len() > 256
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.chars().any(|c| c.is_control())
    {
        return None;
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
    {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn parse_smills_url(url: &Url) -> Result<DeepLinkTarget, String> {
    if !url.scheme().eq_ignore_ascii_case("smills") {
        return Err(format!("Unsupported URL scheme: {}", url.scheme()));
    }
    if !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return Err("Unexpected credentials or port in deep-link URL".to_string());
    }

    let host = url
        .host_str()
        .ok_or_else(|| "Missing host in smills:// deep link".to_string())?;

    let raw_path = url.path();
    if raw_path.contains('\\') || raw_path.contains("..") {
        return Err("Invalid path characters in deep-link URL".to_string());
    }

    let trimmed_path = raw_path.strip_prefix('/').unwrap_or(raw_path);
    let trimmed_path = trimmed_path.strip_suffix('/').unwrap_or(trimmed_path);
    let segments: Vec<&str> = if trimmed_path.is_empty() {
        Vec::new()
    } else {
        trimmed_path.split('/').collect()
    };

    let (provider, owner, model) = if host.eq_ignore_ascii_case("hf") {
        if segments.len() != 2 {
            return Err("Expected smills://hf/{owner}/{model}".to_string());
        }
        ("huggingface", segments[0], segments[1])
    } else if host.eq_ignore_ascii_case("ms") {
        if segments.len() != 2 {
            return Err("Expected smills://ms/{owner}/{model}".to_string());
        }
        ("modelscope", segments[0], segments[1])
    } else if host.eq_ignore_ascii_case("model") {
        if segments.len() != 3 {
            return Err("Expected smills://model/{huggingface|modelscope}/{owner}/{model}".to_string());
        }
        let provider = if segments[0].eq_ignore_ascii_case("huggingface") {
            "huggingface"
        } else if segments[0].eq_ignore_ascii_case("modelscope") {
            "modelscope"
        } else {
            return Err(format!("Unknown model provider in deep link: {}", segments[0]));
        };
        (provider, segments[1], segments[2])
    } else {
        return Err(format!("Unknown deep-link host: {host}"));
    };

    if !is_valid_segment(owner) || !is_valid_segment(model) {
        return Err("Invalid owner or model identifier in deep link".to_string());
    }

    let mut file: Option<String> = None;
    let mut quant: Option<String> = None;
    for (k, v) in url.query_pairs() {
        if k.eq_ignore_ascii_case("file") && file.is_none() {
            file = sanitize_query_param(&v);
        } else if k.eq_ignore_ascii_case("quant") && quant.is_none() {
            quant = sanitize_query_param(&v);
        }
    }

    Ok(DeepLinkTarget {
        raw_url: url.as_str().to_string(),
        provider: provider.to_string(),
        owner: owner.to_string(),
        model: model.to_string(),
        model_id: format!("{owner}/{model}"),
        file,
        quant,
    })
}

pub fn focus_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn handle_incoming_url(app: &AppHandle, url: &Url) {
    if !url.scheme().eq_ignore_ascii_case("smills") {
        return;
    }

    let state = app.state::<DeepLinkState>();
    let ready = state.frontend_ready.load(Ordering::SeqCst);

    match parse_smills_url(url) {
        Ok(target) => {
            if ready {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.emit("smills-deep-link", &target);
                } else {
                    let _ = app.emit("smills-deep-link", &target);
                }
            } else {
                let mut guard = state.pending.lock().unwrap_or_else(|e| e.into_inner());
                guard.push(target);
            }
        }
        Err(err) => {
            eprintln!("[deep-link] Rejected invalid URL '{}': {}", url.as_str(), err);
            if ready {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.emit("smills-deep-link-error", &err);
                } else {
                    let _ = app.emit("smills-deep-link-error", &err);
                }
            } else {
                let mut guard = state.errors.lock().unwrap_or_else(|e| e.into_inner());
                guard.push(err);
            }
        }
    }
}

#[cfg(desktop)]
pub fn setup_deep_links(app: &AppHandle) {
    use tauri_plugin_deep_link::DeepLinkExt;

    if let Err(err) = app.deep_link().register_all() {
        if !matches!(err, tauri_plugin_deep_link::Error::UnsupportedPlatform) {
            eprintln!("[deep-link] Failed to register protocol schemes: {err}");
        }
    }

    match app.deep_link().get_current() {
        Ok(Some(urls)) => {
            for url in urls {
                handle_incoming_url(app, &url);
            }
        }
        Ok(None) => {}
        Err(err) => {
            eprintln!("[deep-link] Failed to inspect initial deep-link URLs: {err}");
        }
    }

    let handle = app.clone();
    app.deep_link().on_open_url(move |event| {
        focus_main_window(&handle);
        for url in event.urls() {
            handle_incoming_url(&handle, &url);
        }
    });
}

#[tauri::command]
pub fn take_pending_deep_links(state: tauri::State<'_, DeepLinkState>) -> PendingDeepLinksPayload {
    let mut pending = state.pending.lock().unwrap_or_else(|e| e.into_inner());
    let mut errors = state.errors.lock().unwrap_or_else(|e| e.into_inner());
    state.frontend_ready.store(true, Ordering::SeqCst);
    PendingDeepLinksPayload {
        targets: std::mem::take(&mut *pending),
        errors: std::mem::take(&mut *errors),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hf_shorthand_and_query() {
        let u = Url::parse("smills://hf/Qwen/Qwen2.5-3B-Instruct-GGUF?quant=Q4_K_M&file=qwen2.5-3b-instruct-q4_k_m.gguf").unwrap();
        let parsed = parse_smills_url(&u).unwrap();
        assert_eq!(parsed.provider, "huggingface");
        assert_eq!(parsed.owner, "Qwen");
        assert_eq!(parsed.model, "Qwen2.5-3B-Instruct-GGUF");
        assert_eq!(parsed.model_id, "Qwen/Qwen2.5-3B-Instruct-GGUF");
        assert_eq!(parsed.quant.as_deref(), Some("Q4_K_M"));
        assert_eq!(parsed.file.as_deref(), Some("qwen2.5-3b-instruct-q4_k_m.gguf"));
    }

    #[test]
    fn parses_ms_and_long_forms() {
        let u1 = Url::parse("smills://ms/Qwen/Qwen3-8B-GGUF/").unwrap();
        let p1 = parse_smills_url(&u1).unwrap();
        assert_eq!(p1.provider, "modelscope");
        assert_eq!(p1.model_id, "Qwen/Qwen3-8B-GGUF");

        let u2 = Url::parse("smills://model/huggingface/bartowski/Llama-3.2-3B-Instruct-GGUF").unwrap();
        let p2 = parse_smills_url(&u2).unwrap();
        assert_eq!(p2.provider, "huggingface");
        assert_eq!(p2.model_id, "bartowski/Llama-3.2-3B-Instruct-GGUF");

        let u3 = Url::parse("smills://model/modelscope/owner_1/model.v2").unwrap();
        let p3 = parse_smills_url(&u3).unwrap();
        assert_eq!(p3.provider, "modelscope");
        assert_eq!(p3.model_id, "owner_1/model.v2");
    }

    #[test]
    fn rejects_invalid_urls() {
        for bad in [
            "https://hf/owner/model",
            "smills://evil.com/owner/model",
            "smills://hf/owner",
            "smills://hf/owner/model/extra",
            "smills://hf/../model",
            "smills://hf/owner/..model",
            "smills://hf/owner/model%2Fextra",
            "smills://hf/owner/model;rm",
            "smills://model/openai/owner/model",
            "smills://user:pass@hf/owner/model",
        ] {
            let u = Url::parse(bad).unwrap();
            assert!(parse_smills_url(&u).is_err(), "expected error for {bad}");
        }
    }

    #[test]
    fn sanitizes_unsafe_query_params() {
        let u = Url::parse("smills://hf/owner/model?file=../secret.gguf&quant=Q4_K_M").unwrap();
        let parsed = parse_smills_url(&u).unwrap();
        assert_eq!(parsed.file, None);
        assert_eq!(parsed.quant.as_deref(), Some("Q4_K_M"));
    }
}
