
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AskUserOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AskUserAnswer {
    pub skipped: bool,
    #[serde(default)]
    pub selected_index: Option<usize>,
    #[serde(default)]
    pub selected_label: Option<String>,
    #[serde(default)]
    pub custom_text: Option<String>,
}

#[derive(Default)]
pub struct InteractionManager {
    pending: Mutex<HashMap<String, mpsc::Sender<AskUserAnswer>>>,
}

static GLOBAL_INTERACTION_MANAGER: OnceLock<InteractionManager> = OnceLock::new();

pub fn global_interaction_manager() -> &'static InteractionManager {
    GLOBAL_INTERACTION_MANAGER.get_or_init(InteractionManager::default)
}

impl InteractionManager {
    pub fn register(&self, request_id: String) -> mpsc::Receiver<AskUserAnswer> {
        let (tx, rx) = mpsc::channel();
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(request_id, tx);
        rx
    }

    pub fn resolve(&self, request_id: &str, answer: AskUserAnswer) -> Result<(), String> {
        let tx_opt = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(request_id);

        match tx_opt {
            Some(tx) => tx
                .send(answer)
                .map_err(|_| "Agent is no longer waiting for this question.".to_string()),
            None => Err("No active question found for this request_id.".to_string()),
        }
    }

    pub fn remove(&self, request_id: &str) {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(request_id);
    }

    pub fn cancel_all(&self) {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    pub fn wait_for_answer(
        &self,
        request_id: &str,
        rx: mpsc::Receiver<AskUserAnswer>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<AskUserAnswer, String> {
        loop {
            if cancel.load(Ordering::SeqCst) {
                self.remove(request_id);
                return Err("Cancelled by user".to_string());
            }
            match rx.recv_timeout(Duration::from_millis(60)) {
                Ok(ans) => return Ok(ans),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.remove(request_id);
                    return Err("Cancelled by user".to_string());
                }
            }
        }
    }
}
