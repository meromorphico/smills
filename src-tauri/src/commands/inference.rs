

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

use super::engine::EngineState;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentRef {
    pub name: String,
    #[serde(default)]
    pub ext: String,
    #[serde(default)]
    pub mime: String,
    pub kind: String,
    #[serde(default)]
    pub storage_path: Option<String>,
    #[serde(default)]
    pub data_url: Option<String>,
    #[serde(default)]
    pub text_content: Option<String>,
    #[serde(default)]
    pub line_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: serde_json::Value,
    #[serde(default)]
    pub attachments: Vec<AttachmentRef>,
    #[serde(default, skip_serializing, alias = "createdAt", alias = "timestamp")]
    pub created_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GenerationResult {
    pub content: String,
    pub model_name: String,
    pub total_time_ms: f64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub tokens_per_sec: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StreamStats {
    pub id: u64,
    pub client_stream_id: Option<String>,
    pub mode: String,
    pub model_name: String,
    pub ttft_ms: f64,
    pub total_time_ms: f64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub tokens_per_sec: f64,
    #[serde(default)]
    pub cached_tokens: u64,
    #[serde(default)]
    pub cache_write_tokens: u64,
    #[serde(default)]
    pub cost_usd: Option<f64>,
    #[serde(default)]
    pub last_round_prompt_tokens: u64,
    #[serde(default)]
    pub last_round_cached_tokens: u64,
    #[serde(default)]
    pub last_round_tool_output_tokens: usize,
}

#[derive(Deserialize)]
struct LlamaResponse {
    #[serde(default)]
    usage: Option<LlamaUsage>,
    choices: Vec<LlamaChoice>,
}

#[derive(Deserialize)]
struct LlamaUsage {
    #[serde(default)]
    prompt_tokens: u64,
    #[serde(default)]
    completion_tokens: u64,
}

#[derive(Deserialize)]
struct LlamaChoice {
    message: LlamaMessage,
}

#[derive(Deserialize)]
struct LlamaMessage {
    #[serde(default)]
    content: Option<String>,
}


#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SamplingParams {
    #[serde(default)]
    pub temperature: Option<f64>,
    #[serde(default)]
    pub top_p: Option<f64>,
    #[serde(default)]
    pub top_k: Option<u32>,
    #[serde(default)]
    pub min_p: Option<f64>,
    #[serde(default)]
    pub repeat_penalty: Option<f64>,
    #[serde(default)]
    pub presence_penalty: Option<f64>,
    #[serde(default)]
    pub max_tokens: Option<u32>,
}

#[derive(Clone)]
struct StreamCtx {
    app: Arc<AppHandle>,
    numeric_id: u64,
    client_stream_id: Option<String>,
    mode: String,
    cancel: Arc<AtomicBool>,
    subagent_id: Option<String>,
    subagent_access: Option<crate::harness::subagents::SubagentAccess>,
    flock_member_name: Option<String>,
    enabled_chat_tools: Option<Vec<String>>,
}

impl StreamCtx {
    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    fn is_code(&self) -> bool {
        self.mode == "code"
    }

    fn web_search_config(&self) -> super::web_tools::WebSearchConfig {
        self.app
            .try_state::<super::web_tools::WebSearchState>()
            .map(|s| s.get_config())
            .unwrap_or_default()
    }

    fn is_web_search_enabled(&self) -> bool {
        self.app
            .try_state::<super::web_tools::WebSearchState>()
            .map(|s| s.is_enabled())
            .unwrap_or(true)
    }

    fn emit_json(&self, event: &str, mut payload: serde_json::Value) {
        if self.is_cancelled() {
            return;
        }
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("stream_id".into(), serde_json::json!(self.numeric_id));
            obj.insert("client_stream_id".into(), serde_json::json!(self.client_stream_id));
            obj.insert("mode".into(), serde_json::json!(self.mode));
            if let Some(ref sid) = self.subagent_id {
                obj.insert("subagent_id".into(), serde_json::json!(sid));
                obj.insert("is_subagent_stream".into(), serde_json::json!(true));
            }
        }
        let _ = self.app.emit(event, payload);
    }
}


fn erase_llama_slot(port: u16, slot_id: u64) {
    if let Ok(mut sock) = TcpStream::connect(("127.0.0.1", port)) {
        let _ = sock.set_read_timeout(Some(Duration::from_millis(800)));
        let _ = sock.set_write_timeout(Some(Duration::from_millis(800)));
        let req = format!(
            "POST /slots/{}?action=erase HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            slot_id, port
        );
        let _ = sock.write_all(req.as_bytes());
        let _ = sock.flush();
        let mut buf = [0u8; 256];
        let _ = sock.read(&mut buf);
    }
}

#[derive(Debug, Clone)]
struct ThinkingRunConfig {
    enabled: Option<bool>,
    effort: Option<String>,
    budget: Option<i32>,
    capability: crate::harness::gguf_meta::ThinkingCapability,
}

impl ThinkingRunConfig {
    fn none() -> Self {
        Self {
            enabled: None,
            effort: None,
            budget: None,
            capability: crate::harness::gguf_meta::ThinkingCapability::none(),
        }
    }

    fn effective_budget(&self) -> i32 {
        if let Some(b) = self.budget {
            if self.capability.budgets.contains(&b) || b == -1 || b >= 0 {
                return b;
            }
        }
        self.capability.default_budget
    }

    fn effective_enabled(&self) -> Option<bool> {
        use crate::harness::gguf_meta::ThinkingKind;
        if self.capability.kind == ThinkingKind::None {
            return None;
        }
        if !self.capability.can_disable {
            return Some(true);
        }
        Some(self.enabled.unwrap_or(self.capability.default_enabled))
    }

    fn effective_effort(&self) -> String {
        if let Some(ref e) = self.effort {
            let low = e.trim().to_ascii_lowercase();
            if self.capability.efforts.iter().any(|x| x == &low) {
                return low;
            }
        }
        if !self.capability.default_effort.is_empty() {
            return self.capability.default_effort.clone();
        }
        self.capability
            .efforts
            .first()
            .cloned()
            .unwrap_or_else(|| "medium".to_string())
    }
}

fn resolve_thinking_capability_sync(
    app: &AppHandle,
    cloud_model: Option<&str>,
    local_model: Option<&str>,
    local_path: Option<&str>,
) -> crate::harness::gguf_meta::ThinkingCapability {
    use crate::harness::capabilities;
    use crate::harness::gguf_meta::{inspect_gguf_thinking, ThinkingCapability, ThinkingKind};

    if let Some(cm) = cloud_model.map(str::trim).filter(|s| !s.is_empty()) {
        let (prov, id) = if let Some(rest) = cm.strip_prefix("gemini:") {
            ("gemini", rest.trim())
        } else if let Some(rest) = cm.strip_prefix("groq:") {
            ("groq", rest.trim())
        } else if let Some(rest) = cm.strip_prefix("openrouter:") {
            ("openrouter", rest.trim())
        } else {
            ("openrouter", cm)
        };
        let model_key = format!("{}:{}", prov, id.to_ascii_lowercase());
        if let Some(ov) = capabilities::get_runtime_override(&model_key) {
            return ov;
        }
        let catalog = capabilities::load_models_dev_from_disk_sync();
        return match prov {
            "gemini" => capabilities::resolve_gemini_capability(id, catalog.as_ref()),
            "groq" => capabilities::resolve_groq_capability(id, catalog.as_ref()),
            "openrouter" => {
                if let Some(or_state) = app.try_state::<super::openrouter::OpenRouterState>() {
                    if let Some(cap) =
                        super::openrouter::lookup_cached_openrouter_capability(app, &or_state, id)
                    {
                        if cap.kind != ThinkingKind::None {
                            return cap;
                        }
                    }
                }
                catalog
                    .as_ref()
                    .and_then(|c| capabilities::lookup_models_dev(c, "openrouter", id))
                    .unwrap_or_else(ThinkingCapability::none)
            }
            _ => ThinkingCapability::none(),
        };
    }

    let key_name = local_model
        .or(local_path)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(name) = key_name {
        let model_key = format!("local:{}", name.to_ascii_lowercase());
        if let Some(ov) = capabilities::get_runtime_override(&model_key) {
            return ov;
        }
    }
    if let Some(lm) = local_model.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(resolved) = super::engine::resolve_model_path(app, lm) {
            return inspect_gguf_thinking(&resolved);
        }
    }
    if let Some(lp) = local_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = std::path::PathBuf::from(lp);
        if p.exists() {
            return inspect_gguf_thinking(&p);
        }
    }
    ThinkingCapability::none()
}

fn apply_local_thinking_params(body_map: &mut serde_json::Value, cfg: &ThinkingRunConfig) -> bool {
    use crate::harness::gguf_meta::ThinkingKind;
    let Some(enabled) = cfg.effective_enabled() else {
        return false;
    };
    let mut applied = false;
    if !enabled {
        if cfg.capability.can_disable {
            let var = cfg
                .capability
                .template_var
                .as_deref()
                .unwrap_or("enable_thinking");
            body_map["chat_template_kwargs"] = serde_json::json!({ var: false });
            body_map["reasoning_effort"] = serde_json::json!("none");
            applied = true;
        }
    } else {
        if let Some(ref var) = cfg.capability.template_var {
            body_map["chat_template_kwargs"] = serde_json::json!({ var: true });
            applied = true;
        }
        if cfg.capability.kind == ThinkingKind::Effort {
            body_map["reasoning_effort"] = serde_json::json!(cfg.effective_effort());
            applied = true;
        }
    }
    applied
}

fn apply_cloud_thinking_params(
    provider: CloudProvider,
    body_map: &mut serde_json::Value,
    cfg: &ThinkingRunConfig,
) {
    use crate::harness::gguf_meta::ThinkingKind;
    let Some(enabled) = cfg.effective_enabled() else {
        return;
    };
    match provider {
        CloudProvider::OpenRouter => {
            if !enabled {
                body_map["reasoning"] = serde_json::json!({ "enabled": false });
            } else if cfg.capability.kind == ThinkingKind::Effort {
                body_map["reasoning"] = serde_json::json!({ "effort": cfg.effective_effort() });
            } else {
                body_map["reasoning"] = serde_json::json!({ "enabled": true });
            }
        }
        CloudProvider::Groq => {
            if !enabled {
                body_map["reasoning_effort"] = serde_json::json!("none");
            } else {
                if cfg.capability.kind == ThinkingKind::Effort {
                    body_map["reasoning_effort"] = serde_json::json!(cfg.effective_effort());
                } else {
                    body_map["reasoning_effort"] = serde_json::json!("default");
                }
                let is_gpt_oss = body_map
                    .get("model")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_ascii_lowercase().contains("gpt-oss"))
                    .unwrap_or(false);
                if !is_gpt_oss {
                    body_map["reasoning_format"] = serde_json::json!("parsed");
                }
            }
        }
        CloudProvider::Gemini => {
            if cfg.capability.kind == ThinkingKind::Budget {
                if !enabled && cfg.capability.can_disable {
                    body_map["extra_body"] = serde_json::json!({
                        "google": {
                            "thinking_config": {
                                "thinking_budget": 0,
                                "include_thoughts": false
                            }
                        }
                    });
                } else {
                    body_map["extra_body"] = serde_json::json!({
                        "google": {
                            "thinking_config": {
                                "thinking_budget": cfg.effective_budget(),
                                "include_thoughts": true
                            }
                        }
                    });
                }
            } else if cfg.capability.kind == ThinkingKind::Effort {
                body_map["extra_body"] = serde_json::json!({
                    "google": {
                        "thinking_config": {
                            "thinking_level": cfg.effective_effort(),
                            "include_thoughts": true
                        }
                    }
                });
            } else if !enabled {
                body_map["extra_body"] = serde_json::json!({
                    "google": {
                        "thinking_config": {
                            "thinking_budget": 0,
                            "include_thoughts": false
                        }
                    }
                });
            } else {
                body_map["extra_body"] = serde_json::json!({
                    "google": {
                        "thinking_config": {
                            "include_thoughts": true
                        }
                    }
                });
            }
        }
    }
}

fn apply_gemini_native_thinking_params(body_map: &mut serde_json::Value, cfg: &ThinkingRunConfig) {
    use crate::harness::gguf_meta::ThinkingKind;
    let Some(enabled) = cfg.effective_enabled() else {
        return;
    };
    let thinking_cfg = if cfg.capability.kind == ThinkingKind::Budget || cfg.capability.uses_budget {
        if !enabled && cfg.capability.can_disable {
            serde_json::json!({ "thinkingBudget": 0 })
        } else {
            serde_json::json!({
                "thinkingBudget": cfg.effective_budget(),
                "includeThoughts": true
            })
        }
    } else if cfg.capability.kind == ThinkingKind::Effort {
        serde_json::json!({
            "thinkingLevel": cfg.effective_effort().to_ascii_uppercase(),
            "includeThoughts": true
        })
    } else if !enabled {
        serde_json::json!({ "thinkingBudget": 0 })
    } else {
        serde_json::json!({ "includeThoughts": true })
    };

    if let Some(gc) = body_map
        .get_mut("generationConfig")
        .and_then(|v| v.as_object_mut())
    {
        gc.insert("thinkingConfig".to_string(), thinking_cfg);
    } else {
        body_map["generationConfig"] = serde_json::json!({ "thinkingConfig": thinking_cfg });
    }
}

#[tauri::command]
pub async fn get_thinking_capability(
    app: AppHandle,
    openrouter_state: State<'_, super::openrouter::OpenRouterState>,
    cloud_model: Option<String>,
    local_model: Option<String>,
    local_path: Option<String>,
) -> Result<crate::harness::gguf_meta::ThinkingCapability, String> {
    use crate::harness::capabilities;
    use crate::harness::gguf_meta::{inspect_gguf_thinking, ThinkingCapability, ThinkingKind};

    if let Some(cm) = cloud_model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let (prov, id) = if let Some(rest) = cm.strip_prefix("gemini:") {
            ("gemini", rest.trim())
        } else if let Some(rest) = cm.strip_prefix("groq:") {
            ("groq", rest.trim())
        } else if let Some(rest) = cm.strip_prefix("openrouter:") {
            ("openrouter", rest.trim())
        } else {
            ("openrouter", cm)
        };
        let model_key = format!("{}:{}", prov, id.to_ascii_lowercase());
        if let Some(ov) = capabilities::get_runtime_override(&model_key) {
            return Ok(ov);
        }
        if prov == "openrouter" {
            if let Some(cap) = super::openrouter::lookup_cached_openrouter_capability(
                &app,
                &openrouter_state,
                id,
            ) {
                if cap.kind != ThinkingKind::None {
                    return Ok(cap);
                }
            }
        }
        let catalog = capabilities::ensure_models_dev_catalog().await;
        let resolved = match prov {
            "gemini" => capabilities::resolve_gemini_capability(id, Some(&catalog)),
            "groq" => capabilities::resolve_groq_capability(id, Some(&catalog)),
            "openrouter" => capabilities::lookup_models_dev(&catalog, "openrouter", id)
                .unwrap_or_else(ThinkingCapability::none),
            _ => ThinkingCapability::none(),
        };
        return Ok(resolved);
    }

    let key_name = local_model
        .as_deref()
        .or(local_path.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(name) = key_name {
        let model_key = format!("local:{}", name.to_ascii_lowercase());
        if let Some(ov) = capabilities::get_runtime_override(&model_key) {
            return Ok(ov);
        }
    }

    if let Some(lm) = local_model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(resolved) = super::engine::resolve_model_path(&app, lm) {
            return Ok(inspect_gguf_thinking(&resolved));
        }
    }

    if let Some(lp) = local_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let p = std::path::PathBuf::from(lp);
        if p.exists() {
            return Ok(inspect_gguf_thinking(&p));
        }
    }

    Ok(ThinkingCapability::none())
}

fn resolve_cloud_modalities_sync(
    app: &AppHandle,
    cloud_model: &str,
) -> Vec<String> {
    let cm = cloud_model.trim();
    let (prov, id) = if let Some(rest) = cm.strip_prefix("gemini:") {
        ("gemini", rest.trim())
    } else if let Some(rest) = cm.strip_prefix("groq:") {
        ("groq", rest.trim())
    } else if let Some(rest) = cm.strip_prefix("openrouter:") {
        ("openrouter", rest.trim())
    } else {
        ("openrouter", cm)
    };
    match prov {
        "gemini" => super::gemini::gemini_modalities_for_id(id),
        "groq" => super::groq::groq_modalities_for_id(id),
        "openrouter" => {
            let or_state = app.state::<super::openrouter::OpenRouterState>();
            if let Some(mods) = super::openrouter::lookup_cached_openrouter_modalities(app, &or_state, id) {
                return mods;
            }
            let low = id.to_ascii_lowercase();
            if low.contains("gemini") {
                vec!["text".into(), "image".into(), "audio".into(), "video".into(), "file".into()]
            } else if low.contains("gpt-4o") || low.contains("gpt-4.1") || low.contains("gpt-5") || low.contains("claude-3") || low.contains("claude-4") || low.contains("claude-sonnet") || low.contains("claude-opus") {
                vec!["text".into(), "image".into(), "file".into()]
            } else if low.contains("vl") || low.contains("vision") || low.contains("qwen3.5") || low.contains("qwen3-vl") || low.contains("gemma-3") || low.contains("gemma-4") {
                vec!["text".into(), "image".into()]
            } else {
                vec!["text".into()]
            }
        }
        _ => vec!["text".into()],
    }
}

#[tauri::command]
pub async fn get_model_modalities(
    app: AppHandle,
    state: State<'_, EngineState>,
    cloud_model: Option<String>,
) -> Result<Vec<String>, String> {
    if let Some(cm) = cloud_model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(resolve_cloud_modalities_sync(&app, cm));
    }
    let local_mods = super::engine::fetch_local_modalities(&state).await;
    let mut out = vec!["text".to_string()];
    if local_mods.vision {
        out.push("image".to_string());
    }
    if local_mods.audio {
        out.push("audio".to_string());
    }
    Ok(out)
}

#[tauri::command]
pub fn reset_inference_slot(state: State<'_, EngineState>) -> Result<(), String> {
    state.abort_active_stream();
    let (running, _, port) = state.get_info();
    if running {
        if let Some(p) = port {
            std::thread::spawn(move || {
                erase_llama_slot(p, 0);
            });
        }
    }
    Ok(())
}


#[tauri::command]
pub async fn generate_response(
    messages: Vec<ChatMessage>,
    state: State<'_, EngineState>,
) -> Result<GenerationResult, String> {
    let (running, model, port) = state.get_info();

    if !running {
        return Err("No model is running. Load a GGUF model first.".into());
    }
    let port = port.ok_or("Engine port unknown")?;
    let model_name = model.unwrap_or_else(|| "local".into());

    let url = format!("http://127.0.0.1:{}/v1/chat/completions", port);
    let body = serde_json::json!({
        "model": model_name,
        "messages": messages,
        "stream": false,
        "cache_prompt": false,
    });

    let started = Instant::now();
    let resp: LlamaResponse = crate::http_pool::localhost_client()
        .post(&url)
        .timeout(std::time::Duration::from_secs(300))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Engine request failed: {}", e))?
        .error_for_status()
        .map_err(|e| format!("Engine returned an error: {}", e))?
        .json()
        .await
        .map_err(|e| format!("Invalid engine response: {}", e))?;

    let elapsed_ms = started.elapsed().as_millis() as f64;
    let content = resp
        .choices
        .first()
        .and_then(|c| c.message.content.clone())
        .unwrap_or_default();
    let usage = resp.usage.unwrap_or(LlamaUsage { prompt_tokens: 0, completion_tokens: 0 });
    let tokens_per_sec = if elapsed_ms > 0.0 {
        usage.completion_tokens as f64 / (elapsed_ms / 1000.0)
    } else {
        0.0
    };

    Ok(GenerationResult {
        content,
        model_name,
        total_time_ms: elapsed_ms,
        prompt_tokens: usage.prompt_tokens,
        completion_tokens: usage.completion_tokens,
        tokens_per_sec,
    })
}

fn clean_generated_title(raw: &str) -> String {
    let mut s = raw.to_string();
    if let (Some(start), Some(end)) = (s.find("<think>"), s.find("</think>")) {
        if end >= start {
            s.replace_range(start..end + "</think>".len(), "");
        }
    } else if let Some(start) = s.find("<think>") {
        s.truncate(start);
    }
    for tag in ["<think>", "</think>", "<thought>", "</thought>"] {
        s = s.replace(tag, "");
    }

    let first_line = s.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut t = first_line.to_string();

    for prefix in &[
        "Title:", "Title -", "Title :", "Title ",
        "Topic:", "Topic -", "Topic :",
        "Heading:", "Heading -", "Heading :",
        "Name:", "Name -", "Name :",
    ] {
        if t.to_lowercase().starts_with(&prefix.to_lowercase()) {
            t = t[prefix.len()..].trim().to_string();
        }
    }

    t = t.replace(['"', '\'', '`', '*', '#', '«', '»', '“', '”'], "");
    t = t.trim().trim_matches(|c: char| c == '.' || c == ',' || c == ':' || c == '-' || c == '—').trim().to_string();

    if t.chars().count() > 36 {
        t = t.chars().take(35).collect::<String>() + "…";
    }
    t
}


#[tauri::command]
pub async fn generate_chat_title(
    app: AppHandle,
    messages: Vec<ChatMessage>,
    provider: Option<String>,
    cloud_model: Option<String>,
    state: State<'_, EngineState>,
) -> Result<String, String> {
    let prov_norm = provider
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let cloud_spec = cloud_model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let (running, model, port) = state.get_info();

    let raw = if let Some(spec) = cloud_spec.or_else(|| {
        prov_norm
            .as_deref()
            .filter(|p| matches!(*p, "openrouter" | "groq" | "gemini"))
    }) {
        let (target_prov, target_model) = if let Some(m) = spec.strip_prefix("groq:") {
            ("groq", m.trim().to_string())
        } else if let Some(m) = spec.strip_prefix("gemini:") {
            ("gemini", m.trim().to_string())
        } else if let Some(m) = spec.strip_prefix("openrouter:") {
            ("openrouter", m.trim().to_string())
        } else {
            let p = prov_norm.as_deref().unwrap_or("openrouter");
            let m = if cloud_spec.is_some() {
                spec.to_string()
            } else {
                String::new()
            };
            (p, m)
        };

        match target_prov {
            "gemini" => {
                let api_key = super::gemini::gemini_load_key_sync(&app)
                    .ok_or_else(|| "Gemini API key not configured".to_string())?;
                let mdl = if target_model.is_empty() {
                    "gemini-2.5-flash".to_string()
                } else {
                    target_model
                };
                let safe_mdl: String = mdl
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                    .collect();
                let url = format!(
                    "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
                    safe_mdl
                );
                let mut contents = Vec::new();
                let mut sys_parts = Vec::new();
                for msg in &messages {
                    let text = match &msg.content {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Array(arr) => arr
                            .iter()
                            .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                            .collect::<Vec<_>>()
                            .join("\n"),
                        _ => String::new(),
                    };
                    if text.trim().is_empty() {
                        continue;
                    }
                    if msg.role == "system" {
                        sys_parts.push(serde_json::json!({ "text": text }));
                    } else {
                        let role = if msg.role == "assistant" { "model" } else { "user" };
                        contents.push(serde_json::json!({
                            "role": role,
                            "parts": [{ "text": text }]
                        }));
                    }
                }
                let mut payload = serde_json::json!({
                    "contents": contents,
                    "generationConfig": { "temperature": 0.2, "maxOutputTokens": 96 }
                });
                if !sys_parts.is_empty() {
                    payload["systemInstruction"] = serde_json::json!({ "parts": sys_parts });
                }
                let resp: serde_json::Value = crate::http_pool::rest_client()
                    .post(&url)
                    .header("x-goog-api-key", api_key)
                    .timeout(std::time::Duration::from_secs(15))
                    .json(&payload)
                    .send()
                    .await
                    .map_err(|e| format!("Gemini title request failed: {}", e))?
                    .json()
                    .await
                    .map_err(|e| format!("Invalid Gemini response: {}", e))?;

                resp.get("candidates")
                    .and_then(|c| c.get(0))
                    .and_then(|c0| c0.get("content"))
                    .and_then(|cnt| cnt.get("parts"))
                    .and_then(|p| p.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                            .collect::<Vec<_>>()
                            .join("")
                    })
                    .unwrap_or_default()
            }
            "groq" => {
                let api_key = super::groq::groq_load_key_sync(&app)
                    .ok_or_else(|| "Groq API key not configured".to_string())?;
                let mdl = if target_model.is_empty() {
                    "llama-3.1-8b-instant".to_string()
                } else {
                    target_model
                };
                let body = serde_json::json!({
                    "model": mdl,
                    "messages": messages,
                    "temperature": 0.2,
                    "max_tokens": 64,
                    "stream": false,
                });
                let resp: serde_json::Value = crate::http_pool::rest_client()
                    .post("https://api.groq.com/openai/v1/chat/completions")
                    .bearer_auth(api_key)
                    .timeout(std::time::Duration::from_secs(15))
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| format!("Groq title request failed: {}", e))?
                    .json()
                    .await
                    .map_err(|e| format!("Invalid Groq response: {}", e))?;

                resp.get("choices")
                    .and_then(|c| c.get(0))
                    .and_then(|c0| c0.get("message"))
                    .and_then(|m| m.get("content"))
                    .and_then(|cnt| cnt.as_str())
                    .unwrap_or("")
                    .to_string()
            }
        _ => {
                let api_key = super::openrouter::load_api_key_sync(&app)?
                    .ok_or_else(|| "OpenRouter API key not configured".to_string())?;
                let mdl = if target_model.is_empty() {
                    "openai/gpt-4o-mini".to_string()
                } else {
                    target_model
                };
                let body = serde_json::json!({
                    "model": mdl,
                    "messages": messages,
                    "temperature": 0.2,
                    "max_tokens": 64,
                    "stream": false,
                });
                let resp: serde_json::Value = crate::http_pool::rest_client()
                    .post("https://openrouter.ai/api/v1/chat/completions")
                    .bearer_auth(api_key)
                    .header("X-OpenRouter-Title", "Smills")
                    .timeout(std::time::Duration::from_secs(15))
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| format!("OpenRouter title request failed: {}", e))?
                    .json()
                    .await
                    .map_err(|e| format!("Invalid OpenRouter response: {}", e))?;

                resp.get("choices")
                    .and_then(|c| c.get(0))
                    .and_then(|c0| c0.get("message"))
                    .and_then(|m| m.get("content"))
                    .and_then(|cnt| cnt.as_str())
                    .unwrap_or("")
                    .to_string()
            }
        }
    } else {
        if !running {
            return Err("No local model is running".into());
        }
        let port = port.ok_or("Engine port unknown")?;
        let model_name = model.unwrap_or_else(|| "local".into());

        let url = format!("http://127.0.0.1:{}/v1/chat/completions", port);
        let body = serde_json::json!({
            "model": model_name,
            "messages": messages,
            "temperature": 0.2,
            "max_tokens": 28,
            "stream": false,
            "cache_prompt": false,
            "reasoning_effort": "none",
            "chat_template_kwargs": { "enable_thinking": false },
        });

        let resp: serde_json::Value = crate::http_pool::localhost_client()
            .post(&url)
            .timeout(std::time::Duration::from_secs(15))
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Engine request failed: {}", e))?
            .json()
            .await
            .map_err(|e| format!("Invalid engine response: {}", e))?;

        resp.get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c0| c0.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|cnt| cnt.as_str())
            .unwrap_or("")
            .to_string()
    };

    let cleaned = clean_generated_title(&raw);
    if cleaned.is_empty() {
        return Err("Empty title generated".into());
    }
    Ok(cleaned)
}


fn read_err(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => {
            "Engine stalled: no output for 5 minutes.".into()
        }
        _ => format!("Engine connection error: {}", e),
    }
}

#[derive(Clone)]
enum EngineTargetOwned {
    Local { port: u16 },
    OpenRouter { api_key: String },
    Groq { api_key: String },
    Gemini { api_key: String },
}

fn resolve_engine_target(
    app: &AppHandle,
    state: &EngineState,
    cloud_model: Option<String>,
) -> Result<(EngineTargetOwned, String, Option<String>), String> {
    let cloud = cloud_model.filter(|s| !s.trim().is_empty());
    if let Some(cm) = cloud.clone() {
        if let Some(groq_id) = cm.strip_prefix("groq:") {
            let api_key = super::groq::groq_load_key_sync(app)
                .ok_or_else(|| "Groq is not connected. Please connect your API key first.".to_string())?;
            Ok((EngineTargetOwned::Groq { api_key }, groq_id.to_string(), cloud))
        } else if let Some(gemini_id) = cm.strip_prefix("gemini:") {
            let api_key = super::gemini::gemini_load_key_sync(app)
                .ok_or_else(|| "Google Gemini is not connected. Please connect your API key first.".to_string())?;
            Ok((EngineTargetOwned::Gemini { api_key }, gemini_id.to_string(), cloud))
        } else {
            let api_key = super::openrouter::load_api_key_sync(app)?
                .ok_or_else(|| "OpenRouter is not connected. Please connect your API key first.".to_string())?;
            Ok((EngineTargetOwned::OpenRouter { api_key }, cm, cloud))
        }
    } else {
        let (running, model, port) = state.get_info();
        if !running {
            return Err("No model is running. Load a GGUF model first.".into());
        }
        let p = port.ok_or("Engine port unknown")?;
        let m = model.unwrap_or_else(|| "local".into());
        Ok((EngineTargetOwned::Local { port: p }, m, None))
    }
}

#[tauri::command]
pub fn stream_generate(
    app: AppHandle,
    state: State<'_, EngineState>,
    messages: Vec<ChatMessage>,
    project_root: Option<String>,
    cloud_model: Option<String>,
    mode: Option<String>,
    client_stream_id: Option<String>,
    reset_slot: Option<bool>,
    project_name: Option<String>,
    project_instructions: Option<String>,
    chat_title: Option<String>,
    thinking_enabled: Option<bool>,
    thinking_effort: Option<String>,
    thinking_budget: Option<i32>,
    sampling: Option<SamplingParams>,
    enabled_tools: Option<Vec<String>>,
) -> Result<u64, String> {
    let (target, model_name, cloud_model_raw) =
        resolve_engine_target(&app, &state, cloud_model)?;

    let thinking_cap = resolve_thinking_capability_sync(
        &app,
        cloud_model_raw.as_deref(),
        if cloud_model_raw.is_none() {
            Some(model_name.as_str())
        } else {
            None
        },
        None,
    );
    let thinking_cfg = ThinkingRunConfig {
        enabled: thinking_enabled,
        effort: thinking_effort,
        budget: thinking_budget,
        capability: thinking_cap,
    };

    let normalized_mode = mode
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s == "code" || s == "chat")
        .unwrap_or_else(|| "chat".to_string());

    let id = state.next_stream_id();
    let client_id = client_stream_id.filter(|s| !s.trim().is_empty());

    let cancel = state.begin_stream_cancel();
    let mode_changed = state.swap_last_mode(&normalized_mode);
    let user_turns = messages.iter().filter(|m| m.role == "user").count();
    let should_reset_slot = reset_slot.unwrap_or(false) || mode_changed || user_turns <= 1;

    let n_ctx = match &target {
        EngineTargetOwned::Gemini { .. } => 128000,
        EngineTargetOwned::OpenRouter { .. } | EngineTargetOwned::Groq { .. } => 64000,
        EngineTargetOwned::Local { .. } => state.get_ctx(),
    };

    if normalized_mode == "code" {
        super::code_tools::ensure_workspace_authorized(&app, project_root.as_deref())?;
    }

    let ctx = StreamCtx {
        app: Arc::new(app),
        numeric_id: id,
        client_stream_id: client_id,
        mode: normalized_mode.clone(),
        cancel,
        subagent_id: None,
        subagent_access: None,
        flock_member_name: None,
        enabled_chat_tools: if normalized_mode == "code" { None } else { enabled_tools },
    };

    let effective_project_root = if ctx.is_code() { project_root } else { None };
    let effective_sampling = if ctx.is_code() { None } else { sampling };

    std::thread::spawn(move || {
        match run_tool_rounds(
            &ctx,
            &target,
            &model_name,
            cloud_model_raw.as_deref(),
            &messages,
            effective_project_root,
            n_ctx,
            should_reset_slot,
            project_name.as_deref(),
            project_instructions.as_deref(),
            chat_title.as_deref(),
            &thinking_cfg,
            effective_sampling.as_ref(),
        ) {
            Ok(stats) => {
                if ctx.is_cancelled() {
                    let _ = ctx.app.emit(
                        "stream-error",
                        serde_json::json!({
                            "id": id,
                            "stream_id": id,
                            "client_stream_id": ctx.client_stream_id,
                            "mode": ctx.mode,
                            "message": "Cancelled by user"
                        }),
                    );
                } else {
                    let _ = ctx.app.emit(
                        "stream-done",
                        StreamStats {
                            id,
                            client_stream_id: ctx.client_stream_id.clone(),
                            mode: ctx.mode.clone(),
                            ..stats
                        },
                    );
                }
            }
            Err(e) => {
                let _ = ctx.app.emit(
                    "stream-error",
                    serde_json::json!({
                        "id": id,
                        "stream_id": id,
                        "client_stream_id": ctx.client_stream_id,
                        "mode": ctx.mode,
                        "message": e
                    }),
                );
            }
        }
    });

    Ok(id)
}

#[tauri::command]
pub fn cancel_generate(state: State<'_, EngineState>) -> Result<(), String> {
    state.abort_active_stream();
    crate::harness::interaction::global_interaction_manager().cancel_all();
    crate::harness::subagents::global_subagent_manager().cancel_all_running();
    Ok(())
}

#[tauri::command]
pub fn list_subagents() -> Vec<crate::harness::subagents::SubagentSummary> {
    crate::harness::subagents::global_subagent_manager().list()
}

#[tauri::command]
pub fn stop_subagent(subagent_id: String) -> Result<(), String> {
    crate::harness::subagents::global_subagent_manager().stop(&subagent_id)
}

#[tauri::command]
pub fn clear_subagents() -> Result<(), String> {
    crate::harness::subagents::global_subagent_manager().clear_all();
    Ok(())
}

#[tauri::command]
pub fn send_user_message_to_subagent(
    app: AppHandle,
    state: State<'_, EngineState>,
    subagent_id: String,
    message: String,
) -> Result<(), String> {
    let clean_msg = message.trim().to_string();
    if clean_msg.is_empty() {
        return Err("Message cannot be empty.".to_string());
    }

    let mgr = crate::harness::subagents::global_subagent_manager();
    let sess_arc = mgr
        .get(&subagent_id)
        .ok_or_else(|| format!("Subagent '{}' not found.", subagent_id))?;

    let (model_cfg, access, mut msgs_snapshot, cancel, summary_running) = {
        let mut guard = sess_arc.lock().unwrap_or_else(|e| e.into_inner());
        if guard.busy {
            return Err("Subagent is currently busy.".to_string());
        }
        guard.busy = true;
        guard.status = crate::harness::subagents::SubagentStatus::Running;
        guard.cancel = Arc::new(AtomicBool::new(false));
        guard.updated_at = crate::harness::subagents::now_ms();
        let msg_ts = crate::harness::subagents::now_ms();
        let llm_msg_text = match format_local_timestamp_tag(msg_ts as i64) {
            Some(tag) => format!("{clean_msg}\n\n{tag}"),
            None => clean_msg.clone(),
        };
        guard.llm_messages.push(serde_json::json!({
            "role": "user",
            "content": llm_msg_text
        }));
        guard
            .unread_user_notes
            .push(format!("User: {}", clean_msg.chars().take(160).collect::<String>()));
        (
            guard.model_cfg.clone(),
            guard.access,
            guard.llm_messages.clone(),
            guard.cancel.clone(),
            guard.to_summary(),
        )
    };

    let (target, model_name, cloud_model_raw) =
        resolve_engine_target(&app, &state, model_cfg.cloud_model.clone())?;

    let _ = app.emit("subagent-updated", serde_json::json!({ "summary": summary_running }));
    let _ = app.emit(
        "subagent-message",
        serde_json::json!({
            "subagent_id": subagent_id,
            "role": "user",
            "content": clean_msg,
            "timestamp": crate::harness::subagents::now_ms(),
        }),
    );

    let stream_id = state.next_stream_id();
    let ctx = StreamCtx {
        app: Arc::new(app),
        numeric_id: stream_id,
        client_stream_id: None,
        mode: "code".to_string(),
        cancel,
        subagent_id: Some(subagent_id.clone()),
        subagent_access: Some(access),
        flock_member_name: None,
        enabled_chat_tools: None,
    };

    let is_cloud = !matches!(target, EngineTargetOwned::Local { .. });
    let profile = crate::harness::prompt::select_profile(is_cloud, model_cfg.n_ctx);
    let project_root = model_cfg.project_root.clone();
    let n_ctx = model_cfg.n_ctx;

    std::thread::spawn(move || {
        let started = Instant::now();
        let res = run_messages_loop(
            &ctx,
            &target,
            &model_name,
            cloud_model_raw.as_deref(),
            &mut msgs_snapshot,
            project_root.as_deref(),
            n_ctx,
            profile,
            24,
            false,
            true,
            &ThinkingRunConfig::none(),
            None,
        );

        let duration_secs = started.elapsed().as_secs().max(1);
        let (final_text, final_status) = match res {
            Ok((_stats, text)) => (text, crate::harness::subagents::SubagentStatus::Idle),
            Err(e) => (
                format!("Subagent stopped: {}", e),
                if ctx.is_cancelled() {
                    crate::harness::subagents::SubagentStatus::Idle
                } else {
                    crate::harness::subagents::SubagentStatus::Error
                },
            ),
        };

        let updated_summary = {
            let mut guard = sess_arc.lock().unwrap_or_else(|e| e.into_inner());
            guard.llm_messages = msgs_snapshot;
            guard.busy = false;
            guard.status = final_status;
            guard.updated_at = crate::harness::subagents::now_ms();
            if !final_text.trim().is_empty() {
                guard.last_response_preview =
                    Some(final_text.chars().take(180).collect());
                guard.unread_user_notes.push(format!(
                    "Subagent replied: {}",
                    final_text.chars().take(160).collect::<String>()
                ));
            }
            guard.to_summary()
        };

        let _ = ctx
            .app
            .emit("subagent-updated", serde_json::json!({ "summary": updated_summary }));
        let _ = ctx.app.emit(
            "subagent-turn-done",
            serde_json::json!({
                "subagent_id": subagent_id,
                "duration_secs": duration_secs,
                "content": final_text,
            }),
        );
    });

    Ok(())
}

#[tauri::command]
pub fn respond_ask_user(
    request_id: String,
    skipped: bool,
    selected_index: Option<usize>,
    selected_label: Option<String>,
    custom_text: Option<String>,
) -> Result<(), String> {
    crate::harness::interaction::global_interaction_manager().resolve(
        &request_id,
        crate::harness::interaction::AskUserAnswer {
            skipped,
            selected_index,
            selected_label,
            custom_text,
        },
    )
}


const MAX_TOOL_ROUNDS: usize = 80;

fn is_web_tool(name: &str) -> bool {
    matches!(name, "web_search" | "web_search_multi" | "web_fetch")
}

fn is_read_only_tool(name: &str) -> bool {
    matches!(
        name,
        "read_file"
            | "glob"
            | "grep"
            | "search_in_files"
            | "list_dir"
            | "read_process"
            | "calculator"
            | "read_skill"
            | "post_message"
            | "read_board"
            | "flock_wait"
            | "flock"
    )
}

fn is_tool_allowed_for_mode(
    name: &str,
    is_code: bool,
    web_search_enabled: bool,
    subagent_access: Option<crate::harness::subagents::SubagentAccess>,
    enabled_chat_tools: Option<&[String]>,
) -> bool {
    if !web_search_enabled && is_web_tool(name) {
        return false;
    }
    if let Some(access) = subagent_access {
        if matches!(
            name,
            "spawn_subagent" | "message_subagent" | "close_subagent" | "ask_user"
        ) {
            return false;
        }
        return match access {
            crate::harness::subagents::SubagentAccess::ReadOnly => {
                is_read_only_tool(name) || (web_search_enabled && is_web_tool(name))
            }
            crate::harness::subagents::SubagentAccess::Verify => {
                is_read_only_tool(name)
                    || matches!(name, "run_command" | "read_process" | "stop_process" | "read_skill" | "post_message" | "read_board" | "flock_wait" | "flock")
                    || (web_search_enabled && is_web_tool(name))
            }
            crate::harness::subagents::SubagentAccess::Full => true,
        };
    }
    if is_code {
        true
    } else {
        let base_ok = matches!(
            name,
            "calculator" | "web_fetch" | "web_search" | "web_search_multi"
        );
        if !base_ok {
            return false;
        }
        if let Some(allowed) = enabled_chat_tools {
            allowed.iter().any(|t| t == name)
        } else {
            true
        }
    }
}

fn evaluate_math_expression(input: &str) -> String {
    let clean = input.trim().replace('_', "");
    if clean.is_empty() {
        return "0".to_string();
    }
    if let Ok(val) = parse_and_eval_math_i128(&clean) {
        return format!("{}", val);
    }
    match parse_and_eval_math(&clean) {
        Ok(val) => {
            if val.fract().abs() < 1e-9 && val.abs() < 9e15 {
                format!("{}", val as i64)
            } else {
                format!("{}", val)
            }
        }
        Err(e) => format!("Error: {}", e),
    }
}

fn parse_and_eval_math_i128(s: &str) -> Result<i128, String> {
    const MAX_MATH_DEPTH: usize = 64;
    struct IParser<'a> {
        chars: std::iter::Peekable<std::str::Chars<'a>>,
    }
    impl<'a> IParser<'a> {
        fn skip_whitespace(&mut self) {
            while let Some(&c) = self.chars.peek() {
                if c.is_whitespace() { self.chars.next(); } else { break; }
            }
        }
        fn parse_expr(&mut self, depth: usize) -> Result<i128, String> {
            if depth > MAX_MATH_DEPTH {
                return Err("Expression nesting limit exceeded".into());
            }
            let mut left = self.parse_term(depth + 1)?;
            loop {
                self.skip_whitespace();
                match self.chars.peek() {
                    Some('+') => { self.chars.next(); left = left.checked_add(self.parse_term(depth + 1)?).ok_or("Overflow in addition")?; }
                    Some('-') => { self.chars.next(); left = left.checked_sub(self.parse_term(depth + 1)?).ok_or("Overflow in subtraction")?; }
                    _ => break,
                }
            }
            Ok(left)
        }
        fn parse_term(&mut self, depth: usize) -> Result<i128, String> {
            if depth > MAX_MATH_DEPTH {
                return Err("Expression nesting limit exceeded".into());
            }
            let mut left = self.parse_factor(depth + 1)?;
            loop {
                self.skip_whitespace();
                match self.chars.peek() {
                    Some('*') => { self.chars.next(); left = left.checked_mul(self.parse_factor(depth + 1)?).ok_or("Overflow in multiplication")?; }
                    Some('/') => {
                        self.chars.next();
                        let right = self.parse_factor(depth + 1)?;
                        if right == 0 { return Err("Division by zero".into()); }
                        if left % right != 0 { return Err("Non-integer division".into()); }
                        left = left.checked_div(right).ok_or("Overflow in division")?;
                    }
                    Some('%') => {
                        self.chars.next();
                        let right = self.parse_factor(depth + 1)?;
                        if right == 0 { return Err("Modulo by zero".into()); }
                        left %= right;
                    }
                    _ => break,
                }
            }
            Ok(left)
        }
        fn parse_factor(&mut self, depth: usize) -> Result<i128, String> {
            if depth > MAX_MATH_DEPTH {
                return Err("Expression nesting limit exceeded".into());
            }
            let left = self.parse_primary(depth + 1)?;
            self.skip_whitespace();
            if let Some('^') = self.chars.peek() {
                self.chars.next();
                let right = self.parse_factor(depth + 1)?;
                if !(0..=64).contains(&right) { return Err("Power out of range".into()); }
                left.checked_pow(right as u32).ok_or_else(|| "Power overflow".to_string())
            } else {
                Ok(left)
            }
        }
        fn parse_primary(&mut self, depth: usize) -> Result<i128, String> {
            if depth > MAX_MATH_DEPTH {
                return Err("Expression nesting limit exceeded".into());
            }
            self.skip_whitespace();
            match self.chars.peek() {
                Some('-') => { self.chars.next(); self.parse_primary(depth + 1)?.checked_neg().ok_or_else(|| "Negation overflow".into()) }
                Some('+') => { self.chars.next(); self.parse_primary(depth + 1) }
                Some('(') => {
                    self.chars.next();
                    let val = self.parse_expr(depth + 1)?;
                    self.skip_whitespace();
                    if self.chars.next() != Some(')') { return Err("Mismatched parentheses".into()); }
                    Ok(val)
                }
                Some(&c) if c.is_ascii_digit() => {
                    let mut num_str = String::new();
                    while let Some(&ch) = self.chars.peek() {
                        if ch.is_ascii_digit() { num_str.push(ch); self.chars.next(); }
                        else if ch == '.' { return Err("Decimal point in integer".into()); }
                        else { break; }
                    }
                    num_str.parse::<i128>().map_err(|e| format!("Invalid integer: {}", e))
                }
                Some(&c) => Err(format!("Unexpected character: '{}'", c)),
                None => Err("Unexpected end of expression".into()),
            }
        }
    }
    let mut p = IParser { chars: s.chars().peekable() };
    let res = p.parse_expr(0)?;
    p.skip_whitespace();
    if let Some(&c) = p.chars.peek() {
        return Err(format!("Unexpected trailing token: '{}'", c));
    }
    Ok(res)
}

fn parse_and_eval_math(s: &str) -> Result<f64, String> {
    const MAX_MATH_DEPTH: usize = 64;
    struct Parser<'a> {
        chars: std::iter::Peekable<std::str::Chars<'a>>,
    }
    impl<'a> Parser<'a> {
        fn skip_whitespace(&mut self) {
            while let Some(&c) = self.chars.peek() {
                if c.is_whitespace() { self.chars.next(); } else { break; }
            }
        }
        fn parse_expr(&mut self, depth: usize) -> Result<f64, String> {
            if depth > MAX_MATH_DEPTH {
                return Err("Expression nesting limit exceeded".into());
            }
            let mut left = self.parse_term(depth + 1)?;
            loop {
                self.skip_whitespace();
                match self.chars.peek() {
                    Some('+') => { self.chars.next(); left += self.parse_term(depth + 1)?; }
                    Some('-') => { self.chars.next(); left -= self.parse_term(depth + 1)?; }
                    _ => break,
                }
            }
            Ok(left)
        }
        fn parse_term(&mut self, depth: usize) -> Result<f64, String> {
            if depth > MAX_MATH_DEPTH {
                return Err("Expression nesting limit exceeded".into());
            }
            let mut left = self.parse_factor(depth + 1)?;
            loop {
                self.skip_whitespace();
                match self.chars.peek() {
                    Some('*') => { self.chars.next(); left *= self.parse_factor(depth + 1)?; }
                    Some('/') => {
                        self.chars.next();
                        let right = self.parse_factor(depth + 1)?;
                        if right.abs() < 1e-15 { return Err("Division by zero".into()); }
                        left /= right;
                    }
                    Some('%') => {
                        self.chars.next();
                        let right = self.parse_factor(depth + 1)?;
                        if right.abs() < 1e-15 { return Err("Modulo by zero".into()); }
                        left %= right;
                    }
                    _ => break,
                }
            }
            Ok(left)
        }
        fn parse_factor(&mut self, depth: usize) -> Result<f64, String> {
            if depth > MAX_MATH_DEPTH {
                return Err("Expression nesting limit exceeded".into());
            }
            let left = self.parse_primary(depth + 1)?;
            self.skip_whitespace();
            if let Some('^') = self.chars.peek() {
                self.chars.next();
                Ok(left.powf(self.parse_factor(depth + 1)?))
            } else {
                Ok(left)
            }
        }
        fn parse_primary(&mut self, depth: usize) -> Result<f64, String> {
            if depth > MAX_MATH_DEPTH {
                return Err("Expression nesting limit exceeded".into());
            }
            self.skip_whitespace();
            match self.chars.peek() {
                Some('-') => { self.chars.next(); Ok(-self.parse_primary(depth + 1)?) }
                Some('+') => { self.chars.next(); self.parse_primary(depth + 1) }
                Some('(') => {
                    self.chars.next();
                    let val = self.parse_expr(depth + 1)?;
                    self.skip_whitespace();
                    if self.chars.next() != Some(')') { return Err("Mismatched parentheses".into()); }
                    Ok(val)
                }
                Some(&c) if c.is_ascii_digit() || c == '.' => {
                    let mut num_str = String::new();
                    while let Some(&ch) = self.chars.peek() {
                        if ch.is_ascii_digit() || ch == '.' { num_str.push(ch); self.chars.next(); } else { break; }
                    }
                    num_str.parse::<f64>().map_err(|e| format!("Invalid number: {}", e))
                }
                Some(&c) => Err(format!("Unexpected character: '{}'", c)),
                None => Err("Unexpected end of expression".into()),
            }
        }
    }
    let mut p = Parser { chars: s.chars().peekable() };
    let res = p.parse_expr(0)?;
    p.skip_whitespace();
    if let Some(&c) = p.chars.peek() {
        return Err(format!("Unexpected trailing token: '{}'", c));
    }
    Ok(res)
}


fn get_tools_definition(
    is_code: bool,
    web_search_enabled: bool,
    profile: crate::harness::prompt::PromptProfile,
    subagent_access: Option<crate::harness::subagents::SubagentAccess>,
    is_flock_worker: bool,
    enabled_tools: Option<&[String]>,
) -> serde_json::Value {
    crate::harness::schemas::get_tools_definition(
        is_code,
        web_search_enabled,
        profile,
        subagent_access,
        is_flock_worker,
        enabled_tools,
    )
}

#[derive(Debug, Clone)]
struct ToolCall {
    id: String,
    provider_id: String,
    name: String,
    arguments: String,
    emitted_call: bool,
    last_activity_key: String,
    last_draft_len: usize,
    extra_content: Option<serde_json::Value>,
}

#[derive(Default)]
struct ThoughtStreamParser {
    in_thought: bool,
    pending: String,
}

impl ThoughtStreamParser {
    fn push(&mut self, chunk: &str) -> Vec<(bool, String)> {
        self.pending.push_str(chunk);
        let mut out = Vec::new();
        loop {
            let tag = if self.in_thought { "</thought>" } else { "<thought>" };
            if let Some(pos) = self.pending.find(tag) {
                if pos > 0 {
                    out.push((self.in_thought, self.pending[..pos].to_string()));
                }
                self.pending.drain(..pos + tag.len());
                self.in_thought = !self.in_thought;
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
                    out.push((self.in_thought, emit));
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
            Some((self.in_thought, std::mem::take(&mut self.pending)))
        }
    }
}

#[derive(Default)]
struct RoundAcc {
    content: String,
    reasoning: String,
    tool_calls: std::collections::BTreeMap<u64, ToolCall>,
    finish_reason: Option<String>,
    first_token: Option<Instant>,
    completion_tokens: u64,
    usage_completion_tokens: Option<u64>,
    prompt_tokens: u64,
    cached_tokens: u64,
    cache_write_tokens: u64,
    eval_prompt_tokens: u64,
    cost_usd: Option<f64>,
    provider_name: Option<String>,
    thought_parser: ThoughtStreamParser,
    xml_open_count: usize,
    xml_tail: String,
    raw_write_open_count: usize,
    raw_write_tail: String,
}

#[allow(dead_code)]
#[derive(Default, Clone)]
struct RoundOutcome {
    content: String,
    reasoning: String,
    tool_calls: Vec<ToolCall>,
    finish_reason: String,
    prompt_tokens: u64,
    completion_tokens: u64,
    cached_tokens: u64,
    cache_write_tokens: u64,
    cost_usd: Option<f64>,
    ttft_ms: f64,
    gen_secs: f64,
    is_xml_tool: bool,
}

fn finalize_prompt_and_cache(acc: &RoundAcc) -> (u64, u64) {
    let effective_prompt = acc.prompt_tokens.max(acc.cached_tokens + acc.eval_prompt_tokens);
    let effective_cached = acc.cached_tokens.min(effective_prompt);
    (effective_prompt, effective_cached)
}

fn strip_thinking_from_text(text: &str) -> String {
    static RE_THINK: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static RE_THOUGHT: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re1 = RE_THINK.get_or_init(|| regex::Regex::new(r"(?is)<think>.*?</think>").unwrap());
    let re2 = RE_THOUGHT.get_or_init(|| regex::Regex::new(r"(?is)<thought>.*?</thought>").unwrap());
    let mut s = re1.replace_all(text, "").into_owned();
    s = re2.replace_all(&s, "").into_owned();
    if let Some(pos) = s.find("<think>") {
        s.truncate(pos);
    }
    s.trim().to_string()
}

pub fn sanitize_tool_content(text: &str) -> String {
    text.replace("<|im_start|>", "")
        .replace("<|im_end|>", "")
        .replace("<|im_sep|>", "")
        .replace("<|endoftext|>", "")
        .replace("{{", "{ {")
        .replace("}}", "} }")
        .replace("{%", "{ %")
        .replace("%}", "% }")
}

fn cap_tool_output_on_insert(text: &str, remaining_tokens_budget: usize) -> String {
    let limit = ((remaining_tokens_budget as f64) * 2.2).round() as usize;
    let limit = limit.clamp(1800, 20_000);
    let total = text.chars().count();
    if total <= limit {
        return text.to_string();
    }
    let head_len = limit / 3;
    let tail_len = limit.saturating_sub(head_len).saturating_sub(400);
    let head: String = text.chars().take(head_len).collect();
    let tail: String = text.chars().skip(total.saturating_sub(tail_len)).collect();
    format!(
        "{}\n\n... [{} chars truncated to preserve context] ...\n\n{}",
        head.trim_end(),
        total.saturating_sub(head_len + tail_len),
        tail.trim_start()
    )
}

fn extract_system_message_text(msg: &serde_json::Value) -> String {
    match &msg["content"] {
        serde_json::Value::String(s) => s.trim().to_string(),
        serde_json::Value::Array(arr) => arr
            .iter()
            .filter_map(|item| {
                if item.get("type").and_then(|t| t.as_str()) == Some("text") {
                    item.get("text").and_then(|t| t.as_str()).map(|s| s.trim())
                } else {
                    None
                }
            })
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn consolidate_system_messages(msgs: &mut Vec<serde_json::Value>) {
    let mut sys_parts: Vec<String> = Vec::new();
    let mut had_system = false;
    msgs.retain(|m| {
        if m.get("role").and_then(|r| r.as_str()) == Some("system") {
            had_system = true;
            let txt = extract_system_message_text(m);
            if !txt.is_empty() {
                sys_parts.push(txt);
            }
            false
        } else {
            true
        }
    });
    if had_system {
        let combined = sys_parts.join("\n\n");
        msgs.insert(0, serde_json::json!({ "role": "system", "content": combined }));
    }
}


fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn inject_local_context(msgs: &mut [serde_json::Value], project_root: Option<&str>, is_code: bool) {
    if !is_code {
        return;
    }
    let Some(first_user) = msgs.iter_mut().find(|m| m.get("role").and_then(|r| r.as_str()) == Some("user")) else {
        return;
    };

    let base_text: String = match &first_user["content"] {
        serde_json::Value::String(s) => {
            if s.contains("<environment_context>") {
                return;
            }
            s.clone()
        }
        serde_json::Value::Array(arr) => {
            let already = arr.iter().any(|item| {
                item.get("text")
                    .and_then(|t| t.as_str())
                    .map(|s| s.contains("<environment_context>"))
                    .unwrap_or(false)
            });
            if already {
                return;
            }
            arr.iter()
                .filter_map(|item| item.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("\n")
        }
        _ => return,
    };

    static ENV_CTX_CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
        std::sync::OnceLock::new();
    let norm_root = project_root
        .map(|p| p.trim().replace('\\', "/").trim_end_matches('/').to_lowercase())
        .unwrap_or_default();
    let cache_key = format!("{}|{:016x}", norm_root, fnv1a_64(base_text.as_bytes()));
    let cache = ENV_CTX_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));

    let snapshot = if let Ok(guard) = cache.lock() {
        guard.get(&cache_key).cloned()
    } else {
        None
    }
    .unwrap_or_else(|| {
        let built = super::code_tools::build_local_context_snapshot_for_mode(project_root, true);
        if !built.is_empty() {
            if let Ok(mut guard) = cache.lock() {
                if guard.len() >= 128 {
                    guard.clear();
                }
                guard.insert(cache_key, built.clone());
            }
        }
        built
    });

    if snapshot.is_empty() {
        return;
    }

    match &mut first_user["content"] {
        serde_json::Value::String(s) => {
            *s = format!("{}\n\n{}", snapshot, s);
        }
        serde_json::Value::Array(arr) => {
            arr.insert(0, serde_json::json!({ "type": "text", "text": format!("{}\n\n", snapshot) }));
        }
        _ => {}
    }
}

fn compute_tool_tokens(msgs: &[serde_json::Value]) -> (usize, usize) {
    let mut tool_output_tokens = 0usize;
    let mut tool_call_tokens = 0usize;
    for m in msgs {
        let role = m.get("role").and_then(|r| r.as_str()).unwrap_or("");
        if role == "tool" {
            let len = m.get("content").and_then(|c| c.as_str()).map(|s| s.len()).unwrap_or(0);
            tool_output_tokens += (len + 3) / 4;
        } else if role == "user" {
            if let Some(s) = m.get("content").and_then(|c| c.as_str()) {
                if s.contains("<tool_response>") {
                    tool_output_tokens += (s.len() + 3) / 4;
                }
            }
        } else if role == "assistant" {
            if let Some(tcs) = m.get("tool_calls").and_then(|t| t.as_array()) {
                for tc in tcs {
                    let name_len = tc.pointer("/function/name").and_then(|n| n.as_str()).map(|s| s.len()).unwrap_or(0);
                    let args_len = tc.pointer("/function/arguments").and_then(|a| a.as_str()).map(|s| s.len()).unwrap_or(0);
                    tool_call_tokens += (name_len + args_len + 3) / 4;
                }
            }
            if let Some(s) = m.get("content").and_then(|c| c.as_str()) {
                if s.contains("<tool_call>") || s.contains("<write_file>") {
                    tool_call_tokens += (s.len() + 3) / 4;
                }
            }
        }
    }
    (tool_output_tokens, tool_call_tokens)
}

#[allow(clippy::too_many_arguments)]
fn load_attachment_bytes(app: &AppHandle, att: &AttachmentRef) -> Result<Vec<u8>, String> {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    if let Some(ref sp) = att.storage_path {
        let dir = super::rag::attachments_dir(app)?
            .canonicalize()
            .map_err(|e| format!("Failed to resolve attachments directory: {e}"))?;
        let canon = std::path::Path::new(sp)
            .canonicalize()
            .map_err(|e| format!("Failed to read attachment '{}': {e}", att.name))?;
        if canon.starts_with(&dir) {
            return std::fs::read(&canon)
                .map_err(|e| format!("Failed to read attachment '{}': {e}", att.name));
        }
    }
    if let Some(ref url) = att.data_url {
        let raw_b64 = match url.find(";base64,") {
            Some(idx) => &url[idx + 8..],
            None => url.as_str(),
        };
        return B64
            .decode(raw_b64.trim())
            .map_err(|e| format!("Invalid base64 for '{}': {e}", att.name));
    }
    Err(format!("Attachment '{}' data is unavailable.", att.name))
}

fn load_attachment_data_url(app: &AppHandle, att: &AttachmentRef) -> Result<String, String> {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    if let Some(ref url) = att.data_url {
        if url.starts_with("data:") && url.contains(";base64,") {
            return Ok(url.clone());
        }
    }
    let bytes = load_attachment_bytes(app, att)?;
    let mime = if att.mime.trim().is_empty() {
        super::rag::mime_for_ext(&att.ext.to_ascii_lowercase())
    } else {
        att.mime.as_str()
    };
    let b64 = B64.encode(&bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}

fn load_attachment_raw_b64(app: &AppHandle, att: &AttachmentRef) -> Result<String, String> {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    if let Some(ref url) = att.data_url {
        if let Some(idx) = url.find(";base64,") {
            let b64 = url[idx + 8..].trim();
            if !b64.is_empty() {
                return Ok(b64.to_string());
            }
        }
    }
    let bytes = load_attachment_bytes(app, att)?;
    Ok(B64.encode(&bytes))
}

fn load_attachment_text(app: &AppHandle, att: &AttachmentRef) -> Result<String, String> {
    if let Some(ref txt) = att.text_content {
        return Ok(txt.clone());
    }
    if let Some(ref sp) = att.storage_path {
        let dir = super::rag::attachments_dir(app)?
            .canonicalize()
            .map_err(|e| format!("Failed to resolve attachments directory: {e}"))?;
        let canon = std::path::Path::new(sp)
            .canonicalize()
            .map_err(|e| format!("Failed to read attachment '{}': {e}", att.name))?;
        if canon.starts_with(&dir) {
            if att.kind == "pdf" {
                let bytes = std::fs::read(&canon)
                    .map_err(|e| format!("Failed to read PDF '{}': {e}", att.name))?;
                return pdf_extract::extract_text_from_mem(&bytes)
                    .map_err(|e| format!("PDF extraction failed for '{}': {e}", att.name));
            }
            return std::fs::read_to_string(&canon)
                .map_err(|e| format!("Failed to read '{}': {e}", att.name));
        }
    }
    Ok(String::new())
}

fn format_local_timestamp_with_tz<Tz: chrono::TimeZone>(
    ts_ms: i64,
    tz: &Tz,
) -> Option<String> {
    use chrono::{Datelike, Offset, Timelike};
    if ts_ms <= 0 {
        return None;
    }
    let dt_utc = chrono::DateTime::from_timestamp_millis(ts_ms)?;
    let dt = dt_utc.with_timezone(tz);
    let wday = match dt.weekday() {
        chrono::Weekday::Mon => "Mon",
        chrono::Weekday::Tue => "Tue",
        chrono::Weekday::Wed => "Wed",
        chrono::Weekday::Thu => "Thu",
        chrono::Weekday::Fri => "Fri",
        chrono::Weekday::Sat => "Sat",
        chrono::Weekday::Sun => "Sun",
    };
    let mon = match dt.month() {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    };
    let offset_secs = dt.offset().fix().local_minus_utc();
    let sign = if offset_secs >= 0 { '+' } else { '-' };
    let abs_secs = offset_secs.abs();
    let off_h = abs_secs / 3600;
    let off_m = (abs_secs % 3600) / 60;
    let offset_str = if off_m == 0 {
        format!("UTC{sign}{off_h}")
    } else {
        format!("UTC{sign}{off_h}:{off_m:02}")
    };
    Some(format!(
        "[Local time: {wday}, {mon} {}, {}, {:02}:{:02} {offset_str}]",
        dt.day(),
        dt.year(),
        dt.hour(),
        dt.minute(),
    ))
}

fn format_local_timestamp_tag(ts_ms: i64) -> Option<String> {
    format_local_timestamp_with_tz(ts_ms, &chrono::Local)
}

fn append_timestamp_to_content(content: &mut serde_json::Value, tag: &str) {
    match content {
        serde_json::Value::String(s) => {
            if s.contains("[Local time:") {
                return;
            }
            if s.trim().is_empty() {
                *s = tag.to_string();
            } else {
                *s = format!("{s}\n\n{tag}");
            }
        }
        serde_json::Value::Array(arr) => {
            let already = arr.iter().any(|item| {
                item.get("text")
                    .and_then(|t| t.as_str())
                    .map(|s| s.contains("[Local time:"))
                    .unwrap_or(false)
            });
            if already {
                return;
            }
            if let Some(text_item) = arr.iter_mut().find(|item| {
                let kind = item.get("type").and_then(|t| t.as_str()).unwrap_or("");
                kind == "text" || (kind.is_empty() && item.get("text").is_some())
            }) {
                let existing = text_item
                    .get("text")
                    .and_then(|t| t.as_str())
                    .unwrap_or("")
                    .to_string();
                let updated = if existing.trim().is_empty() {
                    tag.to_string()
                } else {
                    format!("{existing}\n\n{tag}")
                };
                text_item["text"] = serde_json::Value::String(updated);
            } else {
                arr.push(serde_json::json!({ "type": "text", "text": tag }));
            }
        }
        _ => {}
    }
}

fn hydrate_messages_with_attachments(
    ctx: &StreamCtx,
    target: &EngineTargetOwned,
    model_name: &str,
    cloud_model_raw: Option<&str>,
    messages: &[ChatMessage],
) -> Result<Vec<serde_json::Value>, String> {
    let has_any_att = messages.iter().any(|m| !m.attachments.is_empty());
    let mut supported_mods: Vec<String> = Vec::new();
    let mut local_vision = false;
    let mut local_audio = false;

    if has_any_att {
        match target {
            EngineTargetOwned::Local { .. } => {
                let engine_state = ctx.app.state::<EngineState>();
                let mods = tauri::async_runtime::block_on(
                    super::engine::fetch_local_modalities(&engine_state),
                );
                local_vision = mods.vision;
                local_audio = mods.audio;
            }
            EngineTargetOwned::Gemini { .. } => {
                supported_mods = super::gemini::gemini_modalities_for_id(model_name);
            }
            EngineTargetOwned::Groq { .. } => {
                supported_mods = super::groq::groq_modalities_for_id(model_name);
            }
            EngineTargetOwned::OpenRouter { .. } => {
                let cm = cloud_model_raw.unwrap_or(model_name);
                supported_mods = resolve_cloud_modalities_sync(&ctx.app, cm);
            }
        }
    }

    let supports_mod = |m: &str| -> bool {
        match target {
            EngineTargetOwned::Local { .. } => match m {
                "image" => local_vision,
                "audio" => local_audio,
                "video" => false,
                _ => true,
            },
            _ => supported_mods.iter().any(|x| x == m),
        }
    };

    let mut out = Vec::with_capacity(messages.len());
    for m in messages {
        let base_val = match &m.content {
            serde_json::Value::Null => serde_json::Value::String(String::new()),
            other => other.clone(),
        };
        if m.attachments.is_empty() {
            let mut msg_val = serde_json::json!({ "role": m.role, "content": base_val });
            if m.role == "user" {
                if let Some(ts_ms) = m.created_at {
                    if let Some(tag) = format_local_timestamp_tag(ts_ms) {
                        append_timestamp_to_content(&mut msg_val["content"], &tag);
                    }
                }
            }
            out.push(msg_val);
            continue;
        }

        for att in &m.attachments {
            match att.kind.as_str() {
                "image" if !supports_mod("image") => {
                    if matches!(target, EngineTargetOwned::Local { .. }) {
                        return Err("Current local model has no vision projector (mmproj) loaded. Add the matching mmproj-*.gguf file or switch to a cloud vision model.".to_string());
                    }
                    return Err(format!(
                        "Model '{}' does not support image input. Switch to a vision-capable model (Gemini, OpenRouter VL, or Groq Vision).",
                        model_name
                    ));
                }
                "video" if !supports_mod("video") => {
                    return Err(format!(
                        "Model '{}' does not support video input. Switch to Google Gemini or an OpenRouter multimodal model.",
                        model_name
                    ));
                }
                "audio" if !supports_mod("audio") => {
                    return Err(format!(
                        "Model '{}' does not support audio input. Switch to Google Gemini or an OpenRouter audio-capable model.",
                        model_name
                    ));
                }
                _ => {}
            }
        }

        let mut parts: Vec<serde_json::Value> = Vec::new();
        match &base_val {
            serde_json::Value::String(s) => {
                if !s.is_empty() {
                    parts.push(serde_json::json!({ "type": "text", "text": s }));
                }
            }
            serde_json::Value::Array(arr) => {
                for item in arr {
                    parts.push(item.clone());
                }
            }
            _ => {}
        }

        for att in &m.attachments {
            match att.kind.as_str() {
                "text" => {
                    let txt = load_attachment_text(&ctx.app, att)?;
                    let capped: String = if txt.chars().count() > 180_000 {
                        let head: String = txt.chars().take(180_000).collect();
                        format!("{head}\n...[truncated]")
                    } else {
                        txt
                    };
                    let lines_attr = att
                        .line_count
                        .map(|n| format!(" lines=\"{n}\""))
                        .unwrap_or_default();
                    let block = format!(
                        "<attached_file name=\"{}\" type=\"text\"{lines_attr}>\n{capped}\n</attached_file>",
                        att.name
                    );
                    parts.push(serde_json::json!({ "type": "text", "text": block }));
                }
                "pdf" => {
                    let use_native_pdf = match target {
                        EngineTargetOwned::Gemini { .. } => supports_mod("file"),
                        EngineTargetOwned::OpenRouter { .. } => supports_mod("file"),
                        _ => false,
                    };
                    if use_native_pdf {
                        if matches!(target, EngineTargetOwned::Gemini { .. }) {
                            parts.push(serde_json::json!({
                                "type": "smills_media",
                                "kind": "pdf",
                                "mime": "application/pdf",
                                "name": att.name,
                                "storage_path": att.storage_path,
                                "data_url": att.data_url,
                            }));
                        } else {
                            let data_url = load_attachment_data_url(&ctx.app, att)?;
                            parts.push(serde_json::json!({
                                "type": "file",
                                "file": {
                                    "filename": att.name,
                                    "file_data": data_url,
                                }
                            }));
                        }
                    } else {
                        let txt = load_attachment_text(&ctx.app, att)?;
                        let block = if txt.trim().is_empty() {
                            format!("<attached_file name=\"{}\" type=\"pdf\">[No extractable text]</attached_file>", att.name)
                        } else {
                            format!("<attached_file name=\"{}\" type=\"pdf\">\n{txt}\n</attached_file>", att.name)
                        };
                        parts.push(serde_json::json!({ "type": "text", "text": block }));
                    }
                }
                "image" => {
                    let data_url = load_attachment_data_url(&ctx.app, att)?;
                    parts.push(serde_json::json!({
                        "type": "image_url",
                        "image_url": { "url": data_url }
                    }));
                }
                "video" => {
                    if matches!(target, EngineTargetOwned::Gemini { .. }) {
                        parts.push(serde_json::json!({
                            "type": "smills_media",
                            "kind": "video",
                            "mime": if att.mime.is_empty() { "video/mp4".to_string() } else { att.mime.clone() },
                            "name": att.name,
                            "storage_path": att.storage_path,
                            "data_url": att.data_url,
                        }));
                    } else {
                        let data_url = load_attachment_data_url(&ctx.app, att)?;
                        parts.push(serde_json::json!({
                            "type": "video_url",
                            "video_url": { "url": data_url }
                        }));
                    }
                }
                "audio" => {
                    if matches!(target, EngineTargetOwned::Gemini { .. }) {
                        parts.push(serde_json::json!({
                            "type": "smills_media",
                            "kind": "audio",
                            "mime": if att.mime.is_empty() { "audio/mp3".to_string() } else { att.mime.clone() },
                            "name": att.name,
                            "storage_path": att.storage_path,
                            "data_url": att.data_url,
                        }));
                    } else {
                        let raw_b64 = load_attachment_raw_b64(&ctx.app, att)?;
                        let fmt = if att.ext.trim().is_empty() {
                            "mp3".to_string()
                        } else {
                            att.ext.to_ascii_lowercase()
                        };
                        parts.push(serde_json::json!({
                            "type": "input_audio",
                            "input_audio": {
                                "data": raw_b64,
                                "format": fmt,
                            }
                        }));
                    }
                }
                _ => {}
            }
        }

        if parts.is_empty() {
            parts.push(serde_json::json!({ "type": "text", "text": "" }));
        }
        let mut msg_val = serde_json::json!({ "role": m.role, "content": parts });
        if m.role == "user" {
            if let Some(ts_ms) = m.created_at {
                if let Some(tag) = format_local_timestamp_tag(ts_ms) {
                    append_timestamp_to_content(&mut msg_val["content"], &tag);
                }
            }
        }
        out.push(msg_val);
    }

    Ok(out)
}

fn run_tool_rounds(
    ctx: &StreamCtx,
    target: &EngineTargetOwned,
    model_name: &str,
    cloud_model_raw: Option<&str>,
    messages: &[ChatMessage],
    project_root: Option<String>,
    n_ctx: usize,
    should_reset_slot: bool,
    project_name: Option<&str>,
    project_instructions: Option<&str>,
    chat_title: Option<&str>,
    thinking: &ThinkingRunConfig,
    sampling: Option<&SamplingParams>,
) -> Result<StreamStats, String> {
    let is_cloud = matches!(
        target,
        EngineTargetOwned::OpenRouter { .. }
            | EngineTargetOwned::Groq { .. }
            | EngineTargetOwned::Gemini { .. }
    );
    let profile = crate::harness::prompt::select_profile(is_cloud, n_ctx);

    let mut msgs = hydrate_messages_with_attachments(
        ctx,
        target,
        model_name,
        cloud_model_raw,
        messages,
    )?;

    let session_ctx_block = crate::harness::prompt::format_session_context_block(
        project_name,
        project_instructions,
        chat_title,
    );

    if ctx.is_code() {
        let root_resolved = super::code_tools::safe_resolve(project_root.as_deref(), ".").ok();
        let mut sys_prompt = crate::harness::prompt::build_code_system_prompt(
            profile,
            crate::harness::prompt::AgentMode::Build,
            project_root.as_deref(),
            root_resolved.as_deref(),
            ctx.is_web_search_enabled(),
        );
        if !session_ctx_block.is_empty() {
            sys_prompt.push_str("\n\n");
            sys_prompt.push_str(&session_ctx_block);
        }
        if msgs.first().and_then(|m| m.get("role")).and_then(|r| r.as_str()) == Some("system") {
            msgs[0]["content"] = serde_json::Value::String(sys_prompt);
        } else {
            msgs.insert(0, serde_json::json!({ "role": "system", "content": sys_prompt }));
        }
    } else if !session_ctx_block.is_empty() {
        if msgs.first().and_then(|m| m.get("role")).and_then(|r| r.as_str()) == Some("system") {
            let existing = msgs[0]["content"].as_str().unwrap_or("").trim_end();
            let combined = if existing.is_empty() {
                session_ctx_block
            } else {
                format!("{existing}\n\n{session_ctx_block}")
            };
            msgs[0]["content"] = serde_json::Value::String(combined);
        } else {
            msgs.insert(0, serde_json::json!({ "role": "system", "content": session_ctx_block }));
        }
    }

    inject_local_context(&mut msgs, project_root.as_deref(), ctx.is_code());
    consolidate_system_messages(&mut msgs);

    let (stats, _final_text) = run_messages_loop(
        ctx,
        target,
        model_name,
        cloud_model_raw,
        &mut msgs,
        project_root.as_deref(),
        n_ctx,
        profile,
        MAX_TOOL_ROUNDS,
        should_reset_slot,
        false,
        thinking,
        sampling,
    )?;
    Ok(stats)
}

fn estimate_text_tokens(s: &str) -> f64 {
    let mut ascii = 0usize;
    let mut non_ascii = 0usize;
    for ch in s.chars() {
        if ch.is_ascii() {
            ascii += 1;
        } else {
            non_ascii += 1;
        }
    }
    (ascii as f64 / 3.85) + (non_ascii as f64 / 2.9)
}

fn estimate_value_tokens(val: &serde_json::Value) -> f64 {
    match val {
        serde_json::Value::Null => 1.0,
        serde_json::Value::Bool(_) => 1.0,
        serde_json::Value::Number(_) => 2.0,
        serde_json::Value::String(s) => estimate_text_tokens(s),
        serde_json::Value::Array(arr) => arr.iter().map(estimate_value_tokens).sum::<f64>(),
        serde_json::Value::Object(map) => map
            .iter()
            .map(|(k, v)| (k.len() as f64 / 3.4) + 1.0 + estimate_value_tokens(v))
            .sum::<f64>(),
    }
}

fn estimate_messages_tokens(
    msgs: &[serde_json::Value],
    tools_json: Option<&serde_json::Value>,
) -> usize {
    let mut total: f64 = 0.0;
    for msg in msgs {
        total += 4.0 + estimate_value_tokens(msg);
    }
    if let Some(tools) = tools_json {
        let serialized = tools.to_string();
        total += serialized.len() as f64 / 2.9;
    }
    total.ceil() as usize
}

fn compact_oldest_turns(msgs: &mut Vec<serde_json::Value>, min_keep_turns: usize) -> bool {
    let first_non_sys = msgs
        .iter()
        .position(|m| m.get("role").and_then(|r| r.as_str()) != Some("system"))
        .unwrap_or(msgs.len());
    if first_non_sys >= msgs.len() {
        return false;
    }
    let user_positions: Vec<usize> = msgs[first_non_sys..]
        .iter()
        .enumerate()
        .filter_map(|(offset, m)| {
            if m.get("role").and_then(|r| r.as_str()) == Some("user") {
                Some(first_non_sys + offset)
            } else {
                None
            }
        })
        .collect();
    if user_positions.len() <= min_keep_turns {
        return false;
    }
    let drop_start = user_positions[0];
    let drop_end = user_positions[1];
    if drop_end > drop_start && drop_end <= msgs.len() {
        msgs.drain(drop_start..drop_end);
        return true;
    }
    false
}

fn run_messages_loop(
    ctx: &StreamCtx,
    target: &EngineTargetOwned,
    model_name: &str,
    cloud_model_raw: Option<&str>,
    msgs: &mut Vec<serde_json::Value>,
    project_root: Option<&str>,
    n_ctx: usize,
    profile: crate::harness::prompt::PromptProfile,
    max_rounds: usize,
    _should_reset_slot: bool,
    force_no_cache: bool,
    thinking: &ThinkingRunConfig,
    sampling: Option<&SamplingParams>,
) -> Result<(StreamStats, String), String> {
    let started = Instant::now();
    let mut total_prompt: u64 = 0;
    let mut total_completion: u64 = 0;
    let mut total_cached: u64 = 0;
    let mut total_cache_write: u64 = 0;
    let mut total_cost_usd: Option<f64> = None;
    let mut total_gen_secs: f64 = 0.0;
    let mut first_ttft: Option<f64> = None;
    let mut last_round_prompt: u64 = 0;
    let mut last_round_cached: u64 = 0;
    let mut last_round_tool_output_tokens: usize = 0;

    let mut recent_sigs: Vec<String> = Vec::new();
    let mut stalled_nudge_count: usize = 0;
    let mut active_todos: Vec<serde_json::Value> = Vec::new();
    let mut plan_nudge_count: usize = 0;
    let mut final_text = String::new();

    consolidate_system_messages(msgs);

    for _round in 0..max_rounds {
        if ctx.is_cancelled() {
            return Err("Cancelled by user".into());
        }

        for msg in msgs.iter_mut() {
            if msg.get("role").and_then(|r| r.as_str()) == Some("assistant") {
                if let Some(content_str) = msg.get("content").and_then(|c| c.as_str()) {
                    if content_str.contains("<think>") || content_str.contains("<thought>") {
                        let stripped = strip_thinking_from_text(content_str);
                        msg["content"] = serde_json::Value::String(stripped);
                    }
                } else if msg.get("content").map(|c| c.is_null()).unwrap_or(false) {
                    msg["content"] = serde_json::Value::String(String::new());
                }
            }
        }

        let tools_preview = if _round < (max_rounds - 1) {
            Some(get_tools_definition(
                ctx.is_code(),
                ctx.is_web_search_enabled(),
                profile,
                ctx.subagent_access,
                ctx.flock_member_name.is_some(),
                ctx.enabled_chat_tools.as_deref(),
            ))
        } else {
            None
        };
        let effective_ctx = if n_ctx == 0 { 8192 } else { n_ctx };
        let compact_threshold = (effective_ctx as f64 * 0.85) as usize;
        let budget_limit = (effective_ctx as f64 * 0.90) as usize;

        let estimated_tokens = estimate_messages_tokens(msgs, tools_preview.as_ref());
        if estimated_tokens >= compact_threshold {
            let tool_indices: Vec<usize> = msgs
                .iter()
                .enumerate()
                .filter_map(|(i, m)| {
                    if m.get("role").and_then(|r| r.as_str()) == Some("tool") {
                        Some(i)
                    } else {
                        None
                    }
                })
                .collect();

            if tool_indices.len() > 2 {
                for &idx in &tool_indices[..tool_indices.len() - 2] {
                    if let Some(c) = msgs[idx].get("content").and_then(|s| s.as_str()) {
                        if !c.ends_with("[compacted older tool output]") && c.chars().count() > 400 {
                            let compact: String = c.chars().take(280).collect();
                            msgs[idx]["content"] = serde_json::Value::String(format!(
                                "{}... [compacted older tool output]",
                                compact
                            ));
                        }
                    }
                }
            }

            while estimate_messages_tokens(msgs, tools_preview.as_ref()) >= compact_threshold {
                if !compact_oldest_turns(msgs, 2) {
                    break;
                }
            }
        }

        let estimated_tokens_after = estimate_messages_tokens(msgs, tools_preview.as_ref());
        let allow_tools = _round < (max_rounds - 1) && (_round == 0 || estimated_tokens_after < budget_limit);
        let cache_prompt = !force_no_cache;

        let outcome = match target {
            EngineTargetOwned::Local { port } => {
                stream_round(ctx, *port, model_name, msgs, allow_tools, _round, cache_prompt, n_ctx, profile, thinking, sampling)?
            }
            EngineTargetOwned::OpenRouter { api_key } => {
                stream_round_cloud(ctx, CloudProvider::OpenRouter, api_key, model_name, msgs, allow_tools, _round, profile, thinking, sampling)?
            }
            EngineTargetOwned::Groq { api_key } => {
                stream_round_cloud(ctx, CloudProvider::Groq, api_key, model_name, msgs, allow_tools, _round, profile, thinking, sampling)?
            }
            EngineTargetOwned::Gemini { api_key } => {
                stream_round_cloud(ctx, CloudProvider::Gemini, api_key, model_name, msgs, allow_tools, _round, profile, thinking, sampling)?
            }
        };

        if ctx.is_cancelled() {
            return Err("Cancelled by user".into());
        }

        if first_ttft.is_none() {
            first_ttft = Some(outcome.ttft_ms);
        }
        total_prompt += outcome.prompt_tokens;
        total_completion += outcome.completion_tokens;
        total_cached += outcome.cached_tokens;
        total_cache_write += outcome.cache_write_tokens;
        last_round_prompt = outcome.prompt_tokens;
        last_round_cached = outcome.cached_tokens;
        let (tool_out, last_round_tool_call_tokens) = compute_tool_tokens(msgs);
        last_round_tool_output_tokens = tool_out;
        ctx.emit_json(
            "stream-round-usage",
            serde_json::json!({
                "stream_id": ctx.numeric_id,
                "client_stream_id": ctx.client_stream_id,
                "mode": ctx.mode,
                "prompt_tokens": outcome.prompt_tokens,
                "cached_tokens": outcome.cached_tokens,
                "tool_output_tokens": last_round_tool_output_tokens,
                "tool_call_tokens": last_round_tool_call_tokens,
            }),
        );
        if let Some(c) = outcome.cost_usd {
            total_cost_usd = Some(total_cost_usd.unwrap_or(0.0) + c);
        }
        total_gen_secs += outcome.gen_secs;

        let wants_tools = (!outcome.tool_calls.is_empty() || outcome.finish_reason == "tool_calls") && allow_tools;

        if !wants_tools || outcome.tool_calls.is_empty() {
            let trimmed_content = outcome.content.trim();
            let trimmed_reasoning = outcome.reasoning.trim();
            let is_stalled_thought = (trimmed_content.is_empty() && !trimmed_reasoning.is_empty())
                || (trimmed_content.ends_with(':') || trimmed_content.ends_with('：'));

            if ctx.is_code() && is_stalled_thought && stalled_nudge_count < 1 && _round < (max_rounds - 1) {
                stalled_nudge_count += 1;
                let nudge = if trimmed_content.is_empty() {
                    "[System: You reasoned about the next step, but did not invoke a tool call or write an answer. Execute the required tool now or provide your complete final response.]"
                } else {
                    "[System: Your response ended after an intro colon. Please execute the required tool call or finish your response.]"
                };
                msgs.push(serde_json::json!({
                    "role": "user",
                    "content": nudge
                }));
                continue;
            } else if !ctx.is_code()
                && _round > 0
                && trimmed_content.is_empty()
                && !trimmed_reasoning.is_empty()
                && stalled_nudge_count < 1
                && _round < (max_rounds - 1)
            {
                stalled_nudge_count += 1;
                msgs.push(serde_json::json!({
                    "role": "user",
                    "content": "[System: You finished reviewing the tool results in your thoughts. Now write your complete final visible response directly to the user.]"
                }));
                continue;
            }

            if ctx.is_code() && ctx.subagent_id.is_none() && !active_todos.is_empty() && plan_nudge_count < 2 && _round < (max_rounds - 1) {
                let unfinished: Vec<String> = active_todos
                    .iter()
                    .filter(|t| {
                        matches!(
                            t.get("status").and_then(|s| s.as_str()),
                            Some("in_progress") | Some("pending")
                        )
                    })
                    .filter_map(|t| t.get("content").and_then(|c| c.as_str()).map(|s| s.to_string()))
                    .collect();

                let asked_direct_question = trimmed_content.ends_with('?');
                if !unfinished.is_empty() && !asked_direct_question {
                    plan_nudge_count += 1;
                    msgs.push(serde_json::json!({
                        "role": "assistant",
                        "content": outcome.content,
                    }));
                    msgs.push(serde_json::json!({
                        "role": "user",
                        "content": format!(
                            "[System: Your execution plan still has {} unfinished item(s): {}. Do NOT stop with a progress announcement — immediately invoke the necessary tools to complete and verify the remaining steps, then mark all items 'completed' via todo_write before giving your final response.]",
                            unfinished.len(),
                            unfinished.join(" | ")
                        ),
                    }));
                    continue;
                }
            }
            final_text = outcome.content.clone();
            if !final_text.trim().is_empty() {
                msgs.push(serde_json::json!({
                    "role": "assistant",
                    "content": final_text.clone(),
                }));
            }
            break;
        }

        if outcome.finish_reason == "length" && !outcome.tool_calls.is_empty() {
            for (idx, tc) in outcome.tool_calls.iter().enumerate() {
                let call_id = if tc.id.trim().is_empty() {
                    format!("r{}_call_{}", _round, idx)
                } else {
                    tc.id.clone()
                };
                ctx.emit_json("stream-tool-result", serde_json::json!({
                    "id": call_id,
                    "name": tc.name,
                    "content": "Skipped: tool call truncated by max_tokens limit.",
                    "error": "Truncated by max_tokens (not executed)"
                }));
            }
            msgs.push(serde_json::json!({
                "role": "user",
                "content": "[System: Your previous response was truncated by max_tokens mid-tool-call, so the tool call was NOT executed to prevent corrupting files. Split large edits into smaller `edit_file` / `patch_lines` calls or write smaller chunks.]"
            }));
            continue;
        }

        let mut calls_sig = String::new();
        for tc in &outcome.tool_calls {
            calls_sig.push_str(&tc.name);
            calls_sig.push(':');
            calls_sig.push_str(tc.arguments.trim());
            calls_sig.push(';');
        }
        let is_immediate_dup = recent_sigs.last().map(|s| s == &calls_sig).unwrap_or(false);
        recent_sigs.push(calls_sig.clone());
        if recent_sigs.len() > 6 {
            recent_sigs.remove(0);
        }
        let seen_in_4 = recent_sigs.iter().rev().take(4).filter(|s| *s == &calls_sig).count();
        let seen_in_6 = recent_sigs.iter().filter(|s| *s == &calls_sig).count();

        let is_soft_blocked = is_immediate_dup || (seen_in_4 >= 2 && seen_in_6 < 3);
        if seen_in_6 >= 3 {
            for (idx, tc) in outcome.tool_calls.iter().enumerate() {
                let call_id = if tc.id.trim().is_empty() {
                    format!("r{}_call_{}", _round, idx)
                } else {
                    tc.id.clone()
                };
                ctx.emit_json("stream-tool-result", serde_json::json!({
                    "id": call_id,
                    "name": tc.name,
                    "content": "Halted: identical tool call repeated too many times.",
                    "error": "Repeated identical tool call halted"
                }));
            }
            ctx.emit_json("stream-error", serde_json::json!({
                "id": ctx.numeric_id,
                "message": "Tool loop halted: repeated identical tool calls."
            }));
            break;
        }

        let n_calls = outcome.tool_calls.len();
        let mut results: Vec<Option<String>> = vec![None; n_calls];
        let mut round_had_progress = false;

        let current_prompt_tokens = estimate_messages_tokens(msgs, tools_preview.as_ref());
        let reserve_for_reply = (effective_ctx / 4).clamp(768, 2048);
        let avail_for_tools = effective_ctx.saturating_sub(current_prompt_tokens + reserve_for_reply);
        let per_call_budget = if n_calls > 1 {
            (avail_for_tools / n_calls).max(800)
        } else {
            avail_for_tools
        };


        for (idx, tc) in outcome.tool_calls.iter().enumerate() {
            if tc.name != "todo_write" {
                continue;
            }
            if ctx.is_cancelled() {
                return Err("Cancelled by user".into());
            }
            let call_id = if tc.id.trim().is_empty() {
                if outcome.is_xml_tool {
                    format!("r{}_xml_{}", _round, idx + 1)
                } else {
                    format!("r{}_call_{}", _round, idx)
                }
            } else {
                tc.id.clone()
            };
            let res_txt = if is_soft_blocked {
                let msg = "BLOCKED DUPLICATE TOOL CALL: You just executed this exact same tool call with identical arguments and it failed. Re-read the previous error output carefully and try a DIFFERENT approach.".to_string();
                ctx.emit_json("stream-tool-result", serde_json::json!({
                    "id": call_id,
                    "name": tc.name,
                    "content": msg,
                    "error": "Duplicate call blocked — retrying with new approach"
                }));
                msg
            } else {
                let mut tc_with_id = tc.clone();
                tc_with_id.id = call_id;
                let out = execute_tool(
                    ctx,
                    &tc_with_id,
                    project_root,
                    n_ctx,
                    target,
                    model_name,
                    cloud_model_raw,
                    per_call_budget,
                );
                let parsed = serde_json::from_str::<serde_json::Value>(&tc.arguments)
                    .or_else(|_| serde_json::from_str::<serde_json::Value>(&heal_json(&tc.arguments)));
                if let Ok(val) = parsed {
                    if let Some(arr) = val.get("todos").and_then(|t| t.as_array()) {
                        active_todos = arr.clone();
                    }
                }
                out
            };
            results[idx] = Some(res_txt);
        }

        let remaining_indices: Vec<usize> = (0..n_calls).filter(|&i| results[i].is_none()).collect();
        let can_parallel_read_only = !is_soft_blocked
            && remaining_indices.len() > 1
            && remaining_indices.iter().all(|&i| is_read_only_tool(&outcome.tool_calls[i].name));

        let is_cloud_target = !matches!(target, EngineTargetOwned::Local { .. });
        let can_parallel_subagents = is_cloud_target
            && !is_soft_blocked
            && remaining_indices.len() > 1
            && remaining_indices.iter().all(|&i| {
                matches!(
                    outcome.tool_calls[i].name.as_str(),
                    "spawn_subagent" | "message_subagent"
                )
            });

        if can_parallel_read_only || can_parallel_subagents {
            let p_results = std::thread::scope(|s| {
                let handles: Vec<_> = remaining_indices
                    .iter()
                    .enumerate()
                    .map(|(pos, &idx)| {
                        let tc = &outcome.tool_calls[idx];
                        s.spawn(move || {
                            if can_parallel_subagents && pos > 0 {
                                std::thread::sleep(Duration::from_millis((pos as u64) * 250));
                            }
                            execute_tool(
                                ctx,
                                tc,
                                project_root,
                                n_ctx,
                                target,
                                model_name,
                                cloud_model_raw,
                                per_call_budget,
                            )
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap_or_else(|_| "Error: tool thread panicked.".to_string()))
                    .collect::<Vec<_>>()
            });
            for (pos, &idx) in remaining_indices.iter().enumerate() {
                results[idx] = Some(p_results[pos].clone());
            }
        } else {
            for &idx in &remaining_indices {
                if ctx.is_cancelled() {
                    return Err("Cancelled by user".into());
                }
                let tc = &outcome.tool_calls[idx];
                let call_id = if tc.id.trim().is_empty() {
                    if outcome.is_xml_tool {
                        format!("r{}_xml_{}", _round, idx + 1)
                    } else {
                        format!("r{}_call_{}", _round, idx)
                    }
                } else {
                    tc.id.clone()
                };
                let res_txt = if is_soft_blocked {
                    let msg = "BLOCKED DUPLICATE TOOL CALL: You just executed this exact same tool call with identical arguments and it failed. Re-read the previous error output carefully and try a DIFFERENT approach.".to_string();
                    ctx.emit_json("stream-tool-result", serde_json::json!({
                        "id": call_id,
                        "name": tc.name,
                        "content": msg,
                        "error": "Duplicate call blocked — retrying with new approach"
                    }));
                    msg
                } else {
                    execute_tool(
                        ctx,
                        tc,
                        project_root,
                        n_ctx,
                        target,
                        model_name,
                        cloud_model_raw,
                        per_call_budget,
                    )
                };
                results[idx] = Some(res_txt);
            }
        }

        if outcome.is_xml_tool {
            let mut call_str = String::new();
            for tc in &outcome.tool_calls {
                call_str.push_str(&format!("<tool_call>\n{{\"name\": \"{}\", \"arguments\": {}}}\n</tool_call>\n", tc.name, tc.arguments));
            }
            let assistant_msg = if outcome.content.trim().is_empty() {
                call_str
            } else {
                format!("{}\n\n{}", outcome.content.trim(), call_str)
            };
            msgs.push(serde_json::json!({
                "role": "assistant",
                "content": assistant_msg,
            }));

            for (idx, tc) in outcome.tool_calls.iter().enumerate() {
                if ctx.is_cancelled() {
                    return Err("Cancelled by user".into());
                }
                let result_text = results[idx].take().unwrap_or_default();
                if !is_soft_blocked
                    && ((matches!(
                        tc.name.as_str(),
                        "write_file" | "edit_file" | "patch_lines" | "edit_file_lines"
                    ) && !result_text.starts_with("Error"))
                        || (tc.name == "run_command" && result_text.contains("Exit code: 0")))
                {
                    round_had_progress = true;
                }
                let sanitized = cap_tool_output_on_insert(&sanitize_tool_content(&result_text), per_call_budget);
                let prompt_hint = "\n\n[Tool execution completed. Inspect the output above and either call the next required tool or provide your final answer.]";
                msgs.push(serde_json::json!({
                    "role": "user",
                    "content": format!("<tool_response>\n{}\n</tool_response>{}", sanitized, prompt_hint),
                }));
            }
        } else {
            let calls: Vec<serde_json::Value> = outcome
                .tool_calls
                .iter()
                .enumerate()
                .map(|(idx, tc)| {
                    let call_id = if tc.id.trim().is_empty() {
                        format!("r{}_call_{}", _round, idx)
                    } else {
                        tc.id.clone()
                    };
                    let args_str = if let Ok(val) = serde_json::from_str::<serde_json::Value>(&tc.arguments) {
                        val.to_string()
                    } else if let Ok(val) = serde_json::from_str::<serde_json::Value>(&heal_json(&tc.arguments)) {
                        val.to_string()
                    } else {
                        tc.arguments.clone()
                    };
                    let mut obj = serde_json::json!({
                        "id": call_id,
                        "type": "function",
                        "function": {
                            "name": tc.name,
                            "arguments": args_str
                        },
                    });
                    if let Some(ref ec) = tc.extra_content {
                        obj["extra_content"] = ec.clone();
                    }
                    obj
                })
                .collect();

            msgs.push(serde_json::json!({
                "role": "assistant",
                "content": outcome.content,
                "tool_calls": calls,
            }));

            for (idx, tc) in outcome.tool_calls.iter().enumerate() {
                if ctx.is_cancelled() {
                    return Err("Cancelled by user".into());
                }
                let call_id = if tc.id.trim().is_empty() {
                    format!("r{}_call_{}", _round, idx)
                } else {
                    tc.id.clone()
                };
                let result_text = results[idx].take().unwrap_or_default();
                if !is_soft_blocked
                    && ((matches!(
                        tc.name.as_str(),
                        "write_file" | "edit_file" | "patch_lines" | "edit_file_lines"
                    ) && !result_text.starts_with("Error"))
                        || (tc.name == "run_command" && result_text.contains("Exit code: 0")))
                {
                    round_had_progress = true;
                }
                let sanitized = cap_tool_output_on_insert(&sanitize_tool_content(&result_text), per_call_budget);
                let prompt_hint = "\n\n[Tool execution completed. Inspect the output above and either call the next required tool or provide your final answer.]";
                msgs.push(serde_json::json!({
                    "role": "tool",
                    "tool_call_id": call_id,
                    "name": tc.name,
                    "content": format!("{}{}", sanitized, prompt_hint),
                }));
            }
        }
        if round_had_progress {
            recent_sigs.clear();
        }
        let (post_tool_out, post_tool_call) = compute_tool_tokens(msgs);
        last_round_tool_output_tokens = post_tool_out;
        ctx.emit_json(
            "stream-round-usage",
            serde_json::json!({
                "stream_id": ctx.numeric_id,
                "client_stream_id": ctx.client_stream_id,
                "mode": ctx.mode,
                "prompt_tokens": outcome.prompt_tokens,
                "cached_tokens": outcome.cached_tokens,
                "tool_output_tokens": last_round_tool_output_tokens,
                "tool_call_tokens": post_tool_call,
            }),
        );
    }

    Ok((
        StreamStats {
            id: ctx.numeric_id,
            client_stream_id: ctx.client_stream_id.clone(),
            mode: ctx.mode.clone(),
            model_name: model_name.to_string(),
            ttft_ms: first_ttft.unwrap_or(0.0),
            total_time_ms: started.elapsed().as_secs_f64() * 1000.0,
            prompt_tokens: total_prompt,
            completion_tokens: total_completion,
            tokens_per_sec: if total_gen_secs > 0.0 {
                total_completion as f64 / total_gen_secs
            } else {
                0.0
            },
            cached_tokens: total_cached,
            cache_write_tokens: total_cache_write,
            cost_usd: total_cost_usd,
            last_round_prompt_tokens: last_round_prompt,
            last_round_cached_tokens: last_round_cached,
            last_round_tool_output_tokens,
        },
        final_text,
    ))
}

fn extract_partial_queries(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(arr) = val.get("queries").and_then(|v| v.as_array()) {
            for it in arr {
                if let Some(s) = it.as_str() {
                    let trimmed = s.trim();
                    if !trimmed.is_empty() {
                        out.push(trimmed.to_string());
                    }
                }
            }
        }
    }
    if out.is_empty() {
        if let Some(idx) = raw.find("\"queries\"") {
            let rest = &raw[idx + 9..];
            if let Some(open_b) = rest.find('[') {
                let inside = &rest[open_b + 1..];
                let mut in_quote = false;
                let mut escaped = false;
                let mut current = String::new();
                for ch in inside.chars() {
                    if escaped {
                        current.push(ch);
                        escaped = false;
                        continue;
                    }
                    if ch == '\\' && in_quote {
                        escaped = true;
                        continue;
                    }
                    if ch == ']' && !in_quote {
                        break;
                    }
                    if ch == '"' {
                        if in_quote {
                            let t = current.trim();
                            if !t.is_empty() {
                                out.push(t.to_string());
                            }
                            current.clear();
                            in_quote = false;
                        } else {
                            in_quote = true;
                        }
                    } else if in_quote {
                        current.push(ch);
                    }
                }
                if in_quote && !current.trim().is_empty() {
                    out.push(current.trim().to_string());
                }
            }
        }
    }
    if out.len() > 5 {
        out.truncate(5);
    }
    out
}

fn extract_json_string_partial(raw: &str, key: &str) -> Option<(String, bool)> {
    let needle = format!("\"{}\"", key);
    let idx = raw.find(&needle)?;
    let rest = &raw[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }

    let inner = &after_colon[1..];
    let mut out = String::new();
    let mut chars = inner.chars();
    let mut closed = false;

    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => {}
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => break,
            }
        } else if c == '"' {
            closed = true;
            break;
        } else {
            out.push(c);
        }
    }

    Some((out, closed))
}

fn extract_named_param(raw: &str, key: &str) -> Option<String> {
    extract_json_string_partial(raw, key).map(|(v, _)| v)
}

fn count_streamed_lines(s: &str) -> usize {
    if s.is_empty() {
        0
    } else {
        s.split('\n').count()
    }
}

fn extract_partial_args(raw: &str) -> (String, usize, String, usize, usize) {
    let mut path = String::new();
    let mut lines = 0usize;
    let mut content = String::new();
    let mut lines_added = 0usize;
    let mut lines_removed = 0usize;

    if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(p) = v.get("path").and_then(|p| p.as_str()) {
            path = p.to_string();
        }
        if let Some(cmd) = v.get("command").and_then(|c| c.as_str()) {
            content = cmd.to_string();
            lines = 1;
        } else if let Some(q) = v.get("query").or_else(|| v.get("pattern")).and_then(|q| q.as_str()) {
            content = q.to_string();
            lines = 1;
        } else if let Some(pid) = v.get("process_id").and_then(|p| p.as_str()) {
            content = pid.to_string();
            lines = 1;
        } else if let Some(u) = v.get("url").and_then(|u| u.as_str()) {
            content = u.to_string();
            lines = 1;
        } else if let Some(e) = v.get("expression").and_then(|x| x.as_str()) {
            content = e.to_string();
            lines = 1;
        }
        if let Some(c) = v.get("content").and_then(|c| c.as_str()) {
            content = c.to_string();
            lines = count_streamed_lines(&content).max(1);
            lines_added = lines;
        }
        if let Some(old_s) = v.get("old_str").and_then(|s| s.as_str()) {
            lines_removed = count_streamed_lines(old_s);
        }
        if let Some(new_s) = v.get("new_str").or_else(|| v.get("new_content")).and_then(|s| s.as_str()) {
            lines_added = count_streamed_lines(new_s);
            if content.is_empty() {
                content = new_s.to_string();
            }
        }
        return (path, lines.max(lines_added), content, lines_added, lines_removed);
    }

    if let Some((p, closed)) = extract_json_string_partial(raw, "path") {
        if closed {
            path = p;
        }
    }

    if let Some((c, _)) = extract_json_string_partial(raw, "content") {
        content = c;
        lines = count_streamed_lines(&content).max(1);
        lines_added = lines;
    } else if let Some((cmd, _)) = extract_json_string_partial(raw, "command") {
        content = cmd;
        lines = 1;
    } else if let Some((q, _)) = extract_json_string_partial(raw, "query")
        .or_else(|| extract_json_string_partial(raw, "pattern"))
    {
        content = q;
        lines = 1;
    } else if let Some((pid, _)) = extract_json_string_partial(raw, "process_id") {
        content = pid;
        lines = 1;
    } else if let Some((u, _)) = extract_json_string_partial(raw, "url") {
        content = u;
        lines = 1;
    } else if let Some((expr, _)) = extract_json_string_partial(raw, "expression") {
        content = expr;
        lines = 1;
    }

    if let Some((old_s, _)) = extract_json_string_partial(raw, "old_str") {
        lines_removed = count_streamed_lines(&old_s);
    }

    if let Some((new_s, _)) = extract_json_string_partial(raw, "new_str")
        .or_else(|| extract_json_string_partial(raw, "new_content"))
    {
        lines_added = count_streamed_lines(&new_s);
        if content.is_empty() {
            content = new_s;
        }
    }

    (path, lines.max(lines_added), content, lines_added, lines_removed)
}

fn build_live_payload(entry: &ToolCall) -> serde_json::Value {
    let (path, lines, partial_code, lines_added, lines_removed) = extract_partial_args(&entry.arguments);
    let mut payload = serde_json::json!({
        "id": entry.id,
        "name": entry.name,
        "path": path,
        "lines": lines,
        "lines_added": lines_added,
        "lines_removed": lines_removed,
        "partial_content": partial_code,
    });
    if entry.name == "run_command" {
        payload["command"] = serde_json::json!(partial_code);
    } else if entry.name == "web_search" {
        payload["query"] = serde_json::json!(partial_code);
    } else if entry.name == "search_in_files" {
        payload["query"] = serde_json::json!(partial_code);
        payload["queries"] = serde_json::json!([partial_code]);
    } else if entry.name == "glob" || entry.name == "grep" {
        payload["pattern"] = serde_json::json!(partial_code);
        payload["query"] = serde_json::json!(partial_code);
    } else if entry.name == "read_process" || entry.name == "stop_process" {
        payload["process_id"] = serde_json::json!(partial_code);
    } else if entry.name == "todo_write" {
        payload["partial_content"] = serde_json::json!(entry.arguments);
    } else if entry.name == "web_search_multi" {
        let partial_queries = extract_partial_queries(&entry.arguments);
        payload["queries"] = serde_json::json!(partial_queries);
        if let Some(first_q) = partial_queries.first() {
            payload["query"] = serde_json::json!(first_q);
        }
        payload["partial_content"] = serde_json::json!(entry.arguments);
    } else if entry.name == "web_fetch" {
        payload["url"] = serde_json::json!(partial_code);
        payload["display_url"] = serde_json::json!(super::web_tools::format_display_url(&partial_code));
    } else if entry.name == "calculator" {
        payload["expression"] = serde_json::json!(partial_code);
    }
    payload
}

fn emit_subagent_draft_if_needed(ctx: &StreamCtx, entry: &mut ToolCall) {
    if ctx.subagent_id.is_some() || !ctx.is_code() {
        return;
    }
    if entry.name == "spawn_subagent" {
        let name = extract_named_param(&entry.arguments, "name").unwrap_or_default();
        let slug = extract_named_param(&entry.arguments, "slug").unwrap_or_default();
        let task = extract_named_param(&entry.arguments, "task").unwrap_or_default();
        if (!name.is_empty() && entry.last_draft_len == 0) || task.len() > entry.last_draft_len {
            entry.last_draft_len = task.len();
            ctx.emit_json(
                "subagent-prompt-draft",
                serde_json::json!({
                    "call_id": entry.id,
                    "name": name,
                    "slug": slug,
                    "text": task,
                    "is_followup": false,
                }),
            );
        }
    } else if entry.name == "message_subagent" {
        let sub_id = extract_named_param(&entry.arguments, "subagent_id").unwrap_or_default();
        let msg = extract_named_param(&entry.arguments, "message").unwrap_or_default();
        if !sub_id.is_empty() && msg.len() > entry.last_draft_len {
            entry.last_draft_len = msg.len();
            ctx.emit_json(
                "subagent-prompt-draft",
                serde_json::json!({
                    "call_id": entry.id,
                    "subagent_id": sub_id,
                    "text": msg,
                    "is_followup": true,
                }),
            );
        }
    }
}

fn emit_live_activity(ctx: &StreamCtx, entry: &mut ToolCall) {
    if entry.name.is_empty()
        || !is_tool_allowed_for_mode(
            &entry.name,
            ctx.is_code(),
            ctx.is_web_search_enabled(),
            ctx.subagent_access,
            ctx.enabled_chat_tools.as_deref(),
        )
    {
        return;
    }
    let (path, _lines, _partial_code, _a, _r) = extract_partial_args(&entry.arguments);
    let desc = extract_named_param(&entry.arguments, "description").unwrap_or_default();
    let file_name = path
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();

    let label = match entry.name.as_str() {
        "write_file" => {
            if !file_name.is_empty() {
                format!("Writing {file_name}")
            } else {
                "Writing file".into()
            }
        }
        "edit_file" | "patch_lines" | "edit_file_lines" => {
            if !file_name.is_empty() {
                format!("Editing {file_name}")
            } else {
                "Editing file".into()
            }
        }
        "read_file" => {
            if !file_name.is_empty() {
                format!("Reading {file_name}")
            } else {
                "Reading files".into()
            }
        }
        "glob" | "grep" | "search_in_files" | "list_dir" => "Exploring codebase".into(),
        "run_command" => {
            if !desc.is_empty() {
                format!("Preparing {desc}")
            } else {
                "Preparing command".into()
            }
        }
        "todo_write" => "Updating plan".into(),
        "ask_user" => "Waiting for user input".into(),
        "spawn_subagent" => {
            let sname = extract_named_param(&entry.arguments, "name").unwrap_or_default();
            if !sname.is_empty() {
                format!("Preparing subagent {sname}")
            } else {
                "Preparing subagent".into()
            }
        }
        "message_subagent" => "Messaging subagent".into(),
        "close_subagent" => "Closing subagent".into(),
        "read_skill" => "Loading skill".into(),
        "flock" => "Coordinating flock".into(),
        "post_message" => "Posting to flock board".into(),
        "read_board" => "Reading flock board".into(),
        "flock_wait" => "Waiting on flock board".into(),
        "web_search" | "web_search_multi" | "web_fetch" => "Searching web".into(),
        _ => String::new(),
    };

    if entry.emitted_call && entry.last_activity_key == label {
        return;
    }
    entry.emitted_call = true;
    entry.last_activity_key = label.clone();

    ctx.emit_json(
        "stream-activity",
        serde_json::json!({
            "phase": "working",
            "tool": entry.name,
            "label": label,
        }),
    );
}

fn emit_live_tool_delta(ctx: &StreamCtx, entry: &ToolCall) {
    if !is_tool_allowed_for_mode(
        &entry.name,
        ctx.is_code(),
        ctx.is_web_search_enabled(),
        ctx.subagent_access,
        ctx.enabled_chat_tools.as_deref(),
    ) {
        return;
    }
    let payload = build_live_payload(entry);
    ctx.emit_json("stream-tool-delta", payload);
}

fn emit_live_tool_call(ctx: &StreamCtx, entry: &ToolCall) {
    if !is_tool_allowed_for_mode(
        &entry.name,
        ctx.is_code(),
        ctx.is_web_search_enabled(),
        ctx.subagent_access,
        ctx.enabled_chat_tools.as_deref(),
    ) {
        return;
    }
    let payload = build_live_payload(entry);
    ctx.emit_json("stream-tool-call", payload.clone());
    ctx.emit_json("stream-tool", payload);
}

fn emit_live_xml_tool(ctx: &StreamCtx, content: &str, round_idx: usize) {
    if let Some(pos) = content.rfind("<tool_call>") {
        let seq = content[..=pos].matches("<tool_call>").count();
        let raw_tool = &content[pos + 11..];
        let mut tool_name = String::new();
        if let Some((n, closed)) = extract_json_string_partial(raw_tool, "name") {
            if closed {
                tool_name = n;
            }
        }
        if tool_name.is_empty() {
            for known in &[
                "write_file", "edit_file", "patch_lines", "edit_file_lines",
                "read_file", "list_dir", "glob", "grep", "search_in_files",
                "run_command", "read_process", "stop_process", "todo_write", "ask_user",
                "spawn_subagent", "message_subagent", "close_subagent",
                "web_search_multi", "web_search", "web_fetch", "calculator",
            ] {
                if raw_tool.contains(known) {
                    tool_name = (*known).to_string();
                    break;
                }
            }
        }
        if tool_name.is_empty()
            || !is_tool_allowed_for_mode(
                &tool_name,
                ctx.is_code(),
                ctx.is_web_search_enabled(),
                ctx.subagent_access,
                ctx.enabled_chat_tools.as_deref(),
            )
        {
            return;
        }
        let mut dummy = ToolCall {
            id: format!("r{}_xml_{}", round_idx, seq),
            provider_id: String::new(),
            name: tool_name,
            arguments: raw_tool.to_string(),
            emitted_call: false,
            last_activity_key: String::new(),
            last_draft_len: 0,
            extra_content: None,
        };
        if ctx.is_code() {
            emit_live_activity(ctx, &mut dummy);
        } else {
            emit_live_tool_call(ctx, &dummy);
            emit_live_tool_delta(ctx, &dummy);
        }
    }
}

fn emit_live_raw_write_tool(ctx: &StreamCtx, content: &str, round_idx: usize) {
    static RE_RAW_WRITE_PATH: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    if let Some(pos) = content.rfind("<write_file") {
        let seq = content[..=pos].matches("<write_file").count();
        let rest = &content[pos..];
        if let Some(tag_end) = rest.find('>') {
            let header = &rest[..tag_end];
            let body = &rest[tag_end + 1..];
            let re = RE_RAW_WRITE_PATH.get_or_init(|| regex::Regex::new(r#"path\s*=\s*["']([^"']+)["']"#).unwrap());
            let path = re.captures(header).map(|c| c[1].trim().to_string()).unwrap_or_default();
            if path.is_empty() {
                return;
            }
            if ctx.is_code() {
                let file_name = path.replace('\\', "/").rsplit('/').next().unwrap_or("").to_string();
                let label = if !file_name.is_empty() {
                    format!("Writing {file_name}")
                } else {
                    "Writing file".to_string()
                };
                ctx.emit_json("stream-activity", serde_json::json!({
                    "phase": "working",
                    "tool": "write_file",
                    "label": label,
                }));
                return;
            }
            let lines = count_streamed_lines(body).max(1);
            let payload = serde_json::json!({
                "id": format!("r{}_rawwrite_{}", round_idx, seq),
                "name": "write_file",
                "path": path,
                "lines": lines,
                "lines_added": lines,
                "lines_removed": 0,
                "partial_content": body,
            });
            ctx.emit_json("stream-tool-call", payload.clone());
            ctx.emit_json("stream-tool-delta", payload);
        }
    }
}


pub fn heal_json(raw: &str) -> String {
    let mut trimmed = raw.trim();
    if trimmed.starts_with("```") {
        if let Some(first_nl) = trimmed.find('\n') {
            trimmed = trimmed[first_nl + 1..].trim();
        }
        if let Some(stripped) = trimmed.strip_suffix("```") {
            trimmed = stripped.trim();
        }
    }

    let bytes = trimmed.as_bytes();
    let mut out = String::with_capacity(trimmed.len() + 8);
    let mut stack: Vec<char> = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut i = 0usize;

    for (idx, ch) in trimmed.char_indices() {
        i = idx;
        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }

        match ch {
            '"' => {
                in_string = true;
                out.push('"');
            }
            '{' => {
                stack.push('}');
                out.push('{');
            }
            '[' => {
                stack.push(']');
                out.push('[');
            }
            '}' | ']' => {
                if stack.last() == Some(&ch) {
                    stack.pop();
                }
                out.push(ch);
            }
            ',' => {
                let mut look = idx + 1;
                while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                    look += 1;
                }
                if look < bytes.len() && matches!(bytes[look], b'}' | b']') {

                } else {
                    out.push(',');
                }
            }
            _ => out.push(ch),
        }
    }
    let _ = i;

    if in_string {
        if escaped {
            out.push('\\');
        }
        out.push('"');
    }
    while let Some(closer) = stack.pop() {
        out.push(closer);
    }

    out
}

fn parse_tool_args_json(raw: &str) -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(raw)
        .or_else(|_| serde_json::from_str::<serde_json::Value>(&heal_json(raw)))
        .unwrap_or_else(|_| serde_json::json!({}))
}


fn execute_tool(
    ctx: &StreamCtx,
    call: &ToolCall,
    project_root: Option<&str>,
    n_ctx: usize,
    target: &EngineTargetOwned,
    model_name: &str,
    cloud_model_raw: Option<&str>,
    remaining_tokens_budget: usize,
) -> String {
    if ctx.is_cancelled() {
        return "Cancelled by user".to_string();
    }

    let ws_cfg = ctx.web_search_config();
    if !is_tool_allowed_for_mode(
        &call.name,
        ctx.is_code(),
        ws_cfg.enabled,
        ctx.subagent_access,
        ctx.enabled_chat_tools.as_deref(),
    ) {
        if !ws_cfg.enabled && is_web_tool(&call.name) {
            return "Web search is disabled in Settings -> General.".to_string();
        }
        return format!("Tool '{}' is disabled in {} mode.", call.name, ctx.mode);
    }

    let effective_ctx = if n_ctx == 0 { 8192 } else { n_ctx };
    let search_char_budget = (((remaining_tokens_budget as f64) * 2.2).round() as usize).clamp(1800, 20_000);

    let args: serde_json::Value = parse_tool_args_json(&call.arguments);

    match call.name.as_str() {
        "web_search" => {
            let query = super::web_tools::extract_json_string_field(&call.arguments, "query")
                .or_else(|| args.get("query").and_then(|v| v.as_str()).map(|s| s.to_string()))
                .unwrap_or_else(|| call.arguments.trim().to_string());

            ctx.emit_json("stream-tool-call", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "query": query,
            }));
            ctx.emit_json("stream-tool", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "query": query,
            }));

            let (sources, llm_result) = tauri::async_runtime::block_on(
                super::web_tools::execute_web_search_with_config(
                    &query,
                    &ws_cfg,
                    search_char_budget,
                ),
            );

            if ctx.is_cancelled() {
                return "Cancelled by user".to_string();
            }

            let ui_results: Vec<serde_json::Value> = sources
                .into_iter()
                .map(|s| {
                    serde_json::json!({
                        "title": s.title,
                        "url": s.url,
                        "snippet": s.snippet,
                        "date": s.date,
                    })
                })
                .collect();

            let err_val = if ui_results.is_empty() {
                serde_json::json!(llm_result)
            } else {
                serde_json::Value::Null
            };

            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "query": query,
                "results": ui_results,
                "error": err_val,
            }));

            llm_result
        }
        "web_search_multi" => {
            let mut queries_list: Vec<String> = Vec::new();
            if let Some(arr) = args.get("queries").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        let t = s.trim();
                        if !t.is_empty() { queries_list.push(t.to_string()); }
                    }
                }
            } else if let Some(q) = args.get("query").and_then(|v| v.as_str()) {
                let t = q.trim();
                if !t.is_empty() { queries_list.push(t.to_string()); }
            }

            if queries_list.is_empty() {
                let fallback_q = call.arguments.trim().to_string();
                if !fallback_q.is_empty() { queries_list.push(fallback_q); }
            }
            if queries_list.len() > 5 { queries_list.truncate(5); }

            ctx.emit_json("stream-tool-call", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "queries": queries_list,
                "query": queries_list.first().cloned().unwrap_or_default(),
            }));
            ctx.emit_json("stream-tool", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "queries": queries_list,
                "query": queries_list.first().cloned().unwrap_or_default(),
            }));

            let sub_budget = search_char_budget / queries_list.len().max(1);
            let (all_sub_results, combined_llm) = tauri::async_runtime::block_on(async {
                let mut subs = Vec::new();
                let mut combined_text = String::new();

                if ws_cfg.provider == super::web_tools::WebSearchProvider::Duckduckgo {
                    for (idx, q) in queries_list.iter().enumerate() {
                        if ctx.is_cancelled() {
                            break;
                        }
                        if idx > 0 {
                            tokio::time::sleep(Duration::from_millis(350)).await;
                        }
                        if ctx.is_cancelled() {
                            break;
                        }
                        let (sources, text) = super::web_tools::execute_web_search_with_config(
                            q,
                            &ws_cfg,
                            sub_budget,
                        )
                        .await;
                        if ctx.is_cancelled() {
                            break;
                        }
                        let count = sources.len();
                        let ui_sources: Vec<serde_json::Value> = sources
                            .into_iter()
                            .map(|s| serde_json::json!({ "title": s.title, "url": s.url, "snippet": s.snippet, "date": s.date }))
                            .collect();
                        subs.push(serde_json::json!({ "query": q, "results": ui_sources, "count": count }));
                        if !combined_text.is_empty() { combined_text.push_str("\n\n---\n\n"); }
                        combined_text.push_str(&text);

                        ctx.emit_json("stream-tool-delta", serde_json::json!({
                            "id": call.id,
                            "name": call.name,
                            "queries": queries_list,
                            "sub_results": subs,
                        }));
                    }
                } else {
                    for chunk in queries_list.chunks(3) {
                        if ctx.is_cancelled() {
                            break;
                        }
                        let futs = chunk.iter().map(|q| {
                            let cfg_ref = &ws_cfg;
                            async move {
                                let (sources, text) = super::web_tools::execute_web_search_with_config(
                                    q,
                                    cfg_ref,
                                    sub_budget,
                                )
                                .await;
                                (q.clone(), sources, text)
                            }
                        });
                        let batch_res = futures_util::future::join_all(futs).await;
                        if ctx.is_cancelled() {
                            break;
                        }
                        for (q, sources, text) in batch_res {
                            let count = sources.len();
                            let ui_sources: Vec<serde_json::Value> = sources
                                .into_iter()
                                .map(|s| serde_json::json!({ "title": s.title, "url": s.url, "snippet": s.snippet, "date": s.date }))
                                .collect();
                            subs.push(serde_json::json!({ "query": q, "results": ui_sources, "count": count }));
                            if !combined_text.is_empty() { combined_text.push_str("\n\n---\n\n"); }
                            combined_text.push_str(&text);
                        }

                        ctx.emit_json("stream-tool-delta", serde_json::json!({
                            "id": call.id,
                            "name": call.name,
                            "queries": queries_list,
                            "sub_results": subs,
                        }));
                    }
                }
                (subs, combined_text)
            });

            if ctx.is_cancelled() {
                return "Cancelled by user".to_string();
            }

            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "queries": queries_list,
                "sub_results": all_sub_results,
                "error": serde_json::Value::Null,
            }));

            combined_llm
        }
        "web_fetch" => {
            let url = super::web_tools::extract_json_string_field(&call.arguments, "url")
                .or_else(|| args.get("url").and_then(|v| v.as_str()).map(|s| s.to_string()))
                .unwrap_or_else(|| call.arguments.trim().to_string());

            let display_url = super::web_tools::format_display_url(&url);

            ctx.emit_json("stream-tool-call", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "url": url,
                "display_url": display_url,
            }));
            ctx.emit_json("stream-tool", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "url": url,
                "display_url": display_url,
            }));

            let page_content = tauri::async_runtime::block_on(
                super::web_tools::execute_web_fetch_with_config(&url, &ws_cfg),
            );

            if ctx.is_cancelled() {
                return "Cancelled by user".to_string();
            }

            let capped_page = if (effective_ctx <= 8192 || page_content.chars().count() > search_char_budget)
                && page_content.chars().count() > search_char_budget
            {
                let mut s: String = page_content.chars().take(search_char_budget).collect();
                s.push_str("\n\n... [page content truncated to fit context budget]");
                s
            } else {
                page_content
            };

            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "url": url,
                "display_url": display_url,
                "content": capped_page,
                "error": serde_json::Value::Null,
            }));

            capped_page
        }
        "read_file" => {
            let path = args.get("path").and_then(|p| p.as_str()).unwrap_or("").to_string();
            let start = args.get("start_line").and_then(|n| n.as_u64()).map(|n| n as usize);
            let end = args.get("end_line").and_then(|n| n.as_u64()).map(|n| n as usize);
            if !ctx.is_code() {
                ctx.emit_json("stream-tool-call", serde_json::json!({ "id": call.id, "name": call.name, "path": path }));
                ctx.emit_json("stream-tool", serde_json::json!({ "id": call.id, "name": call.name, "path": path }));
            }
            let result = super::code_tools::read_file(project_root, &path, start, end);
            ctx.emit_json("stream-tool-result", serde_json::json!({ "id": call.id, "name": call.name, "path": path, "content": result, "error": serde_json::Value::Null }));
            result
        }
        "write_file" => {
            let path = args.get("path")
                .or_else(|| args.get("Path"))
                .or_else(|| args.get("file"))
                .and_then(|p| p.as_str()).unwrap_or("").to_string();
            let content = args.get("content")
                .or_else(|| args.get("Content"))
                .and_then(|c| c.as_str()).unwrap_or("").to_string();
            let append = args.get("append")
                .or_else(|| args.get("Append"))
                .and_then(|a| a.as_bool()).unwrap_or(false);

            if !ctx.is_code() {
                ctx.emit_json("stream-tool-call", serde_json::json!({ "id": call.id, "name": call.name, "path": path }));
                ctx.emit_json("stream-tool", serde_json::json!({ "id": call.id, "name": call.name, "path": path }));
            }

            if ctx.subagent_id.is_none() && crate::harness::flock::global_flock_manager().is_active() {
                let err = "Blocked: You are @coordinator of an active flock. Never write or edit files directly — check flock(action: 'status') first (workers may still be working) and delegate all edits to workers via flock(action: 'add') or post_message.".to_string();
                ctx.emit_json("stream-tool-result", serde_json::json!({
                    "id": call.id,
                    "name": call.name,
                    "path": path,
                    "content": err,
                    "error": err,
                }));
                return err;
            }

            if let Some(ref sid) = ctx.subagent_id {
                if let Err(err) = crate::harness::flock::global_flock_manager().check_file_ownership(sid, &path) {
                    ctx.emit_json("stream-tool-result", serde_json::json!({
                        "id": call.id,
                        "name": call.name,
                        "path": path,
                        "content": err,
                        "error": err,
                    }));
                    return err;
                }
            }

            let write_res = super::code_tools::write_file_structured_for_mode(
                project_root,
                &path,
                &content,
                append,
                ctx.is_code(),
            );

            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "path": path,
                "content": write_res.message,
                "file_content": write_res.final_content,
                "is_new": write_res.is_new,
                "start_line": write_res.start_line,
                "lines_added": write_res.lines_added,
                "lines_removed": write_res.lines_removed,
                "diff_entries": write_res.diff_entries,
                "error": if write_res.success { serde_json::Value::Null } else { serde_json::json!(write_res.message) }
            }));
            write_res.message
        }
        "list_dir" => {
            let path = args.get("path").and_then(|p| p.as_str()).unwrap_or(".").to_string();
            let depth = args.get("depth").and_then(|n| n.as_u64()).map(|n| n as usize);
            let show_hidden = args.get("show_hidden").and_then(|b| b.as_bool()).unwrap_or(false);
            if !ctx.is_code() {
                ctx.emit_json("stream-tool-call", serde_json::json!({ "id": call.id, "name": call.name, "path": path }));
                ctx.emit_json("stream-tool", serde_json::json!({ "id": call.id, "name": call.name, "path": path }));
            }
            let result = super::code_tools::list_dir(project_root, &path, depth, show_hidden);
            ctx.emit_json("stream-tool-result", serde_json::json!({ "id": call.id, "name": call.name, "path": path, "content": result, "error": serde_json::Value::Null }));
            result
        }
        "glob" => {
            let pattern = args.get("pattern").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let sub_path = args.get("sub_path").and_then(|v| v.as_str());
            let max_results = args.get("max_results").and_then(|v| v.as_u64()).map(|n| n as usize);
            if !ctx.is_code() {
                ctx.emit_json("stream-tool-call", serde_json::json!({ "id": call.id, "name": call.name, "pattern": pattern, "query": pattern, "path": sub_path.unwrap_or(".") }));
                ctx.emit_json("stream-tool", serde_json::json!({ "id": call.id, "name": call.name, "pattern": pattern, "query": pattern }));
            }
            let result = super::code_tools::glob_files(project_root, &pattern, sub_path, max_results);
            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "pattern": pattern,
                "query": pattern,
                "content": result,
                "error": serde_json::Value::Null
            }));
            result
        }
        "grep" => {
            let pattern = args.get("pattern").or_else(|| args.get("query")).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let sub_path = args.get("sub_path").and_then(|v| v.as_str());
            let include = args.get("include").and_then(|v| v.as_str());
            let case_insensitive = args.get("case_insensitive").and_then(|v| v.as_bool()).unwrap_or(true);
            let context_lines = args.get("context_lines").and_then(|v| v.as_u64()).map(|n| n as usize).unwrap_or(0);
            if !ctx.is_code() {
                ctx.emit_json("stream-tool-call", serde_json::json!({ "id": call.id, "name": call.name, "pattern": pattern, "query": pattern, "path": sub_path.unwrap_or(".") }));
                ctx.emit_json("stream-tool", serde_json::json!({ "id": call.id, "name": call.name, "pattern": pattern, "query": pattern }));
            }
            let result = super::code_tools::grep_files(project_root, &pattern, sub_path, include, case_insensitive, context_lines);
            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "pattern": pattern,
                "query": pattern,
                "content": result,
                "error": serde_json::Value::Null
            }));
            result
        }
        "edit_file_lines" | "patch_lines" => {
            let path = args.get("path")
                .or_else(|| args.get("Path"))
                .and_then(|p| p.as_str()).unwrap_or("").to_string();
            let start_line = args.get("start_line").and_then(|n| n.as_u64()).map(|n| n as usize).unwrap_or(1);
            let end_line = args.get("end_line").and_then(|n| n.as_u64()).map(|n| n as usize).unwrap_or(start_line);
            let start_hash = args.get("start_hash").and_then(|s| s.as_str());
            let end_hash = args.get("end_hash").and_then(|s| s.as_str());
            let new_content = args.get("new_content")
                .or_else(|| args.get("new_str"))
                .or_else(|| args.get("replacement"))
                .and_then(|s| s.as_str()).unwrap_or("").to_string();

            if ctx.subagent_id.is_none() && crate::harness::flock::global_flock_manager().is_active() {
                let err = "Blocked: You are @coordinator of an active flock. Never write or edit files directly — check flock(action: 'status') first (workers may still be working) and delegate all edits to workers via flock(action: 'add') or post_message.".to_string();
                ctx.emit_json("stream-tool-result", serde_json::json!({
                    "id": call.id,
                    "name": call.name,
                    "path": path,
                    "content": err,
                    "error": err,
                }));
                return err;
            }

            if !ctx.is_code() {
                ctx.emit_json("stream-tool-call", serde_json::json!({
                    "id": call.id,
                    "name": "edit_file",
                    "path": path,
                    "new_str": new_content,
                }));
                ctx.emit_json("stream-tool", serde_json::json!({ "id": call.id, "name": "edit_file", "path": path }));
            }

            if ctx.subagent_id.is_none() && crate::harness::flock::global_flock_manager().is_active() {
                let err = "Blocked: You are @coordinator of an active flock. Never write or edit files directly — check flock(action: 'status') first (workers may still be working) and delegate all edits to workers via flock(action: 'add') or post_message.".to_string();
                ctx.emit_json("stream-tool-result", serde_json::json!({
                    "id": call.id,
                    "name": call.name,
                    "path": path,
                    "content": err,
                    "error": err,
                }));
                return err;
            }

            if let Some(ref sid) = ctx.subagent_id {
                if let Err(err) = crate::harness::flock::global_flock_manager().check_file_ownership(sid, &path) {
                    ctx.emit_json("stream-tool-result", serde_json::json!({
                        "id": call.id,
                        "name": "edit_file",
                        "path": path,
                        "content": err,
                        "error": err,
                    }));
                    return err;
                }
            }

            let edit_res = super::code_tools::patch_file_lines(
                project_root,
                &path,
                start_line,
                end_line,
                start_hash,
                end_hash,
                &new_content,
            );

            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": "edit_file",
                "path": path,
                "content": edit_res.message,
                "file_content": edit_res.final_content,
                "start_line": edit_res.start_line,
                "lines_added": edit_res.lines_added,
                "lines_removed": edit_res.lines_removed,
                "diff_entries": edit_res.diff_entries,
                "error": if edit_res.success { serde_json::Value::Null } else { serde_json::json!(edit_res.message) }
            }));

            edit_res.message
        }
        "edit_file" => {
            let path = args.get("path")
                .or_else(|| args.get("Path"))
                .or_else(|| args.get("file"))
                .and_then(|p| p.as_str()).unwrap_or("").to_string();
            let old_str = args.get("old_str")
                .or_else(|| args.get("target"))
                .or_else(|| args.get("Target"))
                .or_else(|| args.get("old_content"))
                .and_then(|s| s.as_str()).unwrap_or("").to_string();
            let new_str = args.get("new_str")
                .or_else(|| args.get("replacement"))
                .or_else(|| args.get("Replacement"))
                .or_else(|| args.get("new_content"))
                .and_then(|s| s.as_str()).unwrap_or("").to_string();
            let replace_all = args.get("replace_all")
                .and_then(|a| a.as_bool()).unwrap_or(false);

            if ctx.subagent_id.is_none() && crate::harness::flock::global_flock_manager().is_active() {
                let err = "Blocked: You are @coordinator of an active flock. Never write or edit files directly — check flock(action: 'status') first (workers may still be working) and delegate all edits to workers via flock(action: 'add') or post_message.".to_string();
                ctx.emit_json("stream-tool-result", serde_json::json!({
                    "id": call.id,
                    "name": call.name,
                    "path": path,
                    "content": err,
                    "error": err,
                }));
                return err;
            }

            if let Some(ref sid) = ctx.subagent_id {
                if let Err(err) = crate::harness::flock::global_flock_manager().check_file_ownership(sid, &path) {
                    ctx.emit_json("stream-tool-result", serde_json::json!({
                        "id": call.id,
                        "name": call.name,
                        "path": path,
                        "content": err,
                        "error": err,
                    }));
                    return err;
                }
            }

            let edit_res = super::code_tools::edit_file_structured(project_root, &path, &old_str, &new_str, replace_all);
            if !ctx.is_code() {
                ctx.emit_json("stream-tool-call", serde_json::json!({
                    "id": call.id,
                    "name": call.name,
                    "path": path,
                    "old_str": old_str,
                    "new_str": new_str,
                    "lines_added": edit_res.lines_added,
                    "lines_removed": edit_res.lines_removed,
                    "start_line": edit_res.start_line,
                }));
                ctx.emit_json("stream-tool", serde_json::json!({ "id": call.id, "name": call.name, "path": path }));
            }
            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "path": path,
                "content": edit_res.message,
                "file_content": edit_res.final_content,
                "start_line": edit_res.start_line,
                "lines_added": edit_res.lines_added,
                "lines_removed": edit_res.lines_removed,
                "diff_entries": edit_res.diff_entries,
                "error": if edit_res.success { serde_json::Value::Null } else { serde_json::json!(edit_res.message) }
            }));
            edit_res.message
        }
        "search_in_files" => {
            let query = args.get("query").and_then(|q| q.as_str()).unwrap_or("").to_string();
            let sub_path = args.get("sub_path").and_then(|p| p.as_str());
            if !ctx.is_code() {
                ctx.emit_json("stream-tool-call", serde_json::json!({ "id": call.id, "name": call.name, "query": query, "path": sub_path.unwrap_or(".") }));
                ctx.emit_json("stream-tool", serde_json::json!({ "id": call.id, "name": call.name, "query": query }));
            }
            let result = super::code_tools::search_in_files(project_root, &query, sub_path);
            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "query": query,
                "content": result,
                "error": serde_json::Value::Null
            }));
            result
        }
        "run_command" => {
            let description = args.get("description")
                .and_then(|d| d.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let command = args.get("command")
                .or_else(|| args.get("cmd"))
                .and_then(|c| c.as_str())
                .unwrap_or("")
                .to_string();
            let background = args.get("background").and_then(|b| b.as_bool()).unwrap_or(false);
            let wait_ms = args.get("wait_ms").and_then(|n| n.as_u64()).unwrap_or(2500);
            let timeout_secs = args.get("timeout_secs").and_then(|n| n.as_u64());

            ctx.emit_json("stream-tool-call", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "description": description,
                "command": command
            }));
            ctx.emit_json("stream-tool", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "description": description,
                "command": command
            }));

            let effective_bg = background
                || crate::harness::exec::is_blocking_server_command(&command);

            let result = if effective_bg {
                let out = super::code_tools::run_command_background(project_root, &command, wait_ms);
                ctx.emit_json("stream-processes-update", serde_json::json!({
                    "processes": crate::harness::exec::global_process_manager().list_processes()
                }));
                out
            } else {
                let ctx_cmd = ctx.clone();
                let call_id = call.id.clone();
                let cmd_copy = command.clone();
                let desc_copy = description.clone();
                let out = super::code_tools::run_command_streaming(
                    project_root,
                    &command,
                    timeout_secs,
                    Some(&ctx.cancel),
                    move |chunk| {
                        ctx_cmd.emit_json("stream-terminal-output", serde_json::json!({
                            "id": call_id,
                            "description": desc_copy,
                            "command": cmd_copy,
                            "chunk": chunk,
                        }));
                    },
                );
                if out.starts_with("Auto-promoted running server") {
                    ctx.emit_json("stream-processes-update", serde_json::json!({
                        "processes": crate::harness::exec::global_process_manager().list_processes()
                    }));
                }
                out
            };

            if ctx.is_cancelled() {
                return "Cancelled by user".to_string();
            }

            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "description": description,
                "command": command,
                "content": result,
                "error": serde_json::Value::Null
            }));
            result
        }
        "read_process" => {
            let process_id = args.get("process_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let only_new = args.get("only_new").and_then(|v| v.as_bool()).unwrap_or(true);
            let tail_lines = args.get("tail_lines").and_then(|v| v.as_u64()).map(|n| n as usize);
            if !ctx.is_code() {
                ctx.emit_json("stream-tool-call", serde_json::json!({ "id": call.id, "name": call.name, "process_id": process_id }));
                ctx.emit_json("stream-tool", serde_json::json!({ "id": call.id, "name": call.name, "process_id": process_id }));
            }
            let result = super::code_tools::read_process_output(&process_id, only_new, tail_lines);
            ctx.emit_json("stream-processes-update", serde_json::json!({
                "processes": crate::harness::exec::global_process_manager().list_processes()
            }));
            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "process_id": process_id,
                "content": result,
                "error": serde_json::Value::Null
            }));
            result
        }
        "stop_process" => {
            let process_id = args.get("process_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if !ctx.is_code() {
                ctx.emit_json("stream-tool-call", serde_json::json!({ "id": call.id, "name": call.name, "process_id": process_id }));
                ctx.emit_json("stream-tool", serde_json::json!({ "id": call.id, "name": call.name, "process_id": process_id }));
            }
            let result = super::code_tools::stop_process(&process_id);
            ctx.emit_json("stream-processes-update", serde_json::json!({
                "processes": crate::harness::exec::global_process_manager().list_processes()
            }));
            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "process_id": process_id,
                "content": result,
                "error": serde_json::Value::Null
            }));
            result
        }
        "todo_write" => {
            let todos = args.get("todos").cloned().unwrap_or_else(|| serde_json::json!([]));
            let count = todos.as_array().map(|a| a.len()).unwrap_or(0);
            ctx.emit_json("stream-todo-update", serde_json::json!({ "todos": todos }));
            let msg = format!("Checklist updated ({} items).", count);
            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "todos": todos,
                "content": msg,
                "error": serde_json::Value::Null
            }));
            msg
        }
        "calculator" => {
            let expr = args.get("expression").and_then(|e| e.as_str()).unwrap_or("").to_string();
            ctx.emit_json("stream-tool-call", serde_json::json!({ "id": call.id, "name": call.name, "expression": expr }));
            ctx.emit_json("stream-tool", serde_json::json!({ "id": call.id, "name": call.name, "expression": expr }));
            let result = evaluate_math_expression(&expr);
            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": call.name,
                "expression": expr,
                "result": result,
                "content": result,
                "error": serde_json::Value::Null
            }));
            result
        }
        "ask_user" => {
            let question = args
                .get("question")
                .and_then(|q| q.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "How would you like to proceed?".to_string());

            let allow_custom = args
                .get("allow_custom")
                .and_then(|b| b.as_bool())
                .unwrap_or(true);

            let mut options: Vec<crate::harness::interaction::AskUserOption> = Vec::new();
            if let Some(arr) = args.get("options").and_then(|v| v.as_array()) {
                for item in arr.iter().take(5) {
                    if let Some(s) = item.as_str() {
                        let lbl = s.trim();
                        if !lbl.is_empty() {
                            options.push(crate::harness::interaction::AskUserOption {
                                label: lbl.to_string(),
                                description: None,
                            });
                        }
                    } else if let Some(obj) = item.as_object() {
                        let lbl = obj
                            .get("label")
                            .or_else(|| obj.get("title"))
                            .or_else(|| obj.get("text"))
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .unwrap_or("");
                        if !lbl.is_empty() {
                            let desc = obj
                                .get("description")
                                .or_else(|| obj.get("detail"))
                                .and_then(|v| v.as_str())
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(|s| s.to_string());
                            options.push(crate::harness::interaction::AskUserOption {
                                label: lbl.to_string(),
                                description: desc,
                            });
                        }
                    }
                }
            }

            let request_id = format!("ask_{}_{}", ctx.numeric_id, call.id);
            let mgr = crate::harness::interaction::global_interaction_manager();
            let rx = mgr.register(request_id.clone());

            ctx.emit_json(
                "stream-tool-call",
                serde_json::json!({
                    "id": call.id,
                    "name": "ask_user",
                    "request_id": request_id,
                    "question": question,
                    "options": options,
                    "allow_custom": allow_custom,
                }),
            );

            ctx.emit_json(
                "stream-ask-user",
                serde_json::json!({
                    "id": call.id,
                    "request_id": request_id,
                    "question": question,
                    "options": options,
                    "allow_custom": allow_custom,
                }),
            );

            let wait_res = mgr.wait_for_answer(&request_id, rx, &ctx.cancel);

            ctx.emit_json(
                "stream-ask-user-resolved",
                serde_json::json!({
                    "id": call.id,
                    "request_id": request_id,
                }),
            );

            match wait_res {
                Ok(ans) => {
                    if ans.skipped {
                        let llm_msg = format!(
                            "User skipped the question \"{}\". Proceed autonomously using your best engineering judgment and sensible defaults.",
                            question
                        );
                        ctx.emit_json(
                            "stream-tool-result",
                            serde_json::json!({
                                "id": call.id,
                                "name": "ask_user",
                                "request_id": request_id,
                                "question": question,
                                "skipped": true,
                                "answer": serde_json::Value::Null,
                                "content": format!("Skipped: {}", question),
                                "error": serde_json::Value::Null,
                            }),
                        );
                        llm_msg
                    } else {
                        let custom_clean = ans
                            .custom_text
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string());
                        let label_clean = ans
                            .selected_label
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string());

                        let (final_answer, is_custom) = match (label_clean, custom_clean) {
                            (Some(lbl), Some(cust)) => (format!("{lbl} ({cust})"), true),
                            (None, Some(cust)) => (cust, true),
                            (Some(lbl), None) => (lbl, false),
                            (None, None) => ("Confirmed".to_string(), false),
                        };

                        let llm_msg = format!(
                            "User answered \"{}\": {}",
                            question, final_answer
                        );
                        ctx.emit_json(
                            "stream-tool-result",
                            serde_json::json!({
                                "id": call.id,
                                "name": "ask_user",
                                "request_id": request_id,
                                "question": question,
                                "skipped": false,
                                "answer": final_answer,
                                "is_custom": is_custom,
                                "content": llm_msg,
                                "error": serde_json::Value::Null,
                            }),
                        );
                        llm_msg
                    }
                }
                Err(e) => {
                    ctx.emit_json(
                        "stream-tool-result",
                        serde_json::json!({
                            "id": call.id,
                            "name": "ask_user",
                            "request_id": request_id,
                            "question": question,
                            "skipped": true,
                            "answer": serde_json::Value::Null,
                            "content": e,
                            "error": e,
                        }),
                    );
                    "Cancelled by user".to_string()
                }
            }
        }
        "spawn_subagent" => {
            if ctx.subagent_id.is_none() && crate::harness::flock::global_flock_manager().is_active() {
                let msg = "Blocked: A flock is currently active. Communicate with flock workers using `post_message` mentioning `@name`, or add workers via `flock(action: \"add\")`.".to_string();
                ctx.emit_json("stream-tool-result", serde_json::json!({
                    "id": call.id,
                    "name": call.name,
                    "content": msg,
                    "error": msg
                }));
                return msg;
            }
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Subagent")
                .to_string();
            let slug_opt = args
                .get("slug")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let role_opt = args
                .get("role")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let access = match args.get("access").and_then(|v| v.as_str()) {
                Some("full") => crate::harness::subagents::SubagentAccess::Full,
                _ => crate::harness::subagents::SubagentAccess::ReadOnly,
            };
            let task = args
                .get("task")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Inspect the workspace and report your findings.")
                .to_string();

            let is_cloud = !matches!(target, EngineTargetOwned::Local { .. });
            let profile = crate::harness::prompt::select_profile(is_cloud, n_ctx);
            let root_resolved = super::code_tools::safe_resolve(project_root, ".").ok();
            let prelim_slug = slug_opt
                .as_deref()
                .map(crate::harness::subagents::slugify_name)
                .unwrap_or_else(|| crate::harness::subagents::slugify_name(&name));

            let sys_prompt = crate::harness::prompt::build_subagent_system_prompt(
                profile,
                &name,
                &prelim_slug,
                role_opt.as_deref(),
                access,
                project_root,
                root_resolved.as_deref(),
                ws_cfg.enabled,
            );

            let model_cfg = crate::harness::subagents::SubagentModelConfig {
                cloud_model: cloud_model_raw.map(|s| s.to_string()),
                model_name: model_name.to_string(),
                project_root: project_root.map(|s| s.to_string()),
                n_ctx,
                web_search_enabled: ws_cfg.enabled,
            };

            let mgr = crate::harness::subagents::global_subagent_manager();
            let sess_arc = mgr.create(name.clone(), slug_opt, role_opt.clone(), access, model_cfg, sys_prompt);

            let (sub_id, summary, cancel_flag, mut child_msgs) = {
                let mut g = sess_arc.lock().unwrap_or_else(|e| e.into_inner());
                let snapshot = super::code_tools::build_local_context_snapshot_for_mode(project_root, true);
                let msg_ts = crate::harness::subagents::now_ms();
                let user_turn = match format_local_timestamp_tag(msg_ts as i64) {
                    Some(tag) => format!("{}\n\n{}\n\n{}", task, tag, snapshot),
                    None => format!("{}\n\n{}", task, snapshot),
                };
                g.llm_messages.push(serde_json::json!({
                    "role": "user",
                    "content": user_turn
                }));
                (g.id.clone(), g.to_summary(), g.cancel.clone(), g.llm_messages.clone())
            };

            ctx.emit_json(
                "stream-tool-call",
                serde_json::json!({
                    "id": call.id,
                    "name": "spawn_subagent",
                    "subagent_id": sub_id,
                    "subagent_name": summary.name,
                    "slug": summary.slug,
                    "role": role_opt,
                    "access": access,
                    "task": task,
                }),
            );

            let _ = ctx.app.emit(
                "subagent-created",
                serde_json::json!({
                    "summary": summary,
                    "call_id": call.id,
                    "initial_task": task,
                }),
            );
            let _ = ctx.app.emit(
                "subagent-message",
                serde_json::json!({
                    "subagent_id": sub_id,
                    "role": "parent",
                    "content": task,
                    "timestamp": crate::harness::subagents::now_ms(),
                }),
            );

            let child_ctx = StreamCtx {
                app: ctx.app.clone(),
                numeric_id: ctx.numeric_id,
                client_stream_id: ctx.client_stream_id.clone(),
                mode: "code".to_string(),
                cancel: cancel_flag,
                subagent_id: Some(sub_id.clone()),
                subagent_access: Some(access),
                flock_member_name: None,
                enabled_chat_tools: None,
            };

            let started = Instant::now();
            let res = run_messages_loop(
                &child_ctx,
                target,
                model_name,
                cloud_model_raw,
                &mut child_msgs,
                project_root,
                n_ctx,
                profile,
                24,
                false,
                true,
                &ThinkingRunConfig::none(),
                None,
            );
            let duration_secs = started.elapsed().as_secs().max(1);

            let (final_text, final_status, err_val) = match res {
                Ok((_stats, text)) => {
                    let clean = if text.trim().is_empty() {
                        "(Subagent completed with no text output.)".to_string()
                    } else {
                        text
                    };
                    (clean, crate::harness::subagents::SubagentStatus::Idle, serde_json::Value::Null)
                }
                Err(e) => {
                    let st = if child_ctx.is_cancelled() {
                        crate::harness::subagents::SubagentStatus::Idle
                    } else {
                        crate::harness::subagents::SubagentStatus::Error
                    };
                    (format!("Subagent error: {}", e), st, serde_json::Value::String(e))
                }
            };

            let updated_summary = {
                let mut g = sess_arc.lock().unwrap_or_else(|e| e.into_inner());
                g.llm_messages = child_msgs;
                g.busy = false;
                g.status = final_status;
                g.updated_at = crate::harness::subagents::now_ms();
                g.last_response_preview = Some(final_text.chars().take(180).collect());
                g.to_summary()
            };

            let _ = ctx.app.emit(
                "subagent-updated",
                serde_json::json!({ "summary": updated_summary }),
            );
            let _ = ctx.app.emit(
                "subagent-turn-done",
                serde_json::json!({
                    "subagent_id": sub_id,
                    "duration_secs": duration_secs,
                    "content": final_text,
                }),
            );

            ctx.emit_json(
                "stream-tool-result",
                serde_json::json!({
                    "id": call.id,
                    "name": "spawn_subagent",
                    "subagent_id": sub_id,
                    "subagent_name": updated_summary.name,
                    "slug": updated_summary.slug,
                    "content": final_text,
                    "error": err_val,
                }),
            );

            format!(
                "Subagent '{}' (id: `{}`, slug: `{}`) finished its turn and is now idle.\n\nSubagent response:\n{}\n\nYou can follow up with `message_subagent(subagent_id=\"{}\", ...)` or finish it with `close_subagent(subagent_id=\"{}\")`.",
                updated_summary.name, sub_id, updated_summary.slug, final_text, sub_id, sub_id
            )
        }
        "message_subagent" => {
            if ctx.subagent_id.is_none() && crate::harness::flock::global_flock_manager().is_active() {
                let msg = "Blocked: A flock is currently active. Communicate with flock workers using `post_message` mentioning `@name`, or add workers via `flock(action: \"add\")`.".to_string();
                ctx.emit_json("stream-tool-result", serde_json::json!({
                    "id": call.id,
                    "name": call.name,
                    "content": msg,
                    "error": msg
                }));
                return msg;
            }
            let sub_id = args
                .get("subagent_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            let message = args
                .get("message")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("")
                .to_string();

            if sub_id.is_empty() || message.is_empty() {
                let err = "Both 'subagent_id' and 'message' are required.".to_string();
                ctx.emit_json(
                    "stream-tool-result",
                    serde_json::json!({
                        "id": call.id,
                        "name": "message_subagent",
                        "subagent_id": sub_id,
                        "content": err,
                        "error": err,
                    }),
                );
                return err;
            }

            let mgr = crate::harness::subagents::global_subagent_manager();
            let Some(sess_arc) = mgr.get(&sub_id) else {
                let err = format!("Subagent '{}' not found.", sub_id);
                ctx.emit_json(
                    "stream-tool-result",
                    serde_json::json!({
                        "id": call.id,
                        "name": "message_subagent",
                        "subagent_id": sub_id,
                        "content": err,
                        "error": err,
                    }),
                );
                return err;
            };

            let (sub_name, sub_slug, access, cancel_flag, mut child_msgs, unread_notes, running_summary) = {
                let mut g = sess_arc.lock().unwrap_or_else(|e| e.into_inner());
                if g.busy {
                    let err = format!("Subagent '{}' is currently busy.", sub_id);
                    ctx.emit_json(
                        "stream-tool-result",
                        serde_json::json!({
                            "id": call.id,
                            "name": "message_subagent",
                            "subagent_id": sub_id,
                            "content": err,
                            "error": err,
                        }),
                    );
                    return err;
                }
                g.busy = true;
                g.status = crate::harness::subagents::SubagentStatus::Running;
                g.cancel = Arc::new(AtomicBool::new(false));
                g.updated_at = crate::harness::subagents::now_ms();
                let msg_ts = crate::harness::subagents::now_ms();
                let llm_msg_text = match format_local_timestamp_tag(msg_ts as i64) {
                    Some(tag) => format!("{message}\n\n{tag}"),
                    None => message.clone(),
                };
                g.llm_messages.push(serde_json::json!({
                    "role": "user",
                    "content": llm_msg_text
                }));
                let notes = std::mem::take(&mut g.unread_user_notes);
                (
                    g.name.clone(),
                    g.slug.clone(),
                    g.access,
                    g.cancel.clone(),
                    g.llm_messages.clone(),
                    notes,
                    g.to_summary(),
                )
            };

            ctx.emit_json(
                "stream-tool-call",
                serde_json::json!({
                    "id": call.id,
                    "name": "message_subagent",
                    "subagent_id": sub_id,
                    "subagent_name": sub_name,
                    "slug": sub_slug,
                    "message": message,
                }),
            );
            let _ = ctx.app.emit(
                "subagent-updated",
                serde_json::json!({ "summary": running_summary }),
            );
            let _ = ctx.app.emit(
                "subagent-message",
                serde_json::json!({
                    "subagent_id": sub_id,
                    "role": "parent",
                    "content": message,
                    "timestamp": crate::harness::subagents::now_ms(),
                }),
            );

            let is_cloud = !matches!(target, EngineTargetOwned::Local { .. });
            let profile = crate::harness::prompt::select_profile(is_cloud, n_ctx);
            let child_ctx = StreamCtx {
                app: ctx.app.clone(),
                numeric_id: ctx.numeric_id,
                client_stream_id: ctx.client_stream_id.clone(),
                mode: "code".to_string(),
                cancel: cancel_flag,
                subagent_id: Some(sub_id.clone()),
                subagent_access: Some(access),
                flock_member_name: None,
                enabled_chat_tools: None,
            };

            let started = Instant::now();
            let res = run_messages_loop(
                &child_ctx,
                target,
                model_name,
                cloud_model_raw,
                &mut child_msgs,
                project_root,
                n_ctx,
                profile,
                24,
                false,
                true,
                &ThinkingRunConfig::none(),
                None,
            );
            let duration_secs = started.elapsed().as_secs().max(1);

            let (final_text, final_status, err_val) = match res {
                Ok((_stats, text)) => {
                    let clean = if text.trim().is_empty() {
                        "(Subagent completed with no text output.)".to_string()
                    } else {
                        text
                    };
                    (clean, crate::harness::subagents::SubagentStatus::Idle, serde_json::Value::Null)
                }
                Err(e) => {
                    let st = if child_ctx.is_cancelled() {
                        crate::harness::subagents::SubagentStatus::Idle
                    } else {
                        crate::harness::subagents::SubagentStatus::Error
                    };
                    (format!("Subagent error: {}", e), st, serde_json::Value::String(e))
                }
            };

            let updated_summary = {
                let mut g = sess_arc.lock().unwrap_or_else(|e| e.into_inner());
                g.llm_messages = child_msgs;
                g.busy = false;
                g.status = final_status;
                g.updated_at = crate::harness::subagents::now_ms();
                g.last_response_preview = Some(final_text.chars().take(180).collect());
                g.to_summary()
            };

            let _ = ctx.app.emit(
                "subagent-updated",
                serde_json::json!({ "summary": updated_summary }),
            );
            let _ = ctx.app.emit(
                "subagent-turn-done",
                serde_json::json!({
                    "subagent_id": sub_id,
                    "duration_secs": duration_secs,
                    "content": final_text,
                }),
            );

            ctx.emit_json(
                "stream-tool-result",
                serde_json::json!({
                    "id": call.id,
                    "name": "message_subagent",
                    "subagent_id": sub_id,
                    "subagent_name": updated_summary.name,
                    "slug": updated_summary.slug,
                    "content": final_text,
                    "error": err_val,
                }),
            );

            let user_note_prefix = if unread_notes.is_empty() {
                String::new()
            } else {
                format!(
                    "[Note: The user also chatted directly with this subagent since your last message: {}]\n\n",
                    unread_notes.join(" | ")
                )
            };

            format!(
                "{}Subagent '{}' (id: `{}`) replied:\n{}\n\nYou can continue messaging it with `message_subagent(subagent_id=\"{}\", ...)` or close it with `close_subagent(subagent_id=\"{}\")`.",
                user_note_prefix, updated_summary.name, sub_id, final_text, sub_id, sub_id
            )
        }
        "close_subagent" => {
            if ctx.subagent_id.is_none() && crate::harness::flock::global_flock_manager().is_active() {
                let msg = "Blocked: A flock is currently active. Communicate with flock workers using `post_message` mentioning `@name`, or add workers via `flock(action: \"add\")`.".to_string();
                ctx.emit_json("stream-tool-result", serde_json::json!({
                    "id": call.id,
                    "name": call.name,
                    "content": msg,
                    "error": msg
                }));
                return msg;
            }
            let sub_id = args
                .get("subagent_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            let summary_note = args
                .get("summary")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Completed")
                .to_string();

            match crate::harness::subagents::global_subagent_manager().mark_completed(&sub_id) {
                Ok(updated) => {
                    let _ = ctx.app.emit(
                        "subagent-updated",
                        serde_json::json!({ "summary": updated }),
                    );
                    let msg = format!("Closed subagent '{}' ({}).", updated.name, summary_note);
                    ctx.emit_json(
                        "stream-tool-result",
                        serde_json::json!({
                            "id": call.id,
                            "name": "close_subagent",
                            "subagent_id": sub_id,
                            "subagent_name": updated.name,
                            "slug": updated.slug,
                            "content": msg,
                            "error": serde_json::Value::Null,
                        }),
                    );
                    msg
                }
                Err(e) => {
                    ctx.emit_json(
                        "stream-tool-result",
                        serde_json::json!({
                            "id": call.id,
                            "name": "close_subagent",
                            "subagent_id": sub_id,
                            "content": e,
                            "error": e,
                        }),
                    );
                    e
                }
            }
        }
        "read_skill" => {
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let sub_file = args.get("file").and_then(|v| v.as_str()).map(|s| s.to_string());
            match crate::harness::skills::load_skill_content(project_root, &name, sub_file.as_deref()) {
                Ok((meta, body)) => {
                    ctx.emit_json(
                        "stream-tool-result",
                        serde_json::json!({
                            "id": call.id,
                            "name": "read_skill",
                            "skill_name": meta.name,
                            "content": body,
                            "error": serde_json::Value::Null,
                        }),
                    );
                    body
                }
                Err(e) => {
                    ctx.emit_json(
                        "stream-tool-result",
                        serde_json::json!({
                            "id": call.id,
                            "name": "read_skill",
                            "skill_name": name,
                            "content": e,
                            "error": e,
                        }),
                    );
                    e
                }
            }
        }
        "flock" => {
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
            let mgr = crate::harness::flock::global_flock_manager();
            if ctx.flock_member_name.is_some() && action != "status" {
                let err = "Flock workers may only call flock(action: 'status').".to_string();
                ctx.emit_json("stream-tool-result", serde_json::json!({
                    "id": call.id, "name": "flock", "action": action, "content": err, "error": err
                }));
                return err;
            }
            match action.as_str() {
                "title" => {
                    let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled Flock").to_string();
                    mgr.set_title(title.clone(), Some(&ctx.app));
                    let out = serde_json::json!({ "status": "titled", "title": title }).to_string();
                    ctx.emit_json("stream-tool-result", serde_json::json!({
                        "id": call.id, "name": "flock", "action": "title", "title": title, "content": out, "error": serde_json::Value::Null
                    }));
                    out
                }
                "plan" => {
                    let goal = args.get("goal").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let tasks: Vec<crate::harness::flock::FlockPlanTask> = args
                        .get("tasks")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .enumerate()
                                .map(|(idx, item)| crate::harness::flock::FlockPlanTask {
                                    id: item.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| format!("t{}", idx + 1)),
                                    member: item.get("member").and_then(|v| v.as_str()).unwrap_or("").trim().trim_start_matches('@').to_ascii_lowercase(),
                                    summary: item.get("summary").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                    done: item.get("done").and_then(|v| v.as_bool()).unwrap_or(false),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    mgr.set_plan(goal.clone(), tasks.clone(), Some(&ctx.app));
                    let out = serde_json::json!({ "status": "planned", "goal": goal, "tasks_count": tasks.len() }).to_string();
                    ctx.emit_json("stream-tool-result", serde_json::json!({
                        "id": call.id, "name": "flock", "action": "plan", "goal": goal, "content": out, "error": serde_json::Value::Null
                    }));
                    out
                }
                "status" => {
                    let snap = mgr.get_snapshot();
                    let out = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "null".to_string());
                    ctx.emit_json("stream-tool-result", serde_json::json!({
                        "id": call.id, "name": "flock", "action": "status", "content": out, "error": serde_json::Value::Null
                    }));
                    out
                }
                "model" => {
                    let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().trim_start_matches('@').to_string();
                    let model = args.get("model").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                    match mgr.set_member_model(&name, model.clone(), Some(&ctx.app)) {
                        Ok(()) => {
                            let out = serde_json::json!({ "status": "model_updated", "name": name, "model": model }).to_string();
                            ctx.emit_json("stream-tool-result", serde_json::json!({
                                "id": call.id, "name": "flock", "action": "model", "member": name, "content": out, "error": serde_json::Value::Null
                            }));
                            out
                        }
                        Err(e) => {
                            ctx.emit_json("stream-tool-result", serde_json::json!({
                                "id": call.id, "name": "flock", "action": "model", "content": e, "error": e
                            }));
                            e
                        }
                    }
                }
                "kill" => {
                    let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().trim_start_matches('@').to_string();
                    match mgr.kill_member(&name, Some(&ctx.app)) {
                        Ok(sub_id) => {
                            let out = serde_json::json!({ "status": "killed", "name": name, "subagent_id": sub_id }).to_string();
                            ctx.emit_json("stream-tool-result", serde_json::json!({
                                "id": call.id, "name": "flock", "action": "kill", "member": name, "content": out, "error": serde_json::Value::Null
                            }));
                            out
                        }
                        Err(e) => {
                            ctx.emit_json("stream-tool-result", serde_json::json!({
                                "id": call.id, "name": "flock", "action": "kill", "content": e, "error": e
                            }));
                            e
                        }
                    }
                }
                "add" => {
                    let raw_name = args.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().trim_start_matches('@').to_string();
                    let brief = args.get("brief").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    if brief.is_empty() {
                        let err = "Both 'name' and 'brief' are required for flock(action: 'add').".to_string();
                        ctx.emit_json("stream-tool-result", serde_json::json!({
                            "id": call.id, "name": "flock", "action": "add", "content": err, "error": err
                        }));
                        return err;
                    }
                    let clean_name = match crate::harness::flock::validate_member_name(&raw_name) {
                        Ok(n) => n,
                        Err(e) => {
                            ctx.emit_json("stream-tool-result", serde_json::json!({
                                "id": call.id, "name": "flock", "action": "add", "content": e, "error": e
                            }));
                            return e;
                        }
                    };
                    let start_parked = args.get("start_parked").and_then(|v| v.as_bool()).unwrap_or(false);
                    let access = match args.get("access").and_then(|v| v.as_str()).unwrap_or("read_only") {
                        "full" => crate::harness::subagents::SubagentAccess::Full,
                        "verify" => crate::harness::subagents::SubagentAccess::Verify,
                        _ => crate::harness::subagents::SubagentAccess::ReadOnly,
                    };
                    let owned_paths: Vec<String> = args
                        .get("owned_paths")
                        .and_then(|v| v.as_array())
                        .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect())
                        .unwrap_or_default();
                    let model_override = args.get("model").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());

                    let is_cloud = !matches!(target, EngineTargetOwned::Local { .. }) || model_override.is_some();
                    let profile = crate::harness::prompt::select_profile(is_cloud, n_ctx);
                    let root_resolved = crate::harness::file_state::safe_resolve_for_mode(project_root, ".", true).ok();
                    let sys_prompt = crate::harness::prompt::build_flock_worker_system_prompt(
                        profile,
                        &clean_name,
                        access,
                        &owned_paths,
                        project_root,
                        root_resolved.as_deref(),
                        ws_cfg.enabled,
                    );
                    let model_cfg = crate::harness::subagents::SubagentModelConfig {
                        cloud_model: model_override.clone().or_else(|| cloud_model_raw.map(|s| s.to_string())),
                        model_name: model_name.to_string(),
                        project_root: project_root.map(|s| s.to_string()),
                        n_ctx,
                        web_search_enabled: ws_cfg.enabled,
                    };
                    let sub_mgr = crate::harness::subagents::global_subagent_manager();
                    let sess_arc = sub_mgr.create(
                        format!("@{clean_name}"),
                        Some(clean_name.clone()),
                        Some("Flock Worker".to_string()),
                        access,
                        model_cfg,
                        sys_prompt,
                    );
                    let (sub_id, summary, cancel_flag, mut child_msgs) = {
                        let mut g = sess_arc.lock().unwrap_or_else(|e| e.into_inner());
                        let snapshot = super::code_tools::build_local_context_snapshot_for_mode(project_root, true);
                        let msg_ts = crate::harness::subagents::now_ms();
                        let user_turn = match format_local_timestamp_tag(msg_ts as i64) {
                            Some(tag) => format!("{}\n\n{}\n\n{}", brief, tag, snapshot),
                            None => format!("{}\n\n{}", brief, snapshot),
                        };
                        g.llm_messages.push(serde_json::json!({
                            "role": "user",
                            "content": user_turn
                        }));
                        (g.id.clone(), g.to_summary(), g.cancel.clone(), g.llm_messages.clone())
                    };

                    if let Err(e) = mgr.register_member(
                        clean_name.clone(),
                        sub_id.clone(),
                        access,
                        owned_paths.clone(),
                        model_override.clone(),
                        cancel_flag.clone(),
                        Some(&ctx.app),
                    ) {
                        let _ = sub_mgr.stop(&sub_id);
                        ctx.emit_json("stream-tool-result", serde_json::json!({
                            "id": call.id, "name": "flock", "action": "add", "content": e, "error": e
                        }));
                        return e;
                    }

                    let board_text = format!("@{} {}", clean_name, brief);
                    let post = match mgr.post_message("coordinator", &board_text, Some(&ctx.app)) {
                        Ok(p) => p,
                        Err(e) => {
                            ctx.emit_json("stream-tool-result", serde_json::json!({
                                "id": call.id, "name": "flock", "action": "add", "content": e, "error": e
                            }));
                            return e;
                        }
                    };

                    let _ = ctx.app.emit(
                        "subagent-created",
                        serde_json::json!({
                            "summary": summary,
                            "call_id": call.id,
                            "initial_task": brief,
                            "from_flock": true,
                        }),
                    );
                    let _ = ctx.app.emit(
                        "subagent-message",
                        serde_json::json!({
                            "subagent_id": sub_id,
                            "role": "parent",
                            "content": brief,
                            "timestamp": crate::harness::subagents::now_ms(),
                        }),
                    );

                    let worker_ctx = StreamCtx {
                        app: ctx.app.clone(),
                        numeric_id: ctx.numeric_id,
                        client_stream_id: ctx.client_stream_id.clone(),
                        mode: "code".to_string(),
                        cancel: cancel_flag.clone(),
                        subagent_id: Some(sub_id.clone()),
                        subagent_access: Some(access),
                        flock_member_name: Some(clean_name.clone()),
                        enabled_chat_tools: None,
                    };
                    let worker_target = target.clone();
                    let worker_model_name = model_name.to_string();
                    let worker_cloud_model = model_override.or_else(|| cloud_model_raw.map(|s| s.to_string()));
                    let worker_project_root = project_root.map(|s| s.to_string());
                    let worker_name = clean_name.clone();
                    let worker_sub_id = sub_id.clone();
                    let mut last_seen_seq = post.seq;

                    std::thread::spawn(move || {
                        if start_parked {
                            let wait_res = crate::harness::flock::global_flock_manager().wait_for_board(
                                &worker_name,
                                last_seen_seq,
                                true,
                                0,
                                &cancel_flag,
                                Some(&worker_ctx.app),
                            );
                            match wait_res {
                                crate::harness::flock::WaitOutcome::Messages(msgs) => {
                                    if msgs.is_empty() {
                                        return;
                                    }
                                    if let Some(last) = msgs.last() {
                                        last_seen_seq = last.seq;
                                    }
                                    let formatted: Vec<String> = msgs
                                        .iter()
                                        .map(|m| format!("#{} @{}: {}", m.seq, m.from, m.text))
                                        .collect();
                                    let msg_ts = crate::harness::subagents::now_ms();
                                    let wake_text = format!("You were just woken by new board messages:\n{}", formatted.join("\n"));
                                    let llm_wake = match format_local_timestamp_tag(msg_ts as i64) {
                                        Some(tag) => format!("{wake_text}\n\n{tag}"),
                                        None => wake_text,
                                    };
                                    child_msgs.push(serde_json::json!({
                                        "role": "user",
                                        "content": llm_wake
                                    }));
                                }
                                _ => return,
                            }
                        }
                        if worker_cloud_model.is_some() {
                            std::thread::sleep(Duration::from_millis(200));
                        }
                        loop {
                            let cur_cloud = crate::harness::flock::global_flock_manager()
                                .get_member_model(&worker_name)
                                .or_else(|| worker_cloud_model.clone());
                            let res = run_messages_loop(
                                &worker_ctx,
                                &worker_target,
                                &worker_model_name,
                                cur_cloud.as_deref(),
                                &mut child_msgs,
                                worker_project_root.as_deref(),
                                n_ctx,
                                profile,
                                24,
                                false,
                                true,
                                &ThinkingRunConfig::none(),
                                None,
                            );
                            let (final_text, final_status, err_val) = match res {
                                Ok((_stats, text)) => {
                                    let clean = if text.trim().is_empty() {
                                        "(Turn finished)".to_string()
                                    } else {
                                        text
                                    };
                                    (clean, crate::harness::subagents::SubagentStatus::Idle, None)
                                }
                                Err(e) => {
                                    crate::harness::flock::global_flock_manager().set_member_state(
                                        &worker_name,
                                        crate::harness::flock::FlockMemberState::Error,
                                        Some(&worker_ctx.app),
                                    );
                                    (format!("Error: {}", e), crate::harness::subagents::SubagentStatus::Error, Some(e))
                                }
                            };

                            if let Some(sess) = crate::harness::subagents::global_subagent_manager().get(&worker_sub_id) {
                                let mut g = sess.lock().unwrap_or_else(|e| e.into_inner());
                                g.llm_messages = child_msgs.clone();
                                g.busy = false;
                                g.status = final_status;
                                g.updated_at = crate::harness::subagents::now_ms();
                                g.last_response_preview = Some(final_text.chars().take(180).collect());
                                let _ = worker_ctx.app.emit("subagent-updated", serde_json::json!({ "summary": g.to_summary() }));
                            }
                            let _ = worker_ctx.app.emit(
                                "subagent-done",
                                serde_json::json!({
                                    "subagent_id": worker_sub_id,
                                    "content": final_text,
                                    "error": err_val,
                                }),
                            );

                            let wait_res = crate::harness::flock::global_flock_manager().wait_for_board(
                                &worker_name,
                                last_seen_seq,
                                true,
                                0,
                                &cancel_flag,
                                Some(&worker_ctx.app),
                            );

                            match wait_res {
                                crate::harness::flock::WaitOutcome::Messages(msgs) => {
                                    if let Some(last) = msgs.last() {
                                        last_seen_seq = last.seq;
                                    }
                                    let formatted: Vec<String> = msgs
                                        .iter()
                                        .map(|m| format!("#{} @{}: {}", m.seq, m.from, m.text))
                                        .collect();
                                    let msg_ts = crate::harness::subagents::now_ms();
                                    let wake_text = format!("New board messages:\n{}", formatted.join("\n"));
                                    let llm_wake = match format_local_timestamp_tag(msg_ts as i64) {
                                        Some(tag) => format!("{wake_text}\n\n{tag}"),
                                        None => wake_text.clone(),
                                    };
                                    child_msgs.push(serde_json::json!({
                                        "role": "user",
                                        "content": llm_wake
                                    }));
                                    if let Some(sess) = crate::harness::subagents::global_subagent_manager().get(&worker_sub_id) {
                                        let mut g = sess.lock().unwrap_or_else(|e| e.into_inner());
                                        g.llm_messages = child_msgs.clone();
                                        g.busy = true;
                                        g.status = crate::harness::subagents::SubagentStatus::Running;
                                        g.updated_at = crate::harness::subagents::now_ms();
                                        let _ = worker_ctx.app.emit("subagent-updated", serde_json::json!({ "summary": g.to_summary() }));
                                    }
                                    let _ = worker_ctx.app.emit(
                                        "subagent-message",
                                        serde_json::json!({
                                            "subagent_id": worker_sub_id,
                                            "role": "parent",
                                            "content": wake_text,
                                            "timestamp": crate::harness::subagents::now_ms(),
                                        }),
                                    );
                                }
                                crate::harness::flock::WaitOutcome::StallNotice(_) => {}
                                crate::harness::flock::WaitOutcome::Killed
                                | crate::harness::flock::WaitOutcome::Cancelled => {
                                    if let Some(sess) = crate::harness::subagents::global_subagent_manager().get(&worker_sub_id) {
                                        let mut g = sess.lock().unwrap_or_else(|e| e.into_inner());
                                        g.busy = false;
                                        g.status = crate::harness::subagents::SubagentStatus::Completed;
                                        g.updated_at = crate::harness::subagents::now_ms();
                                        let _ = worker_ctx.app.emit("subagent-updated", serde_json::json!({ "summary": g.to_summary() }));
                                    }
                                    break;
                                }
                            }
                        }
                    });

                    let out = serde_json::json!({
                        "spawned": clean_name,
                        "board_seq": post.seq,
                        "subagent_id": sub_id,
                        "open_flock": true
                    })
                    .to_string();
                    ctx.emit_json("stream-tool-result", serde_json::json!({
                        "id": call.id,
                        "name": "flock",
                        "action": "add",
                        "member": clean_name,
                        "subagent_id": sub_id,
                        "board_seq": post.seq,
                        "content": out,
                        "error": serde_json::Value::Null
                    }));
                    out
                }
                _ => {
                    let err = format!("Unknown flock action '{}'.", action);
                    ctx.emit_json("stream-tool-result", serde_json::json!({
                        "id": call.id, "name": "flock", "action": action, "content": err, "error": err
                    }));
                    err
                }
            }
        }
        "post_message" => {
            let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let sender = ctx.flock_member_name.as_deref().unwrap_or("coordinator");
            match crate::harness::flock::global_flock_manager().post_message(sender, &text, Some(&ctx.app)) {
                Ok(post) => {
                    let out = serde_json::to_string(&post).unwrap_or_else(|_| "{}".to_string());
                    ctx.emit_json("stream-tool-result", serde_json::json!({
                        "id": call.id,
                        "name": "post_message",
                        "seq": post.seq,
                        "from": post.from,
                        "mentions": post.mentions,
                        "tag": post.tag,
                        "content": out,
                        "error": serde_json::Value::Null,
                    }));
                    out
                }
                Err(e) => {
                    ctx.emit_json("stream-tool-result", serde_json::json!({
                        "id": call.id, "name": "post_message", "content": e, "error": e
                    }));
                    e
                }
            }
        }
        "read_board" => {
            let since = args.get("since").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let reader = ctx.flock_member_name.as_deref().unwrap_or("coordinator");
            let (messages, head) = crate::harness::flock::global_flock_manager().read_board(reader, since);
            let out = serde_json::json!({ "head": head, "messages": messages }).to_string();
            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": "read_board",
                "head": head,
                "count": messages.len(),
                "content": out,
                "error": serde_json::Value::Null,
            }));
            out
        }
        "flock_wait" => {
            let since = args.get("since").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let mentions_only = args.get("mentions_only").and_then(|v| v.as_bool()).unwrap_or(true);
            let timeout_secs = args.get("timeout_secs").and_then(|v| v.as_u64()).unwrap_or(120);
            let reader = ctx.flock_member_name.as_deref().unwrap_or("coordinator");
            let outcome = crate::harness::flock::global_flock_manager().wait_for_board(
                reader,
                since,
                mentions_only,
                timeout_secs,
                &ctx.cancel,
                Some(&ctx.app),
            );
            let out = match outcome {
                crate::harness::flock::WaitOutcome::Messages(msgs) => {
                    serde_json::json!({ "status": "woken", "messages": msgs }).to_string()
                }
                crate::harness::flock::WaitOutcome::StallNotice(notice) => {
                    serde_json::json!({ "status": "stall_notice", "notice": notice }).to_string()
                }
                crate::harness::flock::WaitOutcome::Cancelled => {
                    serde_json::json!({ "status": "cancelled" }).to_string()
                }
                crate::harness::flock::WaitOutcome::Killed => {
                    serde_json::json!({ "status": "killed" }).to_string()
                }
            };
            ctx.emit_json("stream-tool-result", serde_json::json!({
                "id": call.id,
                "name": "flock_wait",
                "content": out,
                "error": serde_json::Value::Null,
            }));
            out
        }
        _ => {
            ctx.emit_json("stream-tool-result", serde_json::json!({ "id": call.id, "name": call.name, "query": "", "results": [], "error": format!("unknown tool '{}'", call.name) }));
            format!("Error: unknown tool '{}'.", call.name)
        }
    }
}

fn count_tag_delta(tail: &mut String, chunk: &str, open_tag: &str, close_tag: &str) -> isize {
    let tail_len = tail.len();
    let mut buf = String::with_capacity(tail_len + chunk.len());
    buf.push_str(tail);
    buf.push_str(chunk);

    let opens = buf
        .match_indices(open_tag)
        .filter(|(idx, _)| idx + open_tag.len() > tail_len)
        .count() as isize;
    let closes = buf
        .match_indices(close_tag)
        .filter(|(idx, _)| idx + close_tag.len() > tail_len)
        .count() as isize;

    let max_keep = open_tag.len().max(close_tag.len()).saturating_sub(1);
    let mut keep_from = buf.len().saturating_sub(max_keep);
    while keep_from < buf.len() && !buf.is_char_boundary(keep_from) {
        keep_from += 1;
    }
    *tail = buf[keep_from..].to_string();
    opens - closes
}

fn handle_data_chunk(
    ctx: &StreamCtx,
    payload: &str,
    acc: &mut RoundAcc,
    allow_tools: bool,
    round_idx: usize,
) -> bool {
    if ctx.is_cancelled() {
        return true;
    }
    if payload.trim() == "[DONE]" {
        return true;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(payload) else {
        return false;
    };
    if let Some(prov) = v.get("provider").and_then(|p| p.as_str()).filter(|s| !s.is_empty()) {
        acc.provider_name = Some(prov.to_string());
    }
    if let Some(u) = v.get("usage").and_then(|u| u.as_object()) {
        if let Some(pt) = u.get("prompt_tokens").and_then(|x| x.as_u64()) {
            acc.prompt_tokens = pt;
        }
        if let Some(ct) = u.get("completion_tokens").and_then(|x| x.as_u64()) {
            acc.usage_completion_tokens = Some(ct);
        }
        if let Some(cached) = v.pointer("/usage/prompt_tokens_details/cached_tokens").and_then(|x| x.as_u64()) {
            acc.cached_tokens = cached;
        }
        if let Some(cw) = v.pointer("/usage/prompt_tokens_details/cache_write_tokens").and_then(|x| x.as_u64()) {
            acc.cache_write_tokens = cw;
        }
        if let Some(cost) = v.pointer("/usage/cost").and_then(|x| x.as_f64()) {
            acc.cost_usd = Some(cost);
        }
    }
    if let Some(cache_n) = v.pointer("/timings/cache_n").and_then(|x| x.as_u64()) {
        if acc.cached_tokens == 0 {
            acc.cached_tokens = cache_n;
        }
    }
    if let Some(prompt_n) = v.pointer("/timings/prompt_n").and_then(|x| x.as_u64()) {
        acc.eval_prompt_tokens = prompt_n;
    }
    if let Some(fr) = v.pointer("/choices/0/finish_reason").and_then(|f| f.as_str()) {
        if !fr.is_empty() {
            acc.finish_reason = Some(fr.to_string());
        }
    }
    let delta = v.pointer("/choices/0/delta").and_then(|d| d.as_object());
    if let Some(delta) = delta {
        let reasoning = delta
            .get("reasoning_content")
            .and_then(|c| c.as_str())
            .or_else(|| delta.get("reasoning").and_then(|c| c.as_str()))
            .filter(|s| !s.is_empty());
        let content = delta.get("content").and_then(|c| c.as_str()).filter(|s| !s.is_empty());

        if let Some(r) = reasoning {
            if acc.first_token.is_none() {
                acc.first_token = Some(Instant::now());
            }
            acc.completion_tokens += 1;
            acc.reasoning.push_str(r);
            ctx.emit_json(
                "stream-token",
                serde_json::json!({ "delta": r, "kind": "reasoning" }),
            );
        }

        if let Some(c) = content {
            if acc.first_token.is_none() {
                acc.first_token = Some(Instant::now());
            }
            acc.completion_tokens += 1;
            acc.content.push_str(c);

            let xml_delta = count_tag_delta(&mut acc.xml_tail, c, "<tool_call>", "</tool_call>");
            acc.xml_open_count = (acc.xml_open_count as isize + xml_delta).max(0) as usize;
            let raw_delta = count_tag_delta(&mut acc.raw_write_tail, c, "<write_file", "</write_file>");
            acc.raw_write_open_count = (acc.raw_write_open_count as isize + raw_delta).max(0) as usize;

            let in_xml_tool = allow_tools && acc.xml_open_count > 0;
            let in_raw_write = allow_tools && ctx.is_code() && acc.raw_write_open_count > 0;

            if in_xml_tool {
                emit_live_xml_tool(ctx, &acc.content, round_idx);
            } else if in_raw_write {
                emit_live_raw_write_tool(ctx, &acc.content, round_idx);
            } else if !allow_tools
                || (xml_delta == 0
                    && raw_delta == 0
                    && !c.contains("<tool_call>")
                    && !c.contains("</tool_call>")
                    && !c.contains("<write_file")
                    && !c.contains("</write_file>"))
            {
                for (is_thought, seg) in acc.thought_parser.push(c) {
                    if is_thought {
                        acc.reasoning.push_str(&seg);
                        ctx.emit_json(
                            "stream-token",
                            serde_json::json!({ "delta": seg, "kind": "reasoning" }),
                        );
                    } else {
                        ctx.emit_json(
                            "stream-token",
                            serde_json::json!({ "delta": seg, "kind": "content" }),
                        );
                    }
                }
            }
        }

        if let Some(tcs) = delta.get("tool_calls").and_then(|t| t.as_array()) {
            for tc in tcs {
                let raw_idx = tc.get("index").and_then(|i| i.as_u64());
                let incoming_id = tc.get("id").and_then(|x| x.as_str()).unwrap_or("").trim();
                let idx = match raw_idx {
                    Some(i) => {

                        if !incoming_id.is_empty() {
                            if let Some(existing) = acc.tool_calls.get(&i) {
                                if !existing.provider_id.is_empty() && existing.provider_id != incoming_id {
                                    acc.tool_calls.keys().next_back().map(|k| k + 1).unwrap_or(0)
                                } else {
                                    i
                                }
                            } else {
                                i
                            }
                        } else {
                            i
                        }
                    }
                    None => {
                        if !incoming_id.is_empty() {
                            acc.tool_calls
                                .iter()
                                .find(|(_, v)| v.provider_id == incoming_id)
                                .map(|(k, _)| *k)
                                .unwrap_or_else(|| acc.tool_calls.keys().next_back().map(|k| k + 1).unwrap_or(0))
                        } else {
                            acc.tool_calls.keys().next_back().copied().unwrap_or(0)
                        }
                    }
                };
                let entry = acc.tool_calls.entry(idx).or_insert_with(|| ToolCall {
                    id: if !incoming_id.is_empty() {
                        incoming_id.to_string()
                    } else {
                        format!("r{}_call_{}", round_idx, idx)
                    },
                    provider_id: incoming_id.to_string(),
                    name: String::new(),
                    arguments: String::new(),
                    emitted_call: false,
                    last_activity_key: String::new(),
                    last_draft_len: 0,
                    extra_content: None,
                });
                if !incoming_id.is_empty() {
                    entry.provider_id = incoming_id.to_string();
                    entry.id = incoming_id.to_string();
                }
                if let Some(ec) = tc.get("extra_content") {
                    if !ec.is_null() {
                        entry.extra_content = Some(ec.clone());
                    }
                }
                if let Some(f) = tc.get("function").and_then(|x| x.as_object()) {
                    if let Some(n) = f.get("name").and_then(|x| x.as_str()) {
                        if !n.is_empty() {
                            entry.name = n.to_string();
                        }
                    }
                    if let Some(a) = f.get("arguments").and_then(|x| x.as_str()) {
                        entry.arguments.push_str(a);
                    }
                }
                if !entry.name.is_empty() {
                    if ctx.is_code() {
                        emit_subagent_draft_if_needed(ctx, entry);
                        emit_live_activity(ctx, entry);
                    } else {
                        if !entry.emitted_call {
                            emit_live_tool_call(ctx, entry);
                            entry.emitted_call = true;
                        }
                        if !entry.arguments.is_empty() {
                            emit_live_tool_delta(ctx, entry);
                        }
                    }
                }
            }
        }
    }
    false
}


fn read_line_with_stall_check<R: BufRead>(
    reader: &mut R,
    buf: &mut String,
    ctx: &StreamCtx,
    last_progress: &mut Instant,
    stall_timeout: Duration,
) -> Result<usize, String> {
    loop {
        if ctx.is_cancelled() {
            return Err("Cancelled by user".into());
        }
        buf.clear();
        match reader.read_line(buf) {
            Ok(n) => {
                if n > 0 {
                    *last_progress = Instant::now();
                }
                return Ok(n);
            }
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::WouldBlock => {
                if ctx.is_cancelled() {
                    return Err("Cancelled by user".into());
                }
                if last_progress.elapsed() >= stall_timeout {
                    return Err("Engine stalled: no output for 5 minutes.".into());
                }
                continue;
            }
            Err(e) => return Err(read_err(e)),
        }
    }
}

fn read_bytes_exact_with_cancel<R: Read>(
    reader: &mut R,
    dest: &mut [u8],
    ctx: &StreamCtx,
    last_progress: &mut Instant,
    stall_timeout: Duration,
    eof_is_error: bool,
) -> Result<bool, String> {
    let mut filled = 0usize;
    while filled < dest.len() {
        if ctx.is_cancelled() {
            return Err("Cancelled by user".into());
        }
        match reader.read(&mut dest[filled..]) {
            Ok(0) => {
                return if eof_is_error {
                    Err("Stream ended unexpectedly".into())
                } else {
                    Ok(false)
                };
            }
            Ok(n) => {
                filled += n;
                *last_progress = Instant::now();
            }
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::WouldBlock => {
                if ctx.is_cancelled() {
                    return Err("Cancelled by user".into());
                }
                if last_progress.elapsed() >= stall_timeout {
                    return Err("Engine stalled: no output for 5 minutes.".into());
                }
                continue;
            }
            Err(e) => {
                return if eof_is_error {
                    Err(read_err(e))
                } else {
                    Ok(false)
                };
            }
        }
    }
    Ok(true)
}

fn stream_round(
    ctx: &StreamCtx,
    port: u16,
    model_name: &str,
    msgs: &[serde_json::Value],
    allow_tools: bool,
    round_idx: usize,
    cache_prompt: bool,
    n_ctx: usize,
    profile: crate::harness::prompt::PromptProfile,
    thinking: &ThinkingRunConfig,
    sampling: Option<&SamplingParams>,
) -> Result<RoundOutcome, String> {
    let started = Instant::now();
    let stall_timeout = Duration::from_secs(300);
    let mut last_progress = Instant::now();

    let _slot_lease = crate::harness::flock::global_slot_pool().acquire(port, &ctx.cancel)?;
    let effective_cache_prompt = if _slot_lease.total_slots == 1 && ctx.subagent_id.is_some() {
        false
    } else {
        cache_prompt
    };

    let stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|e| format!("Cannot reach the engine: {}", e))?;
    stream
        .set_read_timeout(Some(Duration::from_millis(800)))
        .map_err(|e| format!("Socket error: {}", e))?;
    stream.set_nodelay(true).ok();

    let tools_val = if allow_tools {
        let def = get_tools_definition(
            ctx.is_code(),
            ctx.is_web_search_enabled(),
            profile,
            ctx.subagent_access,
            ctx.flock_member_name.is_some(),
            ctx.enabled_chat_tools.as_deref(),
        );
        let has_tools = def.as_array().map(|a| !a.is_empty()).unwrap_or(false);
        if has_tools {
            Some(def)
        } else {
            None
        }
    } else {
        None
    };
    let estimated_prompt = estimate_messages_tokens(msgs, tools_val.as_ref());
    let effective_ctx = if n_ctx == 0 { 8192 } else { n_ctx };
    let remaining = effective_ctx.saturating_sub(estimated_prompt).max(512);
    let max_tokens = match sampling.and_then(|s| s.max_tokens) {
        Some(u) => (u as usize).min(remaining).max(256),
        None => remaining.clamp(512, 16384),
    };
    let mut body_map = serde_json::json!({
        "model": model_name,
        "messages": msgs,
        "stream": true,
        "cache_prompt": effective_cache_prompt,
        "id_slot": _slot_lease.id_slot,
        "max_tokens": max_tokens,
        "stream_options": { "include_usage": true },
    });

    if let Some(s) = sampling {
        if let Some(v) = s.temperature {
            body_map["temperature"] = serde_json::json!(v);
        }
        if let Some(v) = s.top_p {
            body_map["top_p"] = serde_json::json!(v);
        }
        if let Some(v) = s.top_k.filter(|&k| k > 0) {
            body_map["top_k"] = serde_json::json!(v);
        }
        if let Some(v) = s.min_p.filter(|&m| m > 0.0) {
            body_map["min_p"] = serde_json::json!(v);
        }
        if let Some(v) = s.repeat_penalty.filter(|&r| r > 1.0) {
            body_map["repeat_penalty"] = serde_json::json!(v);
        }
        if let Some(v) = s.presence_penalty.filter(|&p| p.abs() > 0.0001) {
            body_map["presence_penalty"] = serde_json::json!(v);
        }
    }

    if let Some(tools) = tools_val {
        body_map["tools"] = tools;
        body_map["tool_choice"] = serde_json::json!("auto");
    } else if let Some(map) = body_map.as_object_mut() {
        map.remove("tools");
        map.remove("tool_choice");
    }

    let thinking_applied = apply_local_thinking_params(&mut body_map, thinking);

    let body = body_map.to_string();

    let request = format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        port,
        body.len(),
        body,
    );

    let mut sock = stream;
    sock.write_all(request.as_bytes())
        .map_err(|e| format!("Send failed: {}", e))?;
    sock.flush().ok();

    let mut reader = BufReader::new(sock);

    let mut status_line = String::new();
    let _ = read_line_with_stall_check(&mut reader, &mut status_line, ctx, &mut last_progress, stall_timeout)?;

    if !status_line.contains("200") {
        let mut err_content_len: Option<usize> = None;
        loop {
            let mut hdr = String::new();
            match reader.read_line(&mut hdr) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let trimmed = hdr.trim();
                    if trimmed.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = trimmed.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            err_content_len = v.trim().parse::<usize>().ok();
                        }
                    }
                }
            }
        }
        let to_read = err_content_len.unwrap_or(4096).min(4096);
        let mut buf = vec![0u8; to_read];
        let mut read_total = 0usize;
        while read_total < to_read {
            match std::io::Read::read(&mut reader, &mut buf[read_total..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => read_total += n,
            }
        }
        let err_body = String::from_utf8_lossy(&buf[..read_total]).to_string();
        eprintln!("llama-server error response: {} | body: {}", status_line.trim(), err_body.trim());

        let err_lower = err_body.to_ascii_lowercase();
        let is_context_overflow = err_lower.contains("exceeds the available context")
            || err_lower.contains("exceed_context_size")
            || err_lower.contains("context size");

        if is_context_overflow {
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&err_body) {
                let err_obj = parsed.get("error").unwrap_or(&parsed);
                if let (Some(n_prompt), Some(n_ctx_err)) = (
                    err_obj.get("n_prompt_tokens").and_then(|v| v.as_u64()),
                    err_obj.get("n_ctx").and_then(|v| v.as_u64()),
                ) {
                    return Err(format!(
                        "Context limit exceeded: request ({} tokens) exceeds model context ({} tokens). Try increasing Context Size or starting a new chat.",
                        n_prompt, n_ctx_err
                    ));
                }
                if let Some(msg) = err_obj.get("message").and_then(|v| v.as_str()) {
                    return Err(format!(
                        "Context limit exceeded: {}. Try increasing Context Size or starting a new chat.",
                        msg
                    ));
                }
            }
            return Err(
                "Context limit exceeded: request exceeds the model's available context size. Try increasing Context Size or starting a new chat."
                    .to_string(),
            );
        }

        if status_line.contains("400")
            && ((allow_tools && body_map.get("tools").is_some()) || thinking_applied)
        {
            let mut stripped_once = false;
            if let Some(map) = body_map.as_object_mut() {
                if thinking_applied
                    && (err_lower.contains("thinking")
                        || err_lower.contains("reasoning")
                        || err_lower.contains("template")
                        || !allow_tools)
                {
                    map.remove("chat_template_kwargs");
                    map.remove("reasoning_effort");
                    stripped_once = true;
                } else if allow_tools && map.contains_key("tools") {
                    map.remove("tools");
                    map.remove("tool_choice");
                    stripped_once = true;
                }
            }
            if stripped_once {
                for attempt in 0..2 {
                    if attempt == 1 {
                        if let Some(map) = body_map.as_object_mut() {
                            map.remove("tools");
                            map.remove("tool_choice");
                            map.remove("chat_template_kwargs");
                            map.remove("reasoning_effort");
                        }
                    }
                    let retry_body = body_map.to_string();
                    if let Ok(mut retry_sock) = TcpStream::connect(("127.0.0.1", port)) {
                        retry_sock.set_read_timeout(Some(Duration::from_millis(800))).ok();
                        retry_sock.set_nodelay(true).ok();
                        let retry_req = format!(
                            "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            port,
                            retry_body.len(),
                            retry_body,
                        );
                        if retry_sock.write_all(retry_req.as_bytes()).is_ok() {
                            let _ = retry_sock.flush();
                            let mut retry_reader = BufReader::new(retry_sock);
                            let mut retry_status = String::new();
                            let _ = read_line_with_stall_check(
                                &mut retry_reader,
                                &mut retry_status,
                                ctx,
                                &mut last_progress,
                                stall_timeout,
                            )?;
                            if retry_status.contains("200") {
                                status_line = retry_status;
                                reader = retry_reader;
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    if !status_line.contains("200") {
        let hint = if status_line.contains("400") {
            " — the request was too large for the model's context window; load the model with a larger context (ctx)"
        } else {
            ""
        };
        return Err(format!("Engine rejected the request: {}{}", status_line.trim(), hint));
    }

    let mut content_length: Option<usize> = None;
    let mut chunked = false;
    loop {
        let mut line = String::new();
        let n = read_line_with_stall_check(&mut reader, &mut line, ctx, &mut last_progress, stall_timeout)?;
        if n == 0 {
            break;
        }
        let l = line.trim().to_ascii_lowercase();
        if l.is_empty() { break; }
        if l.starts_with("content-length:") {
            content_length = l["content-length:".len()..].trim().parse().ok();
        }
        if l.starts_with("transfer-encoding:") && l.contains("chunked") {
            chunked = true;
        }
    }

    let mut acc = RoundAcc::default();

    let process_buffer = |buf: &mut Vec<u8>, acc: &mut RoundAcc| -> bool {
        let mut start = 0usize;
        while let Some(rel_pos) = buf[start..].iter().position(|&b| b == b'\n') {
            let end = start + rel_pos;
            let mut line = &buf[start..end];
            if line.last() == Some(&b'\r') {
                line = &line[..line.len() - 1];
            }
            start = end + 1;
            if line.starts_with(b"data: ") {
                let payload = String::from_utf8_lossy(&line[6..]);
                if handle_data_chunk(ctx, &payload, acc, allow_tools, round_idx) {
                    buf.drain(..start);
                    return true;
                }
            }
        }
        if start > 0 {
            buf.drain(..start);
        }
        false
    };

    let mut pending: Vec<u8> = Vec::new();

    if chunked {
        loop {
            let mut size_line = String::new();
            let n = read_line_with_stall_check(&mut reader, &mut size_line, ctx, &mut last_progress, stall_timeout)?;
            if n == 0 {
                break;
            }
            let size_str = size_line.trim().split(';').next().unwrap_or("").trim();
            let size = usize::from_str_radix(size_str, 16)
                .map_err(|_| format!("Bad chunk header: '{}'", size_str))?;
            if size == 0 { break; }
            let mut chunk = vec![0u8; size];
            read_bytes_exact_with_cancel(&mut reader, &mut chunk, ctx, &mut last_progress, stall_timeout, true)?;
            let mut crlf = [0u8; 2];
            let _ = read_bytes_exact_with_cancel(&mut reader, &mut crlf, ctx, &mut last_progress, stall_timeout, false)?;

            pending.extend_from_slice(&chunk);
            if process_buffer(&mut pending, &mut acc) {
                break;
            }
        }
    } else if let Some(len) = content_length {
        let mut body = vec![0u8; len];
        read_bytes_exact_with_cancel(&mut reader, &mut body, ctx, &mut last_progress, stall_timeout, true)?;
        pending = body;
        process_buffer(&mut pending, &mut acc);
    } else {
        let mut buf = [0u8; 8192];
        loop {
            if ctx.is_cancelled() { return Err("Cancelled by user".into()); }
            match reader.read(&mut buf) {
                Ok(0) => {
                    if !pending.is_empty() {
                        if pending.last() != Some(&b'\n') {
                            pending.push(b'\n');
                        }
                        let _ = process_buffer(&mut pending, &mut acc);
                    }
                    break;
                }
                Ok(n) => {
                    last_progress = Instant::now();
                    pending.extend_from_slice(&buf[..n]);
                    if process_buffer(&mut pending, &mut acc) {
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::WouldBlock => {
                    if ctx.is_cancelled() { return Err("Cancelled by user".into()); }
                    if last_progress.elapsed() >= stall_timeout {
                        return Err("Engine stalled: no output for 5 minutes.".into());
                    }
                    continue;
                }
                Err(e) => {
                    if acc.finish_reason.is_none() {
                        return Err(format!("Engine connection lost: {}", e));
                    }
                    break;
                }
            }
        }
    }

    drop(reader);

    if ctx.is_cancelled() {
        return Err("Cancelled by user".into());
    }

    if let Some((is_thought, tail)) = acc.thought_parser.flush() {
        if is_thought {
            acc.reasoning.push_str(&tail);
            ctx.emit_json("stream-token", serde_json::json!({ "delta": tail, "kind": "reasoning" }));
        } else {
            ctx.emit_json("stream-token", serde_json::json!({ "delta": tail, "kind": "content" }));
        }
    }

    let ttft_ms = acc.first_token.map(|t| (t - started).as_secs_f64() * 1000.0).unwrap_or(0.0);
    let gen_secs = acc.first_token.map(|t| (Instant::now() - t).as_secs_f64()).unwrap_or(0.0);

    let (effective_prompt, effective_cached) = finalize_prompt_and_cache(&acc);
    let tool_calls: Vec<ToolCall> = acc.tool_calls.into_values().collect();
    let final_completion = acc.usage_completion_tokens.unwrap_or(acc.completion_tokens);
    let ws_enabled = ctx.is_web_search_enabled();
    if allow_tools && tool_calls.is_empty() {
        if let Some((cleaned, xml_calls)) = extract_xml_tool_calls(
            &acc.content,
            round_idx,
            ctx.is_code(),
            ws_enabled,
            ctx.enabled_chat_tools.as_deref(),
        ) {
            ctx.emit_json("stream-content-replace", serde_json::json!({ "content": cleaned }));
            return Ok(RoundOutcome {
                content: cleaned,
                reasoning: acc.reasoning,
                tool_calls: xml_calls,
                finish_reason: "tool_calls".into(),
                prompt_tokens: effective_prompt,
                completion_tokens: final_completion,
                cached_tokens: effective_cached,
                cache_write_tokens: acc.cache_write_tokens,
                cost_usd: acc.cost_usd,
                ttft_ms,
                gen_secs,
                is_xml_tool: true,
            });
        } else if let Some((_, xml_calls)) = extract_xml_tool_calls(
            &acc.reasoning,
            round_idx,
            ctx.is_code(),
            ws_enabled,
            ctx.enabled_chat_tools.as_deref(),
        ) {
            return Ok(RoundOutcome {
                content: acc.content,
                reasoning: acc.reasoning,
                tool_calls: xml_calls,
                finish_reason: "tool_calls".into(),
                prompt_tokens: effective_prompt,
                completion_tokens: final_completion,
                cached_tokens: effective_cached,
                cache_write_tokens: acc.cache_write_tokens,
                cost_usd: acc.cost_usd,
                ttft_ms,
                gen_secs,
                is_xml_tool: true,
            });
        }
    }

    Ok(RoundOutcome {
        content: acc.content,
        reasoning: acc.reasoning,
        tool_calls,
        finish_reason: acc.finish_reason.unwrap_or_else(|| "stop".into()),
        prompt_tokens: effective_prompt,
        completion_tokens: final_completion,
        cached_tokens: effective_cached,
        cache_write_tokens: acc.cache_write_tokens,
        cost_usd: acc.cost_usd,
        ttft_ms,
        gen_secs,
        is_xml_tool: false,
    })
}

fn mark_msg_ephemeral_cache(msg: &mut serde_json::Value) {
    if let Some(s) = msg.get("content").and_then(|c| c.as_str()).map(|s| s.to_string()) {
        if !s.is_empty() {
            msg["content"] = serde_json::json!([
                {
                    "type": "text",
                    "text": s,
                    "cache_control": { "type": "ephemeral" }
                }
            ]);
        }
    } else if let Some(arr) = msg.get_mut("content").and_then(|c| c.as_array_mut()) {
        if let Some(last) = arr.last_mut().and_then(|v| v.as_object_mut()) {
            last.insert("cache_control".into(), serde_json::json!({ "type": "ephemeral" }));
        }
    }
}

fn is_openrouter_claude(model_name: &str) -> bool {
    let lower = model_name.to_ascii_lowercase();
    lower.contains("claude") || lower.starts_with("anthropic/")
}

fn is_openrouter_gemini(model_name: &str) -> bool {
    let lower = model_name.to_ascii_lowercase();
    lower.contains("gemini") || lower.starts_with("google/")
}

fn apply_openrouter_cache_control(msgs: &[serde_json::Value], model_name: &str) -> Vec<serde_json::Value> {
    let is_claude = is_openrouter_claude(model_name);
    let is_gemini = is_openrouter_gemini(model_name);
    if !is_claude && !is_gemini {
        return msgs.to_vec();
    }
    let mut out = msgs.to_vec();
    if let Some(first) = out.first_mut() {
        if first.get("role").and_then(|r| r.as_str()) == Some("system") {
            mark_msg_ephemeral_cache(first);
        }
    }
    if is_gemini && out.len() >= 2 {
        let pen_idx = out.len() - 2;
        if pen_idx > 0 || out[0].get("role").and_then(|r| r.as_str()) != Some("system") {
            mark_msg_ephemeral_cache(&mut out[pen_idx]);
        }
    }
    out
}

fn strip_cache_control_from_body(body_map: &mut serde_json::Value) {
    if let Some(obj) = body_map.as_object_mut() {
        obj.remove("cache_control");
    }
    if let Some(tools) = body_map.get_mut("tools").and_then(|t| t.as_array_mut()) {
        for t in tools.iter_mut() {
            if let Some(obj) = t.as_object_mut() {
                obj.remove("cache_control");
            }
        }
    }
    if let Some(msgs) = body_map.get_mut("messages").and_then(|m| m.as_array_mut()) {
        for m in msgs.iter_mut() {
            if let Some(arr) = m.get_mut("content").and_then(|c| c.as_array_mut()) {
                for item in arr.iter_mut() {
                    if let Some(obj) = item.as_object_mut() {
                        obj.remove("cache_control");
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CloudProvider {
    OpenRouter,
    Groq,
    Gemini,
}

impl CloudProvider {
    fn endpoint(self) -> &'static str {
        match self {
            Self::OpenRouter => "https://openrouter.ai/api/v1/chat/completions",
            Self::Groq => "https://api.groq.com/openai/v1/chat/completions",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::OpenRouter => "OpenRouter",
            Self::Groq => "Groq",
            Self::Gemini => "Google Gemini",
        }
    }
}

fn sanitize_openai_messages(msgs: &[serde_json::Value]) -> Vec<serde_json::Value> {
    msgs.iter()
        .map(|m| {
            let mut copy = m.clone();
            if let Some(obj) = copy.as_object_mut() {
                obj.remove("name");
            }
            copy
        })
        .collect()
}

fn compute_rate_limit_wait_ms(attempt: u32, retry_after: Option<&str>, stream_id: u64) -> (u64, u64) {
    let base_secs = retry_after
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|s| s.clamp(2, 25))
        .unwrap_or_else(|| match attempt {
            0 => 4,
            1 => 8,
            2 => 14,
            _ => 22,
        });
    let jitter_ms = (stream_id % 7) * 250;
    (base_secs, base_secs * 1000 + jitter_ms)
}

async fn sleep_retry_with_cancel(ctx: &StreamCtx, total_ms: u64) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_millis(total_ms);
    while Instant::now() < deadline {
        if ctx.is_cancelled() {
            return Err("Cancelled by user".to_string());
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    Ok(())
}

fn msgs_has_multimodal_parts(msgs: &[serde_json::Value]) -> bool {
    msgs.iter().any(|m| {
        m.get("content")
            .and_then(|c| c.as_array())
            .map(|arr| {
                arr.iter().any(|item| {
                    matches!(
                        item.get("type").and_then(|t| t.as_str()),
                        Some("image_url" | "video_url" | "input_audio" | "file" | "smills_media")
                    )
                })
            })
            .unwrap_or(false)
    })
}

fn is_recent_gemini_model(model_name: &str) -> bool {
    let low = model_name.to_ascii_lowercase();
    low.contains("gemini-3.5")
        || low.contains("gemini-3-5")
        || low.contains("gemini-3.6")
        || low.contains("gemini-3-6")
        || low.contains("gemini-4")
}

fn stream_round_cloud(
    ctx: &StreamCtx,
    provider: CloudProvider,
    api_key: &str,
    model_name: &str,
    msgs: &[serde_json::Value],
    allow_tools: bool,
    round_idx: usize,
    profile: crate::harness::prompt::PromptProfile,
    thinking: &ThinkingRunConfig,
    sampling: Option<&SamplingParams>,
) -> Result<RoundOutcome, String> {
    use futures_util::StreamExt;

    if provider == CloudProvider::Gemini && msgs_has_multimodal_parts(msgs) {
        return stream_round_gemini_native(
            ctx,
            api_key,
            model_name,
            msgs,
            allow_tools,
            round_idx,
            profile,
            thinking,
            sampling,
        );
    }

    let started = Instant::now();
    let prepared_msgs = match provider {
        CloudProvider::OpenRouter => apply_openrouter_cache_control(msgs, model_name),
        CloudProvider::Groq | CloudProvider::Gemini => sanitize_openai_messages(msgs),
    };

    let mut body_map = serde_json::json!({
        "model": model_name,
        "messages": prepared_msgs,
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    match provider {
        CloudProvider::OpenRouter => {
            body_map["max_tokens"] = serde_json::json!(sampling.and_then(|s| s.max_tokens).unwrap_or(16384));
            body_map["usage"] = serde_json::json!({ "include": true });
            if is_openrouter_claude(model_name) {
                body_map["cache_control"] = serde_json::json!({ "type": "ephemeral" });
            }
            let sys_str = prepared_msgs.first().and_then(|m| m.get("content")).and_then(|c| c.as_str()).unwrap_or("");
            let first_user_str = prepared_msgs
                .iter()
                .find(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
                .map(|m| m["content"].to_string())
                .unwrap_or_default();
            let sticky_key = format!(
                "{}|{:016x}|{:016x}",
                model_name,
                fnv1a_64(sys_str.as_bytes()),
                fnv1a_64(first_user_str.as_bytes())
            );
            static OPENROUTER_STICKY_PROVIDERS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
                std::sync::OnceLock::new();
            let sticky_map = OPENROUTER_STICKY_PROVIDERS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
            if let Ok(guard) = sticky_map.lock() {
                if let Some(sticky_provider) = guard.get(&sticky_key) {
                    body_map["provider"] = serde_json::json!({
                        "order": [sticky_provider],
                        "allow_fallbacks": true
                    });
                }
            }
        }
        CloudProvider::Groq => {
            body_map["max_tokens"] = serde_json::json!(sampling.and_then(|s| s.max_tokens).map(|m| m.min(8192)).unwrap_or(8192));
        }
        CloudProvider::Gemini => {
            if let Some(m) = sampling.and_then(|s| s.max_tokens) {
                body_map["max_tokens"] = serde_json::json!(m);
            }
        }
    }

    if let Some(s) = sampling {
        let omit_recent_gemini =
            provider == CloudProvider::Gemini && is_recent_gemini_model(model_name);
        if !omit_recent_gemini {
            if let Some(v) = s.temperature {
                body_map["temperature"] = serde_json::json!(v);
            }
            if let Some(v) = s.top_p {
                body_map["top_p"] = serde_json::json!(v);
            }
            if let Some(v) = s.presence_penalty.filter(|&p| p.abs() > 0.0001) {
                body_map["presence_penalty"] = serde_json::json!(v);
            }
        }
        if provider == CloudProvider::OpenRouter {
            if let Some(v) = s.top_k.filter(|&k| k > 0) {
                body_map["top_k"] = serde_json::json!(v);
            }
            if let Some(v) = s.min_p.filter(|&m| m > 0.0) {
                body_map["min_p"] = serde_json::json!(v);
            }
            if let Some(v) = s.repeat_penalty.filter(|&r| r > 1.0) {
                body_map["repetition_penalty"] = serde_json::json!(v);
            }
        }
    }

    let ws_enabled = ctx.is_web_search_enabled();
    if allow_tools {
        let tools_def = get_tools_definition(
            ctx.is_code(),
            ws_enabled,
            profile,
            ctx.subagent_access,
            ctx.flock_member_name.is_some(),
            ctx.enabled_chat_tools.as_deref(),
        );
        let has_tools = tools_def.as_array().map(|a| !a.is_empty()).unwrap_or(false);
        if has_tools {
            let mut tools_val = tools_def;
            if provider == CloudProvider::OpenRouter && is_openrouter_claude(model_name) {
                if let Some(arr) = tools_val.as_array_mut() {
                    if let Some(last) = arr.last_mut().and_then(|v| v.as_object_mut()) {
                        last.insert("cache_control".into(), serde_json::json!({ "type": "ephemeral" }));
                    }
                }
            }
            body_map["tools"] = tools_val;
            body_map["tool_choice"] = serde_json::json!("auto");
        }
    }

    let mut active_thinking = thinking.clone();
    apply_cloud_thinking_params(provider, &mut body_map, &active_thinking);

    let app_title = if ctx.is_code() { "Smills Code" } else { "Smills Chat" };
    let endpoint = provider.endpoint();
    let label = provider.label();

    let send_cloud_req = |client: &reqwest::Client, payload: &serde_json::Value| {
        let mut req = client
            .post(endpoint)
            .bearer_auth(api_key)
            .header("Accept-Encoding", "identity")
            .json(payload);
        req = match provider {
            CloudProvider::OpenRouter => req
                .header("HTTP-Referer", "https://smills.ai")
                .header("X-Title", app_title),
            CloudProvider::Groq | CloudProvider::Gemini => req.header("User-Agent", "Smills/0.1.0"),
        };
        req.send()
    };

    let res_resp = tauri::async_runtime::block_on(async {
        let client = crate::http_pool::stream_client();

        let mut attempt = 0u32;
        let res = loop {
            if ctx.is_cancelled() {
                return Err("Cancelled by user".to_string());
            }
            let r = send_cloud_req(client, &body_map)
                .await
                .map_err(|e| format!("{label} network error: {e}"))?;
            let status_code = r.status().as_u16();
            if (status_code == 429 || status_code == 503) && attempt < 4 {
                let retry_after = r
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string());
                let (wait_secs, wait_ms) =
                    compute_rate_limit_wait_ms(attempt, retry_after.as_deref(), ctx.numeric_id);
                drop(r);
                ctx.emit_json(
                    "stream-activity",
                    serde_json::json!({
                        "phase": "working",
                        "tool": "rate_limit",
                        "label": format!("Rate limited · retrying in {wait_secs}s..."),
                    }),
                );
                sleep_retry_with_cancel(ctx, wait_ms).await?;
                attempt += 1;
                continue;
            }
            break r;
        };

        if !res.status().is_success() {
            let status = res.status();
            let status_code = status.as_u16();
            let body = res.text().await.unwrap_or_default();

            if provider == CloudProvider::Gemini
                && api_key.starts_with("AQ.")
                && (status_code == 401
                    || (status_code == 400
                        && body.to_ascii_lowercase().contains("invalid auth")))
            {
                return Err("__GEMINI_NATIVE_FALLBACK__".to_string());
            }

            if status_code == 400
                && provider == CloudProvider::OpenRouter
                && body.to_ascii_lowercase().contains("cache_control")
            {
                strip_cache_control_from_body(&mut body_map);
                let retry = send_cloud_req(client, &body_map)
                    .await
                    .map_err(|e| format!("{label} network error: {e}"))?;
                if retry.status().is_success() {
                    return Ok::<_, String>(retry);
                }
                let r_status = retry.status();
                let r_body = retry.text().await.unwrap_or_default();
                return Err(format!("{label} error ({r_status}): {r_body}"));
            }

            let low_body_sampling = body.to_ascii_lowercase();
            if status_code == 400
                && (low_body_sampling.contains("penalty")
                    || low_body_sampling.contains("not enabled")
                    || low_body_sampling.contains("invalid_argument")
                    || low_body_sampling.contains("top_k")
                    || low_body_sampling.contains("min_p")
                    || low_body_sampling.contains("repetition_penalty")
                    || low_body_sampling.contains("repeat_penalty")
                    || low_body_sampling.contains("presence")
                    || low_body_sampling.contains("frequency")
                    || low_body_sampling.contains("temperature")
                    || low_body_sampling.contains("top_p")
                    || low_body_sampling.contains("topp")
                    || low_body_sampling.contains("topk")
                    || low_body_sampling.contains("unsupported"))
            {
                if let Some(map) = body_map.as_object_mut() {
                    map.remove("temperature");
                    map.remove("top_p");
                    map.remove("top_k");
                    map.remove("min_p");
                    map.remove("repetition_penalty");
                    map.remove("repeat_penalty");
                    map.remove("presence_penalty");
                    map.remove("frequency_penalty");
                }
                let retry = send_cloud_req(client, &body_map)
                    .await
                    .map_err(|e| format!("{label} network error: {e}"))?;
                if retry.status().is_success() {
                    return Ok::<_, String>(retry);
                }
                let r_status = retry.status();
                let r_body = retry.text().await.unwrap_or_default();
                return Err(format!("{label} error ({r_status}): {r_body}"));
            }

            if allow_tools
                && (status_code == 400 || status_code == 404)
                && body.to_ascii_lowercase().contains("tool")
            {
                if let Some(map) = body_map.as_object_mut() {
                    map.remove("tools");
                    map.remove("tool_choice");
                }
                let retry = send_cloud_req(client, &body_map)
                    .await
                    .map_err(|e| format!("{label} network error: {e}"))?;
                if retry.status().is_success() {
                    return Ok::<_, String>(retry);
                }
                let r_status = retry.status();
                let r_body = retry.text().await.unwrap_or_default();
                return Err(format!("{label} error ({r_status}): {r_body}"));
            }
            if status_code == 400
                && (body.to_ascii_lowercase().contains("thinking")
                    || body.to_ascii_lowercase().contains("reasoning"))
            {
                let prov_name = match provider {
                    CloudProvider::OpenRouter => "openrouter",
                    CloudProvider::Groq => "groq",
                    CloudProvider::Gemini => "gemini",
                };
                let model_key = format!("{}:{}", prov_name, model_name.trim().to_ascii_lowercase());
                let low_body = body.to_ascii_lowercase();
                let is_mandatory_err = low_body.contains("mandatory")
                    || low_body.contains("cannot be disabled")
                    || low_body.contains("cannot turn off")
                    || low_body.contains("does not support disabling")
                    || (low_body.contains("none")
                        && (low_body.contains("unsupported")
                            || low_body.contains("invalid")
                            || low_body.contains("not allowed")));

                if is_mandatory_err
                    && active_thinking.capability.kind
                        != crate::harness::gguf_meta::ThinkingKind::None
                {
                    let mut updated = active_thinking.capability.clone();
                    updated.can_disable = false;
                    updated.default_enabled = true;
                    crate::harness::capabilities::set_runtime_override(
                        &model_key,
                        updated.clone(),
                    );
                    ctx.emit_json(
                        "model-capability-updated",
                        serde_json::json!({ "model_key": model_key, "capability": updated.clone() }),
                    );
                    active_thinking.capability = updated;
                    active_thinking.enabled = Some(true);
                    if let Some(map) = body_map.as_object_mut() {
                        map.remove("reasoning");
                        map.remove("reasoning_effort");
                        map.remove("reasoning_format");
                        map.remove("extra_body");
                        map.remove("generationConfig");
                    }
                    apply_cloud_thinking_params(provider, &mut body_map, &active_thinking);
                } else {
                    if let Some(map) = body_map.as_object_mut() {
                        map.remove("reasoning");
                        map.remove("reasoning_effort");
                        map.remove("reasoning_format");
                        map.remove("extra_body");
                        map.remove("generationConfig");
                    }
                    let updated = crate::harness::gguf_meta::ThinkingCapability::none();
                    crate::harness::capabilities::set_runtime_override(
                        &model_key,
                        updated.clone(),
                    );
                    ctx.emit_json(
                        "model-capability-updated",
                        serde_json::json!({ "model_key": model_key, "capability": updated }),
                    );
                }
                let retry = send_cloud_req(client, &body_map)
                    .await
                    .map_err(|e| format!("{label} network error: {e}"))?;
                if retry.status().is_success() {
                    return Ok::<_, String>(retry);
                }
            }
            if status_code == 429 {
                return Err(
                    "Rate limit reached (429): provider quota exceeded. Wait a moment or switch model."
                        .to_string(),
                );
            }
            return Err(format!("{label} error ({status}): {body}"));
        }

        Ok::<_, String>(res)
    });

    let res_resp = match res_resp {
        Ok(r) => r,
        Err(e) if e == "__GEMINI_NATIVE_FALLBACK__" => {
            return stream_round_gemini_native(
                ctx,
                api_key,
                model_name,
                msgs,
                allow_tools,
                round_idx,
                profile,
                &active_thinking,
                sampling,
            );
        }
        Err(e) => return Err(e),
    };

    let mut acc = RoundAcc::default();

    tauri::async_runtime::block_on(async {
        let mut byte_stream = res_resp.bytes_stream();
        let mut sse_buf: Vec<u8> = Vec::new();
        let mut stream_retried = false;

        while let Some(chunk_res) = byte_stream.next().await {
            if ctx.is_cancelled() {
                return Err("Cancelled by user".to_string());
            }

            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    if !stream_retried && acc.content.is_empty() && acc.reasoning.is_empty() && acc.tool_calls.is_empty() {
                        stream_retried = true;
                        sleep_retry_with_cancel(ctx, 1200).await?;
                        let retry_resp = send_cloud_req(crate::http_pool::stream_client(), &body_map)
                            .await
                            .map_err(|err| format!("{label} network error: {err}"))?;
                        if !retry_resp.status().is_success() {
                            let status = retry_resp.status();
                            let body = retry_resp.text().await.unwrap_or_default();
                            return Err(format!("{label} error ({status}): {body}"));
                        }
                        byte_stream = retry_resp.bytes_stream();
                        sse_buf.clear();
                        continue;
                    }
                    return Err(format!("Stream read error: {e}"));
                }
            };
            sse_buf.extend_from_slice(&chunk);

            let mut start = 0usize;
            while let Some(rel_pos) = sse_buf[start..].iter().position(|&b| b == b'\n') {
                let end = start + rel_pos;
                let mut line_bytes = &sse_buf[start..end];
                if line_bytes.last() == Some(&b'\r') {
                    line_bytes = &line_bytes[..line_bytes.len() - 1];
                }
                start = end + 1;

                if line_bytes.is_empty() || line_bytes[0] == b':' {
                    continue;
                }
                let line = String::from_utf8_lossy(line_bytes);
                if let Some(data) = line.strip_prefix("data: ") {
                    if handle_data_chunk(ctx, data, &mut acc, allow_tools, round_idx) {
                        return Ok(());
                    }
                }
            }
            if start > 0 {
                sse_buf.drain(..start);
            }
        }
        if !sse_buf.is_empty() {
            let line = String::from_utf8_lossy(&sse_buf);
            let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
            if let Some(data) = trimmed.strip_prefix("data: ") {
                let _ = handle_data_chunk(ctx, data, &mut acc, allow_tools, round_idx);
            }
        }
        Ok(())
    })?;

    if ctx.is_cancelled() {
        return Err("Cancelled by user".into());
    }

    if let Some((is_thought, tail)) = acc.thought_parser.flush() {
        if is_thought {
            acc.reasoning.push_str(&tail);
            ctx.emit_json("stream-token", serde_json::json!({ "delta": tail, "kind": "reasoning" }));
        } else {
            ctx.emit_json("stream-token", serde_json::json!({ "delta": tail, "kind": "content" }));
        }
    }

    let ttft_ms = acc.first_token.map(|t| (t - started).as_secs_f64() * 1000.0).unwrap_or(0.0);
    let gen_secs = acc.first_token.map(|t| (Instant::now() - t).as_secs_f64()).unwrap_or(0.0);

    let (effective_prompt, effective_cached) = finalize_prompt_and_cache(&acc);
    let tool_calls: Vec<ToolCall> = acc.tool_calls.into_values().collect();
    let final_completion = acc.usage_completion_tokens.unwrap_or(acc.completion_tokens);
    let ws_enabled = ctx.is_web_search_enabled();
    if allow_tools && tool_calls.is_empty() {
        if let Some((cleaned, xml_calls)) = extract_xml_tool_calls(
            &acc.content,
            round_idx,
            ctx.is_code(),
            ws_enabled,
            ctx.enabled_chat_tools.as_deref(),
        ) {
            ctx.emit_json("stream-content-replace", serde_json::json!({ "content": cleaned }));
            return Ok(RoundOutcome {
                content: cleaned,
                reasoning: acc.reasoning,
                tool_calls: xml_calls,
                finish_reason: "tool_calls".into(),
                prompt_tokens: effective_prompt,
                completion_tokens: final_completion,
                cached_tokens: effective_cached,
                cache_write_tokens: acc.cache_write_tokens,
                cost_usd: acc.cost_usd,
                ttft_ms,
                gen_secs,
                is_xml_tool: true,
            });
        } else if let Some((_, xml_calls)) = extract_xml_tool_calls(
            &acc.reasoning,
            round_idx,
            ctx.is_code(),
            ws_enabled,
            ctx.enabled_chat_tools.as_deref(),
        ) {
            return Ok(RoundOutcome {
                content: acc.content,
                reasoning: acc.reasoning,
                tool_calls: xml_calls,
                finish_reason: "tool_calls".into(),
                prompt_tokens: effective_prompt,
                completion_tokens: final_completion,
                cached_tokens: effective_cached,
                cache_write_tokens: acc.cache_write_tokens,
                cost_usd: acc.cost_usd,
                ttft_ms,
                gen_secs,
                is_xml_tool: true,
            });
        }
    }

    Ok(RoundOutcome {
        content: acc.content,
        reasoning: acc.reasoning,
        tool_calls,
        finish_reason: acc.finish_reason.unwrap_or_else(|| "stop".into()),
        prompt_tokens: effective_prompt,
        completion_tokens: final_completion,
        cached_tokens: effective_cached,
        cache_write_tokens: acc.cache_write_tokens,
        cost_usd: acc.cost_usd,
        ttft_ms,
        gen_secs,
        is_xml_tool: false,
    })
}

async fn upload_to_gemini_files_api(
    ctx: &StreamCtx,
    api_key: &str,
    path: &std::path::Path,
    mime: &str,
    display_name: &str,
) -> Result<String, String> {
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|e| format!("Failed to read '{}' for Gemini upload: {e}", display_name))?;
    let total_len = bytes.len();

    ctx.emit_json(
        "stream-activity",
        serde_json::json!({
            "phase": "working",
            "tool": "upload",
            "label": format!("Uploading {} to Gemini...", display_name),
        }),
    );

    let client = crate::http_pool::stream_client();
    let start_resp = client
        .post("https://generativelanguage.googleapis.com/upload/v1beta/files")
        .header("x-goog-api-key", api_key)
        .header("X-Goog-Upload-Protocol", "resumable")
        .header("X-Goog-Upload-Command", "start")
        .header("X-Goog-Upload-Header-Content-Length", total_len.to_string())
        .header("X-Goog-Upload-Header-Content-Type", mime)
        .header("Content-Type", "application/json")
        .json(&serde_json::json!({ "file": { "display_name": display_name } }))
        .send()
        .await
        .map_err(|e| format!("Gemini Files API start failed: {e}"))?;

    if !start_resp.status().is_success() {
        let st = start_resp.status();
        let body = start_resp.text().await.unwrap_or_default();
        return Err(format!("Gemini Files API start error ({st}): {body}"));
    }

    let upload_url = start_resp
        .headers()
        .get("x-goog-upload-url")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .ok_or_else(|| "Gemini Files API did not return x-goog-upload-url".to_string())?;

    let up_resp = client
        .post(&upload_url)
        .header("Content-Length", total_len.to_string())
        .header("X-Goog-Upload-Offset", "0")
        .header("X-Goog-Upload-Command", "upload, finalize")
        .body(bytes)
        .send()
        .await
        .map_err(|e| format!("Gemini Files API upload failed: {e}"))?;

    if !up_resp.status().is_success() {
        let st = up_resp.status();
        let body = up_resp.text().await.unwrap_or_default();
        return Err(format!("Gemini Files API upload error ({st}): {body}"));
    }

    let up_json: serde_json::Value = up_resp
        .json()
        .await
        .map_err(|e| format!("Gemini Files API invalid response: {e}"))?;
    let file_obj = up_json.get("file").unwrap_or(&up_json);
    let file_uri = file_obj
        .get("uri")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "Gemini Files API response missing file.uri".to_string())?;
    let file_name = file_obj
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut state = file_obj
        .get("state")
        .and_then(|v| v.as_str())
        .unwrap_or("ACTIVE")
        .to_string();

    if state == "PROCESSING" && !file_name.is_empty() {
        ctx.emit_json(
            "stream-activity",
            serde_json::json!({
                "phase": "working",
                "tool": "upload",
                "label": format!("Processing {} on Gemini...", display_name),
            }),
        );
        let poll_url = format!("https://generativelanguage.googleapis.com/v1beta/{file_name}");
        for _ in 0..80 {
            if ctx.is_cancelled() {
                return Err("Cancelled by user".to_string());
            }
            tokio::time::sleep(Duration::from_millis(1500)).await;
            if let Ok(pr) = client.get(&poll_url).header("x-goog-api-key", api_key).send().await {
                if let Ok(pj) = pr.json::<serde_json::Value>().await {
                    state = pj
                        .get("state")
                        .and_then(|v| v.as_str())
                        .unwrap_or("ACTIVE")
                        .to_string();
                    if state == "ACTIVE" {
                        break;
                    }
                    if state == "FAILED" {
                        return Err(format!("Gemini failed to process '{}'.", display_name));
                    }
                }
            }
        }
    }

    Ok(file_uri)
}

fn push_gemini_inline_from_data_url(url: &str, parts: &mut Vec<serde_json::Value>) {
    if let Some(rest) = url.strip_prefix("data:") {
        if let Some((meta, b64)) = rest.split_once(";base64,") {
            let mime = meta.trim();
            if !mime.is_empty() && !b64.is_empty() {
                parts.push(serde_json::json!({
                    "inlineData": {
                        "mimeType": mime,
                        "data": b64
                    }
                }));
            }
        }
    }
}

fn push_gemini_message_parts(
    ctx: &StreamCtx,
    api_key: &str,
    content_val: Option<&serde_json::Value>,
    parts: &mut Vec<serde_json::Value>,
    system_only: bool,
) -> Result<(), String> {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    let Some(val) = content_val else {
        return Ok(());
    };
    match val {
        serde_json::Value::String(s) => {
            if !s.is_empty() {
                parts.push(serde_json::json!({ "text": s }));
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                let kind = item.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if kind == "text" || (kind.is_empty() && item.get("text").is_some()) {
                    if let Some(txt) = item.get("text").and_then(|t| t.as_str()) {
                        if !txt.is_empty() {
                            parts.push(serde_json::json!({ "text": txt }));
                        }
                    }
                } else if !system_only && kind == "image_url" {
                    if let Some(url) = item.pointer("/image_url/url").and_then(|u| u.as_str()) {
                        push_gemini_inline_from_data_url(url, parts);
                    }
                } else if !system_only && kind == "video_url" {
                    if let Some(url) = item.pointer("/video_url/url").and_then(|u| u.as_str()) {
                        push_gemini_inline_from_data_url(url, parts);
                    }
                } else if !system_only && kind == "file" {
                    if let Some(url) = item.pointer("/file/file_data").and_then(|u| u.as_str()) {
                        push_gemini_inline_from_data_url(url, parts);
                    }
                } else if !system_only && kind == "input_audio" {
                    if let Some(b64) = item.pointer("/input_audio/data").and_then(|u| u.as_str()) {
                        let fmt = item.pointer("/input_audio/format").and_then(|u| u.as_str()).unwrap_or("mp3");
                        let mime = super::rag::mime_for_ext(fmt);
                        parts.push(serde_json::json!({
                            "inlineData": {
                                "mimeType": mime,
                                "data": b64
                            }
                        }));
                    }
                } else if !system_only && kind == "smills_media" {
                    let mime = item.get("mime").and_then(|v| v.as_str()).unwrap_or("application/octet-stream");
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("media");
                    let sp = item.get("storage_path").and_then(|v| v.as_str());
                    let data_url = item.get("data_url").and_then(|v| v.as_str());

                    if let Some(path_str) = sp {
                        let p = std::path::Path::new(path_str);
                        let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                        if size >= 18 * 1024 * 1024 {
                            let uri = tauri::async_runtime::block_on(upload_to_gemini_files_api(
                                ctx, api_key, p, mime, name,
                            ))?;
                            parts.push(serde_json::json!({
                                "fileData": {
                                    "mimeType": mime,
                                    "fileUri": uri
                                }
                            }));
                            continue;
                        }
                        if let Ok(bytes) = std::fs::read(p) {
                            let b64 = B64.encode(&bytes);
                            parts.push(serde_json::json!({
                                "inlineData": {
                                    "mimeType": mime,
                                    "data": b64
                                }
                            }));
                            continue;
                        }
                    }
                    if let Some(url) = data_url {
                        push_gemini_inline_from_data_url(url, parts);
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn stream_round_gemini_native(
    ctx: &StreamCtx,
    api_key: &str,
    model_name: &str,
    msgs: &[serde_json::Value],
    allow_tools: bool,
    round_idx: usize,
    profile: crate::harness::prompt::PromptProfile,
    thinking: &ThinkingRunConfig,
    sampling: Option<&SamplingParams>,
) -> Result<RoundOutcome, String> {
    use futures_util::StreamExt;

    let started = Instant::now();
    let mut system_parts: Vec<serde_json::Value> = Vec::new();
    let mut contents: Vec<serde_json::Value> = Vec::new();

    for m in msgs {
        let role = m.get("role").and_then(|r| r.as_str()).unwrap_or("user");

        if role == "system" {
            push_gemini_message_parts(ctx, api_key, m.get("content"), &mut system_parts, true)?;
            continue;
        }

        if role == "tool" {
            let fn_name = m.get("name").and_then(|n| n.as_str()).unwrap_or("tool");
            let text_content = m
                .get("content")
                .and_then(|c| c.as_str())
                .unwrap_or("");
            contents.push(serde_json::json!({
                "role": "user",
                "parts": [{
                    "functionResponse": {
                        "name": fn_name,
                        "response": { "result": text_content }
                    }
                }]
            }));
            continue;
        }

        let native_role = if role == "assistant" { "model" } else { "user" };
        let mut parts: Vec<serde_json::Value> = Vec::new();
        push_gemini_message_parts(ctx, api_key, m.get("content"), &mut parts, false)?;
        if let Some(tcs) = m.get("tool_calls").and_then(|t| t.as_array()) {
            for tc in tcs {
                let name = tc.pointer("/function/name").and_then(|n| n.as_str()).unwrap_or("");
                let args_raw = tc.pointer("/function/arguments").and_then(|a| a.as_str()).unwrap_or("{}");
                let args_val: serde_json::Value =
                    serde_json::from_str(args_raw).unwrap_or_else(|_| serde_json::json!({}));
                let mut part = serde_json::json!({
                    "functionCall": {
                        "name": name,
                        "args": args_val
                    }
                });
                if let Some(sig) = tc.pointer("/extra_content/google/thought_signature") {
                    part["thoughtSignature"] = sig.clone();
                }
                parts.push(part);
            }
        }
        if !parts.is_empty() {
            contents.push(serde_json::json!({
                "role": native_role,
                "parts": parts
            }));
        }
    }

    let mut body_map = serde_json::json!({
        "contents": contents,
    });
    if !system_parts.is_empty() {
        body_map["systemInstruction"] = serde_json::json!({ "parts": system_parts });
    }
    apply_gemini_native_thinking_params(&mut body_map, thinking);
    if let Some(s) = sampling {
        let mut gen_cfg = body_map
            .get("generationConfig")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        if !is_recent_gemini_model(model_name) {
            if let Some(v) = s.temperature {
                gen_cfg.insert("temperature".into(), serde_json::json!(v));
            }
            if let Some(v) = s.top_p {
                gen_cfg.insert("topP".into(), serde_json::json!(v));
            }
            if let Some(v) = s.top_k.filter(|&k| k > 0) {
                gen_cfg.insert("topK".into(), serde_json::json!(v));
            }
            if let Some(v) = s.presence_penalty.filter(|&p| p.abs() > 0.0001) {
                gen_cfg.insert("presencePenalty".into(), serde_json::json!(v));
            }
        }
        if let Some(v) = s.max_tokens {
            gen_cfg.insert("maxOutputTokens".into(), serde_json::json!(v));
        }
        if !gen_cfg.is_empty() {
            body_map["generationConfig"] = serde_json::Value::Object(gen_cfg);
        }
    }
    if allow_tools {
        let ws_enabled = ctx.is_web_search_enabled();
        let openai_tools = get_tools_definition(
            ctx.is_code(),
            ws_enabled,
            profile,
            ctx.subagent_access,
            ctx.flock_member_name.is_some(),
            ctx.enabled_chat_tools.as_deref(),
        );
        if let Some(arr) = openai_tools.as_array() {
            let decls: Vec<serde_json::Value> = arr
                .iter()
                .filter_map(|t| t.get("function").cloned())
                .collect();
            if !decls.is_empty() {
                body_map["tools"] = serde_json::json!([{ "functionDeclarations": decls }]);
            }
        }
    }

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model_name}:streamGenerateContent?alt=sse"
    );

    let mut acc = RoundAcc::default();
    let mut call_seq: u64 = 0;

    let handle_gemini_sse_line = |line: &str, acc: &mut RoundAcc, call_seq: &mut u64| -> bool {
        let Some(data) = line.strip_prefix("data: ") else {
            return false;
        };
        if data.trim() == "[DONE]" {
            return true;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(data) else {
            return false;
        };
        if let Some(u) = v.get("usageMetadata") {
            if let Some(pt) = u.get("promptTokenCount").and_then(|x| x.as_u64()) {
                acc.prompt_tokens = pt;
            }
            if let Some(ct) = u.get("candidatesTokenCount").and_then(|x| x.as_u64()) {
                acc.usage_completion_tokens = Some(ct);
            }
            if let Some(cached) = u.get("cachedContentTokenCount").and_then(|x| x.as_u64()) {
                acc.cached_tokens = cached;
            }
        }
        if let Some(parts) = v.pointer("/candidates/0/content/parts").and_then(|p| p.as_array()) {
            for part in parts {
                if let Some(txt) = part.get("text").and_then(|t| t.as_str()).filter(|s| !s.is_empty()) {
                    if acc.first_token.is_none() {
                        acc.first_token = Some(Instant::now());
                    }
                    acc.completion_tokens += 1;
                    let is_thought = part.get("thought").and_then(|b| b.as_bool()).unwrap_or(false);
                    if is_thought {
                        acc.reasoning.push_str(txt);
                        ctx.emit_json("stream-token", serde_json::json!({ "delta": txt, "kind": "reasoning" }));
                    } else {
                        acc.content.push_str(txt);
                        for (in_t, seg) in acc.thought_parser.push(txt) {
                            if in_t {
                                acc.reasoning.push_str(&seg);
                                ctx.emit_json("stream-token", serde_json::json!({ "delta": seg, "kind": "reasoning" }));
                            } else {
                                ctx.emit_json("stream-token", serde_json::json!({ "delta": seg, "kind": "content" }));
                            }
                        }
                    }
                }
                if let Some(fc) = part.get("functionCall") {
                    let name = fc.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string();
                    let args = fc.get("args").map(|a| a.to_string()).unwrap_or_else(|| "{}".to_string());
                    let extra = part.get("thoughtSignature").map(|sig| {
                        serde_json::json!({ "google": { "thought_signature": sig } })
                    });
                    let mut entry = ToolCall {
                        id: format!("r{round_idx}_call_{}", *call_seq),
                        provider_id: String::new(),
                        name,
                        arguments: args,
                        emitted_call: false,
                        last_activity_key: String::new(),
                        last_draft_len: 0,
                        extra_content: extra,
                    };
                    if ctx.is_code() {
                        emit_subagent_draft_if_needed(ctx, &mut entry);
                        emit_live_activity(ctx, &mut entry);
                    } else {
                        emit_live_tool_call(ctx, &entry);
                        entry.emitted_call = true;
                    }
                    acc.tool_calls.insert(*call_seq, entry);
                    acc.finish_reason = Some("tool_calls".to_string());
                    *call_seq += 1;
                }
            }
        }
        false
    };

    tauri::async_runtime::block_on(async {
        let client = crate::http_pool::stream_client();

        let mut attempt = 0u32;
        let mut res = loop {
            if ctx.is_cancelled() {
                return Err("Cancelled by user".to_string());
            }
            let r = client
                .post(&url)
                .header("x-goog-api-key", api_key)
                .header("User-Agent", "Smills/0.1.0")
                .header("Accept-Encoding", "identity")
                .json(&body_map)
                .send()
                .await
                .map_err(|e| format!("Google Gemini network error: {e}"))?;
            let status_code = r.status().as_u16();
            if (status_code == 429 || status_code == 503) && attempt < 4 {
                let retry_after = r
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string());
                let (wait_secs, wait_ms) =
                    compute_rate_limit_wait_ms(attempt, retry_after.as_deref(), ctx.numeric_id);
                drop(r);
                ctx.emit_json(
                    "stream-activity",
                    serde_json::json!({
                        "phase": "working",
                        "tool": "rate_limit",
                        "label": format!("Rate limited · retrying in {wait_secs}s..."),
                    }),
                );
                sleep_retry_with_cancel(ctx, wait_ms).await?;
                attempt += 1;
                continue;
            }
            break r;
        };

        if res.status().as_u16() == 400 {
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            let low = body.to_ascii_lowercase();
            let is_sampling_rejection = low.contains("penalty")
                || low.contains("not enabled")
                || low.contains("invalid_argument")
                || low.contains("min_p")
                || low.contains("repetition_penalty")
                || low.contains("repeat_penalty")
                || low.contains("presence")
                || low.contains("frequency")
                || low.contains("temperature")
                || low.contains("topp")
                || low.contains("top_p")
                || low.contains("topk")
                || low.contains("top_k")
                || low.contains("generationconfig")
                || low.contains("unsupported")
                || low.contains("unknown name");
            let has_sampling_fields = body_map
                .get("generationConfig")
                .and_then(|v| v.as_object())
                .map(|cfg| {
                    ["temperature", "topP", "topK", "presencePenalty"]
                        .iter()
                        .any(|k| cfg.contains_key(*k))
                })
                .unwrap_or(false);
            if is_sampling_rejection && has_sampling_fields {
                if let Some(cfg) = body_map
                    .get_mut("generationConfig")
                    .and_then(|v| v.as_object_mut())
                {
                    cfg.remove("temperature");
                    cfg.remove("topP");
                    cfg.remove("topK");
                    cfg.remove("presencePenalty");
                }
                res = client
                    .post(&url)
                    .header("x-goog-api-key", api_key)
                    .header("User-Agent", "Smills/0.1.0")
                    .json(&body_map)
                    .send()
                    .await
                    .map_err(|e| format!("Google Gemini network error: {e}"))?;
            } else {
                return Err(format!("Google Gemini error ({status}): {body}"));
            }
        }

        if !res.status().is_success() {
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            return Err(format!("Google Gemini error ({status}): {body}"));
        }

        let mut byte_stream = res.bytes_stream();
        let mut sse_buf: Vec<u8> = Vec::new();
        let mut stream_retried = false;

        while let Some(chunk_res) = byte_stream.next().await {
            if ctx.is_cancelled() {
                return Err("Cancelled by user".to_string());
            }
            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    if !stream_retried && acc.content.is_empty() && acc.reasoning.is_empty() && acc.tool_calls.is_empty() {
                        stream_retried = true;
                        sleep_retry_with_cancel(ctx, 1200).await?;
                        let retry_resp = client
                            .post(&url)
                            .header("x-goog-api-key", api_key)
                            .header("User-Agent", "Smills/0.1.0")
                            .header("Accept-Encoding", "identity")
                            .json(&body_map)
                            .send()
                            .await
                            .map_err(|err| format!("Google Gemini network error: {err}"))?;
                        if !retry_resp.status().is_success() {
                            let status = retry_resp.status();
                            let body = retry_resp.text().await.unwrap_or_default();
                            return Err(format!("Google Gemini error ({status}): {body}"));
                        }
                        byte_stream = retry_resp.bytes_stream();
                        sse_buf.clear();
                        continue;
                    }
                    return Err(format!("Stream read error: {e}"));
                }
            };
            sse_buf.extend_from_slice(&chunk);

            let mut start = 0usize;
            while let Some(rel_pos) = sse_buf[start..].iter().position(|&b| b == b'\n') {
                let end = start + rel_pos;
                let mut line_bytes = &sse_buf[start..end];
                if line_bytes.last() == Some(&b'\r') {
                    line_bytes = &line_bytes[..line_bytes.len() - 1];
                }
                start = end + 1;
                if line_bytes.is_empty() || line_bytes[0] == b':' {
                    continue;
                }
                let line = String::from_utf8_lossy(line_bytes);
                if handle_gemini_sse_line(&line, &mut acc, &mut call_seq) {
                    return Ok(());
                }
            }
            if start > 0 {
                sse_buf.drain(..start);
            }
        }
        if !sse_buf.is_empty() {
            let line = String::from_utf8_lossy(&sse_buf);
            let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
            let _ = handle_gemini_sse_line(trimmed, &mut acc, &mut call_seq);
        }
        Ok(())
    })?;

    if ctx.is_cancelled() {
        return Err("Cancelled by user".into());
    }
    if let Some((is_thought, tail)) = acc.thought_parser.flush() {
        if is_thought {
            acc.reasoning.push_str(&tail);
            ctx.emit_json("stream-token", serde_json::json!({ "delta": tail, "kind": "reasoning" }));
        } else {
            ctx.emit_json("stream-token", serde_json::json!({ "delta": tail, "kind": "content" }));
        }
    }

    let ttft_ms = acc.first_token.map(|t| (t - started).as_secs_f64() * 1000.0).unwrap_or(0.0);
    let gen_secs = acc.first_token.map(|t| (Instant::now() - t).as_secs_f64()).unwrap_or(0.0);
    let (effective_prompt, effective_cached) = finalize_prompt_and_cache(&acc);
    let tool_calls: Vec<ToolCall> = acc.tool_calls.into_values().collect();
    let final_completion = acc.usage_completion_tokens.unwrap_or(acc.completion_tokens);

    Ok(RoundOutcome {
        content: acc.content,
        reasoning: acc.reasoning,
        tool_calls,
        finish_reason: acc.finish_reason.unwrap_or_else(|| "stop".into()),
        prompt_tokens: effective_prompt,
        completion_tokens: final_completion,
        cached_tokens: effective_cached,
        cache_write_tokens: acc.cache_write_tokens,
        cost_usd: acc.cost_usd,
        ttft_ms,
        gen_secs,
        is_xml_tool: false,
    })
}


fn extract_xml_tool_calls(
    content: &str,
    round_idx: usize,
    is_code: bool,
    web_search_enabled: bool,
    enabled_chat_tools: Option<&[String]>,
) -> Option<(String, Vec<ToolCall>)> {
    static RE_XML_TC: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static RE_XML_PARAM: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static RE_RAW_WRITE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static RE_STRIP_TC: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static RE_STRIP_RW: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

    let mut calls: Vec<ToolCall> = Vec::new();
    let mut xml_seq = 0usize;

    let re_tc = RE_XML_TC.get_or_init(|| regex::Regex::new(r"(?is)<tool_call>\s*(.*?)\s*(?:</tool_call>|$)").unwrap());
    for cap in re_tc.captures_iter(content) {
        xml_seq += 1;
        let live_id = format!("r{}_xml_{}", round_idx, xml_seq);
        let raw_block = cap[1].trim();
        if raw_block.is_empty() { continue; }

        let json_candidate = serde_json::from_str::<serde_json::Value>(raw_block)
            .or_else(|_| {
                let healed_block = heal_json(raw_block);
                serde_json::from_str::<serde_json::Value>(&healed_block)
            });

        let mut parsed_call: Option<ToolCall> = None;

        if let Ok(val) = json_candidate {
            if let Some(name) = val.get("name").and_then(|n| n.as_str()) {
                if is_tool_allowed_for_mode(name, is_code, web_search_enabled, None, enabled_chat_tools) {
                    let args = if let Some(a) = val.get("arguments") {
                        if a.is_string() { a.as_str().unwrap().to_string() } else { a.to_string() }
                    } else if let Some(p) = val.get("parameters") {
                        p.to_string()
                    } else {
                        let mut clone = val.clone();
                        if let Some(obj) = clone.as_object_mut() { obj.remove("name"); }
                        clone.to_string()
                    };
                    parsed_call = Some(ToolCall {
                        id: live_id.clone(),
                        provider_id: String::new(),
                        name: name.to_string(),
                        arguments: args,
                        emitted_call: false,
                        last_activity_key: String::new(),
                        last_draft_len: 0,
                        extra_content: None,
                    });
                }
            }
        }

        if parsed_call.is_none() {
            let mut tool_name = String::new();
            for known in &[
                "write_file", "edit_file", "edit_file_lines", "patch_lines",
                "read_file", "list_dir", "glob", "grep", "search_in_files",
                "run_command", "read_process", "stop_process", "todo_write", "ask_user",
                "spawn_subagent", "message_subagent", "close_subagent",
                "web_search_multi", "web_search", "web_fetch", "calculator",
            ] {
                if raw_block.contains(known) && is_tool_allowed_for_mode(known, is_code, web_search_enabled, None, enabled_chat_tools) {
                    tool_name = (*known).to_string();
                    break;
                }
            }
            if !tool_name.is_empty() {
                let (path, _lines, code_content, _added, _removed) = extract_partial_args(raw_block);
                let mut args_obj = serde_json::Map::new();
                if tool_name == "write_file" {
                    args_obj.insert("path".into(), serde_json::Value::String(if path.is_empty() { "file.txt".into() } else { path }));
                    args_obj.insert("content".into(), serde_json::Value::String(code_content));
                } else if tool_name == "edit_file" {
                    let old_s = extract_named_param(raw_block, "old_str")
                        .or_else(|| extract_named_param(raw_block, "target"))
                        .or_else(|| extract_named_param(raw_block, "Target"))
                        .unwrap_or_default();
                    let new_s = extract_named_param(raw_block, "new_str")
                        .or_else(|| extract_named_param(raw_block, "replacement"))
                        .or_else(|| extract_named_param(raw_block, "Replacement"))
                        .unwrap_or_default();
                    let replace_all = raw_block.contains("\"replace_all\": true") || raw_block.contains("\"replace_all\":true");
                    args_obj.insert("path".into(), serde_json::Value::String(path));
                    args_obj.insert("old_str".into(), serde_json::Value::String(old_s));
                    args_obj.insert("new_str".into(), serde_json::Value::String(new_s));
                    if replace_all {
                        args_obj.insert("replace_all".into(), serde_json::Value::Bool(true));
                    }
                } else if tool_name == "web_search" {
                    args_obj.insert("query".into(), serde_json::Value::String(code_content));
                } else if tool_name == "web_fetch" {
                    args_obj.insert("url".into(), serde_json::Value::String(code_content));
                } else if tool_name == "calculator" {
                    args_obj.insert("expression".into(), serde_json::Value::String(code_content));
                } else if tool_name == "run_command" {
                    args_obj.insert("command".into(), serde_json::Value::String(code_content));
                } else if tool_name == "glob" || tool_name == "grep" {
                    args_obj.insert("pattern".into(), serde_json::Value::String(code_content));
                } else if tool_name == "read_process" || tool_name == "stop_process" {
                    args_obj.insert("process_id".into(), serde_json::Value::String(code_content));
                } else if tool_name == "read_file" || tool_name == "list_dir" {
                    args_obj.insert("path".into(), serde_json::Value::String(path));
                } else if tool_name == "web_search_multi" {
                    let q = extract_partial_queries(raw_block);
                    args_obj.insert("queries".into(), serde_json::json!(q));
                }
                parsed_call = Some(ToolCall {
                    id: live_id.clone(),
                    provider_id: String::new(),
                    name: tool_name,
                    arguments: serde_json::Value::Object(args_obj).to_string(),
                    emitted_call: false,
                    last_activity_key: String::new(),
                    last_draft_len: 0,
                    extra_content: None,
                });
            }
        }

        if parsed_call.is_none() && raw_block.contains("<function=") {
            let pr = RE_XML_PARAM.get_or_init(|| regex::Regex::new(r"(?is)<parameter\s*=\s*([^>]+)>\s*(.*?)\s*</parameter>").unwrap());
            for chunk in raw_block.split("<function=").skip(1) {
                let name_part = chunk.trim_start().trim_start_matches(['"', '\'']);
                let name_end = name_part.find(['>', ' ', '\n', '\r']).unwrap_or(name_part.len());
                let name = name_part[..name_end].trim().to_string();
                if name.is_empty() || !is_tool_allowed_for_mode(&name, is_code, web_search_enabled, None, enabled_chat_tools) { continue; }
                let mut obj = serde_json::Map::new();
                for p in pr.captures_iter(chunk) {
                    let key = p[1].trim().to_string();
                    let raw = p[2].trim().to_string();
                    let val: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::Value::String(raw));
                    obj.insert(key, val);
                }
                parsed_call = Some(ToolCall {
                    id: live_id.clone(),
                    provider_id: String::new(),
                    name,
                    arguments: serde_json::Value::Object(obj).to_string(),
                    emitted_call: false,
                    last_activity_key: String::new(),
                    last_draft_len: 0,
                    extra_content: None,
                });
            }
        }

        if let Some(call) = parsed_call {
            calls.push(call);
        }
    }

    if is_code {
        let mut raw_write_seq = 0usize;
        let raw_write_re = RE_RAW_WRITE.get_or_init(|| regex::Regex::new(r#"(?is)<write_file\s+path=["']([^"']+)["']\s*(?:append=["']?(true|false)["']?)?>([\s\S]*?)(?:</write_file>|$)"#).unwrap());
        for cap in raw_write_re.captures_iter(content) {
            raw_write_seq += 1;
            let target_path = cap[1].trim().to_string();
            let is_append = cap.get(2).map(|m| m.as_str().eq_ignore_ascii_case("true")).unwrap_or(false);
            let file_body = cap[3].to_string();
            if !target_path.is_empty() {
                calls.push(ToolCall {
                    id: format!("r{}_rawwrite_{}", round_idx, raw_write_seq),
                    provider_id: String::new(),
                    name: "write_file".to_string(),
                    arguments: serde_json::json!({
                        "path": target_path,
                        "content": file_body,
                        "append": is_append
                    }).to_string(),
                    emitted_call: false,
                    last_activity_key: String::new(),
                    last_draft_len: 0,
                    extra_content: None,
                });
            }
        }
    }

    if calls.is_empty() {
        return None;
    }

    let re_strip_tc = RE_STRIP_TC.get_or_init(|| regex::Regex::new(r"(?is)<tool_call>.*?(?:</tool_call>|$)").unwrap());
    let cleaned1 = re_strip_tc.replace_all(content, "");
    let re_strip_rw = RE_STRIP_RW.get_or_init(|| regex::Regex::new(r"(?is)<write_file\b[^>]*>[\s\S]*?(?:</write_file>|$)").unwrap());
    let cleaned = re_strip_rw.replace_all(&cleaned1, "");

    Some((cleaned.trim().to_string(), calls))
}

#[tauri::command]
pub fn list_skills(project_root: Option<String>) -> Vec<crate::harness::skills::SkillMeta> {
    crate::harness::skills::list_skill_metas(project_root.as_deref())
}

#[tauri::command]
pub fn get_skill_content(project_root: Option<String>, name: String) -> Result<String, String> {
    crate::harness::skills::load_skill_content(project_root.as_deref(), &name, None).map(|(_, body)| body)
}

#[tauri::command]
pub fn get_flock_state() -> Option<crate::harness::flock::FlockSnapshot> {
    crate::harness::flock::global_flock_manager().get_snapshot()
}

#[tauri::command]
pub fn post_user_flock_message(app: AppHandle, text: String) -> Result<crate::harness::flock::FlockBoardPost, String> {
    crate::harness::flock::global_flock_manager().post_message("user", &text, Some(&app))
}

#[tauri::command]
pub fn stop_flock(app: AppHandle) -> Result<(), String> {
    crate::harness::flock::global_flock_manager().stop_all(Some(&app));
    Ok(())
}

#[tauri::command]
pub fn clear_flock(app: AppHandle) -> Result<(), String> {
    crate::harness::flock::global_flock_manager().clear(Some(&app));
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct SubagentHistoryMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubagentHistoryPayload {
    pub summary: crate::harness::subagents::SubagentSummary,
    pub messages: Vec<SubagentHistoryMessage>,
}

#[tauri::command]
pub fn get_subagent_history(subagent_id: String) -> Result<SubagentHistoryPayload, String> {
    let sess = crate::harness::subagents::global_subagent_manager()
        .get(&subagent_id)
        .ok_or_else(|| format!("Subagent '{}' not found.", subagent_id))?;
    let guard = sess.lock().unwrap_or_else(|e| e.into_inner());
    let mut msgs = Vec::new();
    for m in &guard.llm_messages {
        let role = m.get("role").and_then(|r| r.as_str()).unwrap_or("");
        if role != "user" && role != "assistant" {
            continue;
        }
        let text = match m.get("content") {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(serde_json::Value::Array(arr)) => arr
                .iter()
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        let cleaned = strip_thinking_from_text(&text);
        if !cleaned.trim().is_empty() {
            msgs.push(SubagentHistoryMessage {
                role: role.to_string(),
                content: cleaned,
            });
        }
    }
    Ok(SubagentHistoryPayload {
        summary: guard.to_summary(),
        messages: msgs,
    })
}

#[derive(Debug, Clone, Deserialize)]
pub struct ContextMsgInput {
    pub id: String,
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub reasoning: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessageTokenEstimate {
    pub id: String,
    pub role: String,
    pub content_tokens: usize,
    pub reasoning_tokens: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContextBreakdownReport {
    pub system_tokens: usize,
    pub smills_system_tokens: usize,
    pub user_system_tokens: usize,
    pub tools_tokens: usize,
    pub message_tokens: Vec<MessageTokenEstimate>,
    pub exact_tokenizer: bool,
}

fn fnv1a_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn tokenize_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, usize>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, usize>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

async fn llama_tokenize_cached(
    port: u16,
    model_name: &str,
    tag: &str,
    text: &str,
) -> Option<usize> {
    if text.is_empty() {
        return Some(0);
    }
    let key = format!("{}:{}:{}:{}:{}", port, model_name, tag, text.len(), fnv1a_hash(text));
    if let Ok(guard) = tokenize_cache().lock() {
        if let Some(&v) = guard.get(&key) {
            return Some(v);
        }
    }
    let url = format!("http://127.0.0.1:{}/tokenize", port);
    let resp = crate::http_pool::localhost_client()
        .post(&url)
        .timeout(std::time::Duration::from_millis(1500))
        .json(&serde_json::json!({
            "content": text,
            "add_special": false,
        }))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    let count = val.get("tokens").and_then(|t| t.as_array()).map(|a| a.len())?;
    if let Ok(mut guard) = tokenize_cache().lock() {
        if guard.len() > 2048 {
            guard.clear();
        }
        guard.insert(key, count);
    }
    Some(count)
}

#[derive(Debug, Clone, Serialize)]
pub struct PromptTokenCount {
    pub tokens: Option<usize>,
    pub exact: bool,
}

#[tauri::command]
pub async fn count_prompt_tokens(
    text: String,
    cloud_model: Option<String>,
    state: State<'_, EngineState>,
) -> Result<PromptTokenCount, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(PromptTokenCount {
            tokens: Some(0),
            exact: true,
        });
    }

    let is_cloud = cloud_model
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);

    if is_cloud {
        let est = estimate_text_tokens(trimmed).ceil() as usize;
        return Ok(PromptTokenCount {
            tokens: Some(est),
            exact: false,
        });
    }

    let (running, model_opt, port_opt) = state.get_info();
    if running {
        if let Some(port) = port_opt {
            let model_name = model_opt.unwrap_or_else(|| "local".to_string());
            if let Some(tok) = llama_tokenize_cached(port, &model_name, "user_sys_badge", trimmed).await {
                return Ok(PromptTokenCount {
                    tokens: Some(tok),
                    exact: true,
                });
            }
        }
        let est = estimate_text_tokens(trimmed).ceil() as usize;
        return Ok(PromptTokenCount {
            tokens: Some(est),
            exact: false,
        });
    }

    Ok(PromptTokenCount {
        tokens: None,
        exact: false,
    })
}

#[tauri::command]
pub async fn get_context_breakdown(
    mode: String,
    web_search_enabled: bool,
    system_prompt: String,
    user_system_prompt: Option<String>,
    enabled_tools: Option<Vec<String>>,
    messages: Vec<ContextMsgInput>,
    cloud_model: Option<String>,
    project_root: Option<String>,
    project_name: Option<String>,
    project_instructions: Option<String>,
    chat_title: Option<String>,
    state: State<'_, EngineState>,
) -> Result<ContextBreakdownReport, String> {
    let (running, model_opt, port_opt) = state.get_info();
    let n_ctx = state.get_ctx();
    let is_cloud = cloud_model
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        || !running;
    let is_code = mode.trim().eq_ignore_ascii_case("code");
    let profile = crate::harness::prompt::select_profile(
        is_cloud,
        if n_ctx > 0 { n_ctx } else { 8192 },
    );
    let tools_val = get_tools_definition(
        is_code,
        web_search_enabled,
        profile,
        None,
        false,
        if is_code { None } else { enabled_tools.as_deref() },
    );
    let has_tools = tools_val.as_array().map(|a| !a.is_empty()).unwrap_or(false);
    let tools_json = if has_tools { tools_val.to_string() } else { String::new() };

    let local_port = if running && !is_cloud { port_opt } else { None };
    let model_name = model_opt.unwrap_or_else(|| "local".to_string());
    let mut exact_tokenizer = false;

    let effective_sys: String;
    let clean_user_sys: String;

    if is_code {
        let root_resolved = super::code_tools::safe_resolve(project_root.as_deref(), ".").ok();
        let mut code_sys = crate::harness::prompt::build_code_system_prompt(
            profile,
            crate::harness::prompt::AgentMode::Build,
            project_root.as_deref(),
            root_resolved.as_deref(),
            web_search_enabled,
        );
        let snap = super::code_tools::build_local_context_snapshot_for_mode(project_root.as_deref(), true);
        if !snap.trim().is_empty() {
            code_sys.push_str("\n\n");
            code_sys.push_str(&snap);
        }
        let proj_name_trim = project_name.as_deref().map(|s| s.trim()).unwrap_or("");
        let title_trim = chat_title.as_deref().map(|s| s.trim()).unwrap_or("");
        if !proj_name_trim.is_empty() || !title_trim.is_empty() {
            code_sys.push_str("\n\n<session_context>");
            if !proj_name_trim.is_empty() {
                code_sys.push_str(&format!("\nProject: {}", proj_name_trim));
            }
            if !title_trim.is_empty() {
                code_sys.push_str(&format!("\nSession: {}", title_trim));
            }
            code_sys.push_str("\n</session_context>");
        }
        effective_sys = code_sys;
        clean_user_sys = project_instructions
            .as_deref()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
    } else {
        effective_sys = system_prompt;
        clean_user_sys = user_system_prompt
            .as_deref()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
    }

    let has_any_sys = !effective_sys.is_empty() || !clean_user_sys.is_empty();

    let smills_system_tokens = if effective_sys.is_empty() {
        0
    } else if let Some(port) = local_port {
        match llama_tokenize_cached(port, &model_name, "sys", &effective_sys).await {
            Some(tok) => {
                exact_tokenizer = true;
                if has_any_sys { tok + 4 } else { 0 }
            }
            None => {
                let est = estimate_text_tokens(&effective_sys).ceil() as usize;
                if has_any_sys { est + 4 } else { 0 }
            }
        }
    } else {
        let est = estimate_text_tokens(&effective_sys).ceil() as usize;
        if has_any_sys { est + 4 } else { 0 }
    };

    let user_system_tokens = if clean_user_sys.is_empty() {
        0
    } else if let Some(port) = local_port {
        match llama_tokenize_cached(port, &model_name, "usys", &clean_user_sys).await {
            Some(tok) => {
                exact_tokenizer = true;
                tok
            }
            None => estimate_text_tokens(&clean_user_sys).ceil() as usize,
        }
    } else {
        estimate_text_tokens(&clean_user_sys).ceil() as usize
    };

    let system_tokens = smills_system_tokens + user_system_tokens;

    let tools_tokens = if !has_tools {
        0
    } else if let Some(port) = local_port {
        match llama_tokenize_cached(port, &model_name, "tools", &tools_json).await {
            Some(tok) => {
                exact_tokenizer = true;
                tok
            }
            None => (tools_json.len() as f64 / 2.9).ceil() as usize,
        }
    } else {
        (tools_json.len() as f64 / 2.9).ceil() as usize
    };

    let mut message_tokens = Vec::with_capacity(messages.len());
    for m in messages {
        let content_tokens = if m.content.is_empty() {
            0
        } else if let Some(port) = local_port {
            match llama_tokenize_cached(port, &model_name, "msg", &m.content).await {
                Some(tok) => {
                    exact_tokenizer = true;
                    tok + 4
                }
                None => (estimate_text_tokens(&m.content).ceil() as usize) + 4,
            }
        } else {
            (estimate_text_tokens(&m.content).ceil() as usize) + 4
        };

        let reasoning_tokens = if m.reasoning.is_empty() {
            0
        } else if let Some(port) = local_port {
            match llama_tokenize_cached(port, &model_name, "rsn", &m.reasoning).await {
                Some(tok) => tok,
                None => estimate_text_tokens(&m.reasoning).ceil() as usize,
            }
        } else {
            estimate_text_tokens(&m.reasoning).ceil() as usize
        };

        message_tokens.push(MessageTokenEstimate {
            id: m.id,
            role: m.role,
            content_tokens,
            reasoning_tokens,
        });
    }

    Ok(ContextBreakdownReport {
        system_tokens,
        smills_system_tokens,
        user_system_tokens,
        tools_tokens,
        message_tokens,
        exact_tokenizer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heal_json_preserves_code_inside_strings() {
        let raw = r#"{"path":"foo.js","content":"const a = [1, 2, ]; const s = \"{unclosed\";"}"#;
        let parsed: serde_json::Value = serde_json::from_str(&heal_json(raw)).unwrap();
        assert_eq!(parsed["content"], r#"const a = [1, 2, ]; const s = "{unclosed";"#);
    }

    #[test]
    fn heal_json_fixes_trailing_commas_and_unclosed_braces() {
        let raw = "```json\n{\"name\":\"read_file\",\"arguments\":{\"path\":\"a.txt\",}\n```";
        let healed = heal_json(raw);
        let parsed: serde_json::Value = serde_json::from_str(&healed).unwrap();
        assert_eq!(parsed["name"], "read_file");
        assert_eq!(parsed["arguments"]["path"], "a.txt");
    }

    #[test]
    fn math_parser_rejects_excessive_nesting() {
        let deep = format!("{}1{}", "(".repeat(100), ")".repeat(100));
        assert!(parse_and_eval_math(&deep).is_err());
        assert!(parse_and_eval_math_i128(&deep).is_err());
    }

    #[test]
    fn openrouter_cache_control_claude_marks_system_only() {
        let msgs = vec![
            serde_json::json!({ "role": "system", "content": "sys prompt" }),
            serde_json::json!({ "role": "user", "content": "turn 1" }),
            serde_json::json!({ "role": "assistant", "content": "ans 1" }),
            serde_json::json!({ "role": "user", "content": "turn 2" }),
        ];
        let out = apply_openrouter_cache_control(&msgs, "anthropic/claude-sonnet-4");
        assert_eq!(out[0]["content"][0]["cache_control"]["type"], "ephemeral");
        assert!(out[2]["content"].is_string());
    }

    #[test]
    fn openrouter_cache_control_gemini_marks_system_and_penultimate() {
        let msgs = vec![
            serde_json::json!({ "role": "system", "content": "sys prompt" }),
            serde_json::json!({ "role": "user", "content": "turn 1" }),
            serde_json::json!({ "role": "assistant", "content": "ans 1" }),
            serde_json::json!({ "role": "user", "content": "turn 2" }),
        ];
        let out = apply_openrouter_cache_control(&msgs, "google/gemini-2.5-pro");
        assert_eq!(out[0]["content"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(out[2]["content"][0]["cache_control"]["type"], "ephemeral");
    }

    #[test]
    fn openrouter_cache_control_openai_deepseek_keeps_clean() {
        let msgs = vec![
            serde_json::json!({ "role": "system", "content": "sys prompt" }),
            serde_json::json!({ "role": "user", "content": "turn 1" }),
        ];
        let out_oai = apply_openrouter_cache_control(&msgs, "openai/gpt-4o");
        let out_ds = apply_openrouter_cache_control(&msgs, "deepseek/deepseek-chat");
        assert!(out_oai[0]["content"].is_string());
        assert!(out_ds[0]["content"].is_string());
    }

    #[test]
    fn finalize_prompt_and_cache_clamps_correctly() {
        let mut acc = RoundAcc::default();
        acc.prompt_tokens = 100;
        acc.cached_tokens = 1200;
        acc.eval_prompt_tokens = 80;
        let (p, c) = finalize_prompt_and_cache(&acc);
        assert_eq!(p, 1280);
        assert_eq!(c, 1200);

        let mut acc2 = RoundAcc::default();
        acc2.prompt_tokens = 500;
        acc2.cached_tokens = 700;
        let (p2, c2) = finalize_prompt_and_cache(&acc2);
        assert_eq!(p2, 700);
        assert_eq!(c2, 700);
    }

    #[test]
    fn timestamp_format_uses_offset_and_minutes() {
        // 2026-12-12T19:10:00Z -> 2026-12-12T22:10:00+03:00
        let ts_ms = 1797102600_000i64;
        let utc3 = chrono::FixedOffset::east_opt(3 * 3600).unwrap();
        assert_eq!(
            format_local_timestamp_with_tz(ts_ms, &utc3).as_deref(),
            Some("[Local time: Sat, Dec 12, 2026, 22:10 UTC+3]")
        );
        let ist = chrono::FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap();
        assert_eq!(
            format_local_timestamp_with_tz(ts_ms, &ist).as_deref(),
            Some("[Local time: Sun, Dec 13, 2026, 00:40 UTC+5:30]")
        );
        assert_eq!(format_local_timestamp_with_tz(0, &utc3), None);
        assert_eq!(format_local_timestamp_with_tz(-100, &utc3), None);
    }

    #[test]
    fn timestamp_injection_handles_multimodal_and_idempotency() {
        let tag = "[Local time: Sat, Dec 12, 2026, 22:10 UTC+3]";

        let mut text_val = serde_json::json!("Hello there");
        append_timestamp_to_content(&mut text_val, tag);
        assert_eq!(
            text_val.as_str(),
            Some("Hello there\n\n[Local time: Sat, Dec 12, 2026, 22:10 UTC+3]")
        );
        append_timestamp_to_content(&mut text_val, tag);
        assert_eq!(
            text_val.as_str(),
            Some("Hello there\n\n[Local time: Sat, Dec 12, 2026, 22:10 UTC+3]")
        );

        let mut mm_val = serde_json::json!([
            { "type": "text", "text": "What is in this screenshot?" },
            { "type": "image_url", "image_url": { "url": "data:image/png;base64,AAA" } }
        ]);
        append_timestamp_to_content(&mut mm_val, tag);
        assert_eq!(
            mm_val[0]["text"].as_str(),
            Some("What is in this screenshot?\n\n[Local time: Sat, Dec 12, 2026, 22:10 UTC+3]")
        );
        assert_eq!(mm_val[1]["type"].as_str(), Some("image_url"));
        assert_eq!(
            mm_val[1]["image_url"]["url"].as_str(),
            Some("data:image/png;base64,AAA")
        );

        let mut img_only = serde_json::json!([
            { "type": "image_url", "image_url": { "url": "data:image/png;base64,BBB" } }
        ]);
        append_timestamp_to_content(&mut img_only, tag);
        assert_eq!(img_only.as_array().map(|a| a.len()), Some(2));
        assert_eq!(img_only[0]["type"].as_str(), Some("image_url"));
        assert_eq!(img_only[1]["type"].as_str(), Some("text"));
        assert_eq!(img_only[1]["text"].as_str(), Some(tag));
    }

    #[test]
    fn chat_message_skips_serializing_created_at_and_preserves_prefix() {
        let msg: ChatMessage = serde_json::from_value(serde_json::json!({
            "role": "user",
            "content": "Hi",
            "created_at": 1797102600000i64
        }))
        .unwrap();
        assert_eq!(msg.created_at, Some(1797102600000i64));
        let ser = serde_json::to_value(&msg).unwrap();
        assert!(ser.get("created_at").is_none());

        let t1 = format_local_timestamp_tag(1797102600_000i64).unwrap();
        let t1_again = format_local_timestamp_tag(1797102600_000i64).unwrap();
        assert_eq!(t1, t1_again);
    }
}