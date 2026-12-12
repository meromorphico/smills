
use tauri::{
    AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, Position, Size, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const SPOTLIGHT_WIDTH: f64 = 560.0;
const SPOTLIGHT_INIT_HEIGHT: f64 = 580.0;

#[allow(dead_code)]
#[derive(Debug, Serialize, Deserialize)]
pub struct SpotlightInitPayload {
    pub conversation_id: String,
}

#[derive(Debug, Clone, Serialize)]
struct AuraTriggerPayload {
    #[serde(rename = "portalWidth")]
    portal_width: f64,
    #[serde(rename = "topMargin")]
    top_margin: f64,
    #[serde(rename = "screenW")]
    screen_w: f64,
    #[serde(rename = "screenH")]
    screen_h: f64,
}

static LAST_PRESS: AtomicU64 = AtomicU64::new(0);
static LAST_OPENED: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn resolve_target_monitor(app: &AppHandle, spotlight_win: &WebviewWindow) -> Option<Monitor> {
    if let Ok(cursor) = app.cursor_position() {
        if let Ok(monitors) = app.available_monitors() {
            for m in monitors {
                let pos = m.position();
                let size = m.size();
                let left = pos.x as f64;
                let top = pos.y as f64;
                let right = left + size.width as f64;
                let bottom = top + size.height as f64;
                if cursor.x >= left && cursor.x < right && cursor.y >= top && cursor.y < bottom {
                    return Some(m);
                }
            }
        }
    }

    spotlight_win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| {
            app.get_webview_window("main")
                .and_then(|w| w.current_monitor().ok().flatten())
        })
        .or_else(|| spotlight_win.primary_monitor().ok().flatten())
}

#[cfg(not(target_os = "linux"))]
fn ensure_ripple_window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(existing) = app.get_webview_window("ripple") {
        let _ = existing.set_ignore_cursor_events(true);
        let _ = existing.set_focusable(false);
        return Some(existing);
    }

    let win = WebviewWindowBuilder::new(app, "ripple", WebviewUrl::App("ripple".into()))
        .title("Smills Spotlight Aura")
        .inner_size(1280.0, 720.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()
        .ok()?;

    let _ = win.set_ignore_cursor_events(true);
    let _ = win.set_focusable(false);

    #[cfg(windows)]
    {
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                crate::win_dwm::win_dwm::apply_win11_window_style(hwnd.0 as isize, true);
            }
        }
    }

    let win_clone = win.clone();
    win.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = win_clone.hide();
        }
    });

    Some(win)
}

fn ensure_spotlight_window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(existing) = app.get_webview_window("spotlight") {
        return Some(existing);
    }

    let win = WebviewWindowBuilder::new(app, "spotlight", WebviewUrl::App("spotlight".into()))
        .title("Smills Spotlight")
        .inner_size(SPOTLIGHT_WIDTH, SPOTLIGHT_INIT_HEIGHT)
        .resizable(false)
        .decorations(false)
        .transparent(!cfg!(target_os = "linux"))
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()
        .ok()?;

    #[cfg(windows)]
    {
        if let Ok(hwnd) = win.hwnd() {
            let raw_hwnd = hwnd.0 as isize;
            unsafe {
                crate::win_menu_guard::menu_guard::install(raw_hwnd);
                crate::win_dwm::win_dwm::apply_win11_window_style(raw_hwnd, true);
            }
        }
    }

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
                if let Some(ripple_win) = app.get_webview_window("ripple") {
                    let _ = ripple_win.emit("ripple-exit", ());
                }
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
        let monitor = resolve_target_monitor(app, &spotlight_win);

        #[cfg(not(target_os = "linux"))]
        if let Some(ref mon) = monitor {
            if let Some(ripple_win) = ensure_ripple_window(app) {
                let m_pos = mon.position();
                let m_size = mon.size();
                let scale = mon.scale_factor().max(0.5);
                let _ = ripple_win.set_position(Position::Physical(PhysicalPosition::new(m_pos.x, m_pos.y)));
                let _ = ripple_win.set_size(Size::Physical(PhysicalSize::new(m_size.width, m_size.height)));
                let _ = ripple_win.set_ignore_cursor_events(true);
                let _ = ripple_win.show();
                let _ = ripple_win.emit(
                    "trigger-ripple",
                    AuraTriggerPayload {
                        portal_width: 520.0,
                        top_margin: 18.0,
                        screen_w: (m_size.width as f64 / scale).round(),
                        screen_h: (m_size.height as f64 / scale).round(),
                    },
                );
            }
        }

        if let Some(monitor) = monitor {
            let m_pos = monitor.position();
            let m_size = monitor.size();
            let scale = monitor.scale_factor();
            let win_w = (SPOTLIGHT_WIDTH * scale) as i32;
            let center_x = m_pos.x + (m_size.width as i32 - win_w) / 2;
            let top_y = m_pos.y;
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
    if let Some(ripple_win) = app.get_webview_window("ripple") {
        let _ = ripple_win.emit("ripple-exit", ());
    }
    Ok(())
}

#[tauri::command]
pub fn spotlight_hide_ripple(app: AppHandle) -> Result<(), String> {
    if let Some(ripple_win) = app.get_webview_window("ripple") {
        let _ = ripple_win.hide();
    }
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
    if let Some(ripple_win) = app.get_webview_window("ripple") {
        let _ = ripple_win.hide();
    }

    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.unminimize();
        let _ = main_win.show();
        let _ = main_win.set_focus();
        let _ = main_win.emit("continue-in-smills", conversation_id);
    }

    Ok(())
}
