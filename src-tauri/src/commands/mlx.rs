use serde::Serialize;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use std::path::PathBuf;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use std::process::{Child, Command, Stdio};
use tauri::AppHandle;

#[derive(Debug, Clone, Serialize)]
pub struct MlxModelInfo {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MlxStatus {
    pub supported: bool,
    pub installed: bool,
    pub version: Option<String>,
    pub python_path: Option<String>,
    pub models: Vec<MlxModelInfo>,
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn mlx_venv_dir() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".smills").join("mlx-venv"))
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn mlx_models_dir() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".smills").join("models").join("mlx"))
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn dir_size(path: &std::path::Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Ok(meta) = p.metadata() {
                    total += meta.len();
                }
            } else if p.is_dir() {
                total += dir_size(&p);
            }
        }
    }
    total
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn scan_mlx_models() -> Vec<MlxModelInfo> {
    let mut out = Vec::new();
    let Some(root) = mlx_models_dir() else {
        return out;
    };
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let has_config = p.join("config.json").is_file();
            let has_weights = std::fs::read_dir(&p)
                .ok()
                .map(|rd| {
                    rd.flatten().any(|f| {
                        f.path()
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e == "safetensors")
                            .unwrap_or(false)
                    })
                })
                .unwrap_or(false);
            if has_config && has_weights {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    out.push(MlxModelInfo {
                        name: name.to_string(),
                        path: p.to_string_lossy().to_string(),
                        size_bytes: dir_size(&p),
                    });
                }
            }
        }
    }
    out
}

#[tauri::command]
pub async fn mlx_status(_app: AppHandle) -> Result<MlxStatus, String> {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        let venv = mlx_venv_dir();
        let py = venv.as_ref().map(|v| v.join("bin").join("python3"));
        let mlx_bin = venv.as_ref().map(|v| v.join("bin").join("mlx_lm.server"));
        let installed = mlx_bin.as_ref().map(|p| p.is_file()).unwrap_or(false);
        let version = if installed {
            py.as_ref().and_then(|p| {
                Command::new(p)
                    .args(["-c", "import mlx_lm; print(mlx_lm.__version__)"])
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                    .filter(|s| !s.is_empty())
            })
        } else {
            None
        };
        return Ok(MlxStatus {
            supported: true,
            installed,
            version,
            python_path: py.map(|p| p.to_string_lossy().to_string()),
            models: scan_mlx_models(),
        });
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    {
        Ok(MlxStatus {
            supported: false,
            installed: false,
            version: None,
            python_path: None,
            models: Vec::new(),
        })
    }
}

#[tauri::command]
pub async fn install_mlx_runtime(_app: AppHandle) -> Result<MlxStatus, String> {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        let venv = mlx_venv_dir().ok_or_else(|| "HOME directory not found".to_string())?;
        if let Some(parent) = venv.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let venv_str = venv.to_string_lossy().to_string();
        let uv_ok = Command::new("uv")
            .args(["venv", &venv_str])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !uv_ok {
            let py_ok = Command::new("python3")
                .args(["-m", "venv", &venv_str])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !py_ok {
                return Err("Failed to create Python venv for MLX.".to_string());
            }
        }
        let pip = venv.join("bin").join("pip");
        let install_ok = Command::new(&pip)
            .args(["install", "--upgrade", "mlx-lm"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !install_ok {
            return Err("Failed to install mlx-lm into ~/.smills/mlx-venv.".to_string());
        }
        return mlx_status(_app).await;
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    {
        Err("MLX is only supported on Apple Silicon macOS.".to_string())
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub fn spawn_mlx_server(_app: &AppHandle, model_name: &str, port: u16) -> Result<Child, String> {
    let venv = mlx_venv_dir().ok_or_else(|| "HOME directory not found".to_string())?;
    let server_bin = venv.join("bin").join("mlx_lm.server");
    if !server_bin.is_file() {
        return Err("MLX runtime not installed. Install it in Settings -> Dependencies.".to_string());
    }
    let models_root = mlx_models_dir().ok_or_else(|| "HOME directory not found".to_string())?;
    let model_dir = models_root.join(model_name);
    if !model_dir.is_dir() {
        return Err(format!("MLX model directory not found: {}", model_dir.display()));
    }
    Command::new(server_bin)
        .arg("--model")
        .arg(model_dir)
        .arg("--host")
        .arg("127.0.0.1")
        .arg("--port")
        .arg(port.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn mlx_lm.server: {}", e))
}
