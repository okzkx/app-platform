//! 多应用 SEP-1865 MCP 宿主管理器：
//! - 支持按需懒启动、LRU 保活上限自动淘汰、崩溃检测与一键重启；
//! - 将托管子进程 PID 与 `stderr` 无缝接入步骤 3 `ProcessMonitor` 与环形日志；
//! - 平台关闭时一键清理全部托管 MCP 子进程，确保零残留。

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::launcher::{AppLauncher, LogStream};
use crate::mcp_host::config::resolve_mcp_server_spec;
use crate::mcp_host::session::{DEFAULT_CALL_TIMEOUT, DEFAULT_HANDSHAKE_TIMEOUT, McpSession};
use crate::model::{AppEntry, AppKind, McpDataDirMode};
use crate::process::ProcessMonitor;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpEmbeddedSessionDto {
    pub app_id: String,
    pub server_name: String,
    pub pid: u32,
    pub alive: bool,
    pub ui_resource_uri: Option<String>,
    pub html: String,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSessionSummaryDto {
    pub app_id: String,
    pub server_name: String,
    pub pid: u32,
    pub alive: bool,
    pub ui_resource_uri: Option<String>,
    pub last_error: Option<String>,
}

struct ManagedEntry {
    session: Arc<McpSession>,
    data_dir_mode: McpDataDirMode,
    last_used: Instant,
}

#[derive(Clone, Default)]
pub struct McpHostManager {
    sessions: Arc<Mutex<HashMap<String, ManagedEntry>>>,
}

impl McpHostManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// 懒启动或复用已有存活 MCP 会话，必要时按 LRU 淘汰最久未使用的非活跃会话。
    pub fn ensure_started(
        &self,
        app: &AppEntry,
        platform_data_dir: &Path,
        launcher: &AppLauncher,
        monitor: &ProcessMonitor,
        keepalive_limit: usize,
        data_dir_mode: McpDataDirMode,
    ) -> Result<McpEmbeddedSessionDto> {
        if app.kind != AppKind::TauriMcp {
            bail!("应用「{}」尚未配置 SEP-1865 MCP 协议，无法内嵌运行", app.name);
        }

        // 先检查是否已有同数据策略的存活会话可直接秒切复用
        let mut stale_to_drop: Option<Arc<McpSession>> = None;
        {
            let mut guard = self.sessions.lock().map_err(|_| anyhow::anyhow!("MCP 锁异常"))?;
            if let Some(entry) = guard.get_mut(&app.id) {
                if entry.session.is_alive() && entry.data_dir_mode == data_dir_mode {
                    entry.last_used = Instant::now();
                    return Ok(session_to_dto(&entry.session));
                }
                // 进程已崩溃退出或数据目录策略已变更，先移出待清理
                if let Some(dead) = guard.remove(&app.id) {
                    stale_to_drop = Some(dead.session);
                }
            }
        }
        if let Some(dead) = stale_to_drop {
            monitor.unregister_mcp_pid(&app.id);
            dead.shutdown();
        }

        // 检查 LRU 保活上限，按需在锁外优雅停掉最久未用会话
        let limit = keepalive_limit.clamp(1, 16);
        let evicted: Vec<(String, Arc<McpSession>)> = {
            let mut guard = self.sessions.lock().map_err(|_| anyhow::anyhow!("MCP 锁异常"))?;
            let mut to_evict = Vec::new();
            while guard.len() >= limit {
                let oldest_key = guard
                    .iter()
                    .min_by_key(|(_, v)| v.last_used)
                    .map(|(k, _)| k.clone());
                if let Some(k) = oldest_key
                    && let Some(removed) = guard.remove(&k)
                {
                    to_evict.push((k, removed.session));
                } else {
                    break;
                }
            }
            to_evict
        };
        for (evicted_id, sess) in evicted {
            monitor.unregister_mcp_pid(&evicted_id);
            launcher.push_log(
                &evicted_id,
                LogStream::System,
                "[MCP 宿主] 达到保活上限（LRU），已自动停止该内嵌后台服务释放内存",
            );
            sess.shutdown();
        }

        // 锁外启动子进程并完成握手（绝不持锁阻塞 I/O）
        let spec = resolve_mcp_server_spec(
            &app.id,
            Path::new(&app.root_path),
            platform_data_dir,
            data_dir_mode,
        )?;
        let session = McpSession::start(&spec, launcher, DEFAULT_HANDSHAKE_TIMEOUT)?;
        let pid = session.pid();
        let dto = session_to_dto(&session);

        {
            let mut guard = self.sessions.lock().map_err(|_| anyhow::anyhow!("MCP 锁异常"))?;
            guard.insert(
                app.id.clone(),
                ManagedEntry {
                    session,
                    data_dir_mode,
                    last_used: Instant::now(),
                },
            );
        }

        monitor.register_mcp_pid(&app.id, pid);
        monitor.record_event(
            &app.id,
            &app.name,
            "started",
            format!("右侧 MCP 内嵌服务已就绪 (PID {pid})"),
        );

        Ok(dto)
    }

    pub fn restart_session(
        &self,
        app: &AppEntry,
        platform_data_dir: &Path,
        launcher: &AppLauncher,
        monitor: &ProcessMonitor,
        keepalive_limit: usize,
        data_dir_mode: McpDataDirMode,
    ) -> Result<McpEmbeddedSessionDto> {
        self.stop_session(&app.id, launcher, monitor);
        self.ensure_started(
            app,
            platform_data_dir,
            launcher,
            monitor,
            keepalive_limit,
            data_dir_mode,
        )
    }

    pub fn stop_session(&self, app_id: &str, launcher: &AppLauncher, monitor: &ProcessMonitor) {
        let removed = self
            .sessions
            .lock()
            .ok()
            .and_then(|mut g| g.remove(app_id));
        monitor.unregister_mcp_pid(app_id);
        if let Some(entry) = removed {
            launcher.push_log(
                app_id,
                LogStream::System,
                format!("[MCP 宿主] 正在停止内嵌服务 PID {}", entry.session.pid()),
            );
            entry.session.shutdown();
        }
    }

    pub fn stop_all(&self, launcher: &AppLauncher, monitor: &ProcessMonitor) {
        let all: Vec<(String, ManagedEntry)> = self
            .sessions
            .lock()
            .ok()
            .map(|mut g| g.drain().collect())
            .unwrap_or_default();
        for (app_id, entry) in all {
            monitor.unregister_mcp_pid(&app_id);
            launcher.push_log(
                &app_id,
                LogStream::System,
                format!("[MCP 宿主] 平台退出回收内嵌服务 PID {}", entry.session.pid()),
            );
            entry.session.shutdown();
        }
    }

    /// 并发转发 `tools/call` 到目标存活 MCP 会话（查表后立即释放容器锁）。
    pub fn call_tool(&self, app_id: &str, tool_name: &str, arguments: Value) -> Result<Value> {
        let session = self.get_live_session(app_id)?;
        session.call_tool(tool_name, arguments, DEFAULT_CALL_TIMEOUT)
    }

    pub fn read_resource(&self, app_id: &str, uri: &str) -> Result<Value> {
        let session = self.get_live_session(app_id)?;
        session.read_resource(uri, DEFAULT_CALL_TIMEOUT)
    }

    /// 返回指定活跃内嵌会话的已缓存单文件 HTML，供独立 `mcp-embed` 自定义协议源直接提供给 `<iframe>`。
    pub fn cached_html(&self, app_id: &str) -> Option<String> {
        let guard = self.sessions.lock().ok()?;
        guard
            .get(app_id)
            .map(|e| e.session.app_html().to_string())
    }

    pub fn list_sessions(&self) -> Vec<McpSessionSummaryDto> {
        let Ok(guard) = self.sessions.lock() else {
            return Vec::new();
        };
        guard
            .values()
            .map(|e| McpSessionSummaryDto {
                app_id: e.session.app_id().to_string(),
                server_name: e.session.server_name().to_string(),
                pid: e.session.pid(),
                alive: e.session.is_alive(),
                ui_resource_uri: e.session.ui_resource_uri().map(ToString::to_string),
                last_error: e.session.last_error(),
            })
            .collect()
    }

    fn get_live_session(&self, app_id: &str) -> Result<Arc<McpSession>> {
        let mut guard = self.sessions.lock().map_err(|_| anyhow::anyhow!("MCP 锁异常"))?;
        let entry = guard
            .get_mut(app_id)
            .with_context(|| format!("应用 {app_id} 的 MCP 服务尚未启动"))?;
        if !entry.session.is_alive() {
            bail!("MCP 服务已退出，请点击顶部「重启服务」重连");
        }
        entry.last_used = Instant::now();
        Ok(Arc::clone(&entry.session))
    }
}

fn session_to_dto(session: &McpSession) -> McpEmbeddedSessionDto {
    McpEmbeddedSessionDto {
        app_id: session.app_id().to_string(),
        server_name: session.server_name().to_string(),
        pid: session.pid(),
        alive: session.is_alive(),
        ui_resource_uri: session.ui_resource_uri().map(ToString::to_string),
        html: session.app_html().to_string(),
        last_error: session.last_error(),
    }
}
