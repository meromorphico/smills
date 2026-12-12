mod commands;
pub mod harness;
pub mod http_pool;
pub mod secrets;
#[cfg(windows)]
mod win_menu_guard;
#[cfg(windows)]
mod win_dwm;

use commands::browser::BrowserWebviewState;
use commands::code_tools::AuthorizedWorkspaces;
use commands::deep_link::DeepLinkState;
use commands::engine::EngineState;
use commands::gemini::GeminiState;
use commands::groq::GroqState;
use commands::openai::OpenAiState;
use commands::openrouter::OpenRouterState;
use commands::rag::AuthorizedAttachmentPaths;
use commands::web_tools::WebSearchState;
use tauri::Manager;

#[cfg(unix)]
fn augment_unix_path() {
    use std::path::PathBuf;
    let mut extra: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        extra.push(PathBuf::from("/opt/homebrew/bin"));
        extra.push(PathBuf::from("/opt/homebrew/sbin"));
        extra.push(PathBuf::from("/usr/local/bin"));
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        extra.push(home.join(".cargo").join("bin"));
        extra.push(home.join(".local").join("bin"));
    }
    extra.push(PathBuf::from("/usr/bin"));
    extra.push(PathBuf::from("/bin"));

    let existing_os = std::env::var_os("PATH").unwrap_or_default();
    let mut paths: Vec<PathBuf> = std::env::split_paths(&existing_os).collect();
    let mut changed = false;
    for dir in extra {
        if dir.is_dir() && !paths.iter().any(|p| p == &dir) {
            paths.push(dir);
            changed = true;
        }
    }
    if changed {
        if let Ok(joined) = std::env::join_paths(paths) {
            std::env::set_var("PATH", joined);
        }
    }
}

#[tauri::command]
fn show_main_window(app: tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.set_focus();
    }
}

#[tauri::command]
fn set_window_backdrop(app: tauri::AppHandle, active: bool, blur: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let _ = (app, active, blur);
        return Ok(());
    }

    #[cfg(not(target_os = "linux"))]
    {
        let Some(win) = app.get_webview_window("main") else {
            return Ok(());
        };

        #[allow(unused_imports)]
        use tauri::window::{Color, Effect, EffectState, EffectsBuilder};

        if active && blur {
            #[cfg(target_os = "windows")]
            {
                if let Ok(hwnd) = win.hwnd() {
                    unsafe {
                        win_dwm::win_dwm::apply_win11_window_style(hwnd.0 as isize, false);
                    }
                }
                let effects = EffectsBuilder::new()
                    .effect(Effect::Acrylic)
                    .color(Color(0, 0, 0, 1))
                    .build();
                let _ = win.set_effects(Some(effects));
            }
            #[cfg(target_os = "macos")]
            {
                let effects = EffectsBuilder::new()
                    .effect(Effect::HudWindow)
                    .state(EffectState::Active)
                    .radius(14.0)
                    .build();
                let _ = win.set_effects(Some(effects));
            }
        } else {
            let _ = win.set_effects(None);
            #[cfg(target_os = "windows")]
            {
                if let Ok(hwnd) = win.hwnd() {
                    unsafe {
                        win_dwm::win_dwm::apply_win11_window_style(hwnd.0 as isize, true);
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        commands::deep_link::focus_main_window(app);
    }));
    let app = builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol("ort", |ctx, request| {
            use tauri::http::{header, Method, Response, StatusCode};
            let req_path = request.uri().path().trim_start_matches('/');
            if *request.method() == Method::OPTIONS {
                return Response::builder()
                    .status(StatusCode::NO_CONTENT)
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .header("Cross-Origin-Resource-Policy", "cross-origin")
                    .body(Vec::new())
                    .unwrap_or_else(|_| Response::new(Vec::new()));
            }
            if *request.method() != Method::GET && *request.method() != Method::HEAD {
                return Response::builder()
                    .status(StatusCode::METHOD_NOT_ALLOWED)
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .header("Cross-Origin-Resource-Policy", "cross-origin")
                    .body(Vec::new())
                    .unwrap_or_else(|_| Response::new(Vec::new()));
            }
            let mime = match req_path {
                "ort-wasm-simd-threaded.asyncify.wasm" => "application/wasm",
                "ort-wasm-simd-threaded.asyncify.mjs" => "text/javascript",
                _ => {
                    return Response::builder()
                        .status(StatusCode::NOT_FOUND)
                        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                        .header("Cross-Origin-Resource-Policy", "cross-origin")
                        .body(Vec::new())
                        .unwrap_or_else(|_| Response::new(Vec::new()));
                }
            };
            let file_path = commands::runtime_manager::ort_runtime_dir(ctx.app_handle()).join(req_path);
            match std::fs::read(&file_path) {
                Ok(bytes) => Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .header("Cross-Origin-Resource-Policy", "cross-origin")
                    .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
                    .body(if *request.method() == Method::HEAD { Vec::new() } else { bytes })
                    .unwrap_or_else(|_| Response::new(Vec::new())),
                Err(_) => Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .header("Cross-Origin-Resource-Policy", "cross-origin")
                    .body(Vec::new())
                    .unwrap_or_else(|_| Response::new(Vec::new())),
            }
        })
        .manage(EngineState::new())
        .manage(OpenAiState::new())
        .manage(OpenRouterState::default())
        .manage(GroqState::default())
        .manage(GeminiState::default())
        .manage(WebSearchState::new())
        .manage(AuthorizedAttachmentPaths::default())
        .manage(AuthorizedWorkspaces::default())
        .manage(BrowserWebviewState::default())
        .manage(DeepLinkState::default())
        .setup(|app| {
            #[cfg(unix)]
            augment_unix_path();

            #[cfg(desktop)]
            commands::deep_link::setup_deep_links(app.handle());

            tauri::async_runtime::spawn(async {
                let _ = crate::harness::capabilities::ensure_models_dev_catalog().await;
            });
            crate::harness::skills::sync_builtin_skills();
            commands::web_tools::load_config_into_state(app.handle());
            commands::openai::maybe_auto_start(app.handle());
            #[cfg(windows)]
            {
                if let Some(win) = app.get_webview_window("main") {
                    if let Ok(hwnd) = win.hwnd() {
                        let raw_hwnd = hwnd.0 as isize;
                        unsafe {
                            win_menu_guard::menu_guard::install(raw_hwnd);
                            win_dwm::win_dwm::apply_win11_window_style(raw_hwnd, true);
                        };
                    }
                }
            }

            if let Err(e) = commands::spotlight::setup_spotlight(&app.handle()) {
                eprintln!("[spotlight] Failed to setup global shortcut: {}", e);
            }

            let startup_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                let st = startup_handle.state::<EngineState>();
                let is_busy = st.starting.load(std::sync::atomic::Ordering::SeqCst)
                    || st.child.lock().unwrap_or_else(|e| e.into_inner()).is_some();
                if !is_busy {
                    let sweep_handle = startup_handle.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        commands::engine::terminate_smills_engines(&sweep_handle, &[], Some(8017));
                    })
                    .await;
                }
            });

            let show_failsafe_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(8000)).await;
                if let Some(win) = show_failsafe_handle.get_webview_window("main") {
                    if matches!(win.is_visible(), Ok(false)) {
                        let _ = win.show();
                        let _ = win.set_focus();
                    }
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                if window.label() == "main" {
                    let app_handle = window.app_handle();
                    if let Some(sw) = app_handle.get_webview_window("spotlight") {
                        let _ = sw.destroy();
                    }
                    if let Some(rw) = app_handle.get_webview_window("ripple") {
                        let _ = rw.destroy();
                    }
                    commands::browser::close_all_browser_webviews_sync(app_handle);
                    let state = app_handle.state::<EngineState>();
                    commands::engine::shutdown_engines_sync(app_handle, &state);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            show_main_window,
            set_window_backdrop,
            commands::deep_link::take_pending_deep_links,
            commands::hardware::get_hardware_info,
            commands::logs::get_logs,
            commands::logs::clear_logs,
            commands::logs::push_client_log,
            commands::logs::open_logs_dir,
            commands::logs::generate_diagnostic_report,
            commands::runtime_manager::get_runtime_overview,
            commands::runtime_manager::install_runtime,
            commands::runtime_manager::select_runtime,
            commands::runtime_manager::rollback_runtime,
            commands::runtime_manager::remove_runtime,
            commands::runtime_manager::update_runtime_settings,
            commands::runtime_manager::open_runtime_folder,
            commands::runtime_manager::maybe_auto_update_runtime,
            commands::runtime_manager::check_dependencies,
            commands::runtime_manager::install_dependency_engine,
            commands::runtime_manager::cancel_runtime_download,
            commands::runtime_manager::ensure_ort_runtime,
            commands::runtime_manager::ensure_vc_redist,
            commands::engine::app_init,
            commands::engine::list_models,
            commands::engine::import_model,
            commands::engine::delete_model,
            commands::engine::reveal_models_dir,
            commands::engine::start_engine,
            commands::mlx::mlx_status,
            commands::mlx::install_mlx_runtime,
            commands::engine::stop_engine,
            commands::engine::engine_status,
            commands::engine::get_local_modalities,
            commands::inference::get_subagent_history,
            commands::inference::generate_response,
            commands::inference::generate_chat_title,
            commands::inference::get_context_breakdown,
            commands::inference::count_prompt_tokens,
            commands::inference::stream_generate,
            commands::inference::cancel_generate,
            commands::inference::respond_ask_user,
            commands::inference::list_subagents,
            commands::inference::stop_subagent,
            commands::inference::clear_subagents,
            commands::inference::send_user_message_to_subagent,
            commands::inference::reset_inference_slot,
            commands::inference::get_thinking_capability,
            commands::inference::get_model_modalities,
            commands::vram::estimate_vram,
            commands::hf::hf_search_models,
            commands::hf::hf_model_details,
            commands::hf::hf_readme,
            commands::hf_download::hf_quants,
            commands::hf_download::hf_download_start,
            commands::hf_download::hf_download_mmproj_for_local,
            commands::hf_download::hf_download_pause,
            commands::hf_download::hf_download_resume,
            commands::hf_download::hf_download_cancel,
            commands::hf_download::hf_downloads_list,
            commands::openai::openai_start,
            commands::openai::openai_stop,
            commands::openai::openai_status,
            commands::openai::openai_get_config,
            commands::openai::openai_save_config,
            commands::openai::openai_generate_key,
            commands::openai::openai_test_ping,
            commands::rag::chunk_document,
            commands::rag::search_chunks,
            commands::rag::extract_text,
            commands::rag::read_file_base64,
            commands::rag::pick_chat_attachment,
            commands::rag::pick_chat_attachments,
            commands::rag::save_chat_attachment,
            commands::rag::read_chat_attachment_text,
            commands::rag::read_chat_attachment_media_url,
            commands::web_tools::web_search_tool,
            commands::web_tools::web_search_get_config,
            commands::web_tools::web_search_save_config,
            commands::web_tools::web_search_clear_key,
            commands::web_tools::web_search_test,
            commands::code_tools::pick_workspace_folder,
            commands::code_tools::list_workspace_files,
            commands::code_tools::list_workspace_tree,
            commands::code_tools::search_workspace_paths,
            commands::code_tools::read_workspace_file,
            commands::code_tools::list_background_processes,
            commands::code_tools::kill_background_process,
            commands::code_tools::read_background_process_logs,
            commands::spotlight::spotlight_show,
            commands::spotlight::spotlight_hide,
            commands::spotlight::spotlight_hide_ripple,
            commands::spotlight::spotlight_resize,
            commands::spotlight::spotlight_continue_in_smills,
            commands::openrouter::openrouter_get_auth_status,
            commands::openrouter::openrouter_connect_with_api_key,
            commands::openrouter::openrouter_disconnect,
            commands::openrouter::openrouter_cancel_oauth,
            commands::openrouter::openrouter_start_oauth_pkce,
            commands::openrouter::openrouter_list_models,
            commands::openrouter::openrouter_stream_chat,
            commands::openrouter::openrouter_abort_stream,
            commands::groq::groq_get_auth_status,
            commands::groq::groq_connect_with_api_key,
            commands::groq::groq_disconnect,
            commands::groq::groq_list_models,
            commands::gemini::gemini_get_auth_status,
            commands::gemini::gemini_connect_with_api_key,
            commands::gemini::gemini_disconnect,
            commands::storage::save_app_store,
            commands::storage::load_app_store,
            commands::gemini::gemini_list_models,
            commands::inference::list_skills,
            commands::inference::get_skill_content,
            commands::inference::get_flock_state,
            commands::inference::post_user_flock_message,
            commands::inference::stop_flock,
            commands::inference::clear_flock,
            commands::browser::browser_open_or_navigate,
            commands::browser::browser_set_bounds,
            commands::browser::browser_hide_all,
            commands::browser::browser_nav_action,
            commands::browser::browser_close_tab,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Smills");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            commands::browser::close_all_browser_webviews_sync(app_handle);
            let state = app_handle.state::<EngineState>();
            commands::engine::shutdown_engines_sync(app_handle, &state);
        }
    });
}
