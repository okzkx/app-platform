//! Tauri v2 桌面薄壳库入口：组装纯 Rust 业务服务、恢复多屏安全窗口边界与原生缩放、暴露薄命令转发。

mod commands;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use app_platform::cli::CliOptions;
use app_platform::logging;
use app_platform::model::{AppKind, DisplayRect, clamp_ui_zoom, sanitize_window_bounds};
use app_platform::service::AppPlatformService;
use app_platform::updater::UpdatePhase;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, LogicalPosition, LogicalSize, Manager, WindowEvent};

pub struct AppState {
    pub service: AppPlatformService,
    pub force_quit: Arc<AtomicBool>,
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
fn force_close_window(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.force_quit.store(true, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window("main") {
        win.destroy().map_err(|e| format!("关闭窗口失败：{e}"))?;
    }
    Ok(())
}

pub fn run(opts: CliOptions) {
    let service = AppPlatformService::new(&opts).expect("初始化 app-platform 核心业务服务失败");
    let force_quit = Arc::new(AtomicBool::new(false));
    let svc_for_setup = service.clone();
    let fq_for_setup = Arc::clone(&force_quit);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            service,
            force_quit,
        })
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
            let rt_svc = svc_for_setup.clone();
            svc_for_setup.set_runtime_event_callback(Arc::new(move |snap| {
                let _ = rt_handle.emit("ap://runtime-snapshot", &snap);
                if let Some(tray) = rt_handle.tray_by_id("main-tray") {
                    let upd = rt_svc.update_get_status();
                    let upd_suffix = match (upd.state, upd.version.as_deref()) {
                        (UpdatePhase::Ready, Some(v)) => format!(" · 新版本 v{v} 已就绪"),
                        (UpdatePhase::Available, Some(v)) => format!(" · 发现新版本 v{v}"),
                        _ => String::new(),
                    };
                    let tip = format!(
                        "app-platform · 运行 {} 应用 / {} 进程 / 内嵌 {}{}",
                        snap.running_app_count,
                        snap.total_process_count,
                        snap.embedded_app_count,
                        upd_suffix
                    );
                    let _ = tray.set_tooltip(Some(tip));
                }
            }));
            svc_for_setup.start_process_monitor();

            let upd_handle = app.handle().clone();
            let upd_svc = svc_for_setup.clone();
            let last_tray_offer = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
            svc_for_setup.set_update_event_callback(Arc::new(move |status| {
                let _ = upd_handle.emit("ap://update-status", &status);
                let offer_ver = status
                    .version
                    .clone()
                    .filter(|_| matches!(status.state, UpdatePhase::Ready | UpdatePhase::Available));
                let mut changed = false;
                if let Ok(mut guard) = last_tray_offer.lock()
                    && *guard != offer_ver
                {
                    *guard = offer_ver.clone();
                    changed = true;
                }
                if changed && let Some(tray) = upd_handle.tray_by_id("main-tray") {
                    if let Ok(menu) = build_tray_menu(&upd_handle, &upd_svc, offer_ver.as_deref()) {
                        let _ = tray.set_menu(Some(menu));
                    }
                    let snap = upd_svc.get_runtime_snapshot();
                    let suffix = offer_ver
                        .as_deref()
                        .map(|v| format!(" · 新版本 v{v} 可用"))
                        .unwrap_or_default();
                    let _ = tray.set_tooltip(Some(format!(
                        "app-platform · 运行 {} 应用 / {} 进程{}",
                        snap.running_app_count, snap.total_process_count, suffix
                    )));
                }
            }));
            svc_for_setup.start_update_checker();

            setup_system_tray(app.handle(), &svc_for_setup, Arc::clone(&fq_for_setup));

            if let Some(window) = app.get_webview_window("main") {
                restore_window_bounds(&window, &svc_for_setup);
                let _ = window.show();

                let svc_ev = svc_for_setup.clone();
                let win_ev = window.clone();
                let fq_ev = Arc::clone(&fq_for_setup);
                window.on_window_event(move |event| {
                    match event {
                        WindowEvent::Focused(focused) => {
                            svc_ev.set_monitor_window_visible(*focused);
                        }
                        WindowEvent::CloseRequested { api, .. } => {
                            let to_tray = !fq_ev.load(Ordering::SeqCst)
                                && svc_ev
                                    .get_preferences()
                                    .map(|p| p.minimize_to_tray)
                                    .unwrap_or(false);
                            if to_tray {
                                api.prevent_close();
                                let _ = win_ev.hide();
                                svc_ev.set_monitor_window_visible(false);
                            } else {
                                persist_window_bounds(&win_ev, &svc_ev);
                                svc_ev.cleanup_on_platform_exit();
                            }
                        }
                        WindowEvent::Destroyed => {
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
            commands::app_touch_opened,
            commands::app_add_group,
            commands::app_get_readme,
            commands::app_read_readme_asset,
            commands::app_redetect,
            commands::app_get_preferences,
            commands::app_save_preferences,
            commands::app_open_in_explorer,
            commands::app_reveal_in_explorer,
            commands::app_open_in_terminal,
            commands::app_open_url,
            commands::app_check_url_ready,
            commands::app_launch,
            commands::app_get_logs,
            commands::app_clear_logs,
            commands::app_save_launch_profile,
            commands::app_delete_launch_profile,
            commands::app_set_active_profile,
            commands::app_discover_targets,
            commands::app_check_freshness,
            commands::app_check_all_freshness,
            commands::app_refresh_after_build,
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
            commands::update_get_status,
            commands::update_check_now,
            commands::update_download_now,
            commands::update_cancel_download,
            commands::update_install_now,
            commands::update_open_release_page,
            commands::update_reveal_installer,
            commands::update_dismiss_version,
            commands::update_get_auth_status,
            commands::update_save_token,
            commands::update_clear_token,
            commands::update_get_changelog,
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

pub(crate) fn persist_window_bounds(window: &tauri::WebviewWindow, svc: &AppPlatformService) {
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

fn show_and_focus_main(app: &tauri::AppHandle, svc: &AppPlatformService) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        svc.set_monitor_window_visible(true);
    }
}

fn build_tray_menu(
    app: &tauri::AppHandle,
    svc: &AppPlatformService,
    offered_update_version: Option<&str>,
) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let mut builder = MenuBuilder::new(app);
    if let Ok(show_item) = MenuItemBuilder::with_id("tray_show", "显示主窗口").build(app) {
        builder = builder.item(&show_item);
    }

    if let Some(ver) = offered_update_version
        && let Ok(upd_item) =
            MenuItemBuilder::with_id("tray_update", format!("更新到 v{ver}")).build(app)
    {
        builder = builder.item(&upd_item);
    }

    let snap = svc.get_runtime_snapshot();
    if let Ok(status_item) = MenuItemBuilder::with_id(
        "tray_status",
        format!(
            "运行状态：{} 应用运行 · {} 进程",
            snap.running_app_count, snap.total_process_count
        ),
    )
    .enabled(false)
    .build(app)
    {
        builder = builder.item(&status_item);
    }

    if let Ok(reg) = svc.list_registry() {
        let pinned: Vec<_> = reg.apps.into_iter().filter(|a| a.pinned).take(5).collect();
        if !pinned.is_empty() {
            builder = builder.separator();
            for app_entry in pinned {
                let id = format!("tray_launch::{}", app_entry.id);
                let label = if app_entry.kind == AppKind::TauriMcp {
                    format!("打开内嵌：{}", app_entry.name)
                } else {
                    format!("快捷启动：{}", app_entry.name)
                };
                if let Ok(item) = MenuItemBuilder::with_id(id, label).build(app) {
                    builder = builder.item(&item);
                }
            }
        }
    }

    builder = builder.separator();
    if let Ok(quit_item) = MenuItemBuilder::with_id("tray_quit", "彻底退出").build(app) {
        builder = builder.item(&quit_item);
    }
    builder.build()
}

fn setup_system_tray(
    app: &tauri::AppHandle,
    svc: &AppPlatformService,
    force_quit: Arc<AtomicBool>,
) {
    let upd_status = svc.update_get_status();
    let offered = upd_status
        .version
        .as_deref()
        .filter(|_| matches!(upd_status.state, UpdatePhase::Ready | UpdatePhase::Available));

    let Ok(menu) = build_tray_menu(app, svc, offered) else {
        return;
    };

    let mut tray_builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("app-platform · 本地应用聚合平台")
        .show_menu_on_left_click(false);

    if let Some(icon) = app.default_window_icon().cloned() {
        tray_builder = tray_builder.icon(icon);
    }

    let svc_menu = svc.clone();
    let svc_click = svc.clone();
    let fq_menu = Arc::clone(&force_quit);
    let _ = tray_builder
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_and_focus_main(tray.app_handle(), &svc_click);
            }
        })
        .on_menu_event(move |app_handle, event| {
            let id = event.id().as_ref();
            if id == "tray_show" {
                show_and_focus_main(app_handle, &svc_menu);
            } else if id == "tray_update" {
                show_and_focus_main(app_handle, &svc_menu);
                let _ = app_handle.emit("ap://open-update-dialog", true);
            } else if id == "tray_quit" {
                fq_menu.store(true, Ordering::SeqCst);
                if let Some(win) = app_handle.get_webview_window("main") {
                    persist_window_bounds(&win, &svc_menu);
                }
                svc_menu.cleanup_on_platform_exit();
                app_handle.exit(0);
            } else if let Some(app_id) = id.strip_prefix("tray_launch::") {
                let target_id = app_id.to_string();
                let is_mcp = svc_menu
                    .list_registry()
                    .ok()
                    .and_then(|r| r.apps.into_iter().find(|a| a.id == target_id))
                    .map(|a| a.kind == AppKind::TauriMcp)
                    .unwrap_or(false);
                if is_mcp {
                    show_and_focus_main(app_handle, &svc_menu);
                } else {
                    let svc_bg = svc_menu.clone();
                    std::thread::spawn(move || {
                        let _ = svc_bg.launch_app(&target_id, None);
                    });
                }
            }
        })
        .build(app);
}
