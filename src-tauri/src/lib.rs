//! Tauri v2 桌面薄壳库入口：仅负责窗口生命周期、缩放兜底与转发纯 Rust 核心命令。

use app_platform::cli::CliOptions;
use app_platform::logging;
use tauri::Manager;

#[tauri::command]
fn ping_core() -> String {
    format!("app-platform-core v{}", env!("CARGO_PKG_VERSION"))
}

#[tauri::command]
fn force_close_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        win.destroy().map_err(|e| format!("关闭窗口失败：{e}"))?;
    }
    Ok(())
}

pub fn run(_opts: CliOptions) {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
            }
            logging::info("tauri", "app-platform Tauri 桌面壳启动就绪");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![ping_core, force_close_window])
        .run(tauri::generate_context!())
        .expect("运行 app-platform Tauri 应用失败");
}
