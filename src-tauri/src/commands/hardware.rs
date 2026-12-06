use serde::{Deserialize, Serialize};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use sysinfo::{Disks, System};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuDeviceInfo {
    pub index: usize,
    pub name: String,
    pub vram_mb: u64,
    pub backend: String,
    pub compute_cap: Option<f32>,
    pub cuda_driver_version: Option<f32>,
    pub is_integrated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct HardwareInfo {
    pub cpu_name: String,
    pub cpu_cores: usize,
    pub cpu_frequency_mhz: u64,
    pub cpu_arch: String,
    pub cpu_features: Vec<String>,
    pub total_ram_mb: u64,
    pub used_ram_mb: u64,
    pub available_ram_mb: u64,
    pub os_name: String,
    pub os_version: String,
    pub gpu_name: String,
    pub gpu_vram_mb: u64,
    pub gpu_backend: String,
    pub has_usable_gpu: bool,
    pub compute_cap: Option<f32>,
    pub cuda_driver_version: Option<f32>,
    pub gpus: Vec<GpuDeviceInfo>,
    pub total_gpu_vram_mb: u64,
    pub disk_total_gb: f64,
    pub disk_used_gb: f64,
    pub disk_free_gb: f64,
    pub disk_mount: String,
}

static HW_INFO_CACHE: std::sync::OnceLock<HardwareInfo> = std::sync::OnceLock::new();

pub fn collect_hardware_info() -> HardwareInfo {
    HW_INFO_CACHE.get_or_init(collect_hardware_info_uncached).clone()
}

fn collect_hardware_info_uncached() -> HardwareInfo {
    let mut sys = System::new_all();
    sys.refresh_all();

    let cpu_name = sys
        .cpus()
        .first()
        .map(|c| c.brand().to_string())
        .unwrap_or_else(|| "Unknown CPU".to_string());

    let cpu_cores = sys.cpus().len();
    let cpu_frequency = sys
        .cpus()
        .first()
        .map(|c| c.frequency())
        .unwrap_or(0);

    let total_ram_mb = sys.total_memory() / (1024 * 1024);
    let used_ram_mb = sys.used_memory() / (1024 * 1024);
    let available_ram_mb = sys.available_memory() / (1024 * 1024);

    let os_name = System::name().unwrap_or_else(|| "Unknown".to_string());
    let os_version = System::os_version().unwrap_or_else(|| "Unknown".to_string());

    let gpus = detect_all_gpus(total_ram_mb);
    let primary = gpus
        .iter()
        .find(|g| !g.is_integrated)
        .or_else(|| gpus.first())
        .cloned();
    let (gpu_name, gpu_vram_mb, compute_cap, cuda_driver_version) = match &primary {
        Some(g) => (
            g.name.clone(),
            g.vram_mb,
            g.compute_cap,
            g.cuda_driver_version,
        ),
        None => ("Software / CPU Only".to_string(), 0, None, None),
    };
    let has_usable_gpu = !gpus.is_empty() && !(gpu_vram_mb == 0 && compute_cap.is_none());
    let gpu_backend = if has_usable_gpu {
        primary
            .as_ref()
            .map(|g| g.backend.clone())
            .unwrap_or_else(|| detect_gpu_backend(&gpu_name))
    } else {
        "Software / CPU Only".to_string()
    };
    let discrete_vram: u64 = gpus
        .iter()
        .filter(|g| !g.is_integrated)
        .map(|g| g.vram_mb)
        .sum();
    let total_gpu_vram_mb = if discrete_vram > 0 {
        discrete_vram
    } else {
        gpus.iter().map(|g| g.vram_mb).sum()
    };
    let cpu_arch = std::env::consts::ARCH.to_string();
    let cpu_features = detect_cpu_features();
    let (disk_total_gb, disk_used_gb, disk_free_gb, disk_mount) = detect_primary_disk();

    HardwareInfo {
        cpu_name,
        cpu_cores,
        cpu_frequency_mhz: cpu_frequency,
        cpu_arch,
        cpu_features,
        total_ram_mb,
        used_ram_mb,
        available_ram_mb,
        os_name,
        os_version,
        gpu_name,
        gpu_vram_mb,
        gpu_backend,
        has_usable_gpu,
        compute_cap,
        cuda_driver_version,
        gpus,
        total_gpu_vram_mb,
        disk_total_gb,
        disk_used_gb,
        disk_free_gb,
        disk_mount,
    }
}

fn detect_primary_disk() -> (f64, f64, f64, String) {
    let disks = Disks::new_with_refreshed_list();
    let exe_path = std::env::current_exe().ok();

    let best = disks
        .list()
        .iter()
        .filter(|d| d.total_space() > 0)
        .max_by_key(|d| {
            let mount = d.mount_point();
            let matches_exe = exe_path
                .as_ref()
                .map(|p| p.starts_with(mount))
                .unwrap_or(false);
            let mount_len = mount.to_string_lossy().len();
            (matches_exe as u8, mount_len, d.total_space())
        });

    if let Some(d) = best {
        let gib = 1024.0 * 1024.0 * 1024.0;
        let total = d.total_space() as f64 / gib;
        let free = d.available_space() as f64 / gib;
        let used = (total - free).max(0.0);
        let mount = d.mount_point().to_string_lossy().to_string();
        return (total, used, free, mount);
    }
    (0.0, 0.0, 0.0, String::new())
}

#[tauri::command]
pub async fn get_hardware_info() -> Result<HardwareInfo, String> {
    tokio::task::spawn_blocking(collect_hardware_info)
        .await
        .map_err(|e| format!("Hardware detection failed: {}", e))
}

fn detect_cpu_features() -> Vec<String> {
    let mut feats = Vec::new();
    #[cfg(target_arch = "x86_64")]
    {
        if std::is_x86_feature_detected!("sse4.1") {
            feats.push("SSE4.1".to_string());
        }
        if std::is_x86_feature_detected!("avx") {
            feats.push("AVX".to_string());
        }
        if std::is_x86_feature_detected!("avx2") {
            feats.push("AVX2".to_string());
        }
        if std::is_x86_feature_detected!("fma") {
            feats.push("FMA".to_string());
        }
        if std::is_x86_feature_detected!("avx512f") {
            feats.push("AVX-512".to_string());
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        feats.push("NEON".to_string());
        feats.push("ASIMD".to_string());
    }
    if feats.is_empty() {
        feats.push("x86_64".to_string());
    }
    feats
}

fn detect_gpu_backend(gpu_name: &str) -> String {
    let lower = gpu_name.to_lowercase();
    if lower.contains("nvidia")
        || lower.contains("geforce")
        || lower.contains("rtx")
        || lower.contains("gtx")
        || lower.contains("quadro")
        || lower.contains("tesla")
    {
        "CUDA".to_string()
    } else if lower.contains("radeon") || lower.contains("amd") {
        "ROCm / Vulkan".to_string()
    } else if lower.contains("apple")
        || lower.contains("m1")
        || lower.contains("m2")
        || lower.contains("m3")
        || lower.contains("m4")
        || lower.contains("m5")
    {
        "Metal".to_string()
    } else if lower.contains("intel") || lower.contains("arc") {
        "oneAPI / Vulkan".to_string()
    } else {
        "Direct3D / Vulkan".to_string()
    }
}

fn run_command_with_timeout(mut cmd: Command, timeout: Duration) -> Option<String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().ok()?;
    let stdout_pipe = child.stdout.take();
    let reader_handle = stdout_pipe.map(|mut pipe| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let bytes = reader_handle
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();
                return Some(String::from_utf8_lossy(&bytes).to_string());
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    }
}

pub fn parse_nvidia_smi_header(text: &str) -> (Option<f32>, Option<String>) {
    let mut driver_str = None;
    let mut cuda_ver = None;

    if let Some(pos) = text.find("Driver Version:") {
        let rest = text[pos + 15..].trim_start();
        let val: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
        if !val.is_empty() {
            driver_str = Some(val);
        }
    } else if let Some(pos) = text.find("KMD Version:") {
        let rest = text[pos + 12..].trim_start();
        let val: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
        if !val.is_empty() {
            driver_str = Some(val);
        }
    } else if let Some(pos) = text.find("NVIDIA-SMI ") {
        let rest = text[pos + 11..].trim_start();
        let val: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
        if !val.is_empty() {
            driver_str = Some(val);
        }
    }

    if let Some(pos) = text.find("CUDA Version:") {
        let rest = text[pos + 13..].trim_start();
        let val: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if let Ok(v) = val.parse::<f32>() {
            cuda_ver = Some(v);
        }
    } else if let Some(pos) = text.find("CUDA UMD Version:") {
        let rest = text[pos + 17..].trim_start();
        let val: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if let Ok(v) = val.parse::<f32>() {
            cuda_ver = Some(v);
        }
    }

    (cuda_ver, driver_str)
}

pub fn probe_nvidia_cuda_header() -> (Option<f32>, Option<String>) {
    let cmd = Command::new("nvidia-smi");
    let Some(text) = run_command_with_timeout(cmd, Duration::from_secs(3)) else {
        return (None, None);
    };
    parse_nvidia_smi_header(&text)
}

fn is_integrated_gpu(name: &str, vram_mb: u64) -> bool {
    let low = name.to_lowercase();
    if low.contains("uhd graphics")
        || low.contains("iris")
        || low.contains("hd graphics")
        || low.contains("intel(r) graphics")
    {
        return true;
    }
    if low.contains("amd")
        && (low.contains("radeon(tm) graphics") || low.contains("radeon graphics"))
        && vram_mb <= 2048
    {
        return true;
    }
    false
}

fn detect_all_gpus(fallback_ram_mb: u64) -> Vec<GpuDeviceInfo> {
    let nvidia_gpus = query_nvidia_smi_all();
    if !nvidia_gpus.is_empty() {
        let (cuda_ver, _) = probe_nvidia_cuda_header();
        return nvidia_gpus
            .into_iter()
            .enumerate()
            .map(|(index, (name, vram_mb, compute_cap, _))| GpuDeviceInfo {
                index,
                backend: detect_gpu_backend(&name),
                is_integrated: false,
                name,
                vram_mb,
                compute_cap,
                cuda_driver_version: cuda_ver,
            })
            .collect();
    }

    #[cfg(windows)]
    {
        let wmi_gpus = query_windows_wmi_all();
        if !wmi_gpus.is_empty() {
            return wmi_gpus
                .into_iter()
                .enumerate()
                .map(|(index, (name, vram_mb))| GpuDeviceInfo {
                    index,
                    backend: detect_gpu_backend(&name),
                    is_integrated: is_integrated_gpu(&name, vram_mb),
                    name,
                    vram_mb,
                    compute_cap: None,
                    cuda_driver_version: None,
                })
                .collect();
        }
    }

    #[cfg(target_os = "macos")]
    {
        let mac_gpus = query_macos_gpu_all(fallback_ram_mb);
        if !mac_gpus.is_empty() {
            return mac_gpus
                .into_iter()
                .enumerate()
                .map(|(index, (name, vram_mb))| GpuDeviceInfo {
                    index,
                    backend: detect_gpu_backend(&name),
                    is_integrated: false,
                    name,
                    vram_mb,
                    compute_cap: None,
                    cuda_driver_version: None,
                })
                .collect();
        }
    }

    #[cfg(target_os = "linux")]
    {
        let linux_gpus = query_linux_gpu_all(fallback_ram_mb);
        if !linux_gpus.is_empty() {
            return linux_gpus
                .into_iter()
                .enumerate()
                .map(|(index, (name, vram_mb))| GpuDeviceInfo {
                    index,
                    backend: detect_gpu_backend(&name),
                    is_integrated: is_integrated_gpu(&name, vram_mb),
                    name,
                    vram_mb,
                    compute_cap: None,
                    cuda_driver_version: None,
                })
                .collect();
        }
    }

    let components = sysinfo::Components::new_with_refreshed_list();
    if let Some(c) = components
        .iter()
        .find(|c| c.label().to_lowercase().contains("gpu"))
    {
        let name = c.label().to_string();
        let vram_mb = fallback_ram_mb / 4;
        return vec![GpuDeviceInfo {
            index: 0,
            backend: detect_gpu_backend(&name),
            is_integrated: is_integrated_gpu(&name, vram_mb),
            name,
            vram_mb,
            compute_cap: None,
            cuda_driver_version: None,
        }];
    }

    Vec::new()
}

fn parse_nvidia_query_csv_all(text: &str) -> Vec<(String, u64, Option<f32>, Option<String>)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split(',').map(|s| s.trim()).collect();
        if parts.len() >= 2 {
            let name = parts[0].to_string();
            if name.is_empty() {
                continue;
            }
            let vram = parts[1].parse::<u64>().unwrap_or(0);
            let compute_cap = parts
                .get(2)
                .and_then(|s| s.parse::<f32>().ok())
                .filter(|v| *v > 0.0);
            let driver_str = parts
                .get(3)
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("[N/A]"));
            out.push((name, vram, compute_cap, driver_str));
        }
    }
    out
}

fn query_nvidia_smi_all() -> Vec<(String, u64, Option<f32>, Option<String>)> {
    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,memory.total,compute_cap,driver_version",
        "--format=csv,noheader,nounits",
    ]);
    if let Some(text) = run_command_with_timeout(cmd, Duration::from_secs(3)) {
        let parsed = parse_nvidia_query_csv_all(&text);
        if !parsed.is_empty() {
            return parsed;
        }
    }

    let mut fallback = Command::new("nvidia-smi");
    fallback.args([
        "--query-gpu=name,memory.total",
        "--format=csv,noheader,nounits",
    ]);
    if let Some(text) = run_command_with_timeout(fallback, Duration::from_secs(3)) {
        return parse_nvidia_query_csv_all(&text);
    }
    Vec::new()
}

#[cfg(target_os = "macos")]
fn query_macos_gpu_all(fallback_ram_mb: u64) -> Vec<(String, u64)> {
    let mut cmd = Command::new("system_profiler");
    cmd.args(["SPDisplaysDataType", "-json"]);
    let Some(text) = run_command_with_timeout(cmd, Duration::from_secs(4)) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let Some(displays) = json.get("SPDisplaysDataType").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    displays
        .iter()
        .map(|d| {
            let name = d
                .get("sppci_model")
                .and_then(|v| v.as_str())
                .unwrap_or("Apple GPU")
                .to_string();
            let vram_mb = d
                .get("spdisplays_vram")
                .and_then(|v| v.as_str())
                .and_then(|s| {
                    let num: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
                    let val = num.parse::<u64>().ok()?;
                    if s.to_lowercase().contains("gb") {
                        Some(val * 1024)
                    } else {
                        Some(val)
                    }
                })
                .unwrap_or_else(|| {
                    if std::env::consts::ARCH == "aarch64" {
                        (fallback_ram_mb * 3) / 4
                    } else {
                        fallback_ram_mb / 4
                    }
                });
            (name, vram_mb)
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn query_linux_gpu_all(fallback_ram_mb: u64) -> Vec<(String, u64)> {
    let cmd = Command::new("lspci");
    let Some(text) = run_command_with_timeout(cmd, Duration::from_secs(2)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let low = line.to_lowercase();
        if low.contains("vga compatible controller")
            || low.contains("3d controller")
            || low.contains("display controller")
        {
            if let Some((_, desc)) = line.split_once(": ") {
                let name = desc.trim().to_string();
                if !name.is_empty() {
                    out.push((name, fallback_ram_mb / 4));
                }
            }
        }
    }
    out
}

#[cfg(windows)]
fn is_virtual_display_adapter(name: &str) -> bool {
    let lower = name.to_lowercase();
    [
        "microsoft remote display",
        "microsoft basic display",
        "microsoft basic render",
        "hyper-v video",
        "parsec virtual",
        "citrix indirect",
        "virtual desktop",
        "idd sample",
        "vmware svga",
        "virtualbox graphics",
        "qxl",
        "virtio gpu",
        "luminoncore",
    ]
    .iter()
    .any(|pat| lower.contains(pat))
}

#[cfg(windows)]
fn query_windows_wmi_all() -> Vec<(String, u64)> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-Command",
        "Get-CimInstance Win32_VideoController | ForEach-Object { if ($_.Name) { Write-Output ($_.Name + '|' + $_.AdapterRAM) } }",
    ]);
    cmd.creation_flags(CREATE_NO_WINDOW);

    let Ok(output) = cmd.output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('|').map(|s| s.trim()).collect();
        if !parts.is_empty() && !parts[0].is_empty() {
            let name = parts[0].to_string();
            if is_virtual_display_adapter(&name) {
                continue;
            }
            let vram_bytes = if parts.len() > 1 {
                parts[1].parse::<u64>().unwrap_or(0)
            } else {
                0
            };
            let vram_mb = vram_bytes / (1024 * 1024);
            out.push((name, vram_mb));
        }
    }
    out
}
