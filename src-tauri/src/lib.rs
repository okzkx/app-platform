//! Tauri v2 桌面薄壳库入口：组装纯 Rust 业务服务、恢复多屏安全窗口边界与原生缩放、暴露薄命令转发。

mod commands;

use std::sync::Arc;

use app_platform::cli::CliOptions;
use app_platform::logging;
use app_platform::model::{DisplayRect, clamp_ui_zoom, sanitize_window_bounds};
use app_platform::service::AppPlatformService;
use tauri::{Emitter, LogicalPosition, LogicalSize, Manager, WindowEvent};

pub struct AppState {
    pub service: AppPlatformService,
}

#[tauri::command]
fn set_ui_zoom(app: tauri::AppHandle, zoom: f64) -> Result<f64, String> {
    let clamped = clamp_ui_zoom(zoom);
    if let Some(win) = app.get_webview_window("main") {
        win.set_zoom(clamped)
            .map_err(|e| format!("设置原生界面缩放失败：{e}"))?;
    }
    Ok(clamped)
}

#[tauri::command]
fn force_close_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        win.destroy().map_err(|e| format!("关闭窗口失败：{e}"))?;
    }
    Ok(())
}

pub fn run(opts: CliOptions) {
    let service = AppPlatformService::new(&opts).expect("初始化 app-platform 核心业务服务失败");
    let svc_for_setup = service.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState { service })
        .register_uri_scheme_protocol("mcp-embed", |ctx, request| {
            let path = request.uri().path();
            let app_id = path
                .trim_start_matches('/')
                .strip_prefix("app/")
                .and_then(|rest| rest.split('/').next())
                .unwrap_or("");
            let state = ctx.app_handle().state::<AppState>();
            match state.service.mcp_cached_html(app_id) {
                Some(html) => {
                    let sanitized = inject_mcp_iframe_isolation_shim(&html);
                    tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", "text/html; charset=utf-8")
                        .header("Cache-Control", "no-store")
                        .body(sanitized.into_bytes())
                        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
                }
                None => tauri::http::Response::builder()
                    .status(404)
                    .header("Content-Type", "text/plain; charset=utf-8")
                    .body(format!("MCP 内嵌会话未就绪：{app_id}").into_bytes())
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new())),
            }
        })
        .setup(move |app| {
            let log_handle = app.handle().clone();
            svc_for_setup.set_log_event_callback(Arc::new(move |ev| {
                let _ = log_handle.emit("ap://log-line", &ev);
            }));

            let rt_handle = app.handle().clone();
            svc_for_setup.set_runtime_event_callback(Arc::new(move |snap| {
                let _ = rt_handle.emit("ap://runtime-snapshot", &snap);
            }));
            svc_for_setup.start_process_monitor();

            if let Some(window) = app.get_webview_window("main") {
                restore_window_bounds(&window, &svc_for_setup);
                let _ = window.show();

                let svc_ev = svc_for_setup.clone();
                let win_ev = window.clone();
                window.on_window_event(move |event| {
                    match event {
                        WindowEvent::Focused(focused) => {
                            svc_ev.set_monitor_window_visible(*focused);
                        }
                        WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                            persist_window_bounds(&win_ev, &svc_ev);
                            svc_ev.cleanup_on_platform_exit();
                        }
                        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                            persist_window_bounds(&win_ev, &svc_ev);
                        }
                        _ => {}
                    }
                });
            }
            logging::info("tauri", "app-platform Tauri 桌面工作台就绪");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            set_ui_zoom,
            force_close_window,
            commands::app_bootstrap,
            commands::app_list_registry,
            commands::app_detect_path,
            commands::app_scan_parent_dir,
            commands::app_add_from_path,
            commands::app_add_batch,
            commands::app_update,
            commands::app_remove,
            commands::app_toggle_pin,
            commands::app_redetect,
            commands::app_get_preferences,
            commands::app_save_preferences,
            commands::app_open_in_explorer,
            commands::app_launch,
            commands::app_get_logs,
            commands::app_clear_logs,
            commands::app_save_launch_profile,
            commands::app_delete_launch_profile,
            commands::app_set_active_profile,
            commands::app_discover_targets,
            commands::app_check_freshness,
            commands::app_start_build,
            commands::app_cancel_build,
            commands::app_get_build_status,
            commands::process_get_snapshot,
            commands::process_refresh_now,
            commands::process_focus_window,
            commands::process_graceful_close,
            commands::process_kill_tree,
            commands::process_restart,
            commands::process_graceful_close_batch,
            commands::mcp_ensure_started,
            commands::mcp_restart,
            commands::mcp_stop,
            commands::mcp_call_tool,
            commands::mcp_read_resource,
            commands::mcp_list_sessions,
            commands::workset_upsert,
            commands::workset_remove,
            commands::workset_launch,
            commands::workset_graceful_close,
        ])
        .run(tauri::generate_context!())
        .expect("运行 app-platform Tauri 应用失败");
}

fn restore_window_bounds(window: &tauri::WebviewWindow, svc: &AppPlatformService) {
    let Ok(saved) = svc.get_preferences() else {
        return;
    };
    let displays: Vec<DisplayRect> = window
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|m| {
            let scale = m.scale_factor().max(0.5);
            let pos = m.position();
            let size = m.size();
            DisplayRect {
                x: (pos.x as f64 / scale) as f32,
                y: (pos.y as f64 / scale) as f32,
                width: (size.width as f64 / scale) as f32,
                height: (size.height as f64 / scale) as f32,
            }
        })
        .collect();

    let safe = sanitize_window_bounds(&saved, &displays);
    let _ = window.set_size(LogicalSize::new(
        f64::from(safe.width),
        f64::from(safe.height),
    ));
    let _ = window.set_position(LogicalPosition::new(
        f64::from(safe.x),
        f64::from(safe.y),
    ));
    if saved.maximized {
        let _ = window.maximize();
    }
    let clamped_zoom = clamp_ui_zoom(saved.ui_zoom);
    if (clamped_zoom - 1.0).abs() > f64::EPSILON {
        let _ = window.set_zoom(clamped_zoom);
    }
}

fn persist_window_bounds(window: &tauri::WebviewWindow, svc: &AppPlatformService) {
    if window.is_minimized().unwrap_or(false) {
        return;
    }
    let Ok(mut prefs) = svc.get_preferences() else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
    let maximized = window.is_maximized().unwrap_or(false);
    prefs.maximized = maximized;
    if !maximized {
        if let Ok(pos) = window.outer_position() {
            prefs.window_x = Some((pos.x as f64 / scale) as f32);
            prefs.window_y = Some((pos.y as f64 / scale) as f32);
        }
        if let Ok(size) = window.inner_size() {
            let w = (size.width as f64 / scale) as f32;
            let h = (size.height as f64 / scale) as f32;
            if w >= 400.0 && h >= 300.0 {
                prefs.window_width = w;
                prefs.window_height = h;
            }
        }
    }
    let _ = svc.save_preferences(prefs);
}

/// 规避 Windows WebView2（`wry`）将外层 `AddScriptToExecuteOnDocumentCreated` 无条件注入子 `<iframe>`
/// 且以 `configurable: false` 冻结 `window.__TAURI_INTERNALS__` 的已知行为：
/// 仅在 `mcp-embed` 内存响应流中将 `__TAURI_INTERNALS__` 隔离为未定义别名（零改动任何磁盘源码），
/// 让 `agent-mgr` 等单入口双宿应用在子 `<iframe>` 中精准走 SEP-1865 MCP 宿主模式，同时彻底隔离外层 Tauri IPC。
fn inject_mcp_iframe_isolation_shim(html: &str) -> String {
    html.replace("__TAURI_INTERNALS__", "__AP_MCP_ISOLATED_TAURI_INTERNALS__")
}
