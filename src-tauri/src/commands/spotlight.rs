
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Position, Size, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[allow(dead_code)]
#[derive(Debug, Serialize, Deserialize)]
pub struct SpotlightInitPayload {
    pub conversation_id: String,
}

static LAST_PRESS: AtomicU64 = AtomicU64::new(0);
static LAST_OPENED: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

fn ensure_spotlight_window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(existing) = app.get_webview_window("spotlight") {
        return Some(existing);
    }

    let win = WebviewWindowBuilder::new(app, "spotlight", WebviewUrl::App("spotlight".into()))
        .title("Smills Spotlight")
        .inner_size(440.0, 220.0)
        .resizable(false)
        .decorations(false)
        .transparent(!cfg!(target_os = "linux"))
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()
        .ok()?;

    let win_clone = win.clone();
    win.on_window_event(move |event| match event {
        tauri::WindowEvent::Focused(false) => {
            let now = now_ms();
            let opened = LAST_OPENED.load(Ordering::Relaxed);

            if now.saturating_sub(opened) >= 1200 {
                let _ = win_clone.emit("spotlight-blur", ());
            }
        }
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = win_clone.hide();
        }
        _ => {}
    });

    Some(win)
}

pub fn setup_spotlight(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {

    let shortcut = "alt+space".parse::<Shortcut>()?;
    let app_handle = app.clone();

    app.global_shortcut().on_shortcut(shortcut, move |_app, _shortcut, event| {
        if event.state() == ShortcutState::Pressed {
            let now = now_ms();
            let last = LAST_PRESS.swap(now, Ordering::Relaxed);

            if now.saturating_sub(last) < 450 {
                return;
            }
            handle_shortcut_press(&app_handle);
        }
    })?;

    Ok(())
}

fn handle_shortcut_press(app: &AppHandle) {

    if let Some(main_win) = app.get_webview_window("main") {
        if main_win.is_focused().unwrap_or(false) {
            return;
        }
    }

    toggle_spotlight(app);
}

pub fn toggle_spotlight(app: &AppHandle) {
    if let Some(spotlight_win) = app.get_webview_window("spotlight") {
        let is_visible = spotlight_win.is_visible().unwrap_or(false);
        let now = now_ms();
        let opened = LAST_OPENED.load(Ordering::Relaxed);

        if is_visible {

            if now.saturating_sub(opened) >= 400 {
                let _ = spotlight_win.emit("spotlight-animate-exit", ());
            }
        } else {
            show_spotlight_window(app);
        }
    } else {
        show_spotlight_window(app);
    }
}

pub fn show_spotlight_window(app: &AppHandle) {
    LAST_OPENED.store(now_ms(), Ordering::Relaxed);

    if let Some(spotlight_win) = ensure_spotlight_window(app) {

        let monitor = spotlight_win
            .current_monitor()
            .ok()
            .flatten()
            .or_else(|| app.get_webview_window("main").and_then(|w| w.current_monitor().ok().flatten()))
            .or_else(|| spotlight_win.primary_monitor().ok().flatten());
        if let Some(monitor) = monitor {
            let m_pos = monitor.position();
            let m_size = monitor.size();
            let scale = monitor.scale_factor();
            let win_w = (440.0 * scale) as i32;
            let center_x = m_pos.x + (m_size.width as i32 - win_w) / 2;
            let top_y = m_pos.y + (35.0 * scale) as i32;
            let _ = spotlight_win.set_position(Position::Physical(PhysicalPosition::new(center_x, top_y)));
        }

        let _ = spotlight_win.show();
        let _ = spotlight_win.set_focus();
        let _ = spotlight_win.emit("spotlight-open", ());
    }
}

#[tauri::command]
pub fn spotlight_show(app: AppHandle) -> Result<(), String> {
    show_spotlight_window(&app);
    Ok(())
}

#[tauri::command]
pub fn spotlight_hide(app: AppHandle) -> Result<(), String> {
    if let Some(spotlight_win) = app.get_webview_window("spotlight") {
        let _ = spotlight_win.hide();
    }
    Ok(())
}

#[tauri::command]
pub fn spotlight_hide_ripple(_app: AppHandle) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub fn spotlight_resize(app: AppHandle, width: f64, height: f64) -> Result<(), String> {
    if let Some(spotlight_win) = app.get_webview_window("spotlight") {
        let _ = spotlight_win.set_size(Size::Logical(tauri::LogicalSize::new(width, height)));
    }
    Ok(())
}

#[tauri::command]
pub fn spotlight_continue_in_smills(app: AppHandle, conversation_id: String) -> Result<(), String> {

    if let Some(spotlight_win) = app.get_webview_window("spotlight") {
        let _ = spotlight_win.hide();
    }

    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.unminimize();
        let _ = main_win.show();
        let _ = main_win.set_focus();
        let _ = main_win.emit("continue-in-smills", conversation_id);
    }

    Ok(())
}
