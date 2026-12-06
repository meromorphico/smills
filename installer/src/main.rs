#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::Command;
use tauri::{AppHandle, Emitter};
use tauri_plugin_dialog::DialogExt;

#[cfg(has_embedded_payload)]
const EMBEDDED_SETUP: Option<&[u8]> = Some(include_bytes!("../payload/smills-nsis-setup.exe"));

#[cfg(not(has_embedded_payload))]
const EMBEDDED_SETUP: Option<&[u8]> = None;

#[tauri::command]
fn default_install_dir() -> String {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local_app_data)
            .join("Smills")
            .to_string_lossy()
            .to_string();
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        return PathBuf::from(profile)
            .join("AppData")
            .join("Local")
            .join("Smills")
            .to_string_lossy()
            .to_string();
    }
    "C:\\Smills".to_string()
}

#[tauri::command]
async fn pick_install_dir(app: AppHandle, current: String) -> Option<String> {
    let start_dir = PathBuf::from(&current);
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = app.dialog().file();
        if start_dir.is_dir() {
            dialog = dialog.set_directory(start_dir);
        }
        dialog
            .blocking_pick_folder()
            .map(|p| p.to_string())
    })
    .await
    .ok()
    .flatten()
}

fn find_adjacent_setup() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let direct = dir.join("smills-nsis-setup.exe");
    if direct.is_file() {
        return Some(direct);
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    let low = name.to_ascii_lowercase();
                    if low.starts_with("smills") && low.ends_with("setup.exe") && path != exe {
                        return Some(path);
                    }
                }
            }
        }
    }
    None
}

#[tauri::command]
async fn install_smills(app: AppHandle, install_dir: String) -> Result<String, String> {
    let target_dir = install_dir.trim().to_string();
    if target_dir.is_empty() {
        return Err("Please choose an installation folder.".to_string());
    }

    let _ = app.emit(
        "install-progress",
        serde_json::json!({ "percent": 18, "message": "Preparing installer..." }),
    );

    let (setup_path, cleanup_temp) = if let Some(bytes) = EMBEDDED_SETUP {
        let temp_path = std::env::temp_dir().join("smills-nsis-setup.exe");
        std::fs::write(&temp_path, bytes)
            .map_err(|e| format!("Failed to extract setup payload: {}", e))?;
        (temp_path, true)
    } else if let Some(adjacent) = find_adjacent_setup() {
        (adjacent, false)
    } else {
        return Err("Installer payload not found.".to_string());
    };

    let _ = std::fs::create_dir_all(&target_dir);
    let _ = app.emit(
        "install-progress",
        serde_json::json!({ "percent": 45, "message": "Installing Smills..." }),
    );

    let setup_for_run = setup_path.clone();
    let dir_for_run = target_dir.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let mut cmd = Command::new(&setup_for_run);
        cmd.arg("/S").arg(format!("/D={}", dir_for_run));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.status()
    })
    .await
    .map_err(|e| format!("Installer task failed: {}", e))?
    .map_err(|e| format!("Failed to run installer: {}", e))?;

    if cleanup_temp {
        let _ = std::fs::remove_file(&setup_path);
    }

    if !status.success() {
        return Err(format!("Installer exited with status {}", status));
    }

    let _ = app.emit(
        "install-progress",
        serde_json::json!({ "percent": 100, "message": "Installed" }),
    );

    Ok(target_dir)
}

#[tauri::command]
fn launch_smills(app: AppHandle, install_dir: String) -> Result<(), String> {
    let dir = PathBuf::from(&install_dir);
    let candidates = [dir.join("smills.exe"), dir.join("Smills.exe")];
    let exe = candidates
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| "Installed executable not found.".to_string())?;

    Command::new(exe)
        .spawn()
        .map_err(|e| format!("Failed to launch Smills: {}", e))?;

    app.exit(0);
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            default_install_dir,
            pick_install_dir,
            install_smills,
            launch_smills,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Smills Setup");
}
