//! 纯 Rust 统一应用平台门面服务（供 Tauri 薄壳与集成测试共用，零桌面外壳耦合）。

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::cli::CliOptions;
use crate::detector::freshness::{
    check_app_freshness_full, infer_recommended_build_config, record_verified_build_signatures,
    should_upgrade_legacy_build_config,
};
use crate::detector::manifest::{resolve_manifest_icon_path, sync_entry_from_manifest};
use crate::detector::source_exe::{SourceTargetInfo, discover_source_targets};
use crate::detector::{candidate_to_entry, detect_path, scan_parent_directory};
use crate::launcher::{
    AppLauncher, BuildJobSnapshot, BuildJobState, BuildRunner, LaunchedInstance, LogEventCallback,
    LogSnapshot, kill_pid_tree,
};
use crate::mcp_host::{McpEmbeddedSessionDto, McpHostManager, McpSessionSummaryDto};
use crate::model::{
    AppEntry, AppKind, AppPreferences, AppReadmeAssetDto, AppReadmeDto, AppRegistryData,
    BuildConfig, DetectedAppCandidate, ExitProcessPolicy, FreshnessInfo, LaunchProfile,
    ProcessActionResult, RuntimeOverviewSnapshot, UrlReadinessDto, WorkSet,
};
use crate::process::{
    ProcessMonitor, RuntimeEventCallback, enumerate_main_windows_for_pids,
    focus_and_restore_window, post_wm_close,
};
use crate::storage::{
    RegistryStore, UpsertOutcome, extract_or_load_pe_metadata, normalize_path_str,
    path_compare_key, read_app_readme, read_app_readme_asset, resolve_readme_or_exe_name,
};
use crate::updater::{
    ReleaseEntry, UpdateAuthStatus, UpdateEventCallback, UpdateInstallResult, UpdateManager,
    UpdateStatus, default_current_release_notes, normalize_proxy,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkSetLaunchResult {
    pub work_set_id: String,
    pub work_set_name: String,
    pub launched_ids: Vec<String>,
    pub embedded_ready_ids: Vec<String>,
    pub skipped_running_ids: Vec<String>,
    pub errors: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub registry: AppRegistryData,
    pub preferences: AppPreferences,
    pub data_dir: String,
    pub version: String,
    #[serde(default)]
    pub open_settings: bool,
    #[serde(default)]
    pub open_settings_section: Option<String>,
    #[serde(default)]
    pub launched_after_update: bool,
    #[serde(default)]
    pub update_status: UpdateStatus,
    pub update_auth: UpdateAuthStatus,
    #[serde(default)]
    pub current_changelog: Vec<ReleaseEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddAppResult {
    pub app: AppEntry,
    pub updated_existing: bool,
    pub registry: AppRegistryData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchAddResult {
    pub added: Vec<AppEntry>,
    pub updated: Vec<AppEntry>,
    pub errors: Vec<String>,
    pub registry: AppRegistryData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildRefreshResult {
    pub app: AppEntry,
    pub registry: AppRegistryData,
    pub freshness: FreshnessInfo,
    pub targets: Vec<SourceTargetInfo>,
}

#[derive(Clone)]
pub struct AppPlatformService {
    store: Arc<RegistryStore>,
    launcher: AppLauncher,
    builder: BuildRunner,
    monitor: ProcessMonitor,
    mcp_host: McpHostManager,
    updater: UpdateManager,
    open_settings: bool,
    open_settings_section: Option<String>,
    launched_after_update: bool,
}

impl AppPlatformService {
    pub fn new(opts: &CliOptions) -> Result<Self> {
        let store = RegistryStore::open(opts.state_dir.as_deref())?;
        let data_dir = store.data_dir().to_path_buf();
        let monitor = ProcessMonitor::new();
        if let Ok(prefs) = store.load_preferences() {
            monitor.set_poll_interval_ms(prefs.poll_interval_ms);
        }
        monitor.set_window_title_provider(Arc::new(crate::process::collect_window_titles_for_pids));
        let updater = UpdateManager::new(data_dir);
        Ok(Self {
            store: Arc::new(store),
            launcher: AppLauncher::new(),
            builder: BuildRunner::new(),
            monitor,
            mcp_host: McpHostManager::new(),
            updater,
            open_settings: opts.open_settings,
            open_settings_section: opts.open_settings_section.clone(),
            launched_after_update: opts.updated,
        })
    }

    pub fn updater(&self) -> &UpdateManager {
        &self.updater
    }

    pub fn set_update_event_callback(&self, cb: UpdateEventCallback) {
        self.updater.set_event_callback(cb);
    }

    pub fn start_update_checker(&self) {
        self.updater.start_background_loop(Arc::clone(&self.store));
    }

    pub fn store(&self) -> &RegistryStore {
        &self.store
    }

    pub fn launcher(&self) -> &AppLauncher {
        &self.launcher
    }

    pub fn monitor(&self) -> &ProcessMonitor {
        &self.monitor
    }

    pub fn set_log_event_callback(&self, cb: LogEventCallback) {
        self.launcher.set_event_callback(cb);
    }

    pub fn set_runtime_event_callback(&self, cb: RuntimeEventCallback) {
        self.monitor.set_event_callback(cb);
    }

    pub fn start_process_monitor(&self) {
        let interval = self
            .store
            .load_preferences()
            .map(|p| p.poll_interval_ms)
            .unwrap_or(1500);
        self.monitor
            .start_background_loop(Arc::clone(&self.store), self.launcher.clone(), interval);
    }

    pub fn stop_process_monitor(&self) {
        self.monitor.stop();
    }

    pub fn set_monitor_window_visible(&self, visible: bool) {
        self.monitor.set_window_visible(visible);
    }

    pub fn get_runtime_snapshot(&self) -> RuntimeOverviewSnapshot {
        self.monitor.latest_snapshot()
    }

    pub fn refresh_runtime_now(&self) -> Result<RuntimeOverviewSnapshot> {
        let reg = self.store.load_registry()?;
        Ok(self.monitor.poll_once(&reg.apps, &self.launcher, true))
    }

    /// 唤出并置顶受管应用的主窗口；若为托盘常驻单实例软件（如 Everything）无可见主窗，则通过再次拉起主程序唤出其窗口。
    pub fn focus_app_window(&self, app_id: &str) -> Result<ProcessActionResult> {
        let reg = self.store.load_registry()?;
        let app = reg
            .apps
            .iter()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?
            .clone();

        let _ = self.monitor.poll_once(&reg.apps, &self.launcher, false);
        let pids: HashSet<u32> = self.monitor.managed_pids_for_app(app_id).into_iter().collect();
        let windows = enumerate_main_windows_for_pids(&pids);

        if let Some(primary) = windows.first() {
            let ok = focus_and_restore_window(primary.hwnd);
            let _ = self.store.touch_app_opened(&app.id);
            self.monitor.record_event(
                &app.id,
                &app.name,
                "focused",
                format!("已唤出主窗口「{}」(PID {})", primary.title, primary.pid),
            );
            return Ok(ProcessActionResult {
                ok,
                app_id: app.id,
                affected_pids: vec![primary.pid],
                action: "focus".to_string(),
                message: format!("已将「{}」窗口置顶唤出", app.name),
            });
        }

        // 兜底：托盘常驻单实例程序（无可见主窗）再次启动主程序即可由软件自行激活主窗
        let exe_path = app.effective_profile().exe_path;
        if !exe_path.is_empty() && Path::new(&exe_path).is_file() {
            let inst = self.launch_app(app_id, None)?;
            self.monitor.record_event(
                &app.id,
                &app.name,
                "focused",
                format!("未发现可见窗口，已通过再次拉起唤出单实例程序 (PID {})", inst.pid),
            );
            return Ok(ProcessActionResult {
                ok: true,
                app_id: app.id,
                affected_pids: vec![inst.pid],
                action: "focus_relaunch".to_string(),
                message: format!("已通过再次激活主程序唤出「{}」", app.name),
            });
        }

        Ok(ProcessActionResult {
            ok: false,
            app_id: app.id,
            affected_pids: Vec::new(),
            action: "focus".to_string(),
            message: format!("「{}」当前没有可见主窗口可唤出", app.name),
        })
    }

    /// 温和关闭受管应用：向受管进程树内全部可见主窗口发送 `WM_CLOSE`，在超时内等待自然退出。
    pub fn graceful_close_app(
        &self,
        app_id: &str,
        timeout_ms: Option<u64>,
    ) -> Result<ProcessActionResult> {
        let reg = self.store.load_registry()?;
        let app = reg
            .apps
            .iter()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?
            .clone();

        let _ = self.monitor.poll_once(&reg.apps, &self.launcher, false);
        let pids: HashSet<u32> = self.monitor.managed_pids_for_app(app_id).into_iter().collect();
        if pids.is_empty() {
            return Ok(ProcessActionResult {
                ok: true,
                app_id: app.id,
                affected_pids: Vec::new(),
                action: "graceful_close".to_string(),
                message: format!("「{}」当前未在运行", app.name),
            });
        }

        let windows = enumerate_main_windows_for_pids(&pids);
        if windows.is_empty() {
            return Ok(ProcessActionResult {
                ok: false,
                app_id: app.id,
                affected_pids: Vec::new(),
                action: "graceful_close".to_string(),
                message: format!(
                    "「{}」当前无可见主窗口接收 WM_CLOSE（可能为后台/无头进程），如需关闭请使用「结束进程树」",
                    app.name
                ),
            });
        }

        let mut sent_pids = Vec::new();
        for win in &windows {
            if post_wm_close(win.hwnd) && !sent_pids.contains(&win.pid) {
                sent_pids.push(win.pid);
            }
        }

        let wait_limit = Duration::from_millis(timeout_ms.unwrap_or(2500).clamp(300, 10_000));
        let start = Instant::now();
        let mut all_closed = false;
        while start.elapsed() < wait_limit {
            let snap = self.monitor.poll_once(&reg.apps, &self.launcher, false);
            let still_has_sent = snap
                .apps
                .iter()
                .find(|a| a.app_id == app_id)
                .is_some_and(|a| {
                    let live = self.monitor.managed_pids_for_app(app_id);
                    sent_pids.iter().any(|p| live.contains(p)) && a.instance_count > 0
                });
            if !still_has_sent {
                all_closed = true;
                break;
            }
            thread::sleep(Duration::from_millis(150));
        }

        let _ = self.monitor.poll_once(&reg.apps, &self.launcher, true);
        let msg = if all_closed {
            format!("已温和关闭「{}」", app.name)
        } else {
            format!(
                "已向「{}」发送温和关闭（WM_CLOSE），部分窗口尚未退出（可能在等待保存确认），可按需升级为「结束进程树」",
                app.name
            )
        };
        self.monitor
            .record_event(&app.id, &app.name, "graceful_close", &msg);

        Ok(ProcessActionResult {
            ok: all_closed,
            app_id: app.id,
            affected_pids: sent_pids,
            action: "graceful_close".to_string(),
            message: msg,
        })
    }

    /// 强杀受管应用整棵进程树（或树内经安全白名单校验的单个 PID 子树），严禁越权终止非受管进程。
    pub fn kill_app_process_tree(
        &self,
        app_id: &str,
        target_pid: Option<u32>,
    ) -> Result<ProcessActionResult> {
        let reg = self.store.load_registry()?;
        let app = reg
            .apps
            .iter()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?
            .clone();

        let snap = self.monitor.poll_once(&reg.apps, &self.launcher, false);

        let pids_to_kill: Vec<u32> = if let Some(pid) = target_pid {
            // 安全红线：强制校验目标 PID 必须属于该受管应用的合法进程树
            if !self.monitor.is_pid_managed_by_app(app_id, pid) {
                bail!("安全拦截：PID {pid} 不属于受管应用「{}」的进程树，已拒绝终止操作", app.name);
            }
            vec![pid]
        } else {
            snap.apps
                .iter()
                .find(|a| a.app_id == app_id)
                .map(|a| a.roots.iter().map(|r| r.pid).collect())
                .unwrap_or_default()
        };

        if pids_to_kill.is_empty() {
            return Ok(ProcessActionResult {
                ok: true,
                app_id: app.id,
                affected_pids: Vec::new(),
                action: "kill_tree".to_string(),
                message: format!("「{}」当前没有运行中的受管进程", app.name),
            });
        }

        for &pid in &pids_to_kill {
            kill_pid_tree(pid);
        }

        thread::sleep(Duration::from_millis(250));
        let _ = self.monitor.poll_once(&reg.apps, &self.launcher, true);
        let msg = format!(
            "已清理「{}」进程树（根 PID：{}）",
            app.name,
            pids_to_kill
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
        self.monitor
            .record_event(&app.id, &app.name, "killed_tree", &msg);

        Ok(ProcessActionResult {
            ok: true,
            app_id: app.id,
            affected_pids: pids_to_kill,
            action: "kill_tree".to_string(),
            message: msg,
        })
    }

    /// 一键重启：先尝试温和关闭并等待自然退出，再按当前生效方案重新启动。
    pub fn restart_app(
        &self,
        app_id: &str,
        profile_id: Option<&str>,
    ) -> Result<ProcessActionResult> {
        let reg = self.store.load_registry()?;
        let app = reg
            .apps
            .iter()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?
            .clone();

        let close_res = self.graceful_close_app(app_id, Some(2200))?;
        if !close_res.ok && app.kind == AppKind::LocalService {
            let _ = self.kill_app_process_tree(app_id, None);
        }
        let inst = self.launch_app(app_id, profile_id)?;
        let _ = self.monitor.poll_once(&reg.apps, &self.launcher, true);
        let msg = format!("已重启「{}」(新 PID {})", app.name, inst.pid);
        self.monitor
            .record_event(&app.id, &app.name, "restarted", &msg);

        Ok(ProcessActionResult {
            ok: true,
            app_id: app.id,
            affected_pids: vec![inst.pid],
            action: "restart".to_string(),
            message: msg,
        })
    }

    /// 批量温和关闭多个受管应用（仅发 WM_CLOSE，绝不默认强杀）。
    pub fn graceful_close_batch(&self, app_ids: &[String]) -> Result<Vec<ProcessActionResult>> {
        let mut results = Vec::with_capacity(app_ids.len());
        for id in app_ids {
            match self.graceful_close_app(id, Some(1800)) {
                Ok(res) => results.push(res),
                Err(err) => results.push(ProcessActionResult {
                    ok: false,
                    app_id: id.clone(),
                    affected_pids: Vec::new(),
                    action: "graceful_close".to_string(),
                    message: err.to_string(),
                }),
            }
        }
        Ok(results)
    }

    /// 平台退出回收：严格遵守用户偏好策略，默认只停监控与托管后台服务，绝不误杀用户外部保留应用。
    pub fn cleanup_on_platform_exit(&self) {
        self.mcp_host.stop_all(&self.launcher, &self.monitor);

        let policy = self
            .store
            .load_preferences()
            .map(|p| p.exit_process_policy)
            .unwrap_or(ExitProcessPolicy::KeepExternalStopManaged);

        if policy == ExitProcessPolicy::GracefulClosePlatformLaunched {
            let platform_app_ids: HashSet<String> = self
                .launcher
                .all_launched_instances()
                .into_iter()
                .map(|i| i.app_id)
                .collect();
            let reg_apps = self
                .store
                .load_registry()
                .map(|r| r.apps)
                .unwrap_or_default();
            for app_id in platform_app_ids {
                let is_service = reg_apps
                    .iter()
                    .find(|a| a.id == app_id)
                    .is_some_and(|a| a.kind == AppKind::LocalService);
                if is_service {
                    let _ = self.kill_app_process_tree(&app_id, None);
                } else {
                    let _ = self.graceful_close_app(&app_id, Some(1200));
                }
            }
        }

        self.updater.stop();
        self.stop_process_monitor();
    }

    // ===== SEP-1865 MCP 右侧内嵌宿主接口 =====

    pub fn mcp_ensure_started(&self, app_id: &str) -> Result<McpEmbeddedSessionDto> {
        let mut reg = self.store.load_registry()?;
        let app = reg
            .apps
            .iter_mut()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到 MCP 应用：{app_id}"))?;
        let prefs = self.store.load_preferences().unwrap_or_default();
        let dto = self.mcp_host.ensure_started(
            app,
            self.store.data_dir(),
            &self.launcher,
            &self.monitor,
            prefs.mcp_keepalive_limit,
            prefs.mcp_data_dir_mode,
        )?;
        app.last_opened_at = Some(chrono::Utc::now().timestamp());
        let _ = self.store.save_registry(&reg);
        let _ = self.monitor.poll_once(&reg.apps, &self.launcher, true);
        Ok(dto)
    }

    pub fn mcp_restart(&self, app_id: &str) -> Result<McpEmbeddedSessionDto> {
        let mut reg = self.store.load_registry()?;
        let app = reg
            .apps
            .iter_mut()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到 MCP 应用：{app_id}"))?;
        let prefs = self.store.load_preferences().unwrap_or_default();
        let dto = self.mcp_host.restart_session(
            app,
            self.store.data_dir(),
            &self.launcher,
            &self.monitor,
            prefs.mcp_keepalive_limit,
            prefs.mcp_data_dir_mode,
        )?;
        app.last_opened_at = Some(chrono::Utc::now().timestamp());
        let _ = self.store.save_registry(&reg);
        let _ = self.monitor.poll_once(&reg.apps, &self.launcher, true);
        Ok(dto)
    }

    pub fn mcp_stop(&self, app_id: &str) -> Result<()> {
        self.mcp_host.stop_session(app_id, &self.launcher, &self.monitor);
        if let Ok(reg) = self.store.load_registry() {
            let _ = self.monitor.poll_once(&reg.apps, &self.launcher, true);
        }
        Ok(())
    }

    pub fn mcp_call_tool(
        &self,
        app_id: &str,
        tool_name: &str,
        arguments: serde_json::Value,
    ) -> Result<serde_json::Value> {
        self.mcp_host.call_tool(app_id, tool_name, arguments)
    }

    pub fn mcp_read_resource(&self, app_id: &str, uri: &str) -> Result<serde_json::Value> {
        self.mcp_host.read_resource(app_id, uri)
    }

    pub fn mcp_list_sessions(&self) -> Vec<McpSessionSummaryDto> {
        self.mcp_host.list_sessions()
    }

    pub fn bootstrap(&self) -> Result<BootstrapPayload> {
        let mut registry = self.store.load_registry()?;
        let preferences = self.store.load_preferences()?;
        // 启动时为缺少图标缓存的条目懒补提，并对旧版自动探测遗留的失效/次优默认构建指令做无痛自愈（绝不覆盖用户自定义命令）
        let mut dirty = false;
        for app in &mut registry.apps {
            if app.pe_meta.icon_data_url.is_none() {
                let target = effective_icon_source(app);
                let meta = extract_or_load_pe_metadata(
                    Path::new(&target),
                    Path::new(&app.root_path),
                    self.store.icons_dir(),
                );
                if meta.icon_data_url.is_some() || meta.file_version.is_some() {
                    app.pe_meta = meta;
                    dirty = true;
                }
            }

            let root_buf = PathBuf::from(&app.root_path);
            let root_path = root_buf.as_path();
            if root_path.is_dir() {
                // 最高优先级：若存在 `app-platform.toml`，以文本清单实时同步元数据、MCP、启动方案与构建方案
                let has_manifest = sync_entry_from_manifest(app, root_path);
                if has_manifest {
                    dirty = true;
                }
                let manifest_driven = app.manifest_path.is_some()
                    || root_path.join(crate::detector::manifest::MANIFEST_FILE_NAME).is_file();

                if !manifest_driven {
                    // 无清单时的兼容回退：同步「README 标题 -> 主 .exe 名」、mcp_config.json 与旧构建指令自愈
                    let fallback_plugin = app.mcp.as_ref().map(|m| Path::new(&m.plugin_root));
                    let primary_exe_str = effective_icon_source(app);
                    let primary_exe_opt = if primary_exe_str.trim().is_empty() {
                        None
                    } else {
                        Some(Path::new(&primary_exe_str))
                    };
                    if let Some(preferred_name) =
                        resolve_readme_or_exe_name(root_path, fallback_plugin, primary_exe_opt)
                    {
                        let user_kept_default =
                            app.name == app.original_name || app.original_name.trim().is_empty();
                        if user_kept_default && app.name != preferred_name {
                            app.name = preferred_name.clone();
                            app.original_name = preferred_name;
                            dirty = true;
                        } else if app.original_name != preferred_name {
                            app.original_name = preferred_name;
                            dirty = true;
                        }
                    }

                    if sync_mcp_meta_from_disk(app, root_path) {
                        dirty = true;
                    }

                    let need_infer = match app.build_config.as_ref() {
                        None => true,
                        Some(cfg) => should_upgrade_legacy_build_config(root_path, app.kind, cfg),
                    };
                    if need_infer {
                        let active_exe = app.effective_profile().exe_path;
                        let exe_opt = if active_exe.trim().is_empty() {
                            None
                        } else {
                            Some(Path::new(&active_exe))
                        };
                        if let Some(rec) = infer_recommended_build_config(root_path, app.kind, exe_opt)
                            && app.build_config.as_ref() != Some(&rec)
                        {
                            app.build_config = Some(rec);
                            dirty = true;
                        }
                    }
                }
            }
        }
        if dirty {
            let _ = self.store.save_registry(&registry);
        }

        let version = env!("CARGO_PKG_VERSION").to_string();
        Ok(BootstrapPayload {
            registry,
            preferences,
            data_dir: normalize_path_str(self.store.data_dir()),
            version: version.clone(),
            open_settings: self.open_settings,
            open_settings_section: self.open_settings_section.clone(),
            launched_after_update: self.launched_after_update,
            update_status: self.updater.status(),
            update_auth: self.updater.auth_status(),
            current_changelog: default_current_release_notes(&version),
        })
    }

    pub fn list_registry(&self) -> Result<AppRegistryData> {
        self.store.load_registry()
    }

    pub fn get_preferences(&self) -> Result<AppPreferences> {
        self.store.load_preferences()
    }

    pub fn save_preferences(&self, mut prefs: AppPreferences) -> Result<AppPreferences> {
        let old = self.store.load_preferences().unwrap_or_default();
        if !prefs.update_proxy.trim().is_empty() {
            prefs.update_proxy = normalize_proxy(&prefs.update_proxy)?;
        }
        let saved = self.store.save_preferences(&prefs)?;
        self.monitor.set_poll_interval_ms(saved.poll_interval_ms);
        self.updater.on_preferences_changed(&old, &saved);
        Ok(saved)
    }

    // ===== 自动更新与发布校验接口 =====

    pub fn update_get_status(&self) -> UpdateStatus {
        self.updater.status()
    }

    pub fn update_check_now(&self, auto_download: Option<bool>) -> Result<UpdateStatus> {
        let prefs = self.store.load_preferences().unwrap_or_default();
        Ok(self.updater.check_now(&prefs, auto_download))
    }

    pub fn update_download_now(&self) -> Result<UpdateStatus> {
        let prefs = self.store.load_preferences().unwrap_or_default();
        self.updater.download_now(&prefs)
    }

    pub fn update_cancel_download(&self) -> UpdateStatus {
        self.updater.cancel_download()
    }

    pub fn update_install_now(&self) -> UpdateInstallResult {
        self.updater.install_now()
    }

    pub fn update_open_release_page(&self) -> Result<()> {
        self.updater.open_release_page()
    }

    pub fn update_reveal_installer(&self) -> Result<()> {
        let path = self
            .updater
            .installer_cache_path()
            .context("当前没有已下载的本地安装包")?;
        self.reveal_in_explorer(&path.to_string_lossy())
    }

    pub fn update_dismiss_version(&self, version: Option<String>) -> Result<AppPreferences> {
        let mut prefs = self.store.load_preferences().unwrap_or_default();
        prefs.dismissed_update_version = version.and_then(|v| {
            let trimmed = v.trim().to_string();
            if trimmed.is_empty() { None } else { Some(trimmed) }
        });
        self.store.save_preferences(&prefs)
    }

    pub fn update_get_auth_status(&self) -> UpdateAuthStatus {
        self.updater.auth_status()
    }

    pub fn update_save_token(&self, token: &str) -> Result<UpdateAuthStatus> {
        self.updater.save_token(token)
    }

    pub fn update_clear_token(&self) -> Result<UpdateAuthStatus> {
        self.updater.clear_token()
    }

    pub fn update_get_changelog(&self) -> Vec<ReleaseEntry> {
        default_current_release_notes(env!("CARGO_PKG_VERSION"))
    }

    pub fn detect_single_path(&self, raw_path: &str) -> Result<DetectedAppCandidate> {
        let existing_keys = self.collect_existing_keys()?;
        let mut cand = detect_path(Path::new(raw_path), &existing_keys)?;
        let manifest_icon = resolve_manifest_icon_path(Path::new(&cand.root_path));
        let icon_target_buf = manifest_icon.unwrap_or_else(|| {
            PathBuf::from(
                cand.mcp
                    .as_ref()
                    .and_then(|m| m.standalone_exe.as_deref())
                    .unwrap_or(&cand.entry_path),
            )
        });
        cand.pe_meta = extract_or_load_pe_metadata(
            &icon_target_buf,
            Path::new(&cand.root_path),
            self.store.icons_dir(),
        );
        Ok(cand)
    }

    pub fn scan_parent_dir(&self, parent_dir: &str) -> Result<Vec<DetectedAppCandidate>> {
        let existing_keys = self.collect_existing_keys()?;
        let mut list = scan_parent_directory(Path::new(parent_dir), &existing_keys)?;
        for cand in &mut list {
            let manifest_icon = resolve_manifest_icon_path(Path::new(&cand.root_path));
            let icon_target_buf = manifest_icon.unwrap_or_else(|| {
                PathBuf::from(
                    cand.mcp
                        .as_ref()
                        .and_then(|m| m.standalone_exe.as_deref())
                        .unwrap_or(&cand.entry_path),
                )
            });
            cand.pe_meta = extract_or_load_pe_metadata(
                &icon_target_buf,
                Path::new(&cand.root_path),
                self.store.icons_dir(),
            );
        }
        Ok(list)
    }

    pub fn add_app_from_path(
        &self,
        raw_path: &str,
        custom_name: Option<String>,
        group: Option<String>,
    ) -> Result<AddAppResult> {
        let cand = self.detect_single_path(raw_path)?;
        let mut entry = candidate_to_entry(&cand, group.as_deref());
        if let Some(name) = custom_name
            && !name.trim().is_empty()
        {
            entry.name = name.trim().to_string();
        }
        let outcome = self.store.upsert_app(entry)?;
        let (app, updated_existing) = match outcome {
            UpsertOutcome::Added(a) => (a, false),
            UpsertOutcome::Updated(a) => (a, true),
        };
        let registry = self.store.load_registry()?;
        Ok(AddAppResult {
            app,
            updated_existing,
            registry,
        })
    }

    pub fn add_apps_batch(
        &self,
        paths: Vec<String>,
        group: Option<String>,
    ) -> Result<BatchAddResult> {
        let mut added = Vec::new();
        let mut updated = Vec::new();
        let mut errors = Vec::new();

        for raw in paths {
            match self.add_app_from_path(&raw, None, group.clone()) {
                Ok(res) => {
                    if res.updated_existing {
                        updated.push(res.app);
                    } else {
                        added.push(res.app);
                    }
                }
                Err(err) => errors.push(format!("{raw}: {err}")),
            }
        }
        let registry = self.store.load_registry()?;
        Ok(BatchAddResult {
            added,
            updated,
            errors,
            registry,
        })
    }

    pub fn update_app(&self, mut entry: AppEntry) -> Result<AppRegistryData> {
        let target = effective_icon_source(&entry);
        let meta = extract_or_load_pe_metadata(
            Path::new(&target),
            Path::new(&entry.root_path),
            self.store.icons_dir(),
        );
        if meta.icon_data_url.is_some() || meta.file_version.is_some() {
            entry.pe_meta = meta;
        }
        if entry.verified_artifact_sigs.is_empty()
            && let Ok(reg) = self.store.load_registry()
            && let Some(existing) = reg.apps.iter().find(|a| a.id == entry.id)
        {
            entry.verified_artifact_sigs = existing.verified_artifact_sigs.clone();
        }
        self.store.upsert_app(entry)?;
        self.store.load_registry()
    }

    /// 安全移除：只删清册记录，绝不删除磁盘软件本体。
    pub fn remove_app(&self, app_id: &str) -> Result<AppRegistryData> {
        self.store.remove_app(app_id)?;
        self.store.load_registry()
    }

    pub fn toggle_pin(&self, app_id: &str) -> Result<AppRegistryData> {
        self.store.toggle_pin(app_id)?;
        self.store.load_registry()
    }

    /// 刷新应用的真实最近使用时间并返回最新清册（仅由启动、唤出或右侧直显调用，不含纯查看介绍）。
    pub fn touch_app_opened(&self, app_id: &str) -> Result<AppRegistryData> {
        self.store.touch_app_opened(app_id)
    }

    pub fn add_group(&self, group_name: &str) -> Result<AppRegistryData> {
        self.store.add_group(group_name)
    }

    /// 只读读取指定应用根目录（及 MCP 插件根目录兜底）的 README 文档。
    pub fn get_app_readme(&self, app_id: &str) -> Result<AppReadmeDto> {
        let reg = self.store.load_registry()?;
        let app = reg
            .apps
            .into_iter()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?;
        let fallback = app.mcp.as_ref().map(|m| Path::new(&m.plugin_root));
        Ok(read_app_readme(Path::new(&app.root_path), fallback))
    }

    /// 只读加载应用 README 引用的本地相对图片并转为 `data:` URL（强越界校验）。
    pub fn read_app_readme_asset(
        &self,
        app_id: &str,
        relative_src: &str,
    ) -> Result<AppReadmeAssetDto> {
        let reg = self.store.load_registry()?;
        let app = reg
            .apps
            .into_iter()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?;
        let fallback = app.mcp.as_ref().map(|m| Path::new(&m.plugin_root));
        read_app_readme_asset(Path::new(&app.root_path), fallback, relative_src)
    }

    /// 重新探测已有应用（支持源码 Tauri 接入 MCP 后一键热切换为 `TauriMcp` 并刷新候选 EXE）。
    pub fn redetect_app(&self, app_id: &str) -> Result<AddAppResult> {
        let reg = self.store.load_registry()?;
        let old = reg
            .apps
            .into_iter()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到待重检的应用：{app_id}"))?;

        let probe_path = if Path::new(&old.root_path).is_dir() {
            old.root_path.clone()
        } else {
            old.entry_path.clone()
        };
        let cand = self.detect_single_path(&probe_path)?;
        let mut refreshed = candidate_to_entry(&cand, Some(&old.group));
        // 保留用户个性化字段（ID、分组、标签、备注、置顶、已有自定义启动方案）；
        // 仅当用户手动改过别名（name != original_name）时保留旧别名，否则同步最新的 README 标题 / EXE 名
        let user_renamed = !old.original_name.trim().is_empty() && old.name != old.original_name;
        refreshed.id = old.id;
        if user_renamed {
            refreshed.name = old.name;
        }
        refreshed.group = old.group;
        refreshed.tags = old.tags;
        refreshed.note = old.note;
        refreshed.pinned = old.pinned;
        refreshed.verified_artifact_sigs = old.verified_artifact_sigs;
        refreshed.added_at = old.added_at;
        refreshed.last_launched_at = old.last_launched_at;
        refreshed.last_opened_at = old.last_opened_at;
        if refreshed.manifest_path.is_some() {
            // 文本驱动模式下优先采用 `app-platform.toml` 声明的方案与构建指令，仅保留用户手工新增的 `prof_`/`target_` 方案
            let manifest_ids: HashSet<String> =
                refreshed.profiles.iter().map(|p| p.id.clone()).collect();
            for old_prof in old.profiles {
                if !manifest_ids.contains(&old_prof.id)
                    && (old_prof.id.starts_with("prof_") || old_prof.id.starts_with("target_"))
                {
                    refreshed.profiles.push(old_prof);
                }
            }
            if let Some(old_active) = old.active_profile_id
                && refreshed.profiles.iter().any(|p| p.id == old_active)
            {
                refreshed.active_profile_id = Some(old_active);
            }
        } else {
            if !old.profiles.is_empty() {
                refreshed.profiles = old.profiles;
                refreshed.active_profile_id = old.active_profile_id;
            }
            if let Some(old_build) = old.build_config
                && !should_upgrade_legacy_build_config(
                    Path::new(&refreshed.root_path),
                    refreshed.kind,
                    &old_build,
                )
            {
                refreshed.build_config = Some(old_build);
            }
        }

        let outcome = self.store.upsert_app(refreshed)?;
        let app = match outcome {
            UpsertOutcome::Added(a) | UpsertOutcome::Updated(a) => a,
        };
        let registry = self.store.load_registry()?;
        Ok(AddAppResult {
            app,
            updated_existing: true,
            registry,
        })
    }

    pub fn upsert_work_set(&self, ws: WorkSet) -> Result<AppRegistryData> {
        self.store.upsert_work_set(ws)?;
        self.store.load_registry()
    }

    pub fn remove_work_set(&self, work_set_id: &str) -> Result<AppRegistryData> {
        self.store.remove_work_set(work_set_id)?;
        self.store.load_registry()
    }

    /// 按工作集配置错峰顺序批量启动：已运行的应用自动跳过，MCP 应用自动预热，普通与源码 EXE 间隔 `stagger_ms` 启动。
    pub fn launch_work_set(&self, work_set_id: &str) -> Result<WorkSetLaunchResult> {
        let reg = self.store.load_registry()?;
        let ws = reg
            .work_sets
            .iter()
            .find(|w| w.id == work_set_id)
            .cloned()
            .with_context(|| format!("未找到工作集：{work_set_id}"))?;

        let runtime = self.refresh_runtime_now().unwrap_or_else(|_| self.get_runtime_snapshot());
        let running_set: HashSet<String> = runtime
            .apps
            .iter()
            .filter(|a| a.instance_count > 0)
            .map(|a| a.app_id.clone())
            .collect();

        let stagger = Duration::from_millis(ws.stagger_ms.min(5000));
        let mut launched_ids = Vec::new();
        let mut embedded_ready_ids = Vec::new();
        let mut skipped_running_ids = Vec::new();
        let mut errors = Vec::new();

        let total = ws.app_ids.len();
        for (idx, app_id) in ws.app_ids.iter().enumerate() {
            let Some(app) = reg.apps.iter().find(|a| a.id == *app_id) else {
                errors.push(format!("应用 {app_id} 已不在清册中"));
                continue;
            };
            if running_set.contains(app_id) {
                skipped_running_ids.push(app_id.clone());
                continue;
            }
            if app.kind == AppKind::TauriMcp {
                match self.mcp_ensure_started(app_id) {
                    Ok(_) => embedded_ready_ids.push(app_id.clone()),
                    Err(e) => errors.push(format!("{}：{e}", app.name)),
                }
            } else {
                match self.launch_app(app_id, None) {
                    Ok(_) => launched_ids.push(app_id.clone()),
                    Err(e) => errors.push(format!("{}：{e}", app.name)),
                }
            }
            if idx + 1 < total && !stagger.is_zero() {
                thread::sleep(stagger);
            }
        }

        let _ = self.refresh_runtime_now();
        let message = format!(
            "工作集「{}」执行完成：启动 {}、内嵌就绪 {}、跳过已运行 {}{}",
            ws.name,
            launched_ids.len(),
            embedded_ready_ids.len(),
            skipped_running_ids.len(),
            if errors.is_empty() {
                String::new()
            } else {
                format!("、失败 {}", errors.len())
            }
        );

        Ok(WorkSetLaunchResult {
            work_set_id: ws.id,
            work_set_name: ws.name,
            launched_ids,
            embedded_ready_ids,
            skipped_running_ids,
            errors,
            message,
        })
    }

    /// 按工作集批量温和关闭（仅发 `WM_CLOSE`，绝不默认强杀以防丢失未保存内容）。
    pub fn graceful_close_work_set(&self, work_set_id: &str) -> Result<Vec<ProcessActionResult>> {
        let reg = self.store.load_registry()?;
        let ws = reg
            .work_sets
            .iter()
            .find(|w| w.id == work_set_id)
            .cloned()
            .with_context(|| format!("未找到工作集：{work_set_id}"))?;
        self.graceful_close_batch(&ws.app_ids)
    }

    /// 启动受管应用（支持指定启动方案并刷新 `last_launched_at`）。
    pub fn launch_app(
        &self,
        app_id: &str,
        profile_id: Option<&str>,
    ) -> Result<LaunchedInstance> {
        let mut reg = self.store.load_registry()?;
        let app = reg
            .apps
            .iter_mut()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到要启动的应用：{app_id}"))?;
        let inst = self.launcher.launch_app(app, profile_id)?;
        app.last_launched_at = Some(chrono::Utc::now().timestamp());
        app.last_opened_at = app.last_launched_at;
        let _ = self.store.save_registry(&reg);
        Ok(inst)
    }

    pub fn get_app_logs(
        &self,
        app_id: &str,
        since_seq: Option<u64>,
        limit: Option<usize>,
    ) -> LogSnapshot {
        self.launcher
            .get_logs(app_id, since_seq, limit.unwrap_or(1000))
    }

    pub fn clear_app_logs(&self, app_id: &str) {
        self.launcher.clear_logs(app_id);
    }

    /// 保存或新增应用的启动方案，并可同步设为当前生效方案。
    pub fn save_launch_profile(
        &self,
        app_id: &str,
        mut profile: LaunchProfile,
        set_active: bool,
    ) -> Result<AppRegistryData> {
        let mut reg = self.store.load_registry()?;
        let app = reg
            .apps
            .iter_mut()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?;

        profile.exe_path = normalize_path_str(&profile.exe_path);
        if profile.name.trim().is_empty() {
            profile.name = "自定义方案".to_string();
        }
        if profile.id.trim().is_empty() {
            profile.id = format!(
                "prof_{}",
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
            );
        }

        if let Some(existing) = app.profiles.iter_mut().find(|p| p.id == profile.id) {
            *existing = profile.clone();
        } else {
            app.profiles.push(profile.clone());
        }
        if set_active || app.active_profile_id.is_none() {
            app.active_profile_id = Some(profile.id.clone());
            if !profile.exe_path.is_empty() {
                app.entry_path = profile.exe_path;
            }
        }
        self.store.save_registry(&reg)?;
        Ok(reg)
    }

    pub fn delete_launch_profile(
        &self,
        app_id: &str,
        profile_id: &str,
    ) -> Result<AppRegistryData> {
        let mut reg = self.store.load_registry()?;
        let app = reg
            .apps
            .iter_mut()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?;
        app.profiles.retain(|p| p.id != profile_id);
        if app.active_profile_id.as_deref() == Some(profile_id) {
            app.active_profile_id = app.profiles.first().map(|p| p.id.clone());
        }
        self.store.save_registry(&reg)?;
        Ok(reg)
    }

    pub fn set_active_profile(
        &self,
        app_id: &str,
        profile_id: &str,
    ) -> Result<AppRegistryData> {
        let mut reg = self.store.load_registry()?;
        let app = reg
            .apps
            .iter_mut()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?;
        let found = app
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .with_context(|| format!("未找到启动方案：{profile_id}"))?
            .clone();
        app.active_profile_id = Some(found.id);
        if !found.exe_path.is_empty() {
            app.entry_path = found.exe_path;
        }
        self.store.save_registry(&reg)?;
        Ok(reg)
    }

    pub fn discover_app_targets(&self, app_id: &str) -> Result<Vec<SourceTargetInfo>> {
        let reg = self.store.load_registry()?;
        let app = reg
            .apps
            .into_iter()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?;
        Ok(discover_source_targets(Path::new(&app.root_path)))
    }

    pub fn check_app_freshness(&self, app_id: &str) -> Result<FreshnessInfo> {
        let reg = self.store.load_registry()?;
        let app = reg
            .apps
            .into_iter()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?;
        Ok(check_app_freshness_full(&app))
    }

    /// 批量检测清册中全部应用的源码版本新鲜度与 Release 状态（普通软件秒级跳过）。
    pub fn check_all_freshness(&self) -> Result<BTreeMap<String, FreshnessInfo>> {
        let reg = self.store.load_registry()?;
        let mut map = BTreeMap::new();
        for app in &reg.apps {
            map.insert(app.id.clone(), check_app_freshness_full(app));
        }
        Ok(map)
    }

    /// 构建完成后自动重扫产物、补齐新编出的 Release 独立窗/默认方案、刷新 PE 元数据与新鲜度。
    pub fn refresh_app_after_build(&self, app_id: &str) -> Result<BuildRefreshResult> {
        let mut reg = self.store.load_registry()?;
        let old = reg
            .apps
            .iter()
            .find(|a| a.id == app_id)
            .cloned()
            .with_context(|| format!("未找到应用：{app_id}"))?;

        let root_dir = Path::new(&old.root_path);
        let targets = discover_source_targets(root_dir);
        let mut updated = old.clone();

        if root_dir.is_dir() {
            updated.candidate_exes = targets.iter().map(|t| t.exe_path.clone()).collect();

            // 为双宿 TauriMcp 自动刷新独立桌面窗 .exe
            if let Some(ref mut mcp) = updated.mcp {
                let standalone = targets
                    .iter()
                    .find(|t| {
                        let lower = t.name.to_ascii_lowercase();
                        t.profile_kind == "release"
                            && !lower.ends_with("-mcp")
                            && !lower.ends_with("_mcp")
                    })
                    .or_else(|| {
                        targets.iter().find(|t| {
                            let lower = t.name.to_ascii_lowercase();
                            !lower.ends_with("-mcp") && !lower.ends_with("_mcp")
                        })
                    })
                    .map(|t| t.exe_path.clone());
                if standalone.is_some() {
                    mcp.standalone_exe = standalone;
                }
            } else {
                // 为 SourceExe / TauriSource 自动补齐或修复尚未指向有效 Release .exe 的入口与默认方案
                let primary_release = targets
                    .iter()
                    .find(|t| t.profile_kind == "release")
                    .or_else(|| targets.first());
                if let Some(primary) = primary_release {
                    let cur_entry = Path::new(&updated.entry_path);
                    let entry_missing_or_dir = !cur_entry.is_file()
                        || !cur_entry
                            .extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
                    if entry_missing_or_dir {
                        updated.entry_path = primary.exe_path.clone();
                    }
                    if updated.profiles.is_empty() {
                        updated.profiles.push(LaunchProfile {
                            id: "default".to_string(),
                            name: "Release 默认".to_string(),
                            exe_path: primary.exe_path.clone(),
                            args: Vec::new(),
                            working_dir: Some(updated.root_path.clone()),
                            env: Default::default(),
                            hide_console: false,
                            ready_url: None,
                            open_mode: Default::default(),
                            links: Vec::new(),
                        });
                        updated.active_profile_id = Some("default".to_string());
                    } else if let Some(active) = updated.profiles.iter_mut().find(|p| {
                        updated.active_profile_id.as_deref() == Some(p.id.as_str())
                    }) && !Path::new(&active.exe_path).is_file()
                    {
                        active.exe_path = primary.exe_path.clone();
                    }
                }
            }

            let icon_target = effective_icon_source(&updated);
            let meta = extract_or_load_pe_metadata(
                Path::new(&icon_target),
                root_dir,
                self.store.icons_dir(),
            );
            if meta.icon_data_url.is_some() || meta.file_version.is_some() {
                updated.pe_meta = meta;
            }

            // 构建后如尚未自定义别名，也顺带同步 README 标题或新编出的 .exe 文件名
            let fallback_plugin = updated.mcp.as_ref().map(|m| Path::new(&m.plugin_root));
            let exe_opt = if icon_target.trim().is_empty() {
                None
            } else {
                Some(Path::new(&icon_target))
            };
            if let Some(preferred_name) =
                resolve_readme_or_exe_name(root_dir, fallback_plugin, exe_opt)
            {
                let user_kept_default = updated.name == updated.original_name
                    || updated.original_name.trim().is_empty();
                if user_kept_default {
                    updated.name = preferred_name.clone();
                }
                updated.original_name = preferred_name;
            }

            // 若 app-platform.toml 或 mcp_config.json 已演进，顺带同步至清册
            if !sync_entry_from_manifest(&mut updated, root_dir) {
                let _ = sync_mcp_meta_from_disk(&mut updated, root_dir);
                if updated
                    .build_config
                    .as_ref()
                    .is_some_and(|cfg| should_upgrade_legacy_build_config(root_dir, updated.kind, cfg))
                    && let Some(rec) = infer_recommended_build_config(root_dir, updated.kind, None)
                {
                    updated.build_config = Some(rec);
                }
            }

            // 若本次构建以退出码 0 成功完成，按本次执行命令涵盖的产物范围记录已验证源码状态签名，
            // 避免增量构建脚本命中 SHA-256 跳过重写文件后仍因文件 mtime 晚于旧产物而死循环报「待更新」
            let build_snap = self.builder.get_status(app_id);
            if build_snap.state == BuildJobState::Succeeded
                && !build_snap.command_display.trim().is_empty()
            {
                record_verified_build_signatures(&mut updated, &build_snap.command_display);
            }
        }

        if let Some(slot) = reg.apps.iter_mut().find(|a| a.id == app_id) {
            *slot = updated.clone();
        }
        self.store.save_registry(&reg)?;
        let freshness = check_app_freshness_full(&updated);
        Ok(BuildRefreshResult {
            app: updated,
            registry: reg,
            freshness,
            targets,
        })
    }

    pub fn start_build(
        &self,
        app_id: &str,
        override_cfg: Option<BuildConfig>,
    ) -> Result<BuildJobSnapshot> {
        let reg = self.store.load_registry()?;
        let app = reg
            .apps
            .into_iter()
            .find(|a| a.id == app_id)
            .with_context(|| format!("未找到应用：{app_id}"))?;
        self.builder.start_build(&app, override_cfg, &self.launcher)
    }

    pub fn cancel_build(&self, app_id: &str) -> Result<BuildJobSnapshot> {
        self.builder.cancel_build(app_id, &self.launcher)
    }

    pub fn get_build_status(&self, app_id: &str) -> BuildJobSnapshot {
        self.builder.get_status(app_id)
    }

    pub fn mcp_cached_html(&self, app_id: &str) -> Option<String> {
        self.mcp_host.cached_html(app_id)
    }

    /// 在系统默认浏览器中安全打开受检的 `http://` / `https://` 本地服务或文档链接。
    pub fn open_url(&self, raw_url: &str) -> Result<()> {
        let trimmed = raw_url.trim();
        let lower = trimmed.to_ascii_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) {
            bail!("仅允许打开 http:// 或 https:// 链接：{trimmed}");
        }
        let parsed = url::Url::parse(trimmed)
            .with_context(|| format!("链接地址格式无效：{trimmed}"))?;
        let final_url = parsed.as_str().to_string();

        #[cfg(target_os = "windows")]
        {
            Command::new("rundll32.exe")
                .args(["url.dll,FileProtocolHandler", &final_url])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .with_context(|| format!("在系统浏览器打开链接失败：{final_url}"))?;
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            Command::new("xdg-open")
                .arg(&final_url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .with_context(|| format!("打开链接失败：{final_url}"))?;
            Ok(())
        }
    }

    /// 快速探测本地服务 HTTP URL 是否已就绪（1200ms 超时，非阻塞主线程调用）。
    pub fn check_url_ready(&self, raw_url: &str) -> UrlReadinessDto {
        let trimmed = raw_url.trim().to_string();
        let lower = trimmed.to_ascii_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) {
            return UrlReadinessDto {
                url: trimmed,
                ready: false,
                status_code: None,
                latency_ms: 0,
                error: Some("仅支持检测 http:// 或 https:// 地址".to_string()),
            };
        }
        let start = Instant::now();
        let cfg = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_millis(1200)))
            .http_status_as_error(false)
            .build();
        let agent = ureq::Agent::new_with_config(cfg);
        match agent.get(&trimmed).call() {
            Ok(resp) => {
                let code = resp.status().as_u16();
                UrlReadinessDto {
                    url: trimmed,
                    ready: code < 500,
                    status_code: Some(code),
                    latency_ms: start.elapsed().as_millis() as u64,
                    error: None,
                }
            }
            Err(err) => UrlReadinessDto {
                url: trimmed,
                ready: false,
                status_code: None,
                latency_ms: start.elapsed().as_millis() as u64,
                error: Some(err.to_string()),
            },
        }
    }

    /// 在系统资源管理器中直接打开目录（若目标为文件，则自动定位并高亮选中）。
    pub fn open_in_explorer(&self, raw_path: &str) -> Result<()> {
        let p = Path::new(raw_path);
        if !p.exists() {
            bail!("目标路径不存在：{raw_path}");
        }
        if !p.is_dir() {
            return self.reveal_in_explorer(raw_path);
        }
        #[cfg(target_os = "windows")]
        {
            let clean = normalize_path_str(p);
            let mut cmd = Command::new("explorer.exe");
            cmd.arg(&clean)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            cmd.spawn()
                .with_context(|| format!("打开资源管理器失败：{raw_path}"))?;
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            Command::new("xdg-open")
                .arg(p)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .with_context(|| format!("打开文件管理器失败：{raw_path}"))?;
            Ok(())
        }
    }

    /// 在系统资源管理器中打开父目录并高亮定位指定文件或文件夹。
    pub fn reveal_in_explorer(&self, raw_path: &str) -> Result<()> {
        let p = Path::new(raw_path);
        if !p.exists() {
            bail!("目标路径不存在：{raw_path}");
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let clean = normalize_path_str(p);
            let mut cmd = Command::new("explorer.exe");
            // Windows explorer /select,"<path>" 须用 raw_arg 避免自动转义破坏含空格路径引号
            cmd.raw_arg(format!("/select,\"{clean}\""))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            cmd.spawn()
                .with_context(|| format!("在资源管理器中定位失败：{raw_path}"))?;
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let dir = if p.is_dir() { p } else { p.parent().unwrap_or(p) };
            Command::new("xdg-open")
                .arg(dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .with_context(|| format!("在文件管理器中定位失败：{raw_path}"))?;
            Ok(())
        }
    }

    /// 在系统终端中打开指定目录（若传入文件则自动定位其所在父目录）。
    pub fn open_in_terminal(&self, raw_path: &str) -> Result<()> {
        let dir = resolve_terminal_dir(Path::new(raw_path))?;
        #[cfg(target_os = "windows")]
        {
            use std::io::ErrorKind;
            use std::os::windows::process::CommandExt;
            const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

            let clean = normalize_path_str(&dir);
            // 优先 Windows Terminal，不可用时按独立控制台安全回退 pwsh / powershell / cmd
            match Command::new("wt.exe")
                .arg("-d")
                .arg(&clean)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(_) => return Ok(()),
                Err(err) if err.kind() == ErrorKind::NotFound => {}
                Err(_) => {}
            }

            let fallbacks: &[(&str, &[&str])] = &[
                ("pwsh.exe", &["-NoExit"]),
                ("powershell.exe", &["-NoExit"]),
                ("cmd.exe", &[]),
            ];
            let mut last_err = None;
            for (prog, args) in fallbacks {
                let mut cmd = Command::new(prog);
                cmd.args(*args)
                    .current_dir(&clean)
                    .creation_flags(CREATE_NEW_CONSOLE)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                match cmd.spawn() {
                    Ok(_) => return Ok(()),
                    Err(err) => last_err = Some(err),
                }
            }
            bail!(
                "打开系统终端失败：{}",
                last_err
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "未找到可用终端程序".to_string())
            )
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = dir;
            bail!("当前平台暂未配置系统终端启动器")
        }
    }

    fn collect_existing_keys(&self) -> Result<HashSet<String>> {
        let reg = self.store.load_registry()?;
        let mut keys = HashSet::new();
        for app in reg.apps {
            let root = path_compare_key(&app.root_path);
            let entry = path_compare_key(&app.entry_path);
            keys.insert(format!("{root}|{entry}"));
            keys.insert(root);
        }
        Ok(keys)
    }
}

/// 解析系统终端有效工作目录：目录原样返回，文件自动取其父目录。
pub fn resolve_terminal_dir(path: &Path) -> Result<PathBuf> {
    if !path.exists() {
        bail!("目标路径不存在：{}", path.display());
    }
    if path.is_dir() {
        return Ok(path.to_path_buf());
    }
    let parent = path.parent().context("无法解析目标文件的父目录")?;
    if !parent.is_dir() {
        bail!("父目录不存在或不可访问：{}", parent.display());
    }
    Ok(parent.to_path_buf())
}

fn sync_mcp_meta_from_disk(app: &mut AppEntry, root_path: &Path) -> bool {
    if app.kind != AppKind::TauriMcp {
        return false;
    }
    let mcp_path = root_path.join("mcp_config.json");
    let Ok(raw) = std::fs::read_to_string(&mcp_path) else {
        return false;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}'))
    else {
        return false;
    };
    let Some(servers) = json.get("mcpServers").and_then(serde_json::Value::as_object) else {
        return false;
    };
    let Some((server_name, server_cfg)) = servers.iter().next() else {
        return false;
    };
    let Some(command) = server_cfg
        .get("command")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    let args: Vec<String> = server_cfg
        .get("args")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default();

    let Some(ref mut mcp) = app.mcp else {
        return false;
    };
    let mut changed = false;
    if mcp.server_name != *server_name {
        mcp.server_name = server_name.clone();
        changed = true;
    }
    if mcp.command != command {
        mcp.command = command.to_string();
        changed = true;
    }
    if mcp.args != args {
        mcp.args = args;
        changed = true;
    }
    changed
}

fn effective_icon_source(app: &AppEntry) -> String {
    if let Some(icon_path) = resolve_manifest_icon_path(Path::new(&app.root_path)) {
        return normalize_path_str(icon_path);
    }
    if let Some(ref mcp) = app.mcp
        && let Some(ref exe) = mcp.standalone_exe
        && !exe.is_empty()
    {
        return exe.clone();
    }
    app.effective_profile().exe_path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AppKind, McpDataDirMode};
    use tempfile::TempDir;

    #[test]
    fn service_adds_updates_redetects_and_safely_removes() {
        let state_tmp = TempDir::new().unwrap();
        let app_tmp = TempDir::new().unwrap();

        let tauri_dir = app_tmp.path().join("sample_tauri");
        std::fs::create_dir_all(tauri_dir.join("src-tauri")).unwrap();
        std::fs::write(
            tauri_dir.join("src-tauri/tauri.conf.json"),
            r#"{"productName":"SampleTauri"}"#,
        )
        .unwrap();

        let svc = AppPlatformService::new(&CliOptions {
            state_dir: Some(state_tmp.path().to_path_buf()),
            ..Default::default()
        })
        .unwrap();

        let added = svc
            .add_app_from_path(&tauri_dir.to_string_lossy(), None, None)
            .unwrap();
        assert!(!added.updated_existing);
        assert_eq!(added.app.kind, AppKind::TauriSource);
        assert_eq!(added.registry.apps.len(), 1);

        // 模拟后续给该 Tauri 源码工程补齐 mcp_config.json，一键重检自动升格为 TauriMcp
        std::fs::write(
            tauri_dir.join("mcp_config.json"),
            r#"{"mcpServers":{"sample":{"command":"./sample-mcp.exe","args":["--mcp"]}}}"#,
        )
        .unwrap();
        let redetected = svc.redetect_app(&added.app.id).unwrap();
        assert_eq!(redetected.app.kind, AppKind::TauriMcp);
        assert!(redetected.app.mcp.is_some());

        // 安全移除仅删清册，原目录纹丝不动
        let after = svc.remove_app(&added.app.id).unwrap();
        assert!(after.apps.is_empty());
        assert!(tauri_dir.is_dir());
    }

    #[test]
    fn rejects_killing_unmanaged_arbitrary_pid() {
        let state_tmp = TempDir::new().unwrap();
        let app_tmp = TempDir::new().unwrap();
        let fake_exe = app_tmp.path().join("Sample.exe");
        std::fs::write(&fake_exe, b"MZ").unwrap();

        let svc = AppPlatformService::new(&CliOptions {
            state_dir: Some(state_tmp.path().to_path_buf()),
            ..Default::default()
        })
        .unwrap();
        let added = svc
            .add_app_from_path(&fake_exe.to_string_lossy(), None, None)
            .unwrap();

        // 传入当前测试进程自身 PID（不属于 Sample.exe 进程树），必须被安全拦截拒绝
        let err = svc
            .kill_app_process_tree(&added.app.id, Some(std::process::id()))
            .unwrap_err();
        assert!(err.to_string().contains("安全拦截"));
    }

    #[test]
    fn work_set_crud_staggered_launch_and_graceful_close() {
        let state_tmp = TempDir::new().unwrap();
        let svc = AppPlatformService::new(&CliOptions {
            state_dir: Some(state_tmp.path().to_path_buf()),
            ..Default::default()
        })
        .unwrap();

        let sys_cmd = std::env::var("COMSPEC").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".to_string());
        let isolated_cmd = state_tmp.path().join("ap_ws_cmd_probe.exe");
        std::fs::copy(&sys_cmd, &isolated_cmd).unwrap();
        let added = svc
            .add_app_from_path(&isolated_cmd.to_string_lossy(), Some("CmdTest".to_string()), None)
            .unwrap();
        let app_id = added.app.id;

        let reg = svc
            .upsert_work_set(WorkSet {
                id: "ws_dev".to_string(),
                name: "研发联调".to_string(),
                description: "测试工作集".to_string(),
                app_ids: vec![app_id.clone(), "missing_id".to_string()],
                stagger_ms: 50,
            })
            .unwrap();
        assert_eq!(reg.work_sets.len(), 1);

        let res = svc.launch_work_set("ws_dev").unwrap();
        assert_eq!(res.work_set_id, "ws_dev");
        assert_eq!(res.errors.len(), 1);
        assert!(res.launched_ids.contains(&app_id) || res.skipped_running_ids.contains(&app_id));

        let closed = svc.graceful_close_work_set("ws_dev").unwrap();
        assert_eq!(closed.len(), 2);
        let _ = svc.kill_app_process_tree(&app_id, None);

        let after = svc.remove_work_set("ws_dev").unwrap();
        assert!(after.work_sets.is_empty());
    }

    #[test]
    fn save_preferences_hot_updates_monitor_poll_interval_and_bootstrap_flags() {
        let state_tmp = TempDir::new().unwrap();
        let svc = AppPlatformService::new(&CliOptions {
            state_dir: Some(state_tmp.path().to_path_buf()),
            open_settings: true,
            ..Default::default()
        })
        .unwrap();

        let boot = svc.bootstrap().unwrap();
        assert!(boot.open_settings);
        assert_eq!(svc.monitor().poll_interval_ms(), 1500);

        let mut next = boot.preferences;
        next.poll_interval_ms = 3000;
        let saved = svc.save_preferences(next).unwrap();
        assert_eq!(saved.poll_interval_ms, 3000);
        assert_eq!(svc.monitor().poll_interval_ms(), 3000);
    }

    #[test]
    fn service_reads_app_readme_assets_and_adds_group() {
        let state_tmp = TempDir::new().unwrap();
        let app_tmp = TempDir::new().unwrap();
        let app_dir = app_tmp.path().join("demo_readme_app");
        std::fs::create_dir_all(app_dir.join("assets")).unwrap();
        std::fs::write(app_dir.join("DemoApp.exe"), b"MZ").unwrap();
        std::fs::write(
            app_dir.join("README.md"),
            "# DemoApp\n\n![Shot](./assets/shot.png)\n",
        )
        .unwrap();
        std::fs::write(
            app_dir.join("assets/shot.png"),
            [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
        )
        .unwrap();

        let svc = AppPlatformService::new(&CliOptions {
            state_dir: Some(state_tmp.path().to_path_buf()),
            ..Default::default()
        })
        .unwrap();

        let added = svc
            .add_app_from_path(&app_dir.to_string_lossy(), None, None)
            .unwrap();
        let readme = svc.get_app_readme(&added.app.id).unwrap();
        assert!(readme.found);
        assert_eq!(readme.file_name.as_deref(), Some("README.md"));
        assert!(readme.content.contains("# DemoApp"));

        let asset = svc
            .read_app_readme_asset(&added.app.id, "./assets/shot.png")
            .unwrap();
        assert!(asset.found);
        assert!(asset.data_url.starts_with("data:image/png;base64,"));

        assert!(
            svc.read_app_readme_asset(&added.app.id, "../../outside.png")
                .is_err()
        );

        let reg = svc.add_group("AI 工具").unwrap();
        assert!(reg.groups.contains(&"AI 工具".to_string()));
    }

    #[test]
    fn touches_app_opened_and_resolves_terminal_dir_safely() {
        let state_tmp = TempDir::new().unwrap();
        let app_tmp = TempDir::new().unwrap();
        let app_dir = app_tmp.path().join("demo_touch");
        std::fs::create_dir_all(&app_dir).unwrap();
        let exe = app_dir.join("Tool.exe");
        std::fs::write(&exe, b"MZ").unwrap();

        let svc = AppPlatformService::new(&CliOptions {
            state_dir: Some(state_tmp.path().to_path_buf()),
            ..Default::default()
        })
        .unwrap();
        let added = svc
            .add_app_from_path(&app_dir.to_string_lossy(), None, None)
            .unwrap();
        assert!(added.app.last_opened_at.is_none());

        let updated = svc.touch_app_opened(&added.app.id).unwrap();
        let found = updated.apps.iter().find(|a| a.id == added.app.id).unwrap();
        assert!(found.last_opened_at.is_some());

        // 文件自动归到父目录，不存在路径明确报错
        assert_eq!(resolve_terminal_dir(&exe).unwrap(), app_dir);
        assert_eq!(resolve_terminal_dir(&app_dir).unwrap(), app_dir);
        assert!(resolve_terminal_dir(&app_dir.join("missing.exe")).is_err());

        // 默认 MCP 数据策略为 ShareNative
        assert_eq!(
            svc.get_preferences().unwrap().mcp_data_dir_mode,
            McpDataDirMode::ShareNative
        );
    }

    #[test]
    fn heals_legacy_build_config_checks_all_freshness_and_refreshes_after_build() {
        use crate::model::BuildFreshnessStatus;

        let state_tmp = TempDir::new().unwrap();
        let ws_tmp = TempDir::new().unwrap();

        // 构造一个尚未编译 Release 的双宿 Tauri+MCP 工程（带 scripts/build-release.ps1）
        let tauri_dir = ws_tmp.path().join("demo_dual");
        std::fs::create_dir_all(tauri_dir.join("src-tauri/src")).unwrap();
        std::fs::create_dir_all(tauri_dir.join("ui/src")).unwrap();
        std::fs::create_dir_all(tauri_dir.join("scripts")).unwrap();
        std::fs::write(
            tauri_dir.join("Cargo.toml"),
            "[workspace]\nmembers=[\".\",\"src-tauri\"]\n",
        )
        .unwrap();
        std::fs::write(
            tauri_dir.join("src-tauri/tauri.conf.json"),
            r#"{"productName":"DemoDual","mainBinaryName":"demo-dual","version":"0.1.0"}"#,
        )
        .unwrap();
        std::fs::write(
            tauri_dir.join("mcp_config.json"),
            r#"{"mcpServers":{"dual":{"command":"./target/release/demo-dual-mcp.exe","args":[]}}}"#,
        )
        .unwrap();
        std::fs::write(
            tauri_dir.join("package.json"),
            r#"{"name":"demo-dual","scripts":{"tauri:build":"tauri build"}}"#,
        )
        .unwrap();
        std::fs::write(tauri_dir.join("scripts/build-release.ps1"), "Write-Host OK\n").unwrap();
        std::fs::write(tauri_dir.join("ui/src/App.tsx"), "export {};\n").unwrap();

        let svc = AppPlatformService::new(&CliOptions {
            state_dir: Some(state_tmp.path().to_path_buf()),
            ..Default::default()
        })
        .unwrap();

        let added = svc
            .add_app_from_path(&tauri_dir.to_string_lossy(), None, None)
            .unwrap();
        assert_eq!(added.app.kind, AppKind::TauriMcp);
        assert!(
            added
                .app
                .build_config
                .as_ref()
                .unwrap()
                .args
                .iter()
                .any(|a| a.contains("scripts/build-release.ps1"))
        );

        // 故意写入旧版默认 npm run tauri:build，验证 bootstrap 自动无痛自愈为 scripts/build-release.ps1
        let mut legacy = added.app.clone();
        legacy.build_config = Some(BuildConfig {
            command: "npm".to_string(),
            args: vec!["run".to_string(), "tauri:build".to_string()],
            working_dir: Some(added.app.root_path.clone()),
        });
        svc.update_app(legacy).unwrap();
        let boot = svc.bootstrap().unwrap();
        let healed = boot
            .registry
            .apps
            .iter()
            .find(|a| a.id == added.app.id)
            .unwrap();
        assert!(
            healed
                .build_config
                .as_ref()
                .unwrap()
                .args
                .iter()
                .any(|a| a.contains("scripts/build-release.ps1"))
        );

        // 批量新鲜度检查应识别为 MissingRelease
        let all = svc.check_all_freshness().unwrap();
        let f_before = all.get(&added.app.id).unwrap();
        assert_eq!(f_before.status, BuildFreshnessStatus::MissingRelease);
        assert!(f_before.is_source_project);

        // 模拟构建生成桌面与 MCP 两个 Release 产物，调用 refresh_app_after_build 自动回填 standalone_exe 与最新状态
        std::fs::create_dir_all(tauri_dir.join("target/release")).unwrap();
        std::fs::write(tauri_dir.join("target/release/demo-dual.exe"), b"MZ").unwrap();
        std::fs::write(tauri_dir.join("target/release/demo-dual-mcp.exe"), b"MZ").unwrap();

        let refreshed = svc.refresh_app_after_build(&added.app.id).unwrap();
        assert_eq!(refreshed.freshness.status, BuildFreshnessStatus::UpToDate);
        assert!(
            refreshed
                .app
                .mcp
                .as_ref()
                .and_then(|m| m.standalone_exe.as_deref())
                .is_some_and(|p| p.ends_with("demo-dual.exe"))
        );
    }

    #[test]
    fn prefers_readme_title_over_folder_name_and_respects_custom_alias() {
        let state_tmp = TempDir::new().unwrap();
        let ws_tmp = TempDir::new().unwrap();

        // 1. 有 README 时取 README 一级标题，而非英文目录名或 plugin.json 英文名
        let proj_dir = ws_tmp.path().join("projects-mgr");
        std::fs::create_dir_all(proj_dir.join("src-tauri")).unwrap();
        std::fs::write(
            proj_dir.join("mcp_config.json"),
            r#"{"mcpServers":{"projects-mgr":{"command":"./target/release/projects-mgr-mcp.exe","args":[]}}}"#,
        )
        .unwrap();
        std::fs::write(proj_dir.join("plugin.json"), r#"{"id":"pm","name":"projects-mgr"}"#).unwrap();
        std::fs::write(proj_dir.join("README.md"), "# 开发平台\n\n> 多项目工作台\n").unwrap();

        // 2. 无 README 时取主 .exe 名而非英文目录名
        let src_dir = ws_tmp.path().join("english-folder");
        std::fs::create_dir_all(src_dir.join("target/release")).unwrap();
        std::fs::write(src_dir.join("Cargo.toml"), "[package]\nname = \"ash_renderer\"\n").unwrap();
        std::fs::write(src_dir.join("target/release/ash_renderer.exe"), b"MZ").unwrap();

        let svc = AppPlatformService::new(&CliOptions {
            state_dir: Some(state_tmp.path().to_path_buf()),
            ..Default::default()
        })
        .unwrap();

        let a1 = svc.add_app_from_path(&proj_dir.to_string_lossy(), None, None).unwrap();
        assert_eq!(a1.app.name, "开发平台");
        assert_eq!(a1.app.original_name, "开发平台");

        let a2 = svc.add_app_from_path(&src_dir.to_string_lossy(), None, None).unwrap();
        assert_eq!(a2.app.name, "ash_renderer");

        // 3. 当 README 标题更新后，未自定义别名的应用在 bootstrap 自动同步新标题
        std::fs::write(proj_dir.join("README.md"), "# 项目开发台\n\n> 新简介\n").unwrap();
        let boot1 = svc.bootstrap().unwrap();
        let found1 = boot1.registry.apps.iter().find(|a| a.id == a1.app.id).unwrap();
        assert_eq!(found1.name, "项目开发台");
        assert_eq!(found1.original_name, "项目开发台");

        // 4. 若用户手动修改了别名，bootstrap 保留用户自定义别名不被覆盖
        let mut custom = found1.clone();
        custom.name = "我的专属工作台".to_string();
        svc.update_app(custom).unwrap();
        std::fs::write(proj_dir.join("README.md"), "# 开发平台\n").unwrap();
        let boot2 = svc.bootstrap().unwrap();
        let found2 = boot2.registry.apps.iter().find(|a| a.id == a1.app.id).unwrap();
        assert_eq!(found2.name, "我的专属工作台");
        assert_eq!(found2.original_name, "开发平台");
    }

    #[test]
    fn bootstrap_auto_syncs_mcp_config_and_upgrades_frontend_only_build_config() {
        let state_tmp = TempDir::new().unwrap();
        let ws_tmp = TempDir::new().unwrap();
        let repo = ws_tmp.path().join("agent-mgr-sim");
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::create_dir_all(repo.join("src-tauri/src")).unwrap();
        std::fs::write(
            repo.join("package.json"),
            r#"{"name":"agent-mgr-sim","version":"0.1.0","scripts":{"build:mcp":"vite build --config vite.mcp.config.ts"}}"#,
        )
        .unwrap();
        std::fs::write(
            repo.join("src-tauri/tauri.conf.json"),
            r#"{"productName":"Agent Sim","version":"0.1.0"}"#,
        )
        .unwrap();
        std::fs::write(
            repo.join("src-tauri/Cargo.toml"),
            "[package]\nname = \"agent-sim\"\nversion = \"0.1.0\"\n\n[[bin]]\nname = \"agent-sim-mcp\"\npath = \"src/main.rs\"\n",
        )
        .unwrap();
        std::fs::write(
            repo.join("mcp_config.json"),
            r#"{"mcpServers":{"agent-sim":{"command":"node","args":["${PLUGIN_ROOT}/bin/launch-mcp.mjs"]}}}"#,
        )
        .unwrap();

        let svc = AppPlatformService::new(&CliOptions {
            state_dir: Some(state_tmp.path().to_path_buf()),
            ..Default::default()
        })
        .unwrap();
        let added = svc.add_app_from_path(&repo.to_string_lossy(), None, None).unwrap();

        // 模拟旧版清册遗留的纯前端 buildConfig（npm run build:mcp）
        let mut stale = added.app.clone();
        stale.build_config = Some(BuildConfig {
            command: "npm".to_string(),
            args: vec!["run".to_string(), "build:mcp".to_string()],
            working_dir: Some(normalize_path_str(&repo)),
        });
        svc.update_app(stale).unwrap();

        // 仓库后续升级为直启纯 Rust MCP 二进制 + 增量构建脚本
        std::fs::create_dir_all(repo.join("scripts")).unwrap();
        std::fs::write(
            repo.join("scripts/build-release.ps1"),
            "param(\n  [string[]]$Target = @('all')\n)\n$valid = @('ui', 'agy', 'mcp', 'desktop')\n",
        )
        .unwrap();
        std::fs::write(
            repo.join("mcp_config.json"),
            r#"{"mcpServers":{"agent-sim":{"command":"./src-tauri/target/release/agent-sim-mcp.exe","args":["--plugin-root=${PLUGIN_ROOT}","--data_dir=${PLUGIN_DATA}"]}}}"#,
        )
        .unwrap();

        let boot = svc.bootstrap().unwrap();
        let healed = boot
            .registry
            .apps
            .iter()
            .find(|a| a.id == added.app.id)
            .unwrap();
        assert_eq!(
            healed.mcp.as_ref().unwrap().command,
            "./src-tauri/target/release/agent-sim-mcp.exe"
        );
        let bc = healed.build_config.as_ref().unwrap();
        assert!(
            bc.args.iter().any(|a| a.contains("scripts/build-release.ps1")),
            "expected upgraded build-release.ps1 config, got {bc:?}"
        );
        assert!(bc.args.iter().any(|a| a == "agy,mcp"), "got {bc:?}");
    }
}
