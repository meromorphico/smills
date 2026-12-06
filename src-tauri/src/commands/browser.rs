use std::collections::HashMap;
use std::sync::Mutex;
use tauri::webview::{PageLoadEvent, WebviewBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl};

#[derive(Default)]
pub struct BrowserWebviewState {
    pub labels: Mutex<HashMap<String, String>>,
}

fn sanitize_tab_id(tab_id: &str) -> String {
    let cleaned: String = tab_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if cleaned.is_empty() {
        "default".to_string()
    } else {
        cleaned
    }
}

fn webview_label_for_tab(tab_id: &str) -> String {
    format!("browser_{}", sanitize_tab_id(tab_id))
}

fn parse_http_url(raw: &str) -> Result<tauri::Url, String> {
    let parsed = tauri::Url::parse(raw.trim()).map_err(|e| format!("Invalid URL: {}", e))?;
    match parsed.scheme() {
        "http" | "https" => Ok(parsed),
        other => Err(format!("Unsupported URL scheme '{}'. Only http and https are allowed.", other)),
    }
}

#[cfg(windows)]
fn apply_webview_rounded_corners(
    webview: &tauri::Webview,
    width_logical: f64,
    height_logical: f64,
    radius_logical: f64,
) {
    if width_logical <= 20.0 || height_logical <= 20.0 {
        return;
    }
    let scale = webview.window().scale_factor().unwrap_or(1.0);
    let w = (width_logical * scale).round() as i32;
    let h = (height_logical * scale).round() as i32;
    let r = (radius_logical * scale).round() as i32;
    if w <= 0 || h <= 0 || r <= 0 {
        return;
    }

    let _ = webview.with_webview(move |platform_wv| {
        use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
        use windows_sys::Win32::Graphics::Gdi::{
            CreateRoundRectRgn, DeleteObject, ScreenToClient, SetWindowRgn,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumChildWindows, GetClassNameW, GetWindowRect,
        };

        #[repr(C)]
        struct MatchCtx {
            parent: HWND,
            target_left: i32,
            target_top: i32,
            target_w: i32,
            target_h: i32,
            found: HWND,
        }

        unsafe extern "system" fn enum_child_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam as *mut MatchCtx);
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return 1;
            }
            let cw = rect.right - rect.left;
            let ch = rect.bottom - rect.top;
            let mut pt = POINT {
                x: rect.left,
                y: rect.top,
            };
            if ScreenToClient(ctx.parent, &mut pt) == 0 {
                return 1;
            }
            if (pt.x - ctx.target_left).abs() > 2
                || (pt.y - ctx.target_top).abs() > 2
                || (cw - ctx.target_w).abs() > 2
                || (ch - ctx.target_h).abs() > 2
            {
                return 1;
            }
            let mut class_buf = [0u16; 128];
            let len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
            if len > 0 {
                let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
                if class_name.starts_with("Chrome_WidgetWin_") {
                    ctx.found = hwnd;
                    return 0;
                }
            }
            1
        }

        let controller = platform_wv.controller();
        let mut parent_raw = unsafe { std::mem::zeroed() };
        if unsafe { controller.ParentWindow(&mut parent_raw) }.is_err() {
            return;
        }
        let mut bounds = unsafe { std::mem::zeroed() };
        if unsafe { controller.Bounds(&mut bounds) }.is_err() {
            return;
        }
        let parent_hwnd = parent_raw.0 as HWND;
        if parent_hwnd.is_null() {
            return;
        }
        let mut ctx = MatchCtx {
            parent: parent_hwnd,
            target_left: bounds.left,
            target_top: bounds.top,
            target_w: bounds.right - bounds.left,
            target_h: bounds.bottom - bounds.top,
            found: std::ptr::null_mut(),
        };
        unsafe {
            EnumChildWindows(
                parent_hwnd,
                Some(enum_child_proc),
                (&mut ctx as *mut MatchCtx) as LPARAM,
            );
            if !ctx.found.is_null() {
                let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, r * 2, r * 2);
                if !rgn.is_null() && SetWindowRgn(ctx.found, rgn, 1) == 0 {
                    DeleteObject(rgn);
                }
            }
        }
    });
}

#[cfg(not(windows))]
fn apply_webview_rounded_corners(
    _webview: &tauri::Webview,
    _width_logical: f64,
    _height_logical: f64,
    _radius_logical: f64,
) {
}

fn hide_all_except(app: &AppHandle, keep_label: Option<&str>) {
    for (label, wv) in app.webviews() {
        if label.starts_with("browser_") && keep_label != Some(label.as_str()) {
            let _ = wv.hide();
        }
    }
}

pub fn close_all_browser_webviews_sync(app: &AppHandle) {
    for (label, wv) in app.webviews() {
        if label.starts_with("browser_") {
            let _ = wv.hide();
            let _ = wv.close();
        }
    }
}

async fn run_on_main<F, T>(app: &AppHandle, f: F) -> Result<T, String>
where
    F: FnOnce(AppHandle) -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        let res = f(app_clone);
        let _ = tx.send(res);
    })
    .map_err(|e| format!("Failed to dispatch to main thread: {}", e))?;
    rx.await.map_err(|_| "Main thread task cancelled".to_string())?
}

#[tauri::command]
pub async fn browser_open_or_navigate(
    app: AppHandle,
    state: State<'_, BrowserWebviewState>,
    tab_id: String,
    url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if width <= 20.0 || height <= 20.0 {
        return Ok(());
    }
    let parsed_url = parse_http_url(&url)?;
    let label = webview_label_for_tab(&tab_id);
    if let Ok(mut map) = state.labels.lock() {
        map.insert(tab_id.clone(), label.clone());
    }
    let w = width.max(1.0);
    let h = height.max(1.0);
    let tid = tab_id.clone();

    run_on_main(&app, move |app_handle| {
        hide_all_except(&app_handle, Some(&label));

        if let Some(wv) = app_handle.get_webview(&label) {
            let _ = wv.set_position(LogicalPosition::new(x, y));
            let _ = wv.set_size(LogicalSize::new(w, h));
            wv.navigate(parsed_url)
                .map_err(|e| format!("Failed to navigate: {}", e))?;
            let _ = wv.show();
            apply_webview_rounded_corners(&wv, w, h, 12.0);
            return Ok(());
        }

        let window = app_handle
            .get_window("main")
            .ok_or_else(|| "Main window not found".to_string())?;

        let app_nav = app_handle.clone();
        let tid_nav = tid.clone();
        let app_load = app_handle.clone();
        let tid_load = tid;

        let builder = WebviewBuilder::new(&label, WebviewUrl::External(parsed_url))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
            .on_navigation(move |nav_url| {
                let scheme = nav_url.scheme();
                if scheme != "http" && scheme != "https" {
                    return false;
                }
                let _ = app_nav.emit_to(
                    "main",
                    "browser-url-changed",
                    serde_json::json!({
                        "tab_id": tid_nav,
                        "url": nav_url.as_str(),
                    }),
                );
                true
            })
            .on_page_load(move |_wv, payload| {
                let loading = matches!(payload.event(), PageLoadEvent::Started);
                let _ = app_load.emit_to(
                    "main",
                    "browser-load-state",
                    serde_json::json!({
                        "tab_id": tid_load,
                        "loading": loading,
                        "url": payload.url().as_str(),
                    }),
                );
            });

        let wv = window
            .add_child(
                builder,
                LogicalPosition::new(x, y),
                LogicalSize::new(w, h),
            )
            .map_err(|e| format!("Failed to create embedded browser view: {}", e))?;
        apply_webview_rounded_corners(&wv, w, h, 12.0);

        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn browser_set_bounds(
    app: AppHandle,
    tab_id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    visible: bool,
) -> Result<(), String> {
    let label = webview_label_for_tab(&tab_id);
    run_on_main(&app, move |app_handle| {
        if visible && width > 20.0 && height > 20.0 {
            hide_all_except(&app_handle, Some(&label));
            if let Some(wv) = app_handle.get_webview(&label) {
                let _ = wv.set_position(LogicalPosition::new(x, y));
                let _ = wv.set_size(LogicalSize::new(width, height));
                let _ = wv.show();
                apply_webview_rounded_corners(&wv, width, height, 12.0);
            }
        } else if let Some(wv) = app_handle.get_webview(&label) {
            let _ = wv.hide();
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn browser_hide_all(app: AppHandle) -> Result<(), String> {
    run_on_main(&app, move |app_handle| {
        hide_all_except(&app_handle, None);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn browser_nav_action(
    app: AppHandle,
    tab_id: String,
    action: String,
) -> Result<(), String> {
    let label = webview_label_for_tab(&tab_id);
    run_on_main(&app, move |app_handle| {
        let Some(wv) = app_handle.get_webview(&label) else {
            return Ok(());
        };
        let script = match action.as_str() {
            "back" => "window.history.back();",
            "forward" => "window.history.forward();",
            "reload" => "window.location.reload();",
            _ => return Err(format!("Unknown browser action '{}'", action)),
        };
        wv.eval(script)
            .map_err(|e| format!("Browser action failed: {}", e))
    })
    .await
}

#[tauri::command]
pub async fn browser_close_tab(
    app: AppHandle,
    state: State<'_, BrowserWebviewState>,
    tab_id: String,
) -> Result<(), String> {
    let label = webview_label_for_tab(&tab_id);
    if let Ok(mut map) = state.labels.lock() {
        map.remove(&tab_id);
    }
    run_on_main(&app, move |app_handle| {
        if let Some(wv) = app_handle.get_webview(&label) {
            let _ = wv.hide();
            let _ = wv.close();
        }
        Ok(())
    })
    .await
}
