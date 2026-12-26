//! Tauri v2 薄命令转发层：全部业务逻辑委托给 `app_platform::service::AppPlatformService`。

use std::collections::BTreeMap;

use app_platform::detector::source_exe::SourceTargetInfo;
use app_platform::launcher::{BuildJobSnapshot, LaunchedInstance, LogSnapshot};
use app_platform::mcp_host::{McpEmbeddedSessionDto, McpSessionSummaryDto};
use app_platform::model::{
    AppEntry, AppPreferences, AppReadmeAssetDto, AppReadmeDto, AppRegistryData, BuildConfig,
    DetectedAppCandidate, FreshnessInfo, LaunchProfile, ProcessActionResult,
    RuntimeOverviewSnapshot, WorkSet,
};
use app_platform::service::{
    AddAppResult, BatchAddResult, BootstrapPayload, BuildRefreshResult, WorkSetLaunchResult,
};
use tauri::State;

use crate::AppState;

#[tauri::command]
pub async fn app_bootstrap(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.bootstrap())
        .await
        .map_err(|e| format!("初始化任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_list_registry(state: State<'_, AppState>) -> Result<AppRegistryData, String> {
    state.service.list_registry().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_detect_path(
    state: State<'_, AppState>,
    path: String,
) -> Result<DetectedAppCandidate, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.detect_single_path(&path))
        .await
        .map_err(|e| format!("探测任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_scan_parent_dir(
    state: State<'_, AppState>,
    parent_dir: String,
) -> Result<Vec<DetectedAppCandidate>, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.scan_parent_dir(&parent_dir))
        .await
        .map_err(|e| format!("批量扫描任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_add_from_path(
    state: State<'_, AppState>,
    path: String,
    custom_name: Option<String>,
    group: Option<String>,
) -> Result<AddAppResult, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.add_app_from_path(&path, custom_name, group))
        .await
        .map_err(|e| format!("添加应用任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_add_batch(
    state: State<'_, AppState>,
    paths: Vec<String>,
    group: Option<String>,
) -> Result<BatchAddResult, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.add_apps_batch(paths, group))
        .await
        .map_err(|e| format!("批量导入任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_update(
    state: State<'_, AppState>,
    entry: AppEntry,
) -> Result<AppRegistryData, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.update_app(entry))
        .await
        .map_err(|e| format!("更新应用任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_remove(state: State<'_, AppState>, app_id: String) -> Result<AppRegistryData, String> {
    state.service.remove_app(&app_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_toggle_pin(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<AppRegistryData, String> {
    state.service.toggle_pin(&app_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_touch_opened(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<AppRegistryData, String> {
    state
        .service
        .touch_app_opened(&app_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_add_group(
    state: State<'_, AppState>,
    group_name: String,
) -> Result<AppRegistryData, String> {
    state
        .service
        .add_group(&group_name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_get_readme(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<AppReadmeDto, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.get_app_readme(&app_id))
        .await
        .map_err(|e| format!("读取应用 README 异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_read_readme_asset(
    state: State<'_, AppState>,
    app_id: String,
    relative_src: String,
) -> Result<AppReadmeAssetDto, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.read_app_readme_asset(&app_id, &relative_src))
        .await
        .map_err(|e| format!("读取 README 本地图片异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_redetect(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<AddAppResult, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.redetect_app(&app_id))
        .await
        .map_err(|e| format!("重检任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_get_preferences(state: State<'_, AppState>) -> Result<AppPreferences, String> {
    state.service.get_preferences().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_save_preferences(
    state: State<'_, AppState>,
    prefs: AppPreferences,
) -> Result<AppPreferences, String> {
    state
        .service
        .save_preferences(prefs)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_open_in_explorer(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.open_in_explorer(&path))
        .await
        .map_err(|e| format!("打开资源管理器任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_reveal_in_explorer(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.reveal_in_explorer(&path))
        .await
        .map_err(|e| format!("定位文件任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_open_in_terminal(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.open_in_terminal(&path))
        .await
        .map_err(|e| format!("打开系统终端任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_launch(
    state: State<'_, AppState>,
    app_id: String,
    profile_id: Option<String>,
) -> Result<LaunchedInstance, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.launch_app(&app_id, profile_id.as_deref()))
        .await
        .map_err(|e| format!("启动任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_get_logs(
    state: State<'_, AppState>,
    app_id: String,
    since_seq: Option<u64>,
    limit: Option<usize>,
) -> LogSnapshot {
    state.service.get_app_logs(&app_id, since_seq, limit)
}

#[tauri::command]
pub fn app_clear_logs(state: State<'_, AppState>, app_id: String) {
    state.service.clear_app_logs(&app_id);
}

#[tauri::command]
pub fn app_save_launch_profile(
    state: State<'_, AppState>,
    app_id: String,
    profile: LaunchProfile,
    set_active: bool,
) -> Result<AppRegistryData, String> {
    state
        .service
        .save_launch_profile(&app_id, profile, set_active)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_delete_launch_profile(
    state: State<'_, AppState>,
    app_id: String,
    profile_id: String,
) -> Result<AppRegistryData, String> {
    state
        .service
        .delete_launch_profile(&app_id, &profile_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_set_active_profile(
    state: State<'_, AppState>,
    app_id: String,
    profile_id: String,
) -> Result<AppRegistryData, String> {
    state
        .service
        .set_active_profile(&app_id, &profile_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_discover_targets(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<Vec<SourceTargetInfo>, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.discover_app_targets(&app_id))
        .await
        .map_err(|e| format!("扫描目标异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_check_freshness(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<FreshnessInfo, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.check_app_freshness(&app_id))
        .await
        .map_err(|e| format!("检查源码新鲜度异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_check_all_freshness(
    state: State<'_, AppState>,
) -> Result<BTreeMap<String, FreshnessInfo>, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.check_all_freshness())
        .await
        .map_err(|e| format!("批量检查源码新鲜度异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_refresh_after_build(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<BuildRefreshResult, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.refresh_app_after_build(&app_id))
        .await
        .map_err(|e| format!("构建后刷新目标异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_start_build(
    state: State<'_, AppState>,
    app_id: String,
    override_cfg: Option<BuildConfig>,
) -> Result<BuildJobSnapshot, String> {
    state
        .service
        .start_build(&app_id, override_cfg)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_cancel_build(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<BuildJobSnapshot, String> {
    state
        .service
        .cancel_build(&app_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn app_get_build_status(state: State<'_, AppState>, app_id: String) -> BuildJobSnapshot {
    state.service.get_build_status(&app_id)
}

#[tauri::command]
pub fn process_get_snapshot(state: State<'_, AppState>) -> RuntimeOverviewSnapshot {
    state.service.get_runtime_snapshot()
}

#[tauri::command]
pub async fn process_refresh_now(
    state: State<'_, AppState>,
) -> Result<RuntimeOverviewSnapshot, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.refresh_runtime_now())
        .await
        .map_err(|e| format!("采集进程快照异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn process_focus_window(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<ProcessActionResult, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.focus_app_window(&app_id))
        .await
        .map_err(|e| format!("唤出窗口任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn process_graceful_close(
    state: State<'_, AppState>,
    app_id: String,
    timeout_ms: Option<u64>,
) -> Result<ProcessActionResult, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.graceful_close_app(&app_id, timeout_ms))
        .await
        .map_err(|e| format!("温和关闭任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn process_kill_tree(
    state: State<'_, AppState>,
    app_id: String,
    target_pid: Option<u32>,
) -> Result<ProcessActionResult, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.kill_app_process_tree(&app_id, target_pid))
        .await
        .map_err(|e| format!("结束进程树任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn process_restart(
    state: State<'_, AppState>,
    app_id: String,
    profile_id: Option<String>,
) -> Result<ProcessActionResult, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.restart_app(&app_id, profile_id.as_deref()))
        .await
        .map_err(|e| format!("重启应用任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn process_graceful_close_batch(
    state: State<'_, AppState>,
    app_ids: Vec<String>,
) -> Result<Vec<ProcessActionResult>, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.graceful_close_batch(&app_ids))
        .await
        .map_err(|e| format!("批量温和关闭任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mcp_ensure_started(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<McpEmbeddedSessionDto, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.mcp_ensure_started(&app_id))
        .await
        .map_err(|e| format!("启动 MCP 服务任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mcp_restart(
    state: State<'_, AppState>,
    app_id: String,
) -> Result<McpEmbeddedSessionDto, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.mcp_restart(&app_id))
        .await
        .map_err(|e| format!("重启 MCP 服务任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mcp_stop(state: State<'_, AppState>, app_id: String) -> Result<(), String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.mcp_stop(&app_id))
        .await
        .map_err(|e| format!("停止 MCP 服务任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mcp_call_tool(
    state: State<'_, AppState>,
    app_id: String,
    tool_name: String,
    arguments: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.mcp_call_tool(&app_id, &tool_name, arguments))
        .await
        .map_err(|e| format!("MCP 工具调用任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mcp_read_resource(
    state: State<'_, AppState>,
    app_id: String,
    uri: String,
) -> Result<serde_json::Value, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.mcp_read_resource(&app_id, &uri))
        .await
        .map_err(|e| format!("MCP 资源读取任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn mcp_list_sessions(state: State<'_, AppState>) -> Vec<McpSessionSummaryDto> {
    state.service.mcp_list_sessions()
}

#[tauri::command]
pub fn workset_upsert(
    state: State<'_, AppState>,
    work_set: WorkSet,
) -> Result<AppRegistryData, String> {
    state
        .service
        .upsert_work_set(work_set)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn workset_remove(
    state: State<'_, AppState>,
    work_set_id: String,
) -> Result<AppRegistryData, String> {
    state
        .service
        .remove_work_set(&work_set_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn workset_launch(
    state: State<'_, AppState>,
    work_set_id: String,
) -> Result<WorkSetLaunchResult, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.launch_work_set(&work_set_id))
        .await
        .map_err(|e| format!("工作集批量启动任务异常：{e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn workset_graceful_close(
    state: State<'_, AppState>,
    work_set_id: String,
) -> Result<Vec<ProcessActionResult>, String> {
    let svc = state.service.clone();
    tauri::async_runtime::spawn_blocking(move || svc.graceful_close_work_set(&work_set_id))
        .await
        .map_err(|e| format!("工作集批量温和关闭任务异常：{e}"))?
        .map_err(|e| e.to_string())
}
