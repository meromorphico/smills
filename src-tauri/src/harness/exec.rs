
use regex::Regex;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::file_state::{safe_resolve, save_artifact};

const MAX_INLINE_OUTPUT_CHARS: usize = 12_000;
const MAX_BG_BUFFER_BYTES: usize = 256_000;
const MAX_TRACKED_BG_PROCS: usize = 16;

const SCRUBBED_ENV_KEYS: &[&str] = &[
    "OPENROUTER_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GROQ_API_KEY",
    "TAVILY_API_KEY",
    "EXA_API_KEY",
    "SERPER_API_KEY",
    "JINA_API_KEY",
    "HF_TOKEN",
    "HUGGING_FACE_HUB_TOKEN",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "GITHUB_TOKEN",
    "GH_TOKEN",
];

pub fn strip_ansi(input: &str) -> String {
    static ANSI_CSI_RE: OnceLock<Regex> = OnceLock::new();
    static ANSI_OSC_RE: OnceLock<Regex> = OnceLock::new();
    static ANSI_ESC_RE: OnceLock<Regex> = OnceLock::new();
    static STRAY_SGR_RE: OnceLock<Regex> = OnceLock::new();

    let csi = ANSI_CSI_RE.get_or_init(|| Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]").unwrap());
    let osc = ANSI_OSC_RE.get_or_init(|| Regex::new(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)").unwrap());
    let esc = ANSI_ESC_RE.get_or_init(|| Regex::new(r"\x1b[@-Z\\-_]").unwrap());
    let stray = STRAY_SGR_RE.get_or_init(|| Regex::new(r"0?\[[0-9;]*m").unwrap());

    let s = csi.replace_all(input, "");
    let s = osc.replace_all(&s, "");
    let s = esc.replace_all(&s, "");
    let s = stray.replace_all(&s, "");
    s.chars()
        .filter(|&c| c != '\x1b' && c != '\x07' && c != '\x08')
        .collect()
}

#[cfg(windows)]
struct ProcessTreeGuard {
    job_handle: usize,
    pid: u32,
    temp_script: Option<PathBuf>,
}

#[cfg(windows)]
impl ProcessTreeGuard {
    fn attach(child: &Child, temp_script: Option<PathBuf>) -> Self {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };

        let pid = child.id();
        let mut job_raw: usize = 0;
        unsafe {
            let job: HANDLE = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if !job.is_null() {
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok_set = SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const std::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if ok_set != 0 {
                    let proc_handle = child.as_raw_handle() as HANDLE;
                    if AssignProcessToJobObject(job, proc_handle) != 0 {
                        job_raw = job as usize;
                    } else {
                        CloseHandle(job);
                    }
                } else {
                    CloseHandle(job);
                }
            }
        }
        Self { job_handle: job_raw, pid, temp_script }
    }

    fn kill_tree(&mut self) {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;

        if self.job_handle != 0 {
            unsafe {
                let job = self.job_handle as HANDLE;
                let _ = TerminateJobObject(job, 1);
                let _ = CloseHandle(job);
            }
            self.job_handle = 0;
        } else if self.pid > 0 {
            let mut killer = Command::new("taskkill");
            killer.args(["/F", "/T", "/PID", &self.pid.to_string()]);
            killer.creation_flags(0x08000000);
            let _ = killer.stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
    }
}

#[cfg(windows)]
impl Drop for ProcessTreeGuard {
    fn drop(&mut self) {
        if self.job_handle != 0 {
            use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
            unsafe {
                let _ = CloseHandle(self.job_handle as HANDLE);
            }
            self.job_handle = 0;
        }
        if let Some(p) = self.temp_script.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(not(windows))]
struct ProcessTreeGuard {
    pid: u32,
}

#[cfg(not(windows))]
impl ProcessTreeGuard {
    fn attach(child: &Child, _temp_script: Option<PathBuf>) -> Self {
        Self { pid: child.id() }
    }

    fn kill_tree(&mut self) {
        if self.pid > 0 {
            let _ = Command::new("kill")
                .args(["-9", &format!("-{}", self.pid)])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

#[cfg(windows)]
fn resolve_windows_shell() -> &'static str {
    static SHELL: OnceLock<String> = OnceLock::new();
    SHELL
        .get_or_init(|| {
            use std::os::windows::process::CommandExt;
            let has_pwsh = Command::new("pwsh")
                .args(["-NoProfile", "-Command", "exit 0"])
                .creation_flags(0x08000000)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if has_pwsh {
                "pwsh".to_string()
            } else {
                "powershell.exe".to_string()
            }
        })
        .as_str()
}

fn configure_common_env(cmd: &mut Command, root: &PathBuf) {
    cmd.current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUNBUFFERED", "1")
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .env("TERM", "dumb");

    for key in SCRUBBED_ENV_KEYS {
        cmd.env_remove(key);
    }
}

fn build_shell_command(root: &PathBuf, command: &str) -> Result<(Command, Option<PathBuf>), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        static SCRIPT_SEQ: AtomicU64 = AtomicU64::new(1);

        let shell = resolve_windows_shell();
        let seq = SCRIPT_SEQ.fetch_add(1, Ordering::Relaxed);
        let script_path = std::env::temp_dir().join(format!(
            "smills_cmd_{}_{}.ps1",
            std::process::id(),
            seq
        ));

        let script_body = format!(
            "$ProgressPreference = 'SilentlyContinue'\r\n\
             $ErrorActionPreference = 'Continue'\r\n\
             $e = [System.Text.UTF8Encoding]::new($false)\r\n\
             $OutputEncoding = [Console]::InputEncoding = [Console]::OutputEncoding = $e\r\n\
             cmd /c chcp 65001 > $null\r\n\
             $PSDefaultParameterValues['Invoke-WebRequest:UseBasicParsing'] = $true\r\n\
             $PSDefaultParameterValues['Invoke-RestMethod:UseBasicParsing'] = $true\r\n\
             {command}\r\n\
             if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }}\r\n\
             if (-not $?) {{ exit 1 }}\r\n"
        );

        let mut bytes = Vec::with_capacity(3 + script_body.len());
        bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        bytes.extend_from_slice(script_body.as_bytes());
        std::fs::write(&script_path, bytes)
            .map_err(|e| format!("Failed to write temp script: {e}"))?;

        let mut c = Command::new(shell);
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
        c.arg(&script_path);
        c.creation_flags(0x08000000);
        configure_common_env(&mut c, root);
        Ok((c, Some(script_path)))
    }

    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        let shell = if std::path::Path::new("/bin/bash").exists() {
            "/bin/bash"
        } else {
            "/bin/sh"
        };
        let mut c = Command::new(shell);
        c.args(["-c", command]);
        unsafe {
            c.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }
        configure_common_env(&mut c, root);
        Ok((c, None))
    }
}

fn spawn_reader_thread<R: Read + Send + 'static>(mut reader: R, tx: mpsc::Sender<String>) {
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut pending: Vec<u8> = Vec::new();
        let mut saw_cr = false;

        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    for &b in &buf[..n] {
                        if b == b'\n' {
                            saw_cr = false;
                            let raw = String::from_utf8_lossy(&pending).to_string();
                            pending.clear();
                            let cleaned = strip_ansi(&raw);
                            let _ = tx.send(format!("{cleaned}\n"));
                        } else if b == b'\r' {
                            saw_cr = true;
                        } else {
                            if saw_cr {

                                pending.clear();
                                saw_cr = false;
                            }
                            pending.push(b);
                        }
                    }
                }
                Err(_) => break,
            }
        }

        if !pending.is_empty() {
            let raw = String::from_utf8_lossy(&pending).to_string();
            let cleaned = strip_ansi(&raw);
            if !cleaned.is_empty() {
                let _ = tx.send(format!("{cleaned}\n"));
            }
        }
    });
}

fn normalize_terminal_output(raw: &str) -> String {
    let trimmed = raw.trim_matches(|c| c == '\r' || c == '\n');
    let mut out = String::with_capacity(trimmed.len());
    let mut consecutive_empty = 0usize;
    for line in trimmed.lines() {
        if line.trim().is_empty() {
            consecutive_empty += 1;
            if consecutive_empty <= 1 {
                out.push('\n');
            }
        } else {
            consecutive_empty = 0;
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line.trim_end());
        }
    }
    out
}

fn format_head_tail(combined: &str, max_chars: usize) -> String {
    let total_chars = combined.chars().count();
    if total_chars <= max_chars {
        return combined.to_string();
    }
    let head_keep = max_chars / 3;
    let tail_keep = max_chars - head_keep;
    let head: String = combined.chars().take(head_keep).collect();
    let tail: String = combined
        .chars()
        .skip(total_chars.saturating_sub(tail_keep))
        .collect();
    format!(
        "{}\n\n... [{} characters omitted from middle] ...\n\n{}",
        head.trim_end(),
        total_chars.saturating_sub(head_keep + tail_keep),
        tail.trim_start()
    )
}

struct OutputBuffer {
    text: String,
    read_cursor: usize,
}

impl OutputBuffer {
    fn new() -> Self {
        Self {
            text: String::new(),
            read_cursor: 0,
        }
    }

    fn push(&mut self, chunk: &str) {
        self.text.push_str(chunk);
        if self.text.len() > MAX_BG_BUFFER_BYTES {
            let mut drop_at = self.text.len() - (MAX_BG_BUFFER_BYTES * 3 / 4);
            while drop_at < self.text.len() && !self.text.is_char_boundary(drop_at) {
                drop_at += 1;
            }
            self.text.drain(..drop_at);
            self.read_cursor = self.read_cursor.saturating_sub(drop_at);
        }
    }

    fn take_unread(&mut self) -> String {
        let start = self.read_cursor.min(self.text.len());
        let out = self.text[start..].to_string();
        self.read_cursor = self.text.len();
        out
    }

    fn tail_lines(&self, n: usize) -> String {
        let lines: Vec<&str> = self.text.lines().collect();
        let start = lines.len().saturating_sub(n);
        lines[start..].join("\n")
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct BackgroundProcessInfo {
    pub id: String,
    pub command: String,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub uptime_secs: u64,
    pub detected_url: Option<String>,
}

fn detect_localhost_url(text: &str) -> Option<String> {
    static URL_RE: OnceLock<Regex> = OnceLock::new();
    static PORT_RE: OnceLock<Regex> = OnceLock::new();

    let url_re = URL_RE.get_or_init(|| {
        Regex::new(r"https?://(?:localhost|127\.0\.0\.1|\[::1\]):\d{2,5}(?:/[^\s\)\]\x22\x27]*)?").unwrap()
    });
    if let Some(m) = url_re.find(text) {
        return Some(m.as_str().to_string());
    }

    let port_re = PORT_RE.get_or_init(|| Regex::new(r"(?i)port\s+(\d{2,5})").unwrap());
    if let Some(cap) = port_re.captures(text) {
        return Some(format!("http://localhost:{}", &cap[1]));
    }
    None
}

pub struct ManagedProcess {
    pub id: String,
    pub command: String,
    pub started_at: Instant,
    output: Mutex<OutputBuffer>,
    exit_code: Mutex<Option<i32>>,
    finished: AtomicBool,
    kill_tx: Mutex<Option<mpsc::Sender<()>>>,
}

pub fn is_blocking_server_command(command: &str) -> bool {
    let low = command.trim().to_ascii_lowercase();
    if low.is_empty() || low.contains("--help") || low.contains("--version") || low.contains(" -h") {
        return false;
    }
    let finite_markers = ["vite build", "next build", "nuxt build", "astro build", "npm run build", "cargo build", "cargo check"];
    if finite_markers.iter().any(|m| low.contains(m)) && !low.contains("http.server") {
        return false;
    }
    let daemon_patterns = [
        "http.server",
        "simplehttpserver",
        "npm run dev",
        "npm run preview",
        "pnpm dev",
        "pnpm run dev",
        "yarn dev",
        "bun run dev",
        "next dev",
        "nuxt dev",
        "astro dev",
        "uvicorn ",
        "flask run",
        "live-server",
        "http-server",
        "npx serve",
        "trunk serve",
    ];
    if daemon_patterns.iter().any(|p| low.contains(p)) {
        return true;
    }
    let tokens: Vec<&str> = low.split_whitespace().collect();
    if tokens.first().copied() == Some("vite")
        && !tokens.iter().any(|t| matches!(*t, "build" | "optimize" | "preview"))
    {
        return true;
    }
    false
}

fn has_server_ready_banner(text: &str) -> bool {
    if detect_localhost_url(text).is_some() {
        return true;
    }
    let low = text.to_ascii_lowercase();
    [
        "serving http on",
        "listening on ",
        "started server on",
        "running on http",
        "uvicorn running on",
        "development server at",
        "local:   http",
        "available on:",
    ]
    .iter()
    .any(|m| low.contains(m))
}

pub struct ProcessManager {
    next_id: AtomicU64,
    procs: Mutex<HashMap<String, Arc<ManagedProcess>>>,
}

impl ProcessManager {
    fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            procs: Mutex::new(HashMap::new()),
        }
    }

    pub fn adopt_running_child(
        &self,
        command: String,
        mut child: Child,
        mut tree_guard: ProcessTreeGuard,
        out_rx: mpsc::Receiver<String>,
        existing_output: String,
    ) -> String {
        let (kill_tx, kill_rx) = mpsc::channel::<()>();
        let proc_id = format!("proc_{}", self.next_id.fetch_add(1, Ordering::SeqCst));
        let mut init_buf = OutputBuffer::new();
        init_buf.push(&existing_output);
        init_buf.read_cursor = init_buf.text.len();

        let managed = Arc::new(ManagedProcess {
            id: proc_id.clone(),
            command: command.clone(),
            started_at: Instant::now(),
            output: Mutex::new(init_buf),
            exit_code: Mutex::new(None),
            finished: AtomicBool::new(false),
            kill_tx: Mutex::new(Some(kill_tx)),
        });

        {
            let mut guard = self.procs.lock().unwrap_or_else(|e| e.into_inner());
            guard.retain(|_, p| {
                !(p.finished.load(Ordering::Relaxed)
                    && p.started_at.elapsed() > Duration::from_secs(600))
            });
            if guard.len() >= MAX_TRACKED_BG_PROCS {
                if let Some(oldest_done) = guard
                    .iter()
                    .filter(|(_, p)| p.finished.load(Ordering::Relaxed))
                    .min_by_key(|(_, p)| p.started_at)
                    .map(|(k, _)| k.clone())
                {
                    guard.remove(&oldest_done);
                }
            }
            guard.insert(proc_id.clone(), managed.clone());
        }

        let managed_bg = managed.clone();
        std::thread::spawn(move || {
            loop {
                while let Ok(chunk) = out_rx.try_recv() {
                    managed_bg
                        .output
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(&chunk);
                }
                if kill_rx.try_recv().is_ok() {
                    tree_guard.kill_tree();
                    let _ = child.kill();
                    let _ = child.wait();
                    *managed_bg.exit_code.lock().unwrap_or_else(|e| e.into_inner()) = Some(-1);
                    managed_bg.finished.store(true, Ordering::SeqCst);
                    break;
                }
                match child.try_wait() {
                    Ok(Some(status)) => {
                        let drain_until = Instant::now() + Duration::from_millis(120);
                        while Instant::now() < drain_until {
                            match out_rx.recv_timeout(Duration::from_millis(20)) {
                                Ok(chunk) => managed_bg
                                    .output
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .push(&chunk),
                                Err(_) => break,
                            }
                        }
                        *managed_bg.exit_code.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(status.code().unwrap_or(-1));
                        managed_bg.finished.store(true, Ordering::SeqCst);
                        break;
                    }
                    Ok(None) => {
                        if let Ok(chunk) = out_rx.recv_timeout(Duration::from_millis(50)) {
                            managed_bg
                                .output
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push(&chunk);
                        }
                    }
                    Err(_) => {
                        managed_bg.finished.store(true, Ordering::SeqCst);
                        break;
                    }
                }
            }
        });

        let norm = normalize_terminal_output(&existing_output);
        let url_note = detect_localhost_url(&norm)
            .or_else(|| detect_localhost_url(&command))
            .map(|u| format!(" ({u})"))
            .unwrap_or_default();
        let display = if norm.trim().is_empty() {
            "(no output yet)".to_string()
        } else {
            format_head_tail(&norm, 4000)
        };
        format!(
            "Auto-promoted running server to background process `{proc_id}`{url_note}.\nCommand: {command}\n\nInitial output:\n{display}\n\nServer is live and managed in Background Tasks. Use `read_process` or `stop_process` with process_id=\"{proc_id}\"."
        )
    }

    pub fn spawn_background(
        &self,
        project_root: Option<&str>,
        command: &str,
        wait_ms: u64,
    ) -> String {
        let root = match safe_resolve(project_root, ".") {
            Ok(p) => p,
            Err(e) => return format!("Error: {}", e),
        };
        let trimmed = command.trim();
        if trimmed.is_empty() {
            return "Error: empty command.".to_string();
        }

        let (mut cmd, temp_script) = match build_shell_command(&root, trimmed) {
            Ok(pair) => pair,
            Err(e) => return format!("Error preparing background command '{}': {}", trimmed, e),
        };
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                if let Some(p) = temp_script {
                    let _ = std::fs::remove_file(p);
                }
                return format!("Error starting background command '{}': {}", trimmed, e);
            }
        };

        let mut tree_guard = ProcessTreeGuard::attach(&child, temp_script);
        let (out_tx, out_rx) = mpsc::channel::<String>();
        if let Some(stdout) = child.stdout.take() {
            spawn_reader_thread(stdout, out_tx.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_reader_thread(stderr, out_tx.clone());
        }
        drop(out_tx);

        let (kill_tx, kill_rx) = mpsc::channel::<()>();
        let proc_id = format!("proc_{}", self.next_id.fetch_add(1, Ordering::SeqCst));

        let managed = Arc::new(ManagedProcess {
            id: proc_id.clone(),
            command: trimmed.to_string(),
            started_at: Instant::now(),
            output: Mutex::new(OutputBuffer::new()),
            exit_code: Mutex::new(None),
            finished: AtomicBool::new(false),
            kill_tx: Mutex::new(Some(kill_tx)),
        });

        {
            let mut guard = self.procs.lock().unwrap_or_else(|e| e.into_inner());

            guard.retain(|_, p| {
                !(p.finished.load(Ordering::Relaxed)
                    && p.started_at.elapsed() > Duration::from_secs(600))
            });
            if guard.len() >= MAX_TRACKED_BG_PROCS {
                if let Some(oldest_done) = guard
                    .iter()
                    .filter(|(_, p)| p.finished.load(Ordering::Relaxed))
                    .min_by_key(|(_, p)| p.started_at)
                    .map(|(k, _)| k.clone())
                {
                    guard.remove(&oldest_done);
                }
            }
            guard.insert(proc_id.clone(), managed.clone());
        }

        let managed_bg = managed.clone();
        std::thread::spawn(move || {
            loop {
                while let Ok(chunk) = out_rx.try_recv() {
                    managed_bg
                        .output
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(&chunk);
                }

                if kill_rx.try_recv().is_ok() {
                    tree_guard.kill_tree();
                    let _ = child.kill();
                    let _ = child.wait();
                    *managed_bg.exit_code.lock().unwrap_or_else(|e| e.into_inner()) = Some(-1);
                    managed_bg.finished.store(true, Ordering::SeqCst);
                    break;
                }

                match child.try_wait() {
                    Ok(Some(status)) => {
                        let drain_until = Instant::now() + Duration::from_millis(120);
                        while Instant::now() < drain_until {
                            match out_rx.recv_timeout(Duration::from_millis(20)) {
                                Ok(chunk) => managed_bg
                                    .output
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .push(&chunk),
                                Err(_) => break,
                            }
                        }
                        *managed_bg.exit_code.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(status.code().unwrap_or(-1));
                        managed_bg.finished.store(true, Ordering::SeqCst);
                        break;
                    }
                    Ok(None) => {
                        if let Ok(chunk) = out_rx.recv_timeout(Duration::from_millis(50)) {
                            managed_bg
                                .output
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push(&chunk);
                        }
                    }
                    Err(_) => {
                        managed_bg.finished.store(true, Ordering::SeqCst);
                        break;
                    }
                }
            }
        });

        let wait_clamped = wait_ms.clamp(300, 15_000);
        let wait_deadline = Instant::now() + Duration::from_millis(wait_clamped);
        while Instant::now() < wait_deadline {
            if managed.finished.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(60));
        }

        let initial_out = managed
            .output
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take_unread();
        let norm_initial = normalize_terminal_output(&initial_out);
        let display_out = if norm_initial.trim().is_empty() {
            "(no output yet)".to_string()
        } else {
            format_head_tail(&norm_initial, 4000)
        };

        if managed.finished.load(Ordering::SeqCst) {
            let code = managed
                .exit_code
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .unwrap_or(-1);
            self.procs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&proc_id);
            format!(
                "Background process `{proc_id}` exited immediately with code {code}.\nCommand: {trimmed}\n\n{display_out}"
            )
        } else {
            format!(
                "Started background process `{proc_id}` (running).\nCommand: {trimmed}\n\nInitial output ({wait_clamped}ms):\n{display_out}\n\nUse `read_process` with process_id=\"{proc_id}\" to inspect live logs, or `stop_process` to terminate it cleanly."
            )
        }
    }

    pub fn read_process(&self, process_id: &str, only_new: bool, tail_lines: Option<usize>) -> String {
        let proc_opt = self
            .procs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(process_id.trim())
            .cloned();

        let Some(managed) = proc_opt else {
            return format!(
                "Error: background process '{}' not found (it may have already been stopped).",
                process_id
            );
        };

        let is_done = managed.finished.load(Ordering::SeqCst);
        let code = *managed.exit_code.lock().unwrap_or_else(|e| e.into_inner());
        let uptime_s = managed.started_at.elapsed().as_secs();

        let body = {
            let mut buf = managed.output.lock().unwrap_or_else(|e| e.into_inner());
            if only_new {
                buf.take_unread()
            } else {
                buf.tail_lines(tail_lines.unwrap_or(80).clamp(5, 400))
            }
        };

        let status_str = if is_done {
            format!("exited with code {}", code.unwrap_or(-1))
        } else {
            format!("running ({uptime_s}s)")
        };

        let norm_body = normalize_terminal_output(&body);
        let display = if norm_body.trim().is_empty() {
            if only_new {
                "(no new output since last read)".to_string()
            } else {
                "(no output)".to_string()
            }
        } else {
            format_head_tail(&norm_body, 8000)
        };

        format!(
            "Process `{}` [{}]\nCommand: {}\n\n{}",
            managed.id, status_str, managed.command, display
        )
    }

    pub fn stop_process(&self, process_id: &str) -> String {
        let proc_opt = self
            .procs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(process_id.trim());

        let Some(managed) = proc_opt else {
            return format!("Process '{}' is not running or was already stopped.", process_id);
        };

        if let Some(tx) = managed.kill_tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tx.send(());
        }

        let deadline = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < deadline && !managed.finished.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(40));
        }

        let tail = managed
            .output
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .tail_lines(25);

        if tail.trim().is_empty() {
            format!("Stopped background process `{}` (`{}`).", managed.id, managed.command)
        } else {
            format!(
                "Stopped background process `{}` (`{}`).\nLast output:\n{}",
                managed.id,
                managed.command,
                tail.trim_end()
            )
        }
    }

    pub fn stop_all(&self) {
        let ids: Vec<String> = self
            .procs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect();
        for id in ids {
            let _ = self.stop_process(&id);
        }
    }

    pub fn list_processes(&self) -> Vec<BackgroundProcessInfo> {
        let guard = self.procs.lock().unwrap_or_else(|e| e.into_inner());
        let mut list: Vec<BackgroundProcessInfo> = guard
            .values()
            .map(|p| {
                let buf = p.output.lock().unwrap_or_else(|e| e.into_inner());
                let detected_url = detect_localhost_url(&buf.text)
                    .or_else(|| detect_localhost_url(&p.command));
                BackgroundProcessInfo {
                    id: p.id.clone(),
                    command: p.command.clone(),
                    running: !p.finished.load(Ordering::SeqCst),
                    exit_code: *p.exit_code.lock().unwrap_or_else(|e| e.into_inner()),
                    uptime_secs: p.started_at.elapsed().as_secs(),
                    detected_url,
                }
            })
            .collect();
        list.sort_by(|a, b| a.id.cmp(&b.id));
        list
    }
}

static GLOBAL_PROCESS_MANAGER: OnceLock<ProcessManager> = OnceLock::new();

pub fn global_process_manager() -> &'static ProcessManager {
    GLOBAL_PROCESS_MANAGER.get_or_init(ProcessManager::new)
}

pub fn run_command_foreground<F>(
    project_root: Option<&str>,
    command: &str,
    timeout_secs: Option<u64>,
    cancel: Option<&Arc<AtomicBool>>,
    mut on_chunk: F,
) -> String
where
    F: FnMut(&str),
{
    let root = match safe_resolve(project_root, ".") {
        Ok(p) => p,
        Err(e) => return format!("Error: {}", e),
    };

    let trimmed = command.trim();
    if trimmed.is_empty() {
        return "Error: empty command.".to_string();
    }

    let (mut cmd, temp_script) = match build_shell_command(&root, trimmed) {
        Ok(pair) => pair,
        Err(e) => return format!("Error preparing command '{}': {}", trimmed, e),
    };
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            if let Some(p) = temp_script {
                let _ = std::fs::remove_file(p);
            }
            return format!("Error executing command '{}': {}", trimmed, e);
        }
    };

    let mut tree_guard = ProcessTreeGuard::attach(&child, temp_script);

    let (tx, rx) = mpsc::channel::<String>();
    if let Some(stdout) = child.stdout.take() {
        spawn_reader_thread(stdout, tx.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_reader_thread(stderr, tx.clone());
    }
    drop(tx);

    let mut combined = String::new();
    let idle_timeout = Duration::from_secs(timeout_secs.unwrap_or(120).clamp(15, 300));
    let hard_deadline = Instant::now() + Duration::from_secs(600);
    let mut last_activity = Instant::now();
    let mut exit_code: Option<i32> = None;
    let mut timed_out = false;
    let mut cancelled = false;

    loop {
        while let Ok(chunk) = rx.try_recv() {
            last_activity = Instant::now();
            on_chunk(&chunk);
            if combined.len() < 400_000 {
                combined.push_str(&chunk);
            }
        }

        if let Some(flag) = cancel {
            if flag.load(Ordering::SeqCst) {
                tree_guard.kill_tree();
                let _ = child.kill();
                cancelled = true;
                break;
            }
        }

        match child.try_wait() {
            Ok(Some(status)) => {
                exit_code = Some(status.code().unwrap_or(-1));
                break;
            }
            Ok(None) => {
                let now = Instant::now();
                if has_server_ready_banner(&combined)
                    && now.duration_since(last_activity) >= Duration::from_millis(2200)
                {
                    return global_process_manager().adopt_running_child(
                        trimmed.to_string(),
                        child,
                        tree_guard,
                        rx,
                        combined,
                    );
                }
                if now >= hard_deadline || now.duration_since(last_activity) >= idle_timeout {
                    tree_guard.kill_tree();
                    let _ = child.kill();
                    timed_out = true;
                    break;
                }
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(chunk) => {
                        last_activity = Instant::now();
                        on_chunk(&chunk);
                        if combined.len() < 400_000 {
                            combined.push_str(&chunk);
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) | Err(mpsc::RecvTimeoutError::Disconnected) => {}
                }
            }
            Err(_) => break,
        }
    }

    let drain_end = Instant::now() + Duration::from_millis(120);
    while Instant::now() < drain_end {
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(chunk) => {
                on_chunk(&chunk);
                if combined.len() < 400_000 {
                    combined.push_str(&chunk);
                }
            }
            Err(_) => break,
        }
    }

    if cancelled {
        return "Exit code: -1 (Cancelled by user)".to_string();
    }

    let trimmed_out = normalize_terminal_output(&combined);
    let display_body = if trimmed_out.is_empty() {
        "(Command executed with no output)".to_string()
    } else if trimmed_out.chars().count() > MAX_INLINE_OUTPUT_CHARS {
        let preview = format_head_tail(&trimmed_out, 8_000);
        if let Some(art_path) = save_artifact("cmd", &trimmed_out) {
            format!(
                "{preview}\n\n[Full output ({} chars) saved to artifact: {} — inspect slices via `read_file` if needed.]",
                trimmed_out.chars().count(),
                art_path.to_string_lossy().replace('\\', "/")
            )
        } else {
            preview
        }
    } else {
        trimmed_out
    };

    if timed_out {
        format!(
            "Exit code: -1 (Timed out after {}s of inactivity — if this is a dev server or watcher, re-run with `background: true`)\n\n{display_body}",
            idle_timeout.as_secs()
        )
    } else {
        format!("Exit code: {}\n\n{}", exit_code.unwrap_or(-1), display_body)
    }
}
