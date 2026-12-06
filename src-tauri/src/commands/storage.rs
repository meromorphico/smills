use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager};

fn chats_write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn code_sessions_write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub fn validate_store_key(key: &str) -> Result<&'static str, String> {
    match key {
        "chats" => Ok("chats"),
        "code_sessions" => Ok("code_sessions"),
        _ => Err(format!("Invalid store key: {key}")),
    }
}

fn state_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let base = app
        .path()
        .home_dir()
        .ok()
        .map(|h| h.join(".smills"))
        .or_else(|| app.path().app_data_dir().ok())
        .ok_or_else(|| "Failed to resolve state directory".to_string())?;
    Ok(base.join("state"))
}

pub fn write_store_atomic(dir: &Path, key: &str, json: &str) -> Result<(), String> {
    let valid_key = validate_store_key(key)?;
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create state directory: {e}"))?;
    let final_path = dir.join(format!("{valid_key}.json"));
    let tmp_path = dir.join(format!("{valid_key}.json.tmp.{}", std::process::id()));

    {
        let mut file = std::fs::File::create(&tmp_path)
            .map_err(|e| format!("Failed to create temp store file: {e}"))?;
        file.write_all(json.as_bytes())
            .map_err(|e| format!("Failed to write temp store file: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("Failed to sync temp store file: {e}"))?;
    }

    if let Err(rename_err) = std::fs::rename(&tmp_path, &final_path) {
        if final_path.exists() {
            let _ = std::fs::remove_file(&final_path);
            std::fs::rename(&tmp_path, &final_path)
                .map_err(|e| format!("Failed to replace store file: {e}"))?;
        } else {
            return Err(format!("Failed to rename temp store file: {rename_err}"));
        }
    }
    Ok(())
}

pub fn read_store_file(dir: &Path, key: &str) -> Result<Option<String>, String> {
    let valid_key = validate_store_key(key)?;
    let path = dir.join(format!("{valid_key}.json"));
    match std::fs::read_to_string(&path) {
        Ok(contents) => Ok(Some(contents)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Failed to read store file: {e}")),
    }
}

#[tauri::command]
pub async fn save_app_store(app: AppHandle, key: String, json: String) -> Result<(), String> {
    let valid_key = validate_store_key(&key)?;
    let dir = state_dir(&app)?;
    tokio::task::spawn_blocking(move || {
        let lock = match valid_key {
            "chats" => chats_write_lock(),
            _ => code_sessions_write_lock(),
        };
        let _guard = lock.lock().map_err(|_| "Store write lock poisoned".to_string())?;
        write_store_atomic(&dir, valid_key, &json)
    })
    .await
    .map_err(|e| format!("Store write task failed: {e}"))?
}

#[tauri::command]
pub async fn load_app_store(app: AppHandle, key: String) -> Result<Option<String>, String> {
    let valid_key = validate_store_key(&key)?;
    let dir = state_dir(&app)?;
    tokio::task::spawn_blocking(move || read_store_file(&dir, valid_key))
        .await
        .map_err(|e| format!("Store read task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_rejects_unknown_keys() {
        assert!(validate_store_key("chats").is_ok());
        assert!(validate_store_key("code_sessions").is_ok());
        assert!(validate_store_key("../secret").is_err());
        assert!(validate_store_key("other").is_err());
    }

    #[test]
    fn atomic_write_and_read_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("smills_store_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        assert_eq!(read_store_file(&tmp, "chats").unwrap(), None);
        write_store_atomic(&tmp, "chats", r#"{"savedAt":100,"conversations":[]}"#).unwrap();
        assert_eq!(
            read_store_file(&tmp, "chats").unwrap(),
            Some(r#"{"savedAt":100,"conversations":[]}"#.to_string())
        );
        write_store_atomic(&tmp, "chats", r#"{"savedAt":200,"conversations":[{"id":"1"}]}"#).unwrap();
        assert_eq!(
            read_store_file(&tmp, "chats").unwrap(),
            Some(r#"{"savedAt":200,"conversations":[{"id":"1"}]}"#.to_string())
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
