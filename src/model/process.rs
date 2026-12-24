//! 实时运行态监控、父子进程树、生命周期流水与管控结果模型。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchSource {
    Platform,
    External,
    McpService,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeStatus {
    Stopped,
    Running,
    MultiInstance,
    EmbeddedActive,
}

/// 进程树中的单个进程节点。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessNodeDto {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub exe_path: String,
    pub source: LaunchSource,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub started_at: Option<i64>,
    pub window_title: Option<String>,
    pub has_visible_window: bool,
    pub is_service_or_restricted: bool,
    pub children: Vec<ProcessNodeDto>,
}

/// 单个受管应用的实时运行快照。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppRuntimeSnapshot {
    pub app_id: String,
    pub status: RuntimeStatus,
    pub instance_count: usize,
    pub total_process_count: usize,
    pub total_cpu_percent: f32,
    pub total_memory_bytes: u64,
    pub earliest_started_at: Option<i64>,
    pub has_platform_instance: bool,
    pub has_external_instance: bool,
    pub mcp_embedded_active: bool,
    pub mcp_pid: Option<u32>,
    pub primary_window_title: Option<String>,
    pub roots: Vec<ProcessNodeDto>,
}

/// 全局运行态汇总快照（推送至左侧栏、底栏与「运行与进程」总控台）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RuntimeOverviewSnapshot {
    pub collected_at: i64,
    pub running_app_count: usize,
    pub embedded_app_count: usize,
    pub total_process_count: usize,
    pub total_cpu_percent: f32,
    pub total_memory_bytes: u64,
    pub apps: Vec<AppRuntimeSnapshot>,
    pub recent_events: Vec<ProcessEventRecord>,
}

/// 进程生命周期事件流水记录（启动、外部发现、退出、温和关闭、强杀等）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessEventRecord {
    pub id: u64,
    pub timestamp: i64,
    pub app_id: String,
    pub app_name: String,
    pub kind: String, // "started" | "external_detected" | "exited" | "focused" | "graceful_close" | "killed_tree" | "restarted"
    pub detail: String,
}

/// 窗口唤出、温和关闭、强杀与重启的操作回执。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessActionResult {
    pub ok: bool,
    pub app_id: String,
    pub affected_pids: Vec<u32>,
    pub action: String,
    pub message: String,
}
