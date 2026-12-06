use globset::{Glob, GlobSetBuilder};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::Emitter;

use super::subagents::{global_subagent_manager, now_ms, SubagentAccess};

pub struct LocalSlotPool {
    inner: Mutex<SlotPoolState>,
    cvar: Condvar,
}

struct SlotPoolState {
    port: u16,
    total_slots: usize,
    free_slots: Vec<u64>,
}

pub struct SlotLease {
    pub id_slot: u64,
    pub total_slots: usize,
    pool: &'static LocalSlotPool,
}

impl Drop for SlotLease {
    fn drop(&mut self) {
        let mut guard = self.pool.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.free_slots.contains(&self.id_slot) {
            guard.free_slots.push(self.id_slot);
            guard.free_slots.sort_unstable();
        }
        self.pool.cvar.notify_one();
    }
}

static GLOBAL_SLOT_POOL: OnceLock<LocalSlotPool> = OnceLock::new();

pub fn global_slot_pool() -> &'static LocalSlotPool {
    GLOBAL_SLOT_POOL.get_or_init(|| LocalSlotPool {
        inner: Mutex::new(SlotPoolState {
            port: 0,
            total_slots: 1,
            free_slots: vec![0],
        }),
        cvar: Condvar::new(),
    })
}

fn probe_llama_slots(port: u16) -> usize {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else {
        return 1;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));
    let req = format!(
        "GET /slots HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
        port
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return 1;
    }
    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);
    if let Some((_, body)) = raw.split_once("\r\n\r\n") {
        if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(body.trim()) {
            if !arr.is_empty() {
                return arr.len();
            }
        }
    }
    1
}

impl LocalSlotPool {
    pub fn acquire(&'static self, port: u16, cancel: &AtomicBool) -> Result<SlotLease, String> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.port != port {
            let detected = probe_llama_slots(port).max(1);
            guard.port = port;
            guard.total_slots = detected;
            guard.free_slots = (0..detected as u64).collect();
        }

        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err("Cancelled while waiting for local inference slot.".to_string());
            }
            if !guard.free_slots.is_empty() {
                let id_slot = guard.free_slots.remove(0);
                return Ok(SlotLease {
                    id_slot,
                    total_slots: guard.total_slots,
                    pool: self,
                });
            }
            let (next_guard, _) = self
                .cvar
                .wait_timeout(guard, Duration::from_millis(100))
                .unwrap_or_else(|e| e.into_inner());
            guard = next_guard;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlockMemberState {
    Working,
    Waiting,
    Completed,
    Killed,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlockPlanTask {
    pub id: String,
    pub member: String,
    pub summary: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlockPlan {
    pub goal: String,
    pub tasks: Vec<FlockPlanTask>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlockBoardPost {
    pub seq: usize,
    pub from: String,
    pub mentions: Vec<String>,
    pub tag: Option<String>,
    pub text: String,
    pub timestamp_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlockMember {
    pub name: String,
    pub subagent_id: String,
    pub access: SubagentAccess,
    pub owned_paths: Vec<String>,
    pub state: FlockMemberState,
    pub model_override: Option<String>,
    pub wait_since: usize,
    pub mentions_only: bool,
    pub last_read_seq: usize,
    pub last_post_seq: Option<usize>,
    pub joined_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlockSnapshot {
    pub active: bool,
    pub title: String,
    pub plan: Option<FlockPlan>,
    pub members: Vec<FlockMember>,
    pub posts: Vec<FlockBoardPost>,
    pub head: usize,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

pub enum WaitOutcome {
    Messages(Vec<FlockBoardPost>),
    StallNotice(String),
    Cancelled,
    Killed,
}

struct FlockInner {
    active: bool,
    title: String,
    plan: Option<FlockPlan>,
    members: Vec<FlockMember>,
    posts: Vec<FlockBoardPost>,
    created_at_ms: u64,
    updated_at_ms: u64,
    worker_cancels: Vec<Arc<AtomicBool>>,
}

impl FlockInner {
    fn empty() -> Self {
        Self {
            active: false,
            title: String::new(),
            plan: None,
            members: Vec::new(),
            posts: Vec::new(),
            created_at_ms: 0,
            updated_at_ms: 0,
            worker_cancels: Vec::new(),
        }
    }

    fn snapshot(&self) -> Option<FlockSnapshot> {
        if !self.active && self.members.is_empty() && self.posts.is_empty() && self.title.is_empty() {
            return None;
        }
        Some(FlockSnapshot {
            active: self.active,
            title: if self.title.is_empty() {
                "Untitled Flock".to_string()
            } else {
                self.title.clone()
            },
            plan: self.plan.clone(),
            members: self.members.clone(),
            posts: self.posts.clone(),
            head: self.posts.len(),
            created_at_ms: self.created_at_ms,
            updated_at_ms: self.updated_at_ms,
        })
    }
}

pub struct FlockManager {
    inner: Mutex<FlockInner>,
    cvar: Condvar,
}

static GLOBAL_FLOCK_MANAGER: OnceLock<FlockManager> = OnceLock::new();

pub fn global_flock_manager() -> &'static FlockManager {
    GLOBAL_FLOCK_MANAGER.get_or_init(|| FlockManager {
        inner: Mutex::new(FlockInner::empty()),
        cvar: Condvar::new(),
    })
}

pub fn extract_valid_mentions(text: &str, known_members: &[String]) -> Vec<String> {
    static RE_MENTION: OnceLock<Regex> = OnceLock::new();
    let re = RE_MENTION.get_or_init(|| Regex::new(r"(?:^|[^a-zA-Z0-9_])@([a-zA-Z0-9_-]+)").unwrap());
    let mut out = Vec::new();
    for cap in re.captures_iter(text) {
        let name = cap[1].to_ascii_lowercase();
        let valid = matches!(name.as_str(), "all" | "coordinator" | "user")
            || known_members.iter().any(|k| k.eq_ignore_ascii_case(&name));
        if valid && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

pub fn extract_leading_tag(text: &str) -> Option<String> {
    static RE_TAG: OnceLock<Regex> = OnceLock::new();
    let re = RE_TAG.get_or_init(|| {
        Regex::new(r"(?i)^(?:\s*@[a-zA-Z0-9_-]+)*\s*\[(done|contract|issue|stall|plan|blocked)\]").unwrap()
    });
    let first_line = text.lines().next().unwrap_or("");
    re.captures(first_line).map(|c| c[1].to_ascii_lowercase())
}

pub fn validate_member_name(name: &str) -> Result<String, String> {
    let clean = name.trim().to_ascii_lowercase();
    if clean.is_empty() || clean.len() > 28 {
        return Err("Worker name must be 1-28 characters.".to_string());
    }
    if matches!(clean.as_str(), "coordinator" | "all" | "user") {
        return Err(format!("'{}' is a reserved flock name.", clean));
    }
    if !clean
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err("Worker name must use lowercase kebab-case (a-z, 0-9, -, _).".to_string());
    }
    Ok(clean)
}

fn emit_snapshot(inner: &FlockInner, app: Option<&tauri::AppHandle>) {
    if let Some(handle) = app {
        if let Some(snap) = inner.snapshot() {
            let _ = handle.emit("flock-state-update", snap);
        } else {
            let _ = handle.emit("flock-state-update", serde_json::Value::Null);
        }
    }
}

impl FlockManager {
    pub fn ensure_started(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.active && guard.members.is_empty() && guard.posts.is_empty() {
            let ts = now_ms();
            guard.active = true;
            guard.created_at_ms = ts;
            guard.updated_at_ms = ts;
        } else if !guard.active {
            guard.active = true;
            guard.updated_at_ms = now_ms();
        }
    }

    pub fn set_title(&self, title: String, app: Option<&tauri::AppHandle>) {
        self.ensure_started();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.title = title.trim().to_string();
        guard.updated_at_ms = now_ms();
        emit_snapshot(&guard, app);
    }

    pub fn set_plan(&self, goal: String, tasks: Vec<FlockPlanTask>, app: Option<&tauri::AppHandle>) {
        self.ensure_started();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.plan = Some(FlockPlan {
            goal: goal.trim().to_string(),
            tasks,
        });
        guard.updated_at_ms = now_ms();
        emit_snapshot(&guard, app);
    }

    pub fn register_member(
        &self,
        name: String,
        subagent_id: String,
        access: SubagentAccess,
        owned_paths: Vec<String>,
        model_override: Option<String>,
        worker_cancel: Arc<AtomicBool>,
        app: Option<&tauri::AppHandle>,
    ) -> Result<(), String> {
        let clean_name = validate_member_name(&name)?;
        self.ensure_started();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.members.iter().any(|m| m.name == clean_name && m.state != FlockMemberState::Killed) {
            return Err(format!("Worker '{}' already exists in the flock.", clean_name));
        }
        let ts = now_ms();
        let head = guard.posts.len();
        guard.members.push(FlockMember {
            name: clean_name,
            subagent_id,
            access,
            owned_paths,
            state: FlockMemberState::Working,
            model_override,
            wait_since: head,
            mentions_only: true,
            last_read_seq: head,
            last_post_seq: None,
            joined_at_ms: ts,
        });
        guard.worker_cancels.push(worker_cancel);
        guard.updated_at_ms = ts;
        emit_snapshot(&guard, app);
        Ok(())
    }

    pub fn post_message(
        &self,
        from: &str,
        text: &str,
        app: Option<&tauri::AppHandle>,
    ) -> Result<FlockBoardPost, String> {
        let clean_text = text.trim();
        if clean_text.is_empty() {
            return Err("Board message cannot be empty.".to_string());
        }
        self.ensure_started();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let ts = now_ms();
        let seq = guard.posts.len() + 1;
        let known_members: Vec<String> = guard.members.iter().map(|m| m.name.clone()).collect();
        let mentions = extract_valid_mentions(clean_text, &known_members);
        let tag = extract_leading_tag(clean_text);
        let clean_from = from.trim().to_ascii_lowercase();

        let post = FlockBoardPost {
            seq,
            from: clean_from.clone(),
            mentions: mentions.clone(),
            tag: tag.clone(),
            text: clean_text.to_string(),
            timestamp_ms: ts,
        };
        guard.posts.push(post.clone());
        guard.updated_at_ms = ts;

        if let Some(m) = guard.members.iter_mut().find(|m| m.name == clean_from) {
            m.last_post_seq = Some(seq);
            m.last_read_seq = seq;
        }

        if clean_from != "coordinator" && tag.as_deref() == Some("done") {
            if let Some(ref mut plan) = guard.plan {
                for task in &mut plan.tasks {
                    if task.member.eq_ignore_ascii_case(&clean_from) {
                        task.done = true;
                    }
                }
            }
        }

        if clean_from == "coordinator" && tag.as_deref() == Some("done") && mentions.is_empty() {
            guard.active = false;
            for m in &mut guard.members {
                if matches!(m.state, FlockMemberState::Waiting | FlockMemberState::Working) {
                    m.state = FlockMemberState::Completed;
                }
            }
            for c in &guard.worker_cancels {
                c.store(true, Ordering::SeqCst);
            }
        }

        emit_snapshot(&guard, app);
        self.cvar.notify_all();
        Ok(post)
    }

    pub fn read_board(&self, reader: &str, since: usize) -> (Vec<FlockBoardPost>, usize) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let head = guard.posts.len();
        let clean_reader = reader.trim().to_ascii_lowercase();
        if let Some(m) = guard.members.iter_mut().find(|m| m.name == clean_reader) {
            m.last_read_seq = head;
        }
        let posts = guard
            .posts
            .iter()
            .filter(|p| p.seq > since)
            .cloned()
            .collect();
        (posts, head)
    }

    pub fn set_member_state(
        &self,
        name: &str,
        state: FlockMemberState,
        app: Option<&tauri::AppHandle>,
    ) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let clean = name.trim().to_ascii_lowercase();
        if let Some(m) = guard.members.iter_mut().find(|m| m.name == clean) {
            if m.state != FlockMemberState::Killed {
                m.state = state;
                guard.updated_at_ms = now_ms();
                emit_snapshot(&guard, app);
                self.cvar.notify_all();
            }
        }
    }

    pub fn set_member_model(
        &self,
        name: &str,
        model: Option<String>,
        app: Option<&tauri::AppHandle>,
    ) -> Result<(), String> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let clean = name.trim().to_ascii_lowercase();
        let Some(m) = guard.members.iter_mut().find(|m| m.name == clean) else {
            return Err(format!("Worker '{}' not found.", name));
        };
        m.model_override = model;
        guard.updated_at_ms = now_ms();
        emit_snapshot(&guard, app);
        self.cvar.notify_all();
        Ok(())
    }

    pub fn get_member_model(&self, name: &str) -> Option<String> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let clean = name.trim().to_ascii_lowercase();
        guard
            .members
            .iter()
            .find(|m| m.name == clean)
            .and_then(|m| m.model_override.clone())
    }

    pub fn kill_member(
        &self,
        name: &str,
        app: Option<&tauri::AppHandle>,
    ) -> Result<String, String> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let clean = name.trim().to_ascii_lowercase();
        let Some(m) = guard.members.iter_mut().find(|m| m.name == clean) else {
            return Err(format!("Worker '{}' not found.", name));
        };
        m.state = FlockMemberState::Killed;
        let sub_id = m.subagent_id.clone();
        guard.updated_at_ms = now_ms();
        let _ = global_subagent_manager().stop(&sub_id);
        emit_snapshot(&guard, app);
        self.cvar.notify_all();
        Ok(sub_id)
    }

    pub fn wait_for_board(
        &self,
        member_name: &str,
        since: usize,
        mentions_only: bool,
        timeout_secs: u64,
        cancel: &AtomicBool,
        app: Option<&tauri::AppHandle>,
    ) -> WaitOutcome {
        let clean_name = member_name.trim().to_ascii_lowercase();
        {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(m) = guard.members.iter_mut().find(|m| m.name == clean_name) {
                if m.state == FlockMemberState::Killed {
                    return WaitOutcome::Killed;
                }
                m.state = FlockMemberState::Waiting;
                m.wait_since = since;
                m.mentions_only = mentions_only;
                guard.updated_at_ms = now_ms();
                emit_snapshot(&guard, app);
                self.cvar.notify_all();
            }
        }

        let started = Instant::now();
        let mut stall_since: Option<Instant> = None;
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());

        loop {
            if cancel.load(Ordering::SeqCst) {
                return WaitOutcome::Cancelled;
            }
            if let Some(m) = guard.members.iter().find(|m| m.name == clean_name) {
                if m.state == FlockMemberState::Killed {
                    return WaitOutcome::Killed;
                }
            }
            if clean_name != "coordinator" && !guard.active {
                return WaitOutcome::Cancelled;
            }

            let matching: Vec<FlockBoardPost> = guard
                .posts
                .iter()
                .filter(|p| {
                    p.seq > since
                        && (!mentions_only
                            || p.mentions.iter().any(|m| m == &clean_name || m == "all"))
                })
                .cloned()
                .collect();

            if !matching.is_empty() {
                let head = guard.posts.len();
                if let Some(m) = guard.members.iter_mut().find(|m| m.name == clean_name) {
                    if m.state != FlockMemberState::Killed {
                        m.state = FlockMemberState::Working;
                        m.last_read_seq = head;
                        guard.updated_at_ms = now_ms();
                        emit_snapshot(&guard, app);
                    }
                }
                return WaitOutcome::Messages(matching);
            }

            if clean_name == "coordinator" && guard.active {
                let live_workers: Vec<&FlockMember> = guard
                    .members
                    .iter()
                    .filter(|m| m.state != FlockMemberState::Killed && m.state != FlockMemberState::Completed)
                    .collect();
                let all_idle = !live_workers.is_empty()
                    && live_workers
                        .iter()
                        .all(|m| matches!(m.state, FlockMemberState::Waiting | FlockMemberState::Error));
                if all_idle {
                    let st = stall_since.get_or_insert_with(Instant::now);
                    if st.elapsed() >= Duration::from_millis(3500) {
                        let summary: Vec<String> = live_workers
                            .iter()
                            .map(|m| format!("@{} ({:?})", m.name, m.state))
                            .collect();
                        let head = guard.posts.len();
                        return WaitOutcome::StallNotice(format!(
                            "[stall_notice] All active workers are idle ({}) and board head is #{}. Read recent posts or assign the next step.",
                            summary.join(", "),
                            head
                        ));
                    }
                } else {
                    stall_since = None;
                }
            }

            if timeout_secs > 0 && started.elapsed() >= Duration::from_secs(timeout_secs) {
                return WaitOutcome::Messages(Vec::new());
            }

            let (next_guard, _) = self
                .cvar
                .wait_timeout(guard, Duration::from_millis(120))
                .unwrap_or_else(|e| e.into_inner());
            guard = next_guard;
        }
    }

    pub fn check_file_ownership(&self, subagent_id: &str, rel_path: &str) -> Result<(), String> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(member) = guard.members.iter().find(|m| m.subagent_id == subagent_id) else {
            return Ok(());
        };
        if member.access == SubagentAccess::ReadOnly {
            return Err(format!(
                "Ownership violation: @{} has read_only access and cannot modify '{}'.",
                member.name, rel_path
            ));
        }
        if member.owned_paths.is_empty() {
            return Ok(());
        }

        let norm = rel_path.replace('\\', "/");
        let norm = norm.trim_start_matches("./");
        let mut builder = GlobSetBuilder::new();
        for pat in &member.owned_paths {
            let p = pat.trim().replace('\\', "/");
            let p = p.trim_start_matches("./");
            if p.ends_with('/') {
                if let Ok(g) = Glob::new(&format!("{}**", p)) {
                    builder.add(g);
                }
            } else {
                if let Ok(g) = Glob::new(p) {
                    builder.add(g);
                }
                if !p.contains('*') {
                    if let Ok(g) = Glob::new(&format!("{}/**", p.trim_end_matches('/'))) {
                        builder.add(g);
                    }
                }
            }
        }
        let Ok(set) = builder.build() else {
            return Ok(());
        };
        if set.is_match(norm) {
            return Ok(());
        }
        Err(format!(
            "Ownership violation: '{}' is outside your owned_paths ({:?}). Post a request on the board via post_message mentioning the file owner instead of editing it directly.",
            norm, member.owned_paths
        ))
    }

    pub fn is_active(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.active
    }

    pub fn get_snapshot(&self) -> Option<FlockSnapshot> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.snapshot()
    }

    pub fn get_member_subagent_ids(&self) -> Vec<String> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.members.iter().map(|m| m.subagent_id.clone()).collect()
    }

    pub fn stop_all(&self, app: Option<&tauri::AppHandle>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.active = false;
        for c in &guard.worker_cancels {
            c.store(true, Ordering::SeqCst);
        }
        for m in &mut guard.members {
            let _ = global_subagent_manager().stop(&m.subagent_id);
            if matches!(m.state, FlockMemberState::Waiting | FlockMemberState::Working) {
                m.state = FlockMemberState::Completed;
            }
        }
        guard.updated_at_ms = now_ms();
        emit_snapshot(&guard, app);
        self.cvar.notify_all();
    }

    pub fn clear(&self, app: Option<&tauri::AppHandle>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        for c in &guard.worker_cancels {
            c.store(true, Ordering::SeqCst);
        }
        for m in &guard.members {
            let _ = global_subagent_manager().stop(&m.subagent_id);
        }
        *guard = FlockInner::empty();
        emit_snapshot(&guard, app);
        self.cvar.notify_all();
    }
}
