
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubagentAccess {
    ReadOnly,
    Verify,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubagentStatus {
    Running,
    Idle,
    Completed,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentSummary {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub role: Option<String>,
    pub access: SubagentAccess,
    pub status: SubagentStatus,
    pub created_at: u64,
    pub updated_at: u64,
    pub last_response_preview: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SubagentModelConfig {
    pub cloud_model: Option<String>,
    pub model_name: String,
    pub project_root: Option<String>,
    pub n_ctx: usize,
    pub web_search_enabled: bool,
}

pub struct SubagentSession {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub role: Option<String>,
    pub access: SubagentAccess,
    pub status: SubagentStatus,
    pub created_at: u64,
    pub updated_at: u64,
    pub last_response_preview: Option<String>,
    pub model_cfg: SubagentModelConfig,

    pub llm_messages: Vec<serde_json::Value>,

    pub unread_user_notes: Vec<String>,
    pub cancel: Arc<AtomicBool>,
    pub busy: bool,
}

impl SubagentSession {
    pub fn to_summary(&self) -> SubagentSummary {
        SubagentSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            slug: self.slug.clone(),
            role: self.role.clone(),
            access: self.access,
            status: self.status,
            created_at: self.created_at,
            updated_at: self.updated_at,
            last_response_preview: self.last_response_preview.clone(),
        }
    }
}

pub struct SubagentManager {
    seq: AtomicU64,
    sessions: Mutex<HashMap<String, Arc<Mutex<SubagentSession>>>>,
}

static GLOBAL_SUBAGENT_MANAGER: OnceLock<SubagentManager> = OnceLock::new();

pub fn global_subagent_manager() -> &'static SubagentManager {
    GLOBAL_SUBAGENT_MANAGER.get_or_init(|| SubagentManager {
        seq: AtomicU64::new(1),
        sessions: Mutex::new(HashMap::new()),
    })
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn slugify_name(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 42 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "subagent".to_string()
    } else {
        trimmed
    }
}

impl SubagentManager {
    pub fn create(
        &self,
        name: String,
        slug: Option<String>,
        role: Option<String>,
        access: SubagentAccess,
        model_cfg: SubagentModelConfig,
        system_prompt: String,
    ) -> Arc<Mutex<SubagentSession>> {
        let num = self.seq.fetch_add(1, Ordering::SeqCst);
        let id = format!("sub_{num}");
        let clean_name = if name.trim().is_empty() {
            format!("Subagent {num}")
        } else {
            name.trim().to_string()
        };
        let clean_slug = slug
            .as_deref()
            .map(slugify_name)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| slugify_name(&clean_name));

        let ts = now_ms();
        let session = Arc::new(Mutex::new(SubagentSession {
            id: id.clone(),
            name: clean_name,
            slug: clean_slug,
            role: role.map(|r| r.trim().to_string()).filter(|r| !r.is_empty()),
            access,
            status: SubagentStatus::Running,
            created_at: ts,
            updated_at: ts,
            last_response_preview: None,
            model_cfg,
            llm_messages: vec![serde_json::json!({
                "role": "system",
                "content": system_prompt
            })],
            unread_user_notes: Vec::new(),
            cancel: Arc::new(AtomicBool::new(false)),
            busy: true,
        }));

        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, session.clone());
        session
    }

    pub fn get(&self, id: &str) -> Option<Arc<Mutex<SubagentSession>>> {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id.trim())
            .cloned()
    }

    pub fn list(&self) -> Vec<SubagentSummary> {
        let guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<SubagentSummary> = guard
            .values()
            .map(|s| s.lock().unwrap_or_else(|e| e.into_inner()).to_summary())
            .collect();
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        out
    }

    pub fn mark_completed(&self, id: &str) -> Result<SubagentSummary, String> {
        let sess = self
            .get(id)
            .ok_or_else(|| format!("Subagent '{}' not found.", id))?;
        let mut guard = sess.lock().unwrap_or_else(|e| e.into_inner());
        guard.cancel.store(true, Ordering::SeqCst);
        guard.status = SubagentStatus::Completed;
        guard.busy = false;
        guard.updated_at = now_ms();
        Ok(guard.to_summary())
    }

    pub fn stop(&self, id: &str) -> Result<(), String> {
        let sess = self
            .get(id)
            .ok_or_else(|| format!("Subagent '{}' not found.", id))?;
        let guard = sess.lock().unwrap_or_else(|e| e.into_inner());
        guard.cancel.store(true, Ordering::SeqCst);
        Ok(())
    }

    pub fn cancel_all_running(&self) {
        let guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        for s in guard.values() {
            let sg = s.lock().unwrap_or_else(|e| e.into_inner());
            if sg.busy {
                sg.cancel.store(true, Ordering::SeqCst);
            }
        }
    }

    pub fn clear_all(&self) {
        self.cancel_all_running();
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}
