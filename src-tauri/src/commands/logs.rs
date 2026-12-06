use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, State};

use crate::commands::engine::EngineState;
use crate::commands::hardware;

const MAX_LOG_ENTRIES: usize = 1500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: u64,
    pub timestamp: String,
    pub level: String,
    pub source: String,
    pub message: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticReportPayload {
    pub file_path: String,
    pub file_name: String,
    pub content: String,
}

static LOG_BUFFER: OnceLock<Mutex<VecDeque<LogEntry>>> = OnceLock::new();
static NEXT_LOG_ID: AtomicU64 = AtomicU64::new(1);

fn buffer() -> &'static Mutex<VecDeque<LogEntry>> {
    LOG_BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_LOG_ENTRIES)))
}

fn logs_dir() -> PathBuf {
    let base = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(".smills").join("logs")
}

#[cfg(windows)]
fn local_time_parts() -> (u16, u16, u16, u16, u16, u16, u16) {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    (
        st.wYear,
        st.wMonth,
        st.wDay,
        st.wHour,
        st.wMinute,
        st.wSecond,
        st.wMilliseconds,
    )
}

#[cfg(unix)]
fn local_time_parts() -> (u16, u16, u16, u16, u16, u16, u16) {
    use std::ffi::{c_char, c_int, c_long};

    #[repr(C)]
    struct Tm {
        tm_sec: c_int,
        tm_min: c_int,
        tm_hour: c_int,
        tm_mday: c_int,
        tm_mon: c_int,
        tm_year: c_int,
        tm_wday: c_int,
        tm_yday: c_int,
        tm_isdst: c_int,
        tm_gmtoff: c_long,
        tm_zone: *const c_char,
    }

    extern "C" {
        fn localtime_r(timep: *const c_long, result: *mut Tm) -> *mut Tm;
    }

    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs() as c_long;
    let ms = dur.subsec_millis() as u16;
    let mut tm: Tm = unsafe { std::mem::zeroed() };
    let ptr = unsafe { localtime_r(&secs, &mut tm) };
    if ptr.is_null() {
        let s = (dur.as_secs() % 60) as u16;
        let m = ((dur.as_secs() / 60) % 60) as u16;
        let h = ((dur.as_secs() / 3600) % 24) as u16;
        return (1970, 1, 1, h, m, s, ms);
    }
    (
        (tm.tm_year + 1900) as u16,
        (tm.tm_mon + 1) as u16,
        tm.tm_mday as u16,
        tm.tm_hour as u16,
        tm.tm_min as u16,
        tm.tm_sec as u16,
        ms,
    )
}

fn now_timestamp() -> String {
    let (_, _, _, h, m, s, ms) = local_time_parts();
    format!("{:02}:{:02}:{:02}.{:03}", h, m, s, ms)
}

fn now_datetime() -> String {
    let (y, mo, d, h, m, s, ms) = local_time_parts();
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}", y, mo, d, h, m, s, ms)
}

fn session_log_path() -> PathBuf {
    logs_dir().join("smills-session.log")
}

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.'
}

fn scrub_prefix_token(input: &str, prefix: &str, min_tail: usize) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < input.len() {
        if input[i..].starts_with(prefix) {
            let start = i + prefix.len();
            let mut end = start;
            while end < bytes.len() && is_token_char(bytes[end]) {
                end += 1;
            }
            if end - start >= min_tail {
                out.push_str("[REDACTED]");
                i = end;
                continue;
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn scrub_bearer(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < input.len() {
        if input[i..].starts_with("Bearer ") || input[i..].starts_with("bearer ") {
            let mut start = i + 7;
            while start < bytes.len() && bytes[start] == b' ' {
                start += 1;
            }
            let mut end = start;
            while end < bytes.len() && is_token_char(bytes[end]) {
                end += 1;
            }
            if end > start {
                out.push_str(&input[i..i + 7]);
                out.push_str("[REDACTED]");
                i = end;
                continue;
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn scrub_api_key_kv(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < input.len() {
        if input[i..].len() >= 7 && input[i..].to_ascii_lowercase().starts_with("api_key") {
            let mut j = i + 7;
            while j < bytes.len()
                && (bytes[j] == b'"'
                    || bytes[j] == b'\''
                    || bytes[j] == b' '
                    || bytes[j] == b':'
                    || bytes[j] == b'=')
            {
                j += 1;
            }
            let mut end = j;
            while end < bytes.len() && is_token_char(bytes[end]) {
                end += 1;
            }
            if j > i + 7 && end > j {
                out.push_str(&input[i..j]);
                out.push_str("[REDACTED]");
                i = end;
                continue;
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

pub fn redact_secrets(input: &str) -> String {
    let s = scrub_prefix_token(input, "sk-", 12);
    let s = scrub_prefix_token(&s, "gsk_", 12);
    let s = scrub_prefix_token(&s, "AIza", 12);
    let s = scrub_bearer(&s);
    scrub_api_key_kv(&s)
}

pub fn push_log(
    app: Option<&AppHandle>,
    level: &str,
    source: &str,
    message: impl Into<String>,
    detail: Option<String>,
) {
    let clean_msg = redact_secrets(&message.into());
    let clean_detail = detail.map(|d| redact_secrets(&d));
    let timestamp = now_timestamp();
    let entry = LogEntry {
        id: NEXT_LOG_ID.fetch_add(1, Ordering::Relaxed),
        timestamp: timestamp.clone(),
        level: level.to_string(),
        source: source.to_string(),
        message: clean_msg.clone(),
        detail: clean_detail.clone(),
    };

    if let Ok(mut buf) = buffer().lock() {
        if buf.len() >= MAX_LOG_ENTRIES {
            buf.pop_front();
        }
        buf.push_back(entry.clone());
    }

    let dir = logs_dir();
    if fs::create_dir_all(&dir).is_ok() {
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(session_log_path())
        {
            let _ = writeln!(
                file,
                "[{}] [{}] [{}] {}",
                timestamp,
                entry.level.to_uppercase(),
                entry.source,
                clean_msg
            );
            if let Some(ref d) = clean_detail {
                let _ = writeln!(file, "  DETAIL: {}", d);
            }
        }
    }

    if let Some(handle) = app {
        let _ = handle.emit("smills-log-entry", &entry);
    }
}

#[tauri::command]
pub fn get_logs() -> Vec<LogEntry> {
    buffer()
        .lock()
        .map(|b| b.iter().cloned().collect())
        .unwrap_or_default()
}

#[tauri::command]
pub fn clear_logs() -> Result<(), String> {
    if let Ok(mut buf) = buffer().lock() {
        buf.clear();
    }
    let path = session_log_path();
    if path.exists() {
        fs::write(&path, "").map_err(|e| format!("Failed to clear log file: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
pub fn push_client_log(
    app: AppHandle,
    level: String,
    source: String,
    message: String,
    detail: Option<String>,
) {
    push_log(Some(&app), &level, &source, message, detail);
}

#[tauri::command]
pub fn open_logs_dir(app: AppHandle) -> Result<(), String> {
    let dir = logs_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create logs directory: {}", e))?;
    let path_str = dir.to_string_lossy().to_string();
    tauri_plugin_opener::open_path(&path_str, None::<&str>)
        .map_err(|e| format!("Failed to open logs folder: {}", e))?;
    let _ = app;
    Ok(())
}

#[tauri::command]
pub async fn generate_diagnostic_report(
    _app: AppHandle,
    engine_state: State<'_, EngineState>,
) -> Result<DiagnosticReportPayload, String> {
    let hw = hardware::collect_hardware_info();
    let engine_running = engine_state
        .child
        .lock()
        .ok()
        .map(|g| g.is_some())
        .unwrap_or(false);
    let running_model = engine_state
        .model
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| "None".to_string());
    let engine_port = engine_state
        .port
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|p| p.to_string())
        .unwrap_or_else(|| "N/A".to_string());
    let engine_ctx = engine_state.get_ctx();

    let entries = get_logs();
    let error_warns: Vec<&LogEntry> = entries
        .iter()
        .filter(|e| e.level == "error" || e.level == "warn")
        .collect();

    let mut report = String::new();
    report.push_str("=== SMILLS DIAGNOSTIC REPORT ===\n");
    report.push_str(&format!("Generated: {}\n", now_datetime()));
    report.push_str(&format!("Smills Version: {}\n", env!("CARGO_PKG_VERSION")));
    report.push_str(&format!(
        "OS: {} ({})\n",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    report.push_str("\n[HARDWARE]\n");
    report.push_str(&format!(
        "CPU: {} ({} cores, {} MHz, arch: {})\n",
        hw.cpu_name, hw.cpu_cores, hw.cpu_frequency_mhz, hw.cpu_arch
    ));
    report.push_str(&format!(
        "CPU Features: {}\n",
        if hw.cpu_features.is_empty() {
            "None".to_string()
        } else {
            hw.cpu_features.join(", ")
        }
    ));
    report.push_str(&format!(
        "RAM: {} MB used / {} MB total ({} MB free)\n",
        hw.used_ram_mb, hw.total_ram_mb, hw.available_ram_mb
    ));
    report.push_str(&format!(
        "Disk ({}): {:.1} GB used / {:.1} GB total ({:.1} GB free)\n",
        hw.disk_mount, hw.disk_used_gb, hw.disk_total_gb, hw.disk_free_gb
    ));
    report.push_str(&format!(
        "GPU: {} (VRAM: {} MB, Backend: {}, Compute Cap: {}, CUDA Driver: {})\n",
        hw.gpu_name,
        hw.gpu_vram_mb,
        if hw.gpu_backend.is_empty() {
            "None"
        } else {
            &hw.gpu_backend
        },
        hw.compute_cap
            .map(|v| format!("{:.1}", v))
            .unwrap_or_else(|| "N/A".to_string()),
        hw.cuda_driver_version
            .map(|v| format!("{:.1}", v))
            .unwrap_or_else(|| "N/A".to_string())
    ));

    report.push_str("\n[LOCAL ENGINE]\n");
    report.push_str(&format!("Status: {}\n", if engine_running { "Running" } else { "Idle" }));
    report.push_str(&format!("Model: {}\n", running_model));
    report.push_str(&format!("Port: {}\n", engine_port));
    report.push_str(&format!("Context Size: {}\n", engine_ctx));

    report.push_str(&format!(
        "\n[RECENT ERRORS & WARNINGS] ({})\n",
        error_warns.len()
    ));
    if error_warns.is_empty() {
        report.push_str("No errors or warnings recorded in this session.\n");
    } else {
        for e in error_warns {
            report.push_str(&format!(
                "[{}] [{}] [{}] {}\n",
                e.timestamp,
                e.level.to_uppercase(),
                e.source,
                e.message
            ));
            if let Some(ref d) = e.detail {
                report.push_str(&format!("  DETAIL: {}\n", d));
            }
        }
    }

    report.push_str(&format!("\n[SESSION LOGS] ({})\n", entries.len()));
    for e in &entries {
        report.push_str(&format!(
            "[{}] [{}] [{}] {}\n",
            e.timestamp,
            e.level.to_uppercase(),
            e.source,
            e.message
        ));
        if let Some(ref d) = e.detail {
            report.push_str(&format!("  DETAIL: {}\n", d));
        }
    }

    let safe_report = redact_secrets(&report);
    let ts_file = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let file_name = format!("smills-diagnostic-report-{}.txt", ts_file);
    let dir = logs_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create logs directory: {}", e))?;
    let file_path = dir.join(&file_name);
    fs::write(&file_path, &safe_report)
        .map_err(|e| format!("Failed to write diagnostic report: {}", e))?;

    Ok(DiagnosticReportPayload {
        file_path: file_path.to_string_lossy().to_string(),
        file_name,
        content: safe_report,
    })
}

#[cfg(test)]
mod tests {
    use super::redact_secrets;

    #[test]
    fn redact_secrets_scrubs_tokens() {
        let raw = "key=sk-1234567890abcdef groq=gsk_abcdef1234567890 google=AIzaSyD1234567890abcd auth=Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig";
        let scrubbed = redact_secrets(raw);
        assert!(!scrubbed.contains("sk-1234567890abcdef"));
        assert!(!scrubbed.contains("gsk_abcdef1234567890"));
        assert!(!scrubbed.contains("AIzaSyD1234567890abcd"));
        assert!(!scrubbed.contains("eyJhbGciOiJIUzI1NiJ9.payload.sig"));
        assert!(scrubbed.contains("[REDACTED]"));
    }
}
