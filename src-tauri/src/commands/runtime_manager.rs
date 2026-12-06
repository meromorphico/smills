

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;

use super::engine::{bin_dir, smills_root_dir};
use super::hardware;

const GITHUB_RELEASES_URL: &str = "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=30";
const GITHUB_LATEST_URL: &str = "https://api.github.com/repos/ggml-org/llama.cpp/releases/latest";
const CATALOG_CACHE_TTL_SECS: u64 = 300;

static INSTALL_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static CATALOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn install_lock() -> &'static Mutex<()> {
    INSTALL_LOCK.get_or_init(|| Mutex::new(()))
}

fn catalog_lock() -> &'static Mutex<()> {
    CATALOG_LOCK.get_or_init(|| Mutex::new(()))
}


#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    Stable,
    Nightly,
}

impl Default for UpdateChannel {
    fn default() -> Self {
        Self::Stable
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RuntimeAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BackendOption {
    pub backend_id: String,
    pub display_name: String,
    pub compatible: bool,
    pub recommended: bool,
    pub compatibility_reason: Option<String>,
    pub main_asset: RuntimeAsset,
    pub vendor_id: Option<String>,
    pub vendor_asset: Option<RuntimeAsset>,
    pub total_download_size: u64,
    pub vendor_cached: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CatalogRelease {
    pub release_id: String,
    pub channel: UpdateChannel,
    pub version_tag: String,
    pub build_tag: String,
    pub build_number: u64,
    pub title: String,
    pub notes: Option<String>,
    pub published_at: String,
    pub html_url: String,
    pub backends: Vec<BackendOption>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InstalledRuntime {
    pub runtime_id: String,
    pub family: String,
    pub backend_id: String,
    pub display_name: String,
    pub channel: UpdateChannel,
    pub version_tag: String,
    pub build_tag: String,
    pub build_number: u64,
    pub install_dir: String,
    pub executable_rel_path: String,
    pub vendor_id: Option<String>,
    pub size_bytes: u64,
    pub installed_at: u64,
    pub sha256: Option<String>,
    pub verified: bool,
    pub is_active: bool,
    pub is_previous: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RuntimeState {
    pub active_runtime_id: Option<String>,
    pub previous_runtime_id: Option<String>,
    pub channel: UpdateChannel,
    pub auto_update: bool,
    pub max_versions_per_backend: usize,
    pub last_checked_at: Option<u64>,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            active_runtime_id: None,
            previous_runtime_id: None,
            channel: UpdateChannel::Stable,
            auto_update: true,
            max_versions_per_backend: 5,
            last_checked_at: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HardwareCapabilities {
    pub os: String,
    pub arch: String,
    pub gpu_name: String,
    pub gpu_vendor: String,
    pub vram_mb: u64,
    pub compute_cap: Option<f32>,
    pub cuda_driver_version: Option<f32>,
    pub nvidia_driver_str: Option<String>,
    pub has_avx2: bool,
    pub recommended_backend: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RuntimeOverview {
    pub state: RuntimeState,
    pub hardware: HardwareCapabilities,
    pub installed: Vec<InstalledRuntime>,
    pub catalog: Vec<CatalogRelease>,
    pub update_available: Option<UpdateAvailableInfo>,
    pub runtimes_dir: String,
    pub offline_fallback: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UpdateAvailableInfo {
    pub current_runtime_id: Option<String>,
    pub current_build: Option<u64>,
    pub target_release_id: String,
    pub target_version_tag: String,
    pub target_build: u64,
    pub target_backend_id: String,
    pub download_size: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct DependencyDownloadEvent {
    pub id: u64,
    pub model_id: String,
    pub file_name: String,
    pub total: u64,
    pub downloaded: u64,
    pub status: String,
    pub error: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct RuntimeProgressEvent {
    pub runtime_id: String,
    pub stage: String,
    pub file_name: String,
    pub downloaded: u64,
    pub total: u64,
    pub percent: f64,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct VendorManifest {
    pub vendor_id: String,
    pub sha256: Option<String>,
    pub installed_at: u64,
    pub size_bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct CatalogCacheFile {
    pub cached_at: u64,
    pub etag_releases: Option<String>,
    pub etag_latest: Option<String>,
    pub raw_releases: Vec<serde_json::Value>,
    pub raw_latest: Option<serde_json::Value>,
    pub nightly_tag_map: HashMap<String, String>,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ResolvedBinary {
    pub executable: PathBuf,
    pub working_dir: PathBuf,
    pub vendor_dir: Option<PathBuf>,
    pub runtime_id: Option<String>,
    pub build_number: Option<u64>,
}


fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn runtimes_root_dir(app: &AppHandle) -> PathBuf {
    smills_root_dir(app).join("runtimes")
}

fn backends_dir(app: &AppHandle) -> PathBuf {
    runtimes_root_dir(app).join("backends")
}

fn vendors_dir(app: &AppHandle) -> PathBuf {
    runtimes_root_dir(app).join("vendors")
}

fn staging_dir(app: &AppHandle) -> PathBuf {
    runtimes_root_dir(app).join(".staging")
}

fn state_file_path(app: &AppHandle) -> PathBuf {
    runtimes_root_dir(app).join("state.json")
}

fn catalog_cache_path(app: &AppHandle) -> PathBuf {
    runtimes_root_dir(app).join("catalog-cache.json")
}

fn load_state(app: &AppHandle) -> RuntimeState {
    let p = state_file_path(app);
    if let Ok(raw) = fs::read_to_string(&p) {
        if let Ok(st) = serde_json::from_str::<RuntimeState>(&raw) {
            return st;
        }
    }
    RuntimeState::default()
}

fn save_state(app: &AppHandle, state: &RuntimeState) -> Result<(), String> {
    let root = runtimes_root_dir(app);
    fs::create_dir_all(&root).map_err(|e| format!("Failed to create runtimes dir: {}", e))?;
    let tmp = root.join("state.json.tmp");
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    fs::write(&tmp, json).map_err(|e| format!("Failed to write state tmp: {}", e))?;
    atomic_replace_file(&tmp, &state_file_path(app))
}

fn load_catalog_cache(app: &AppHandle) -> Option<CatalogCacheFile> {
    let raw = fs::read_to_string(catalog_cache_path(app)).ok()?;
    serde_json::from_str::<CatalogCacheFile>(&raw).ok()
}

fn save_catalog_cache(app: &AppHandle, cache: &CatalogCacheFile) {
    let root = runtimes_root_dir(app);
    let _ = fs::create_dir_all(&root);
    let tmp = root.join("catalog-cache.json.tmp");
    if let Ok(json) = serde_json::to_string(cache) {
        if fs::write(&tmp, json).is_ok() {
            let _ = atomic_replace_file(&tmp, &catalog_cache_path(app));
        }
    }
}

fn atomic_replace_file(tmp: &Path, dest: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        for attempt in 0..8 {
            if dest.exists() {
                let _ = fs::remove_file(dest);
            }
            match fs::rename(tmp, dest) {
                Ok(_) => return Ok(()),
                Err(_) if attempt < 7 => std::thread::sleep(Duration::from_millis(80 * (attempt + 1))),
                Err(e) => return Err(format!("Failed to replace {}: {}", dest.display(), e)),
            }
        }
        return Err(format!("Failed to replace {}", dest.display()));
    }
    #[cfg(not(windows))]
    {
        fs::rename(tmp, dest).map_err(|e| format!("Failed to rename to {}: {}", dest.display(), e))
    }
}

fn atomic_move_dir(src: &Path, dest: &Path) -> Result<(), String> {
    let bak = dest.with_extension("bak_prev");
    for attempt in 0..12 {
        if bak.exists() {
            let _ = fs::remove_dir_all(&bak);
        }
        let had_existing = dest.exists();
        if had_existing && fs::rename(dest, &bak).is_err() {
            if attempt < 11 {
                std::thread::sleep(Duration::from_millis(120 * (attempt + 1) as u64));
                continue;
            }
            return Err(format!("Failed to stage replacement for {}", dest.display()));
        }
        match fs::rename(src, dest) {
            Ok(_) => {
                if bak.exists() {
                    let _ = fs::remove_dir_all(&bak);
                }
                return Ok(());
            }
            Err(e) => {
                if had_existing && bak.exists() {
                    let _ = fs::rename(&bak, dest);
                }
                if attempt < 11 {
                    std::thread::sleep(Duration::from_millis(120 * (attempt + 1) as u64));
                } else {
                    return Err(format!("Failed to move directory into {}: {}", dest.display(), e));
                }
            }
        }
    }
    Err(format!("Failed to move directory into {}", dest.display()))
}


fn probe_nvidia_driver() -> (Option<f32>, Option<String>) {
    hardware::probe_nvidia_cuda_header()
}

pub fn select_recommended_backend(
    os: &str,
    arch: &str,
    gpu_vendor: &str,
    vram_mb: u64,
    compute_cap: Option<f32>,
    cuda_driver_version: Option<f32>,
) -> String {
    if os == "macos" {
        return if arch == "aarch64" {
            "metal".to_string()
        } else {
            "cpu".to_string()
        };
    }

    if gpu_vendor == "nvidia" && vram_mb >= 1500 {
        let can_cuda13 = compute_cap.map(|cc| cc >= 7.5).unwrap_or(false)
            && cuda_driver_version.map(|d| d + 0.001 >= 13.5).unwrap_or(false);
        if can_cuda13 {
            return "cuda-13.5".to_string();
        }
        let can_cuda12 = compute_cap.map(|cc| cc >= 6.0).unwrap_or(false)
            && cuda_driver_version.map(|d| d + 0.001 >= 12.4).unwrap_or(false);
        if can_cuda12 {
            return "cuda-12.4".to_string();
        }
        if vram_mb >= 1000 {
            return "vulkan".to_string();
        }
        return "cpu".to_string();
    }

    if vram_mb >= 1000 && (gpu_vendor == "amd" || gpu_vendor == "intel") {
        return "vulkan".to_string();
    }

    "cpu".to_string()
}

pub fn evaluate_cuda_compatibility(
    toolkit_ver: f32,
    hw: &HardwareCapabilities,
) -> (bool, Option<String>) {
    if hw.gpu_vendor != "nvidia" {
        return (false, Some("Requires an NVIDIA GPU".to_string()));
    }
    if hw.vram_mb < 1500 {
        return (false, Some("Insufficient GPU VRAM (< 1.5 GB)".to_string()));
    }
    if toolkit_ver >= 13.0 {
        if let Some(cc) = hw.compute_cap {
            if cc < 7.5 {
                return (
                    false,
                    Some(format!(
                        "CUDA 13 requires Turing (RTX 20xx / GTX 16xx) or newer (detected sm_{:.0}, compute {:.1})",
                        cc * 10.0,
                        cc
                    )),
                );
            }
        } else {
            return (
                false,
                Some("CUDA 13 requires verified Turing+ NVIDIA GPU compute capability (sm_75+)".to_string()),
            );
        }
        match hw.cuda_driver_version {
            Some(drv) if drv + 0.001 >= toolkit_ver => (true, None),
            Some(drv) => (
                false,
                Some(format!(
                    "Requires NVIDIA driver supporting CUDA {:.1}+ (detected max CUDA: {:.1})",
                    toolkit_ver, drv
                )),
            ),
            None => (
                false,
                Some(format!("Requires NVIDIA driver supporting CUDA {:.1}+", toolkit_ver)),
            ),
        }
    } else {
        if let Some(cc) = hw.compute_cap {
            if cc < 5.2 {
                return (
                    false,
                    Some(format!(
                        "CUDA 12 requires Maxwell (sm_52) or newer GPU (detected compute {:.1})",
                        cc
                    )),
                );
            }
        }
        if let Some(drv) = hw.cuda_driver_version {
            if drv + 0.001 < toolkit_ver {
                return (
                    false,
                    Some(format!(
                        "Requires NVIDIA driver supporting CUDA {:.1}+ (detected max CUDA: {:.1})",
                        toolkit_ver, drv
                    )),
                );
            }
        }
        (true, None)
    }
}

pub fn detect_hardware_capabilities() -> HardwareCapabilities {
    let hw = hardware::collect_hardware_info();
    let os = std::env::consts::OS.to_string();
    let arch = std::env::consts::ARCH.to_string();

    let gpu_lower = hw.gpu_name.to_lowercase();
    let (probed_cuda, nvidia_driver_str) = if os != "macos" {
        probe_nvidia_driver()
    } else {
        (None, None)
    };
    let cuda_driver_version = hw.cuda_driver_version.or(probed_cuda);

    let gpu_vendor = if !hw.has_usable_gpu {
        "cpu".to_string()
    } else if os == "macos" && arch == "aarch64" {
        "apple".to_string()
    } else if gpu_lower.contains("nvidia")
        || gpu_lower.contains("geforce")
        || gpu_lower.contains("rtx")
        || gpu_lower.contains("gtx")
        || gpu_lower.contains("quadro")
        || gpu_lower.contains("tesla")
        || cuda_driver_version.is_some()
        || hw.compute_cap.is_some()
    {
        "nvidia".to_string()
    } else if gpu_lower.contains("amd") || gpu_lower.contains("radeon") {
        "amd".to_string()
    } else if gpu_lower.contains("intel") || gpu_lower.contains("arc") {
        "intel".to_string()
    } else {
        "unknown".to_string()
    };

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    let has_avx2 = std::is_x86_feature_detected!("avx2");
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    let has_avx2 = false;

    let recommended_backend = select_recommended_backend(
        &os,
        &arch,
        &gpu_vendor,
        hw.gpu_vram_mb,
        hw.compute_cap,
        cuda_driver_version,
    );

    HardwareCapabilities {
        os,
        arch,
        gpu_name: hw.gpu_name,
        gpu_vendor,
        vram_mb: hw.gpu_vram_mb,
        compute_cap: hw.compute_cap,
        cuda_driver_version,
        nvidia_driver_str,
        has_avx2,
        recommended_backend,
    }
}


pub fn parse_build_number(text: &str) -> Option<u64> {
    let lower = text.to_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    for i in 0..tokens.len() {
        if (tokens[i] == "build" || tokens[i] == "version") && i + 1 < tokens.len() {
            if let Ok(n) = tokens[i + 1].parse::<u64>() {
                if n >= 1000 {
                    return Some(n);
                }
            }
        }
        if let Some(rest) = tokens[i].strip_prefix('b') {
            if rest.len() >= 4 && rest.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(n) = rest.parse::<u64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn exe_filename() -> &'static str {
    if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}


#[cfg(windows)]
const VC_DLLS: &[(&str, &[u8])] = &[
    ("vcruntime140.dll", include_bytes!(concat!(env!("OUT_DIR"), "/vcruntime140.dll"))),
    ("vcruntime140_1.dll", include_bytes!(concat!(env!("OUT_DIR"), "/vcruntime140_1.dll"))),
    ("msvcp140.dll", include_bytes!(concat!(env!("OUT_DIR"), "/msvcp140.dll"))),
    ("vcomp140.dll", include_bytes!(concat!(env!("OUT_DIR"), "/vcomp140.dll"))),
];

pub fn ensure_app_local_vc_dlls_in_dir(dir: &Path) {
    #[cfg(windows)]
    {
        let _ = fs::create_dir_all(dir);
        for (name, bytes) in VC_DLLS {
            let target = dir.join(name);
            if !target.is_file() {
                let _ = fs::write(&target, bytes);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
    }
}

pub fn ensure_app_local_vc_dlls(app: &AppHandle) {
    #[cfg(windows)]
    {
        if let Ok(bdir) = super::engine::bin_dir(app) {
            ensure_app_local_vc_dlls_in_dir(&bdir);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = app;
    }
}

pub fn has_windows_vc_redist(runtime_dir: Option<&Path>) -> bool {
    #[cfg(not(windows))]
    {
        let _ = runtime_dir;
        true
    }
    #[cfg(windows)]
    {
        let sys32 = std::env::var_os("SYSTEMROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join("System32");
        let home_bin = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(|h| PathBuf::from(h).join(".smills").join("bin"));
        ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"]
            .iter()
            .all(|dll| {
                sys32.join(dll).is_file()
                    || runtime_dir.map(|d| d.join(dll).is_file()).unwrap_or(false)
                    || home_bin.as_ref().map(|b| b.join(dll).is_file()).unwrap_or(false)
            })
    }
}

pub async fn ensure_vc_redist_inner(app: &AppHandle) -> Result<(), String> {
    ensure_app_local_vc_dlls(app);
    Ok(())
}

#[tauri::command]
pub async fn ensure_vc_redist(app: AppHandle) -> Result<(), String> {
    ensure_vc_redist_inner(&app).await
}

pub fn probe_binary_version(exe_path: &Path, vendor_dir: Option<&Path>) -> Result<Option<u64>, String> {
    if !exe_path.is_file() {
        return Err(format!("Binary file does not exist: {}", exe_path.display()));
    }

    #[cfg(windows)]
    if let Some(parent) = exe_path.parent() {
        ensure_app_local_vc_dlls_in_dir(parent);
    }

    let mut cmd = std::process::Command::new(exe_path);
    cmd.arg("--version");
    if let Some(parent) = exe_path.parent() {
        cmd.current_dir(parent);
    }


    apply_runtime_env(&mut cmd, exe_path.parent(), vendor_dir);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    match cmd.output() {
        Ok(out) => {
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(format!(
                    "llama-server exited with {:?}: {}",
                    out.status.code(),
                    if stderr.is_empty() { "missing DLL or incompatible CUDA driver" } else { &stderr }
                ));
            }
            let combined = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            Ok(parse_build_number(&combined))
        }
        Err(e) => {
            #[cfg(windows)]
            if e.raw_os_error() == Some(225) || e.raw_os_error() == Some(5) {
                return Err(format!(
                    "Windows Defender / Antivirus blocked or quarantined {} (OS error {:?}). Add ~/.smills/runtimes to exclusions.",
                    exe_path.display(),
                    e.raw_os_error()
                ));
            }
            Err(format!("Failed to execute {}: {}", exe_path.display(), e))
        }
    }
}

pub fn apply_runtime_env(
    cmd: &mut std::process::Command,
    backend_dir: Option<&Path>,
    vendor_dir: Option<&Path>,
) {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(b) = backend_dir {
        dirs.push(b.to_path_buf());
    }
    if let Some(v) = vendor_dir {
        if v.is_dir() {
            dirs.push(v.to_path_buf());
        }
    }
    #[cfg(windows)]
    {
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            let home_bin = PathBuf::from(home).join(".smills").join("bin");
            if !dirs.iter().any(|d| d == &home_bin) {
                dirs.push(home_bin);
            }
        }
        if dirs.is_empty() {
            return;
        }
        let existing = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = dirs;
        paths.extend(std::env::split_paths(&existing));
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("PATH", joined);
        }
    }

    #[cfg(target_os = "linux")]
    {
        let existing = std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default();
        let mut paths = dirs;
        paths.extend(std::env::split_paths(&existing));
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("LD_LIBRARY_PATH", joined);
        }
    }

    #[cfg(target_os = "macos")]
    {
        let existing = std::env::var_os("DYLD_LIBRARY_PATH").unwrap_or_default();
        let mut paths = dirs;
        paths.extend(std::env::split_paths(&existing));
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("DYLD_LIBRARY_PATH", joined);
        }
    }
}

fn probe_legacy_binary_cached(exe_path: &Path) -> Option<u64> {
    static LEGACY_BUILD_CACHE: OnceLock<std::sync::Mutex<Option<(PathBuf, u64, u64, Option<u64>)>>> =
        OnceLock::new();
    let meta = fs::metadata(exe_path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let len = meta.len();

    let cache = LEGACY_BUILD_CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((ref p, cached_m, cached_l, cached_b)) = *guard {
            if p == exe_path && cached_m == mtime && cached_l == len {
                return cached_b;
            }
        }
    }

    let build = probe_binary_version(exe_path, None).ok().flatten();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((exe_path.to_path_buf(), mtime, len, build));
    }
    build
}


pub fn resolve_active_llama_binary(app: &AppHandle) -> Option<ResolvedBinary> {
    let installed = scan_installed_runtimes(app);
    let state = load_state(app);


    if let Some(active_id) = &state.active_runtime_id {
        if let Some(rt) = installed.iter().find(|r| &r.runtime_id == active_id) {
            let dir = PathBuf::from(&rt.install_dir);
            let exe = dir.join(&rt.executable_rel_path);
            if exe.is_file() {
                let vendor = rt.vendor_id.as_ref().map(|v| vendors_dir(app).join(v));
                return Some(ResolvedBinary {
                    executable: exe,
                    working_dir: dir,
                    vendor_dir: vendor,
                    runtime_id: Some(rt.runtime_id.clone()),
                    build_number: Some(rt.build_number),
                });
            }
        }
    }


    if let Some(rt) = installed.first() {
        let dir = PathBuf::from(&rt.install_dir);
        let exe = dir.join(&rt.executable_rel_path);
        if exe.is_file() {
            let vendor = rt.vendor_id.as_ref().map(|v| vendors_dir(app).join(v));
            return Some(ResolvedBinary {
                executable: exe,
                working_dir: dir,
                vendor_dir: vendor,
                runtime_id: Some(rt.runtime_id.clone()),
                build_number: Some(rt.build_number),
            });
        }
    }


    let exe_name = exe_filename();
    let legacy = smills_root_dir(app).join("bin").join(exe_name);
    if legacy.is_file() {
        let build = probe_legacy_binary_cached(&legacy);
        return Some(ResolvedBinary {
            working_dir: legacy.parent().unwrap_or_else(|| Path::new(".")).to_path_buf(),
            executable: legacy,
            vendor_dir: None,
            runtime_id: None,
            build_number: build,
        });
    }

    None
}


#[derive(Serialize, Deserialize, Clone, Debug)]
struct StoredRuntimeManifest {
    pub runtime_id: String,
    pub family: String,
    pub backend_id: String,
    pub display_name: String,
    pub channel: UpdateChannel,
    pub version_tag: String,
    pub build_tag: String,
    pub build_number: u64,
    pub executable_rel_path: String,
    pub vendor_id: Option<String>,
    pub size_bytes: u64,
    pub installed_at: u64,
    pub sha256: Option<String>,
    pub verified: bool,
}

fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size_bytes(&p);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

fn scan_installed_runtimes(app: &AppHandle) -> Vec<InstalledRuntime> {
    let root = backends_dir(app);
    let state = load_state(app);
    let mut items = Vec::new();

    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let manifest_path = dir.join("runtime-manifest.json");
            if let Ok(raw) = fs::read_to_string(&manifest_path) {
                if let Ok(m) = serde_json::from_str::<StoredRuntimeManifest>(&raw) {
                    let exe_exists = dir.join(&m.executable_rel_path).is_file();
                    if !exe_exists {
                        continue;
                    }
                    let is_active = state.active_runtime_id.as_deref() == Some(&m.runtime_id);
                    let is_previous = state.previous_runtime_id.as_deref() == Some(&m.runtime_id);
                    items.push(InstalledRuntime {
                        runtime_id: m.runtime_id,
                        family: m.family,
                        backend_id: m.backend_id,
                        display_name: m.display_name,
                        channel: m.channel,
                        version_tag: m.version_tag,
                        build_tag: m.build_tag,
                        build_number: m.build_number,
                        install_dir: dir.to_string_lossy().to_string(),
                        executable_rel_path: m.executable_rel_path,
                        vendor_id: m.vendor_id,
                        size_bytes: m.size_bytes,
                        installed_at: m.installed_at,
                        sha256: m.sha256,
                        verified: m.verified,
                        is_active,
                        is_previous,
                    });
                }
            }
        }
    }


    let legacy_exe = smills_root_dir(app).join("bin").join(exe_filename());
    if legacy_exe.is_file() {
        let legacy_id = "llama.cpp-legacy-bin".to_string();
        let build = probe_legacy_binary_cached(&legacy_exe).unwrap_or(0);
        let is_active = state.active_runtime_id.is_none()
            || state.active_runtime_id.as_deref() == Some(&legacy_id);
        let legacy_parent = legacy_exe.parent().unwrap_or_else(|| Path::new("."));
        items.push(InstalledRuntime {
            runtime_id: legacy_id,
            family: "llama.cpp".to_string(),
            backend_id: "legacy".to_string(),
            display_name: "Legacy Binaries (~/.smills/bin)".to_string(),
            channel: UpdateChannel::Stable,
            version_tag: if build > 0 { format!("b{}", build) } else { "legacy".to_string() },
            build_tag: if build > 0 { format!("b{}", build) } else { "legacy".to_string() },
            build_number: build,
            install_dir: legacy_parent.to_string_lossy().to_string(),
            executable_rel_path: exe_filename().to_string(),
            vendor_id: None,
            size_bytes: dir_size_bytes(legacy_parent),
            installed_at: 0,
            sha256: None,
            verified: true,
            is_active: is_active && items.iter().all(|i| !i.is_active),
            is_previous: false,
        });
    }


    items.sort_by(|a, b| {
        b.is_active
            .cmp(&a.is_active)
            .then_with(|| b.build_number.cmp(&a.build_number))
            .then_with(|| b.installed_at.cmp(&a.installed_at))
    });
    items
}


fn github_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::ACCEPT,
        reqwest::header::HeaderValue::from_static("application/vnd.github+json"),
    );
    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        let t = token.trim();
        if !t.is_empty() {
            if let Ok(val) = reqwest::header::HeaderValue::from_str(&format!("Bearer {}", t)) {
                headers.insert(reqwest::header::AUTHORIZATION, val);
            }
        }
    }

    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .default_headers(headers)
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Smills/2.0")
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {}", e))
}

fn parse_assets(rel: &serde_json::Value) -> Vec<RuntimeAsset> {
    rel.get("assets")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let name = item.get("name")?.as_str()?.to_string();
                    let download_url = item.get("browser_download_url")?.as_str()?.to_string();
                    let size = item.get("size").and_then(|s| s.as_u64()).unwrap_or(0);
                    let sha256 = item
                        .get("digest")
                        .and_then(|d| d.as_str())
                        .map(|s| s.strip_prefix("sha256:").unwrap_or(s).to_string());
                    Some(RuntimeAsset {
                        name,
                        download_url,
                        size,
                        sha256,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn clean_release_notes(raw: &str) -> Option<String> {
    let mut clean = raw.to_string();
    for marker in &[
        "\n## Assets",
        "\n### Assets",
        "\nAssets",
        "\n## More info",
        "\n### More info",
        "\nWebsite:",
        "\nAttestations:",
    ] {
        if let Some(pos) = clean.find(marker) {
            clean.truncate(pos);
        }
    }
    let trimmed = clean.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn is_vendor_cached(app: &AppHandle, vendor_id: &str, expected_sha: Option<&str>) -> bool {
    let vdir = vendors_dir(app).join(vendor_id);
    let mpath = vdir.join("vendor-manifest.json");
    let Ok(raw) = fs::read_to_string(&mpath) else {
        return false;
    };
    let Ok(m) = serde_json::from_str::<VendorManifest>(&raw) else {
        return false;
    };
    if !vdir.is_dir() {
        return false;
    }
    match (expected_sha, m.sha256.as_deref()) {
        (Some(exp), Some(cur)) => exp.eq_ignore_ascii_case(cur),
        (None, _) => true,
        (Some(_), None) => false,
    }
}

fn build_backend_options(
    app: &AppHandle,
    assets: &[RuntimeAsset],
    hw: &HardwareCapabilities,
) -> Vec<BackendOption> {
    build_backend_options_inner(Some(app), assets, hw)
}

#[cfg(test)]
pub fn build_backend_options_for_hw(
    assets: &[RuntimeAsset],
    hw: &HardwareCapabilities,
) -> Vec<BackendOption> {
    build_backend_options_inner(None, assets, hw)
}

fn build_backend_options_inner(
    app: Option<&AppHandle>,
    assets: &[RuntimeAsset],
    hw: &HardwareCapabilities,
) -> Vec<BackendOption> {
    let mut options = Vec::new();
    let os = hw.os.as_str();
    let arch = hw.arch.as_str();

    if os == "windows" {
        let arch_suffix = if arch == "aarch64" { "-arm64.zip" } else { "-x64.zip" };

        for main_asset in assets
            .iter()
            .filter(|a| a.name.starts_with("llama-") && a.name.contains("-bin-win-cuda-") && a.name.ends_with(arch_suffix))
            .cloned()
        {
            let cuda_ver_tag = extract_cuda_subver(&main_asset.name).unwrap_or_else(|| "12.4".to_string());
            let toolkit_ver = cuda_ver_tag.parse::<f32>().unwrap_or(12.4);
            let cudart_prefix = format!("cudart-llama-bin-win-cuda-{}.", cuda_ver_tag.split('.').next().unwrap_or("12"));
            let exact_cudart = format!("cudart-llama-bin-win-cuda-{}", cuda_ver_tag);
            let vendor_asset = assets
                .iter()
                .find(|a| a.name.starts_with(&exact_cudart) && a.name.ends_with(arch_suffix))
                .or_else(|| assets.iter().find(|a| a.name.starts_with(&cudart_prefix) && a.name.ends_with(arch_suffix)))
                .cloned();
            let vendor_id = vendor_asset.as_ref().map(|_| format!("win-cuda-{}-{}", cuda_ver_tag, arch));
            let vendor_cached = match (app, vendor_id.as_deref()) {
                (Some(a), Some(vid)) => is_vendor_cached(a, vid, vendor_asset.as_ref().and_then(|v| v.sha256.as_deref())),
                _ => false,
            };

            let (compatible, reason) = evaluate_cuda_compatibility(toolkit_ver, hw);
            let backend_id = format!("cuda-{}", cuda_ver_tag);
            let total_dl = main_asset.size
                + if vendor_cached {
                    0
                } else {
                    vendor_asset.as_ref().map(|v| v.size).unwrap_or(0)
                };

            options.push(BackendOption {
                recommended: false,
                backend_id,
                display_name: format!("CUDA {} llama.cpp (Windows)", cuda_ver_tag),
                compatible,
                compatibility_reason: reason,
                main_asset,
                vendor_id,
                vendor_asset,
                total_download_size: total_dl,
                vendor_cached,
            });
        }

        if let Some(main_asset) = assets
            .iter()
            .find(|a| a.name.starts_with("llama-") && a.name.contains("-bin-win-vulkan-") && a.name.ends_with(arch_suffix))
            .cloned()
        {
            let compatible = hw.vram_mb >= 1000;
            options.push(BackendOption {
                recommended: false,
                backend_id: "vulkan".to_string(),
                display_name: "Vulkan llama.cpp (Windows)".to_string(),
                compatible,
                compatibility_reason: if compatible { None } else { Some("No Vulkan-capable GPU with >= 1 GB VRAM detected".to_string()) },
                total_download_size: main_asset.size,
                main_asset,
                vendor_id: None,
                vendor_asset: None,
                vendor_cached: false,
            });
        }

        if arch != "aarch64" {
            if let Some(main_asset) = assets
                .iter()
                .find(|a| {
                    a.name.starts_with("llama-")
                        && (a.name.contains("-bin-win-rocm-") || a.name.contains("-bin-win-hip-"))
                        && a.name.ends_with("-x64.zip")
                })
                .cloned()
            {
                let compatible = hw.gpu_vendor == "amd" && hw.vram_mb >= 2000;
                options.push(BackendOption {
                    recommended: false,
                    backend_id: "rocm".to_string(),
                    display_name: "ROCm llama.cpp (Windows AMD)".to_string(),
                    compatible,
                    compatibility_reason: if compatible { None } else { Some("Requires a supported AMD Radeon GPU".to_string()) },
                    total_download_size: main_asset.size,
                    main_asset,
                    vendor_id: None,
                    vendor_asset: None,
                    vendor_cached: false,
                });
            }

            if let Some(main_asset) = assets
                .iter()
                .find(|a| a.name.starts_with("llama-") && a.name.contains("-bin-win-sycl-") && a.name.ends_with("-x64.zip"))
                .cloned()
            {
                let compatible = hw.gpu_vendor == "intel" && hw.vram_mb >= 2000;
                options.push(BackendOption {
                    recommended: false,
                    backend_id: "sycl".to_string(),
                    display_name: "SYCL llama.cpp (Windows Intel)".to_string(),
                    compatible,
                    compatibility_reason: if compatible { None } else { Some("Requires Intel Arc / oneAPI GPU".to_string()) },
                    total_download_size: main_asset.size,
                    main_asset,
                    vendor_id: None,
                    vendor_asset: None,
                    vendor_cached: false,
                });
            }
        }

        if let Some(main_asset) = assets
            .iter()
            .find(|a| a.name.starts_with("llama-") && a.name.contains("-bin-win-cpu-") && a.name.ends_with(arch_suffix))
            .cloned()
        {
            options.push(BackendOption {
                recommended: false,
                backend_id: "cpu".to_string(),
                display_name: "CPU llama.cpp (Windows)".to_string(),
                compatible: true,
                compatibility_reason: None,
                total_download_size: main_asset.size,
                main_asset,
                vendor_id: None,
                vendor_asset: None,
                vendor_cached: false,
            });
        }
    } else if os == "macos" {
        let suffix = if arch == "aarch64" { "-bin-macos-arm64.tar.gz" } else { "-bin-macos-x64.tar.gz" };
        if let Some(main_asset) = assets
            .iter()
            .find(|a| a.name.starts_with("llama-") && a.name.ends_with(suffix))
            .cloned()
        {
            let backend_id = if arch == "aarch64" { "metal" } else { "cpu" }.to_string();
            let display = if arch == "aarch64" {
                "Metal llama.cpp (macOS Apple Silicon)"
            } else {
                "CPU llama.cpp (macOS Intel)"
            };
            options.push(BackendOption {
                recommended: false,
                backend_id,
                display_name: display.to_string(),
                compatible: true,
                compatibility_reason: None,
                total_download_size: main_asset.size,
                main_asset,
                vendor_id: None,
                vendor_asset: None,
                vendor_cached: false,
            });
        }
    } else if os == "linux" {
        let arch_suffix = if arch == "aarch64" { "-arm64.tar.gz" } else { "-x64.tar.gz" };

        for main_asset in assets
            .iter()
            .filter(|a| a.name.starts_with("llama-") && a.name.contains("-bin-ubuntu-cuda-") && a.name.ends_with(arch_suffix))
            .cloned()
        {
            let cuda_ver_tag = extract_cuda_subver(&main_asset.name).unwrap_or_else(|| "12.4".to_string());
            let toolkit_ver = cuda_ver_tag.parse::<f32>().unwrap_or(12.4);
            let cudart_prefix = format!("cudart-llama-bin-ubuntu-cuda-{}.", cuda_ver_tag.split('.').next().unwrap_or("12"));
            let exact_cudart = format!("cudart-llama-bin-ubuntu-cuda-{}", cuda_ver_tag);
            let vendor_asset = assets
                .iter()
                .find(|a| a.name.starts_with(&exact_cudart) && a.name.ends_with(arch_suffix))
                .or_else(|| assets.iter().find(|a| a.name.starts_with(&cudart_prefix) && a.name.ends_with(arch_suffix)))
                .cloned();
            let vendor_id = vendor_asset.as_ref().map(|_| format!("linux-cuda-{}-{}", cuda_ver_tag, arch));
            let vendor_cached = match (app, vendor_id.as_deref()) {
                (Some(a), Some(vid)) => is_vendor_cached(a, vid, vendor_asset.as_ref().and_then(|v| v.sha256.as_deref())),
                _ => false,
            };

            let (compatible, reason) = evaluate_cuda_compatibility(toolkit_ver, hw);
            let total_dl = main_asset.size
                + if vendor_cached {
                    0
                } else {
                    vendor_asset.as_ref().map(|v| v.size).unwrap_or(0)
                };

            options.push(BackendOption {
                recommended: false,
                backend_id: format!("cuda-{}", cuda_ver_tag),
                display_name: format!("CUDA {} llama.cpp (Linux)", cuda_ver_tag),
                compatible,
                compatibility_reason: reason,
                main_asset,
                vendor_id,
                vendor_asset,
                total_download_size: total_dl,
                vendor_cached,
            });
        }

        if let Some(main_asset) = assets
            .iter()
            .find(|a| a.name.starts_with("llama-") && a.name.contains("-bin-ubuntu-vulkan-") && a.name.ends_with(arch_suffix))
            .cloned()
        {
            let compatible = hw.vram_mb >= 1000;
            options.push(BackendOption {
                recommended: false,
                backend_id: "vulkan".to_string(),
                display_name: "Vulkan llama.cpp (Linux)".to_string(),
                compatible,
                compatibility_reason: if compatible { None } else { Some("Requires Vulkan GPU".to_string()) },
                total_download_size: main_asset.size,
                main_asset,
                vendor_id: None,
                vendor_asset: None,
                vendor_cached: false,
            });
        }

        if arch != "aarch64" {
            if let Some(main_asset) = assets
                .iter()
                .find(|a| a.name.starts_with("llama-") && a.name.contains("-bin-ubuntu-rocm-") && a.name.ends_with("-x64.tar.gz"))
                .cloned()
            {
                let compatible = hw.gpu_vendor == "amd" && hw.vram_mb >= 2000;
                options.push(BackendOption {
                    recommended: false,
                    backend_id: "rocm".to_string(),
                    display_name: "ROCm llama.cpp (Linux AMD)".to_string(),
                    compatible,
                    compatibility_reason: if compatible { None } else { Some("Requires AMD GPU with ROCm".to_string()) },
                    total_download_size: main_asset.size,
                    main_asset,
                    vendor_id: None,
                    vendor_asset: None,
                    vendor_cached: false,
                });
            }
        }

        let cpu_name = if arch == "aarch64" {
            "-bin-ubuntu-arm64.tar.gz"
        } else {
            "-bin-ubuntu-x64.tar.gz"
        };
        if let Some(main_asset) = assets
            .iter()
            .find(|a| a.name.starts_with("llama-") && a.name.ends_with(cpu_name))
            .cloned()
        {
            options.push(BackendOption {
                recommended: false,
                backend_id: "cpu".to_string(),
                display_name: "CPU llama.cpp (Linux)".to_string(),
                compatible: true,
                compatibility_reason: None,
                total_download_size: main_asset.size,
                main_asset,
                vendor_id: None,
                vendor_asset: None,
                vendor_cached: false,
            });
        }
    }

    mark_recommended_backend(&mut options, hw);
    options
}

fn mark_recommended_backend(options: &mut [BackendOption], hw: &HardwareCapabilities) {
    for opt in options.iter_mut() {
        opt.recommended = false;
    }

    let pick_idx = |options: &[BackendOption], pred: &dyn Fn(&BackendOption) -> bool| -> Option<usize> {
        options
            .iter()
            .enumerate()
            .filter(|(_, o)| o.compatible && pred(o))
            .max_by(|(_, a), (_, b)| {
                let va = a.backend_id.strip_prefix("cuda-").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let vb = b.backend_id.strip_prefix("cuda-").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                va.partial_cmp(&vb).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(i, _)| i)
    };

    let chosen = if hw.os == "macos" {
        let target = if hw.arch == "aarch64" { "metal" } else { "cpu" };
        pick_idx(options, &|o| o.backend_id == target)
            .or_else(|| pick_idx(options, &|_| true))
    } else if hw.gpu_vendor == "nvidia" && hw.vram_mb >= 1500 {
        let prefer_cuda13 = hw.compute_cap.map(|c| c >= 7.5).unwrap_or(false)
            && hw.cuda_driver_version.map(|d| d >= 13.0).unwrap_or(false);
        let prefer_cuda12 = hw.compute_cap.map(|c| c >= 6.0).unwrap_or(false)
            && hw.cuda_driver_version.map(|d| d + 0.001 >= 12.4).unwrap_or(false);

        let mut idx = None;
        if prefer_cuda13 {
            idx = pick_idx(options, &|o| o.backend_id.starts_with("cuda-13"));
        }
        if idx.is_none() && prefer_cuda12 {
            idx = pick_idx(options, &|o| o.backend_id.starts_with("cuda-12"));
        }
        if idx.is_none() {
            idx = pick_idx(options, &|o| o.backend_id == "vulkan");
        }
        if idx.is_none() {
            idx = pick_idx(options, &|o| o.backend_id.starts_with("cuda-12"));
        }
        if idx.is_none() {
            idx = pick_idx(options, &|o| o.backend_id == "cpu");
        }
        idx.or_else(|| pick_idx(options, &|_| true))
    } else if hw.vram_mb >= 1000 && (hw.gpu_vendor == "amd" || hw.gpu_vendor == "intel") {
        pick_idx(options, &|o| o.backend_id == "vulkan")
            .or_else(|| pick_idx(options, &|o| o.backend_id == "cpu"))
            .or_else(|| pick_idx(options, &|_| true))
    } else {
        pick_idx(options, &|o| o.backend_id == "cpu")
            .or_else(|| pick_idx(options, &|_| true))
    };

    if let Some(i) = chosen {
        options[i].recommended = true;
    }
}

fn extract_cuda_subver(asset_name: &str) -> Option<String> {
    let pos = asset_name.find("-cuda-")?;
    let rest = &asset_name[pos + 6..];
    let ver: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    if ver.is_empty() { None } else { Some(ver) }
}

async fn resolve_stable_nightly_tag(
    client: &reqwest::Client,
    rel: &serde_json::Value,
    cache: &mut CatalogCacheFile,
) -> Option<String> {
    let stable_tag = rel.get("tag_name").and_then(|t| t.as_str())?;
    if let Some(cached) = cache.nightly_tag_map.get(stable_tag) {
        return Some(cached.clone());
    }


    if let Some(assets) = rel.get("assets").and_then(|a| a.as_array()) {
        if let Some(nt_asset) = assets
            .iter()
            .find(|a| a.get("name").and_then(|n| n.as_str()) == Some("nightly-tag.txt"))
        {
            if let Some(url) = nt_asset.get("browser_download_url").and_then(|u| u.as_str()) {
                if let Ok(resp) = client.get(url).send().await {
                    if resp.status().is_success() {
                        if let Ok(txt) = resp.text().await {
                            let tag = txt.trim().to_string();
                            if tag.starts_with('b') && tag[1..].chars().all(|c| c.is_ascii_digit()) {
                                cache.nightly_tag_map.insert(stable_tag.to_string(), tag.clone());
                                return Some(tag);
                            }
                        }
                    }
                }
            }
        }
    }


    let body = rel.get("body").and_then(|b| b.as_str()).unwrap_or("");
    if let Some(pos) = body.find("Nightly build:") {
        let rest = body[pos + 14..].trim_start();
        let token: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if token.starts_with('b') && token.len() >= 4 {
            cache.nightly_tag_map.insert(stable_tag.to_string(), token.clone());
            return Some(token);
        }
    }

    None
}

async fn fetch_release_by_tag(
    client: &reqwest::Client,
    tag: &str,
) -> Option<serde_json::Value> {
    let url = format!("https://api.github.com/repos/ggml-org/llama.cpp/releases/tags/{}", tag);
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<serde_json::Value>().await.ok()
}

pub async fn fetch_runtime_catalog(
    app: &AppHandle,
    hw: &HardwareCapabilities,
    force_refresh: bool,
) -> (Vec<CatalogRelease>, bool) {
    let _guard = catalog_lock().lock().await;
    let mut offline_fallback = false;
    let mut cache = load_catalog_cache(app).unwrap_or(CatalogCacheFile {
        cached_at: 0,
        etag_releases: None,
        etag_latest: None,
        raw_releases: Vec::new(),
        raw_latest: None,
        nightly_tag_map: HashMap::new(),
    });

    let age = now_unix().saturating_sub(cache.cached_at);
    let should_fetch = force_refresh || cache.raw_releases.is_empty() || age > CATALOG_CACHE_TTL_SECS;

    if should_fetch {
        if let Ok(client) = github_client(10) {
            let mut req_list = client.get(GITHUB_RELEASES_URL);
            if let Some(etag) = &cache.etag_releases {
                req_list = req_list.header("If-None-Match", etag);
            }
            let mut req_latest = client.get(GITHUB_LATEST_URL);
            if let Some(etag) = &cache.etag_latest {
                req_latest = req_latest.header("If-None-Match", etag);
            }

            let (res_list, res_latest) = tokio::join!(req_list.send(), req_latest.send());
            let mut any_network_ok = false;

            if let Ok(resp) = res_list {
                if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
                    any_network_ok = true;
                } else if resp.status().is_success() {
                    if let Some(etag) = resp.headers().get("etag").and_then(|v| v.to_str().ok()) {
                        cache.etag_releases = Some(etag.to_string());
                    }
                    if let Ok(list) = resp.json::<Vec<serde_json::Value>>().await {
                        cache.raw_releases = list;
                        any_network_ok = true;
                    }
                }
            }

            if let Ok(resp) = res_latest {
                if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
                    any_network_ok = true;
                } else if resp.status().is_success() {
                    if let Some(etag) = resp.headers().get("etag").and_then(|v| v.to_str().ok()) {
                        cache.etag_latest = Some(etag.to_string());
                    }
                    if let Ok(latest) = resp.json::<serde_json::Value>().await {
                        cache.raw_latest = Some(latest);
                        any_network_ok = true;
                    }
                }
            }

            if any_network_ok {
                cache.cached_at = now_unix();
            } else {
                offline_fallback = true;
            }
        } else {
            offline_fallback = true;
        }
    }

    let mut combined_raw: Vec<serde_json::Value> = Vec::new();
    let mut seen_tags: HashMap<String, usize> = HashMap::new();

    if let Some(latest) = &cache.raw_latest {
        if let Some(tag) = latest.get("tag_name").and_then(|t| t.as_str()) {
            seen_tags.insert(tag.to_string(), 0);
            combined_raw.push(latest.clone());
        }
    }
    for rel in &cache.raw_releases {
        if let Some(tag) = rel.get("tag_name").and_then(|t| t.as_str()) {
            if !seen_tags.contains_key(tag) {
                seen_tags.insert(tag.to_string(), combined_raw.len());
                combined_raw.push(rel.clone());
            }
        }
    }

    let client = github_client(10).ok();
    let mut result = Vec::new();

    let mut by_tag: HashMap<String, serde_json::Value> = HashMap::new();
    for rel in &combined_raw {
        if let Some(tag) = rel.get("tag_name").and_then(|t| t.as_str()) {
            by_tag.insert(tag.to_string(), rel.clone());
        }
    }

    let mut cache_dirty = should_fetch && !offline_fallback;

    for rel in &combined_raw {
        let draft = rel.get("draft").and_then(|d| d.as_bool()).unwrap_or(false);
        if draft {
            continue;
        }
        let tag = rel.get("tag_name").and_then(|t| t.as_str()).unwrap_or("").to_string();
        if tag.is_empty() {
            continue;
        }
        let is_prerelease = rel.get("prerelease").and_then(|p| p.as_bool()).unwrap_or(false);
        let published_at = rel.get("published_at").and_then(|p| p.as_str()).unwrap_or("").to_string();
        let html_url = rel.get("html_url").and_then(|u| u.as_str()).unwrap_or("").to_string();
        let raw_body = rel.get("body").and_then(|b| b.as_str()).unwrap_or("");
        let title = rel
            .get("name")
            .and_then(|n| n.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&tag)
            .to_string();

        if tag.starts_with('v') && !is_prerelease {
            let mut assets = parse_assets(rel);
            let has_bin_assets = assets.iter().any(|a| a.name.starts_with("llama-") && a.name.contains("-bin-"));

            let mut build_tag = tag.clone();
            if !has_bin_assets {
                if let Some(ref c) = client {
                    if let Some(resolved_nightly) = resolve_stable_nightly_tag(c, rel, &mut cache).await {
                        cache_dirty = true;
                        build_tag = resolved_nightly.clone();
                        if let Some(nightly_rel) = by_tag.get(&resolved_nightly) {
                            assets = parse_assets(nightly_rel);
                        } else if let Some(fetched) = fetch_release_by_tag(c, &resolved_nightly).await {
                            assets = parse_assets(&fetched);
                            cache.raw_releases.push(fetched);
                        }
                    }
                }
            }

            let build_num = build_tag
                .strip_prefix('b')
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);

            let backends = build_backend_options(app, &assets, hw);
            if !backends.is_empty() {
                result.push(CatalogRelease {
                    release_id: tag.clone(),
                    channel: UpdateChannel::Stable,
                    version_tag: tag,
                    build_tag,
                    build_number: build_num,
                    title,
                    notes: clean_release_notes(raw_body),
                    published_at,
                    html_url,
                    backends,
                });
            }
        } else if tag.starts_with('b') && tag[1..].chars().all(|c| c.is_ascii_digit()) {
            let assets = parse_assets(rel);
            let backends = build_backend_options(app, &assets, hw);
            if !backends.is_empty() {
                let build_num = tag[1..].parse::<u64>().unwrap_or(0);
                result.push(CatalogRelease {
                    release_id: tag.clone(),
                    channel: UpdateChannel::Nightly,
                    version_tag: tag.clone(),
                    build_tag: tag,
                    build_number: build_num,
                    title,
                    notes: clean_release_notes(raw_body),
                    published_at,
                    html_url,
                    backends,
                });
            }
        }
    }

    if cache_dirty {
        save_catalog_cache(app, &cache);
    }

    result.sort_by(|a, b| b.build_number.cmp(&a.build_number));
    (result, offline_fallback)
}


static RUNTIME_CANCEL_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RUNTIME_CURRENT_CANCEL: OnceLock<std::sync::Mutex<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>> = OnceLock::new();

fn current_cancel_slot() -> &'static std::sync::Mutex<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>> {
    RUNTIME_CURRENT_CANCEL.get_or_init(|| std::sync::Mutex::new(None))
}

fn begin_install_token() -> (u64, std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let gen = RUNTIME_CANCEL_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    if let Ok(mut guard) = current_cancel_slot().lock() {
        if let Some(prev) = guard.take() {
            prev.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        *guard = Some(flag.clone());
    }
    (gen, flag)
}

fn is_token_cancelled(my_gen: u64, task_flag: &std::sync::atomic::AtomicBool) -> bool {
    task_flag.load(std::sync::atomic::Ordering::SeqCst)
        || RUNTIME_CANCEL_GEN.load(std::sync::atomic::Ordering::SeqCst) != my_gen
}

#[tauri::command]
pub fn cancel_runtime_download() {
    RUNTIME_CANCEL_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if let Ok(mut guard) = current_cancel_slot().lock() {
        if let Some(flag) = guard.take() {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

fn emit_all_progress(
    app: &AppHandle,
    dl_id: u64,
    runtime_id: &str,
    stage: &str,
    file_name: &str,
    downloaded: u64,
    total: u64,
    status: &str,
    error: Option<String>,
) {
    let percent = if total > 0 {
        ((downloaded as f64 / total as f64) * 100.0).min(100.0)
    } else {
        0.0
    };

    let legacy_payload = DependencyDownloadEvent {
        id: dl_id,
        model_id: "llama.cpp / Runtime".to_string(),
        file_name: file_name.to_string(),
        total,
        downloaded,
        status: status.to_string(),
        error: error.clone(),
    };
    let _ = app.emit("hf-download", &legacy_payload);

    let rt_payload = RuntimeProgressEvent {
        runtime_id: runtime_id.to_string(),
        stage: stage.to_string(),
        file_name: file_name.to_string(),
        downloaded,
        total,
        percent,
        error,
    };
    let _ = app.emit("runtime-install-progress", &rt_payload);
}

async fn download_asset(
    client: &reqwest::Client,
    app: &AppHandle,
    asset: &RuntimeAsset,
    dest_path: &Path,
    dl_id: u64,
    runtime_id: &str,
    stage: &str,
    cancel_gen: u64,
    cancel_flag: &std::sync::atomic::AtomicBool,
) -> Result<(), String> {
    validate_github_download_url(&asset.download_url)?;
    emit_all_progress(app, dl_id, runtime_id, stage, &asset.name, 0, asset.size, "running", None);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = fs::remove_file(dest_path);

        let mut cmd = std::process::Command::new("curl.exe");
        cmd.arg("-L")
            .arg("-f")
            .arg("--tlsv1.2")
            .arg("--retry")
            .arg("3")
            .arg("--retry-delay")
            .arg("1")
            .arg("-A")
            .arg("Smills-RuntimeManager/2.0")
            .arg("-o")
            .arg(dest_path)
            .arg(&asset.download_url);
        cmd.creation_flags(CREATE_NO_WINDOW);

        if let Ok(mut child) = cmd.spawn() {
            let mut last_emit = std::time::Instant::now();
            loop {
                if is_token_cancelled(cancel_gen, cancel_flag) {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = fs::remove_file(dest_path);
                    emit_all_progress(app, dl_id, runtime_id, "cancelled", &asset.name, 0, asset.size, "cancelled", Some("Cancelled".to_string()));
                    return Err("Cancelled".to_string());
                }
                if let Ok(Some(status)) = child.try_wait() {
                    if status.success() {
                        let actual_len = fs::metadata(dest_path).map(|m| m.len()).unwrap_or(asset.size);
                        let total = if asset.size > 0 { asset.size } else { actual_len };
                        emit_all_progress(app, dl_id, runtime_id, stage, &asset.name, actual_len, total, "running", None);
                        return Ok(());
                    } else {
                        break;
                    }
                }
                if let Ok(meta) = fs::metadata(dest_path) {
                    if last_emit.elapsed() >= Duration::from_millis(200) {
                        last_emit = std::time::Instant::now();
                        emit_all_progress(app, dl_id, runtime_id, stage, &asset.name, meta.len(), asset.size, "running", None);
                    }
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        }
    }

    let resp = client
        .get(&asset.download_url)
        .send()
        .await
        .map_err(|e| format!("Network request failed for {}: {}", asset.name, e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {} while downloading {}", resp.status(), asset.name));
    }

    let total_size = resp.content_length().unwrap_or(asset.size);
    let mut file = tokio::fs::File::create(dest_path)
        .await
        .map_err(|e| format!("Failed to create {}: {}", dest_path.display(), e))?;

    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;

    let mut stream = resp.bytes_stream();
    let mut downloaded = 0u64;
    let mut last_emit = std::time::Instant::now();

    while let Some(chunk_res) = stream.next().await {
        if is_token_cancelled(cancel_gen, cancel_flag) {
            drop(file);
            let _ = fs::remove_file(dest_path);
            emit_all_progress(app, dl_id, runtime_id, "cancelled", &asset.name, 0, total_size, "cancelled", Some("Cancelled".to_string()));
            return Err("Cancelled".to_string());
        }
        let chunk = chunk_res.map_err(|e| format!("Stream interrupted: {}", e))?;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Disk write error: {}", e))?;
        downloaded += chunk.len() as u64;
        if last_emit.elapsed() >= Duration::from_millis(200) {
            last_emit = std::time::Instant::now();
            emit_all_progress(app, dl_id, runtime_id, stage, &asset.name, downloaded, total_size, "running", None);
        }
    }

    file.flush().await.map_err(|e| format!("Disk flush error: {}", e))?;
    emit_all_progress(app, dl_id, runtime_id, stage, &asset.name, downloaded, total_size, "running", None);
    Ok(())
}

async fn verify_sha256(path: &Path, expected_hex: &str) -> Result<(), String> {
    let p = path.to_path_buf();
    let exp = expected_hex.trim().to_lowercase();
    tokio::task::spawn_blocking(move || {
        let mut file = fs::File::open(&p).map_err(|e| format!("Open for SHA256 failed: {}", e))?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 65536];
        loop {
            let n = file.read(&mut buf).map_err(|e| format!("Read for SHA256 failed: {}", e))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        let actual: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect();
        if actual != exp {
            return Err(format!(
                "SHA-256 checksum mismatch for {}: expected {}, got {}",
                p.file_name().unwrap_or_default().to_string_lossy(),
                exp,
                actual
            ));
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("SHA-256 task failed: {}", e))?
}

fn validate_tar_entries(archive_path: &Path, is_gzip: bool) -> Result<(), String> {
    let mut list_cmd = std::process::Command::new("tar");
    if is_gzip {
        list_cmd.arg("-tzf").arg(archive_path);
    } else {
        list_cmd.arg("-tf").arg(archive_path);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        list_cmd.creation_flags(0x0800_0000);
    }
    let list_out = list_cmd
        .output()
        .map_err(|e| format!("Failed to inspect archive with tar: {}", e))?;
    if !list_out.status.success() {
        return Err(format!(
            "Archive listing failed: {}",
            String::from_utf8_lossy(&list_out.stderr)
        ));
    }
    let listing = String::from_utf8_lossy(&list_out.stdout);
    for raw_line in listing.lines() {
        let entry = raw_line.trim_end_matches('\r');
        if entry.is_empty() {
            continue;
        }
        if entry.starts_with('/')
            || entry.starts_with('\\')
            || entry.starts_with('~')
            || entry.contains(':')
            || entry.contains('\0')
            || entry.split(['/', '\\']).any(|seg| seg == "..")
        {
            return Err(format!("Refusing unsafe archive entry: {}", entry));
        }
    }
    Ok(())
}

fn extract_targz_pure_rust(archive_path: &Path, target_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(target_dir).map_err(|e| format!("Cannot create extract dir: {}", e))?;
    let file = fs::File::open(archive_path)
        .map_err(|e| format!("Cannot open archive {}: {}", archive_path.display(), e))?;
    let gz = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(gz);
    archive.set_preserve_permissions(true);

    let entries = archive
        .entries()
        .map_err(|e| format!("Failed to read tar.gz entries: {}", e))?;

    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("Corrupt tar.gz entry: {}", e))?;
        let rel_path = entry
            .path()
            .map_err(|e| format!("Invalid archive entry path: {}", e))?
            .into_owned();
        let path_str = rel_path.to_string_lossy();
        if rel_path.is_absolute()
            || path_str.starts_with('/')
            || path_str.starts_with('\\')
            || path_str.starts_with('~')
            || path_str.contains(':')
            || path_str.contains('\0')
            || rel_path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_)))
        {
            return Err(format!("Refusing unsafe archive entry: {}", path_str));
        }
        entry
            .unpack_in(target_dir)
            .map_err(|e| format!("Failed to unpack {}: {}", path_str, e))?;
    }
    Ok(())
}

fn extract_archive_to_dir(archive_path: &Path, target_dir: &Path) -> Result<(), String> {
    let name_lower = archive_path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let is_gzip = name_lower.ends_with(".tar.gz") || name_lower.ends_with(".tgz");

    if is_gzip {
        extract_targz_pure_rust(archive_path, target_dir)?;
    } else {
        validate_tar_entries(archive_path, false)?;
        fs::create_dir_all(target_dir).map_err(|e| format!("Cannot create extract dir: {}", e))?;
        let mut cmd = std::process::Command::new("tar");
        cmd.arg("-xf").arg(archive_path).arg("-C").arg(target_dir);

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let out = cmd.output().map_err(|e| format!("Failed to invoke tar: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "Archive extraction failed: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }

    flatten_single_subdir_if_needed(target_dir)?;
    Ok(())
}

fn flatten_single_subdir_if_needed(dir: &Path) -> Result<(), String> {
    let exe_name = exe_filename();
    if dir.join(exe_name).is_file() {
        return Ok(());
    }

    let entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();

    if entries.len() == 1 && entries[0].is_dir() {
        let sub = &entries[0];
        for inner in fs::read_dir(sub).map_err(|e| e.to_string())?.flatten() {
            let src = inner.path();
            let dst = dir.join(inner.file_name());
            fs::rename(&src, &dst).map_err(|e| format!("Flatten rename failed: {}", e))?;
        }
        let _ = fs::remove_dir(sub);
    }
    Ok(())
}

fn find_executable_relative(dir: &Path, exe_name: &str) -> Option<String> {
    fn walk(base: &Path, cur: &Path, exe_name: &str, depth: usize) -> Option<String> {
        let direct = cur.join(exe_name);
        if direct.is_file() {
            if let Ok(rel) = direct.strip_prefix(base) {
                return Some(rel.to_string_lossy().replace('\\', "/"));
            }
        }
        if depth >= 3 {
            return None;
        }
        if let Ok(entries) = fs::read_dir(cur) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(found) = walk(base, &p, exe_name, depth + 1) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }
    walk(dir, dir, exe_name, 0)
}

#[cfg(unix)]
fn ensure_executable_perms(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                ensure_executable_perms(&p);
            } else if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if name.starts_with("llama")
                    || name.contains(".so")
                    || name.ends_with(".dylib")
                    || !name.contains('.')
                {
                    if let Ok(meta) = fs::metadata(&p) {
                        let mut perms = meta.permissions();
                        perms.set_mode(0o755);
                        let _ = fs::set_permissions(&p, perms);
                    }
                }
            }
        }
    }
}


fn link_vendor_into_backend(vendor_dir: &Path, backend_exe_dir: &Path) {
    let Ok(entries) = fs::read_dir(vendor_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let src = entry.path();
        if !src.is_file() {
            continue;
        }
        let fname = entry.file_name();
        if fname == "vendor-manifest.json" {
            continue;
        }
        let dst = backend_exe_dir.join(&fname);
        if !dst.exists() {
            if fs::hard_link(&src, &dst).is_err() {
                let _ = fs::copy(&src, &dst);
            }
        }
    }
}

fn cleanup_old_versions(app: &AppHandle, backend_id: &str, state: &RuntimeState) {
    if state.max_versions_per_backend == 0 {
        return;
    }
    let mut matching: Vec<InstalledRuntime> = scan_installed_runtimes(app)
        .into_iter()
        .filter(|r| r.backend_id == backend_id && r.runtime_id != "llama.cpp-legacy-bin")
        .collect();

    if matching.len() <= state.max_versions_per_backend {
        return;
    }

    matching.sort_by(|a, b| {
        b.installed_at
            .cmp(&a.installed_at)
            .then_with(|| b.build_number.cmp(&a.build_number))
    });

    for old in matching.into_iter().skip(state.max_versions_per_backend) {
        if old.is_active || old.is_previous {
            continue;
        }
        let _ = fs::remove_dir_all(&old.install_dir);
    }
}


#[tauri::command]
pub async fn get_runtime_overview(
    app: AppHandle,
    force_refresh: Option<bool>,
) -> Result<RuntimeOverview, String> {
    let hw = tokio::task::spawn_blocking(detect_hardware_capabilities)
        .await
        .map_err(|e| format!("Hardware detection failed: {}", e))?;

    let (catalog, offline_fallback) =
        fetch_runtime_catalog(&app, &hw, force_refresh.unwrap_or(false)).await;

    let mut state = load_state(&app);
    if !offline_fallback {
        state.last_checked_at = Some(now_unix());
        let _ = save_state(&app, &state);
    }

    let installed = scan_installed_runtimes(&app);
    let active = installed.iter().find(|r| r.is_active);
    let current_backend = active
        .map(|r| r.backend_id.clone())
        .filter(|b| b != "legacy")
        .unwrap_or_else(|| hw.recommended_backend.clone());

    let target_release = catalog.iter().find(|rel| rel.channel == state.channel);
    let update_available = target_release.and_then(|rel| {
        let backend_opt = rel
            .backends
            .iter()
            .find(|b| b.backend_id == current_backend && b.compatible)
            .or_else(|| rel.backends.iter().find(|b| b.recommended))
            .or_else(|| rel.backends.iter().find(|b| b.compatible));

        let backend_opt = backend_opt?;
        let current_build = active.map(|a| a.build_number);
        let needs = match current_build {
            None => true,
            Some(cur) => cur < rel.build_number,
        };
        if needs {
            Some(UpdateAvailableInfo {
                current_runtime_id: active.map(|a| a.runtime_id.clone()),
                current_build,
                target_release_id: rel.release_id.clone(),
                target_version_tag: rel.version_tag.clone(),
                target_build: rel.build_number,
                target_backend_id: backend_opt.backend_id.clone(),
                download_size: backend_opt.total_download_size,
            })
        } else {
            None
        }
    });

    Ok(RuntimeOverview {
        state,
        hardware: hw,
        installed,
        catalog,
        update_available,
        runtimes_dir: runtimes_root_dir(&app).to_string_lossy().to_string(),
        offline_fallback,
    })
}

#[tauri::command]
pub async fn install_runtime(
    app: AppHandle,
    release_id: String,
    backend_id: Option<String>,
    activate: Option<bool>,
) -> Result<InstalledRuntime, String> {
    let _install_guard = install_lock().lock().await;
    let (cancel_gen, cancel_flag) = begin_install_token();

    let hw = tokio::task::spawn_blocking(detect_hardware_capabilities)
        .await
        .map_err(|e| format!("Hardware detection failed: {}", e))?;

    let (catalog, _) = fetch_runtime_catalog(&app, &hw, false).await;
    let rel = catalog
        .iter()
        .find(|r| r.release_id == release_id || r.build_tag == release_id)
        .cloned()
        .ok_or_else(|| format!("Release '{}' not found in catalog", release_id))?;

    let backend_opt = if let Some(ref req_id) = backend_id {
        rel.backends
            .iter()
            .find(|b| &b.backend_id == req_id)
            .or_else(|| rel.backends.iter().find(|b| b.recommended))
            .or_else(|| rel.backends.iter().find(|b| b.compatible))
    } else {
        rel.backends
            .iter()
            .find(|b| b.recommended)
            .or_else(|| rel.backends.iter().find(|b| b.backend_id == hw.recommended_backend && b.compatible))
            .or_else(|| rel.backends.iter().find(|b| b.compatible))
    }
    .cloned()
    .ok_or_else(|| {
        format!(
            "Backend '{}' unavailable for {}",
            backend_id.unwrap_or_else(|| hw.recommended_backend.clone()),
            rel.release_id
        )
    })?;

    let runtime_id = format!(
        "llama.cpp-{}-{}-{}-{}",
        hw.os, hw.arch, backend_opt.backend_id, rel.build_tag
    );
    let final_dir = backends_dir(&app).join(&runtime_id);

    if final_dir.join("runtime-manifest.json").is_file() {
        if activate.unwrap_or(true) {
            return select_runtime(app, runtime_id).await;
        }
        if let Some(existing) = scan_installed_runtimes(&app)
            .into_iter()
            .find(|r| r.runtime_id == runtime_id)
        {
            return Ok(existing);
        }
    }

    let client = github_client(900)?;
    let job_staging = staging_dir(&app).join(format!("{}-{}", runtime_id, now_unix()));
    let _ = fs::remove_dir_all(&job_staging);
    fs::create_dir_all(&job_staging).map_err(|e| format!("Staging dir error: {}", e))?;

    let dl_id_base = now_unix();

    let run_install = async {
        let mut resolved_vendor_dir: Option<PathBuf> = None;
        if let (Some(vid), Some(v_asset)) = (&backend_opt.vendor_id, &backend_opt.vendor_asset) {
            let vdir = vendors_dir(&app).join(vid);
            resolved_vendor_dir = Some(vdir.clone());

            if !is_vendor_cached(&app, vid, v_asset.sha256.as_deref()) {
                let v_fname = Path::new(&v_asset.name)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|n| !n.is_empty() && *n != "." && *n != "..")
                    .ok_or_else(|| format!("Invalid vendor archive name '{}'", v_asset.name))?;
                let v_archive = job_staging.join(v_fname);
                download_asset(
                    &client,
                    &app,
                    v_asset,
                    &v_archive,
                    dl_id_base + 1,
                    &runtime_id,
                    "downloading_vendor",
                    cancel_gen,
                    &cancel_flag,
                )
                .await?;

                let exp_sha = v_asset.sha256.as_deref().ok_or_else(|| {
                    format!(
                        "Missing SHA-256 digest on vendor asset '{}' — refusing unverified download.",
                        v_asset.name
                    )
                })?;
                emit_all_progress(
                    &app,
                    dl_id_base + 1,
                    &runtime_id,
                    "verifying",
                    &v_asset.name,
                    100,
                    100,
                    "running",
                    None,
                );
                verify_sha256(&v_archive, exp_sha).await?;

                let v_unpacked = job_staging.join("vendor_unpacked");
                extract_archive_to_dir(&v_archive, &v_unpacked)?;
                let _ = fs::remove_file(&v_archive);

                let v_manifest = VendorManifest {
                    vendor_id: vid.clone(),
                    sha256: v_asset.sha256.clone(),
                    installed_at: now_unix(),
                    size_bytes: dir_size_bytes(&v_unpacked),
                };
                fs::write(
                    v_unpacked.join("vendor-manifest.json"),
                    serde_json::to_string_pretty(&v_manifest).unwrap_or_default(),
                )
                .map_err(|e| format!("Failed to write vendor manifest: {}", e))?;

                fs::create_dir_all(vendors_dir(&app)).map_err(|e| e.to_string())?;
                atomic_move_dir(&v_unpacked, &vdir)?;
            }
        }

        let main_fname = Path::new(&backend_opt.main_asset.name)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty() && *n != "." && *n != "..")
            .ok_or_else(|| format!("Invalid backend archive name '{}'", backend_opt.main_asset.name))?;
        let main_archive = job_staging.join(main_fname);
        download_asset(
            &client,
            &app,
            &backend_opt.main_asset,
            &main_archive,
            dl_id_base,
            &runtime_id,
            "downloading_backend",
            cancel_gen,
            &cancel_flag,
        )
        .await?;

        let exp_sha = backend_opt.main_asset.sha256.as_deref().ok_or_else(|| {
            format!(
                "Missing SHA-256 digest on backend asset '{}' — refusing unverified download.",
                backend_opt.main_asset.name
            )
        })?;
        emit_all_progress(
            &app,
            dl_id_base,
            &runtime_id,
            "verifying",
            &backend_opt.main_asset.name,
            100,
            100,
            "running",
            None,
        );
        verify_sha256(&main_archive, exp_sha).await?;

        emit_all_progress(
            &app,
            dl_id_base,
            &runtime_id,
            "extracting",
            &backend_opt.main_asset.name,
            100,
            100,
            "running",
            None,
        );
        let unpacked_dir = job_staging.join("backend_unpacked");
        extract_archive_to_dir(&main_archive, &unpacked_dir)?;
        let _ = fs::remove_file(&main_archive);

        #[cfg(unix)]
        ensure_executable_perms(&unpacked_dir);

        let exe_rel = find_executable_relative(&unpacked_dir, exe_filename())
            .ok_or_else(|| format!("Archive did not contain {}", exe_filename()))?;
        let exe_abs = unpacked_dir.join(&exe_rel);

        if let Some(ref vdir) = resolved_vendor_dir {
            if let Some(exe_parent) = exe_abs.parent() {
                link_vendor_into_backend(vdir, exe_parent);
            }
        }

        #[cfg(windows)]
        {
            ensure_app_local_vc_dlls(&app);
            if let Some(exe_parent) = exe_abs.parent() {
                ensure_app_local_vc_dlls_in_dir(exe_parent);
            }
        }

        emit_all_progress(
            &app,
            dl_id_base,
            &runtime_id,
            "testing",
            &backend_opt.main_asset.name,
            100,
            100,
            "running",
            None,
        );
        let probed_build = probe_binary_version(&exe_abs, resolved_vendor_dir.as_deref())?;
        let actual_build = probed_build.unwrap_or(rel.build_number);

        let manifest = StoredRuntimeManifest {
            runtime_id: runtime_id.clone(),
            family: "llama.cpp".to_string(),
            backend_id: backend_opt.backend_id.clone(),
            display_name: backend_opt.display_name.clone(),
            channel: rel.channel.clone(),
            version_tag: rel.version_tag.clone(),
            build_tag: rel.build_tag.clone(),
            build_number: actual_build,
            executable_rel_path: exe_rel,
            vendor_id: backend_opt.vendor_id.clone(),
            size_bytes: dir_size_bytes(&unpacked_dir),
            installed_at: now_unix(),
            sha256: backend_opt.main_asset.sha256.clone(),
            verified: true,
        };
        fs::write(
            unpacked_dir.join("runtime-manifest.json"),
            serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?,
        )
        .map_err(|e| format!("Failed to write runtime-manifest.json: {}", e))?;

        fs::create_dir_all(backends_dir(&app)).map_err(|e| e.to_string())?;
        atomic_move_dir(&unpacked_dir, &final_dir)?;

        Ok::<(), String>(())
    }
    .await;

    let _ = fs::remove_dir_all(&job_staging);

    if let Err(err) = run_install {
        emit_all_progress(
            &app,
            dl_id_base,
            &runtime_id,
            "error",
            &backend_opt.main_asset.name,
            0,
            0,
            "error",
            Some(err.clone()),
        );
        return Err(err);
    }

    if activate.unwrap_or(true) {
        let mut st = load_state(&app);
        if st.active_runtime_id.as_deref() != Some(&runtime_id) {
            st.previous_runtime_id = st.active_runtime_id.clone();
            st.active_runtime_id = Some(runtime_id.clone());
        }
        save_state(&app, &st)?;
        cleanup_old_versions(&app, &backend_opt.backend_id, &st);
    }

    emit_all_progress(
        &app,
        dl_id_base,
        &runtime_id,
        "done",
        &format!("llama.cpp ({})", rel.version_tag),
        100,
        100,
        "done",
        None,
    );

    scan_installed_runtimes(&app)
        .into_iter()
        .find(|r| r.runtime_id == runtime_id)
        .ok_or_else(|| "Installed runtime could not be reloaded".to_string())
}

#[tauri::command]
pub async fn select_runtime(app: AppHandle, runtime_id: String) -> Result<InstalledRuntime, String> {
    validate_runtime_id(&runtime_id)?;
    let items = scan_installed_runtimes(&app);
    let target = items
        .into_iter()
        .find(|r| r.runtime_id == runtime_id)
        .ok_or_else(|| format!("Runtime '{}' is not installed", runtime_id))?;

    let exe = PathBuf::from(&target.install_dir).join(&target.executable_rel_path);
    let vdir = target.vendor_id.as_ref().map(|v| vendors_dir(&app).join(v));
    probe_binary_version(&exe, vdir.as_deref())?;

    let mut state = load_state(&app);
    if state.active_runtime_id.as_deref() != Some(&runtime_id) {
        state.previous_runtime_id = state.active_runtime_id.clone();
        state.active_runtime_id = Some(runtime_id.clone());
        save_state(&app, &state)?;
    }

    scan_installed_runtimes(&app)
        .into_iter()
        .find(|r| r.runtime_id == runtime_id)
        .ok_or_else(|| "Runtime vanished after selection".to_string())
}

#[tauri::command]
pub async fn rollback_runtime(app: AppHandle) -> Result<InstalledRuntime, String> {
    let state = load_state(&app);
    let prev = state
        .previous_runtime_id
        .ok_or_else(|| "No previous runtime available for rollback".to_string())?;
    select_runtime(app, prev).await
}

#[tauri::command]
pub async fn remove_runtime(app: AppHandle, runtime_id: String) -> Result<(), String> {
    validate_runtime_id(&runtime_id)?;
    if runtime_id == "llama.cpp-legacy-bin" {
        return Err("Cannot delete legacy ~/.smills/bin slot from Runtime Manager".to_string());
    }
    let state = load_state(&app);
    if state.active_runtime_id.as_deref() == Some(&runtime_id) {
        return Err("Cannot delete the currently active runtime. Switch to another version first.".to_string());
    }
    let backends_root = backends_dir(&app);
    let target_dir = backends_root.join(&runtime_id);
    if !target_dir.exists() {
        return Err(format!("Runtime directory not found: {}", target_dir.display()));
    }
    let canon_backends = fs::canonicalize(&backends_root)
        .map_err(|e| format!("Failed to resolve backends directory: {}", e))?;
    let canon_target = fs::canonicalize(&target_dir)
        .map_err(|e| format!("Failed to resolve runtime directory: {}", e))?;
    if canon_target.parent() != Some(canon_backends.as_path()) {
        return Err("Invalid runtime path outside backends directory".to_string());
    }

    let exe = canon_target.join(exe_filename());
    if exe.is_file() {
        #[cfg(windows)]
        if fs::OpenOptions::new().write(true).open(&exe).is_err() {
            return Err("Runtime binary is currently running. Stop the active model server first.".to_string());
        }
    }

    fs::remove_dir_all(&canon_target).map_err(|e| format!("Failed to remove runtime: {}", e))?;

    if state.previous_runtime_id.as_deref() == Some(&runtime_id) {
        let mut st = state;
        st.previous_runtime_id = None;
        let _ = save_state(&app, &st);
    }
    Ok(())
}

#[tauri::command]
pub async fn update_runtime_settings(
    app: AppHandle,
    channel: Option<UpdateChannel>,
    auto_update: Option<bool>,
    max_versions_per_backend: Option<usize>,
) -> Result<RuntimeState, String> {
    let mut state = load_state(&app);
    if let Some(ch) = channel {
        state.channel = ch;
    }
    if let Some(au) = auto_update {
        state.auto_update = au;
    }
    if let Some(max_v) = max_versions_per_backend {
        state.max_versions_per_backend = max_v;
    }
    save_state(&app, &state)?;
    Ok(state)
}

#[tauri::command]
pub async fn open_runtime_folder(app: AppHandle, runtime_id: Option<String>) -> Result<(), String> {
    let target = if let Some(id) = runtime_id {
        let items = scan_installed_runtimes(&app);
        items
            .into_iter()
            .find(|r| r.runtime_id == id)
            .map(|r| PathBuf::from(r.install_dir))
            .unwrap_or_else(|| backends_dir(&app))
    } else {
        runtimes_root_dir(&app)
    };
    let _ = fs::create_dir_all(&target);

    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn maybe_auto_update_runtime(app: AppHandle) -> Result<Option<InstalledRuntime>, String> {
    let overview = get_runtime_overview(app.clone(), Some(false)).await?;
    if !overview.state.auto_update {
        return Ok(None);
    }
    if let Some(upd) = overview.update_available {
        let installed = install_runtime(
            app,
            upd.target_release_id,
            Some(upd.target_backend_id),
            Some(true),
        )
        .await?;
        return Ok(Some(installed));
    }
    Ok(None)
}


#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DependencyReport {
    pub installed: bool,
    pub current_version: Option<String>,
    pub current_build: Option<u64>,
    pub latest_version: String,
    pub latest_build: u64,
    pub needs_update: bool,
    pub recommended_backend: String,
    pub gpu_name: Option<String>,
    pub vram_mb: u64,
    pub bin_dir: String,
    pub release_title: Option<String>,
    pub release_notes: Option<String>,
    pub release_date: Option<String>,
    pub release_url: Option<String>,
}

#[tauri::command]
pub async fn check_dependencies(app: AppHandle) -> Result<DependencyReport, String> {
    let ov = get_runtime_overview(app.clone(), Some(false)).await?;
    let active = ov.installed.iter().find(|r| r.is_active);
    let target_rel = ov
        .catalog
        .iter()
        .find(|r| r.channel == ov.state.channel)
        .or_else(|| ov.catalog.first());

    let latest_ver = target_rel
        .map(|r| r.version_tag.clone())
        .unwrap_or_else(|| "v1.0.0".to_string());
    let latest_build = target_rel.map(|r| r.build_number).unwrap_or(0);

    Ok(DependencyReport {
        installed: active.is_some(),
        current_version: active.map(|a| format!("{} ({})", a.version_tag, a.build_tag)),
        current_build: active.map(|a| a.build_number),
        latest_version: latest_ver,
        latest_build,
        needs_update: ov.update_available.is_some(),
        recommended_backend: ov.hardware.recommended_backend,
        gpu_name: Some(ov.hardware.gpu_name),
        vram_mb: ov.hardware.vram_mb,
        bin_dir: active
            .map(|a| a.install_dir.clone())
            .unwrap_or_else(|| bin_dir(&app).unwrap_or_else(|_| runtimes_root_dir(&app)).to_string_lossy().to_string()),
        release_title: target_rel.map(|r| r.title.clone()),
        release_notes: target_rel.and_then(|r| r.notes.clone()),
        release_date: target_rel.map(|r| r.published_at.clone()),
        release_url: target_rel.map(|r| r.html_url.clone()),
    })
}

#[tauri::command]
pub async fn install_dependency_engine(
    app: AppHandle,
    backend: Option<String>,
) -> Result<String, String> {
    let ov = get_runtime_overview(app.clone(), Some(false)).await?;
    let target_rel = ov
        .catalog
        .iter()
        .find(|r| r.channel == ov.state.channel)
        .or_else(|| ov.catalog.first())
        .ok_or_else(|| "No release available in catalog".to_string())?;

    let installed = install_runtime(app, target_rel.release_id.clone(), backend, Some(true)).await?;
    Ok(format!("{} ({})", installed.version_tag, installed.build_tag))
}


fn validate_github_download_url(url_str: &str) -> Result<(), String> {
    let parsed = url::Url::parse(url_str).map_err(|e| format!("Invalid runtime URL: {}", e))?;
    if parsed.scheme() != "https" {
        return Err("Refusing non-HTTPS runtime URL".to_string());
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let allowed = host == "github.com"
        || host == "api.github.com"
        || host == "objects.githubusercontent.com"
        || host.ends_with(".githubusercontent.com");
    if !allowed {
        return Err(format!("Untrusted runtime download host: {}", host));
    }
    Ok(())
}

fn validate_runtime_id(runtime_id: &str) -> Result<(), String> {
    if runtime_id.is_empty()
        || runtime_id.len() > 128
        || runtime_id.contains("..")
        || !runtime_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err("Invalid runtime_id".to_string());
    }
    Ok(())
}

pub fn ort_runtime_dir(app: &AppHandle) -> PathBuf {
    runtimes_root_dir(app).join("ort")
}

const ORT_VERSION: &str = "1.31.0-dev.20260914-8d85527a0";
const ORT_REQUIRED_FILES: [(&str, &str); 2] = [
    (
        "ort-wasm-simd-threaded.asyncify.wasm",
        "49871f5a4409519797e127440868a6d1923339d9185907f301a5b2a1d90af082",
    ),
    (
        "ort-wasm-simd-threaded.asyncify.mjs",
        "0966b6105cd936744498aa60df7a22cbd47af3374dbc64a9ab561c08a71e3611",
    ),
];

static ORT_DOWNLOAD_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn ort_download_lock() -> &'static Mutex<()> {
    ORT_DOWNLOAD_LOCK.get_or_init(|| Mutex::new(()))
}

async fn verify_file_sha256(path: PathBuf, expected_hex: &'static str) -> bool {
    tokio::task::spawn_blocking(move || {
        let Ok(mut file) = fs::File::open(&path) else {
            return false;
        };
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 65536];
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => hasher.update(&buf[..n]),
                Err(_) => return false,
            }
        }
        let digest = hasher.finalize();
        let hex: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
        hex.eq_ignore_ascii_case(expected_hex)
    })
    .await
    .unwrap_or(false)
}

#[tauri::command]
pub async fn ensure_ort_runtime(app: AppHandle) -> Result<String, String> {
    let _guard = ort_download_lock().lock().await;
    let dir = ort_runtime_dir(&app);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Failed to create ORT runtime dir: {}", e))?;

    for &(filename, expected_sha) in &ORT_REQUIRED_FILES {
        let dst = dir.join(filename);
        if dst.is_file() && verify_file_sha256(dst.clone(), expected_sha).await {
            continue;
        }

        let urls = [
            format!("https://cdn.jsdelivr.net/npm/onnxruntime-web@{}/dist/{}", ORT_VERSION, filename),
            format!("https://unpkg.com/onnxruntime-web@{}/dist/{}", ORT_VERSION, filename),
        ];

        let mut downloaded = false;
        let mut last_err = String::new();
        for url in &urls {
            let resp = match crate::http_pool::stream_client().get(url).send().await {
                Ok(r) => r,
                Err(e) => {
                    last_err = format!("Request failed for {}: {}", filename, e);
                    continue;
                }
            };
            if !resp.status().is_success() {
                last_err = format!("HTTP {} fetching {}", resp.status(), filename);
                continue;
            }

            let part = dir.join(format!("{}.part", filename));
            let file_res = tokio::fs::File::create(&part).await;
            let mut file = match file_res {
                Ok(f) => f,
                Err(e) => {
                    last_err = format!("Failed to create temp ORT file: {}", e);
                    continue;
                }
            };

            let mut hasher = Sha256::new();
            let mut resp = resp;
            let mut stream_ok = true;
            loop {
                match resp.chunk().await {
                    Ok(Some(chunk)) => {
                        hasher.update(&chunk);
                        if let Err(e) = tokio::io::AsyncWriteExt::write_all(&mut file, &chunk).await {
                            last_err = format!("Write failed for {}: {}", filename, e);
                            stream_ok = false;
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        last_err = format!("Download interrupted for {}: {}", filename, e);
                        stream_ok = false;
                        break;
                    }
                }
            }

            if stream_ok {
                if let Err(e) = tokio::io::AsyncWriteExt::flush(&mut file).await {
                    last_err = format!("Flush failed for {}: {}", filename, e);
                    stream_ok = false;
                }
            }
            drop(file);

            if !stream_ok {
                let _ = tokio::fs::remove_file(&part).await;
                continue;
            }

            let actual_hex: String = hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect();
            if !actual_hex.eq_ignore_ascii_case(expected_sha) {
                let _ = tokio::fs::remove_file(&part).await;
                last_err = format!("SHA-256 mismatch for {}: got {}", filename, actual_hex);
                continue;
            }

            let _ = tokio::fs::remove_file(&dst).await;
            tokio::fs::rename(&part, &dst)
                .await
                .map_err(|e| format!("Failed to finalize {}: {}", filename, e))?;
            downloaded = true;
            break;
        }

        if !downloaded {
            return Err(format!("Failed to provision speech WASM runtime ({}): {}", filename, last_err));
        }
    }

    let base = if cfg!(windows) {
        "http://ort.localhost/".to_string()
    } else {
        "ort://localhost/".to_string()
    };
    Ok(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_win_assets() -> Vec<RuntimeAsset> {
        vec![
            RuntimeAsset {
                name: "llama-b9999-bin-win-cuda-13.5-x64.zip".to_string(),
                download_url: "https://github.com/ggml-org/llama.cpp/releases/download/b9999/llama-b9999-bin-win-cuda-13.5-x64.zip".to_string(),
                size: 100,
                sha256: None,
            },
            RuntimeAsset {
                name: "llama-b9999-bin-win-cuda-12.4-x64.zip".to_string(),
                download_url: "https://github.com/ggml-org/llama.cpp/releases/download/b9999/llama-b9999-bin-win-cuda-12.4-x64.zip".to_string(),
                size: 100,
                sha256: None,
            },
            RuntimeAsset {
                name: "llama-b9999-bin-win-vulkan-x64.zip".to_string(),
                download_url: "https://github.com/ggml-org/llama.cpp/releases/download/b9999/llama-b9999-bin-win-vulkan-x64.zip".to_string(),
                size: 50,
                sha256: None,
            },
            RuntimeAsset {
                name: "llama-b9999-bin-win-cpu-x64.zip".to_string(),
                download_url: "https://github.com/ggml-org/llama.cpp/releases/download/b9999/llama-b9999-bin-win-cpu-x64.zip".to_string(),
                size: 30,
                sha256: None,
            },
        ]
    }

    #[test]
    fn gtx_1060_picks_cuda_12_not_13() {
        let hw = HardwareCapabilities {
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            gpu_name: "NVIDIA GeForce GTX 1060 6GB".to_string(),
            gpu_vendor: "nvidia".to_string(),
            vram_mb: 6144,
            compute_cap: Some(6.1),
            cuda_driver_version: Some(12.6),
            nvidia_driver_str: Some("560.94".to_string()),
            has_avx2: true,
            recommended_backend: select_recommended_backend(
                "windows",
                "x86_64",
                "nvidia",
                6144,
                Some(6.1),
                Some(12.6),
            ),
        };
        let opts = build_backend_options_for_hw(&sample_win_assets(), &hw);
        let rec = opts.iter().find(|o| o.recommended).expect("recommended backend");
        assert_eq!(rec.backend_id, "cuda-12.4");
        let c13 = opts.iter().find(|o| o.backend_id == "cuda-13.5").unwrap();
        assert!(!c13.compatible);
    }

    #[test]
    fn rtx_2060_with_cuda_13_3_driver_skips_13_5() {
        let hw = HardwareCapabilities {
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            gpu_name: "NVIDIA GeForce RTX 2060".to_string(),
            gpu_vendor: "nvidia".to_string(),
            vram_mb: 6144,
            compute_cap: Some(7.5),
            cuda_driver_version: Some(13.3),
            nvidia_driver_str: Some("590.00".to_string()),
            has_avx2: true,
            recommended_backend: select_recommended_backend(
                "windows",
                "x86_64",
                "nvidia",
                6144,
                Some(7.5),
                Some(13.3),
            ),
        };
        let opts = build_backend_options_for_hw(&sample_win_assets(), &hw);
        let rec = opts.iter().find(|o| o.recommended).expect("recommended backend");
        assert_eq!(rec.backend_id, "cuda-12.4");
        let c13 = opts.iter().find(|o| o.backend_id == "cuda-13.5").unwrap();
        assert!(!c13.compatible);
    }

    #[test]
    fn rtx_4070_with_cuda_13_5_picks_cuda_13_5() {
        let hw = HardwareCapabilities {
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            gpu_name: "NVIDIA GeForce RTX 4070".to_string(),
            gpu_vendor: "nvidia".to_string(),
            vram_mb: 12288,
            compute_cap: Some(8.9),
            cuda_driver_version: Some(13.5),
            nvidia_driver_str: Some("595.00".to_string()),
            has_avx2: true,
            recommended_backend: select_recommended_backend(
                "windows",
                "x86_64",
                "nvidia",
                12288,
                Some(8.9),
                Some(13.5),
            ),
        };
        let opts = build_backend_options_for_hw(&sample_win_assets(), &hw);
        let rec = opts.iter().find(|o| o.recommended).expect("recommended backend");
        assert_eq!(rec.backend_id, "cuda-13.5");
    }

    #[test]
    fn amd_radeon_picks_vulkan() {
        let hw = HardwareCapabilities {
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            gpu_name: "AMD Radeon RX 7800 XT".to_string(),
            gpu_vendor: "amd".to_string(),
            vram_mb: 16384,
            compute_cap: None,
            cuda_driver_version: None,
            nvidia_driver_str: None,
            has_avx2: true,
            recommended_backend: select_recommended_backend(
                "windows",
                "x86_64",
                "amd",
                16384,
                None,
                None,
            ),
        };
        let opts = build_backend_options_for_hw(&sample_win_assets(), &hw);
        let rec = opts.iter().find(|o| o.recommended).expect("recommended backend");
        assert_eq!(rec.backend_id, "vulkan");
    }

    #[test]
    fn no_gpu_picks_cpu() {
        let hw = HardwareCapabilities {
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            gpu_name: "Microsoft Basic Display Adapter".to_string(),
            gpu_vendor: "unknown".to_string(),
            vram_mb: 0,
            compute_cap: None,
            cuda_driver_version: None,
            nvidia_driver_str: None,
            has_avx2: true,
            recommended_backend: select_recommended_backend(
                "windows",
                "x86_64",
                "unknown",
                0,
                None,
                None,
            ),
        };
        let opts = build_backend_options_for_hw(&sample_win_assets(), &hw);
        let rec = opts.iter().find(|o| o.recommended).expect("recommended backend");
        assert_eq!(rec.backend_id, "cpu");
    }
}
