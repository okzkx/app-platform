//! 应用清册、三类四态应用标识、启动方案、构建配置与场景工作集模型。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 平台纳管应用的五类明确形态：
/// - `SourceExe`：带源码的 EXE 工程（如 `D:\Workspace\GithubSelf\bevy` -> `target\release\ash_renderer.exe`）
/// - `TauriMcp`：已接入统一 SEP-1865 MCP App 协议的 Tauri 应用或本地插件（支持右侧原生内嵌直显）
/// - `TauriSource`：尚未接入 MCP 协议的自有源码 Tauri 应用（先独立窗口启动 + 进程监控，界面提示最小接入清单）
/// - `LocalService`：文本驱动的本地服务 / 全栈 Web 工程（如 `pnpm dev` / `node server/index.mjs`，托管进程树、日志与就绪页面直达）
/// - `DesktopExe`：普通无源码桌面软件（如 `C:\Program Files\Everything\Everything.exe`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppKind {
    SourceExe,
    TauriMcp,
    TauriSource,
    LocalService,
    DesktopExe,
}

impl AppKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::SourceExe => "源码 EXE",
            Self::TauriMcp => "Tauri / MCP 内嵌",
            Self::TauriSource => "Tauri 源码",
            Self::LocalService => "本地服务",
            Self::DesktopExe => "普通软件",
        }
    }

    pub fn supports_right_embed(self) -> bool {
        matches!(self, Self::TauriMcp)
    }
}

/// 声明式本地服务 / Web 应用的快捷页面链接。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AppLink {
    pub label: String,
    pub url: String,
}

/// 启动方案就绪后的默认页面打开方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProfileOpenMode {
    #[default]
    None,
    Browser,
    Embed,
}

/// 本地 HTTP 服务 URL 探活结果 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UrlReadinessDto {
    pub url: String,
    pub ready: bool,
    pub status_code: Option<u16>,
    pub latency_ms: u64,
    pub error: Option<String>,
}

/// 单个应用的启动方案（支持 `.exe` 路径或 `PATH` 命令、参数、工作目录、环境变量与本地服务 URL）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchProfile {
    pub id: String,
    pub name: String,
    pub exe_path: String,
    pub args: Vec<String>,
    pub working_dir: Option<String>,
    pub env: BTreeMap<String, String>,
    pub hide_console: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_url: Option<String>,
    #[serde(default)]
    pub open_mode: ProfileOpenMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<AppLink>,
}

impl Default for LaunchProfile {
    fn default() -> Self {
        Self {
            id: "default".to_string(),
            name: "默认启动".to_string(),
            exe_path: String::new(),
            args: Vec::new(),
            working_dir: None,
            env: BTreeMap::new(),
            hide_console: false,
            ready_url: None,
            open_mode: ProfileOpenMode::None,
            links: Vec::new(),
        }
    }
}

/// 源码工程按需用户触发的构建命令配置（绝不后台静默自动编译）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BuildConfig {
    pub command: String,
    pub args: Vec<String>,
    pub working_dir: Option<String>,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            command: "cargo".to_string(),
            args: vec!["build".to_string(), "--release".to_string()],
            working_dir: None,
        }
    }
}

/// 源码工程 Release 构建新鲜度状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BuildFreshnessStatus {
    /// 非源码工程（普通无源码软件或无源码纯二进制插件）
    #[default]
    NotApplicable,
    /// 缺少 Release 构建产物（从未构建、仅有 Debug，或双宿工程缺少桌面/MCP 任一 Release 产物）
    MissingRelease,
    /// 已有 Release 产物，但源码文件、源码 Git 提交或声明版本号晚于当前构建
    Outdated,
    /// 当前 Release 产物已覆盖最新源码与最新版本
    UpToDate,
}

/// 源码工程单个产物的核验明细（如桌面 Release、MCP 服务、MCP 前端包）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ArtifactCheckItem {
    pub label: String,
    pub path: String,
    pub exists: bool,
    pub is_release: bool,
    pub modified_at: Option<i64>,
    pub is_stale: bool,
    /// 为 `true` 表示该产物属于可选项（如双宿 Tauri+MCP 的桌面 Release 独立窗），缺失或过期不阻断整体「最新」判定。
    pub optional: bool,
}

/// 源码工程可选构建方案（供前端下拉选择：如 MCP 默认、仅前端、MCP Debug、全套含桌面、仅桌面等）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BuildPreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub is_default: bool,
    pub config: BuildConfig,
}

/// 源码与已编译产物的版本/新鲜度综合检查结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FreshnessInfo {
    pub exe_exists: bool,
    pub exe_modified_at: Option<i64>,
    pub source_modified_at: Option<i64>,
    pub source_is_newer: bool,
    pub hint: String,
    pub status: BuildFreshnessStatus,
    pub is_source_project: bool,
    pub project_tech: String,
    pub release_exists: bool,
    pub has_debug_only: bool,
    pub source_version: Option<String>,
    pub built_version: Option<String>,
    pub version_mismatch: bool,
    pub newest_source_file: Option<String>,
    pub git_head_short: Option<String>,
    pub git_head_time: Option<i64>,
    pub git_dirty: bool,
    pub artifacts: Vec<ArtifactCheckItem>,
    pub recommended_build: Option<BuildConfig>,
    pub build_presets: Vec<BuildPreset>,
}

/// SEP-1865 MCP App 元数据（来自 `mcp_config.json` 与 `plugin.json`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct McpMeta {
    pub config_path: String,
    pub server_name: String,
    pub plugin_root: String,
    pub plugin_id: Option<String>,
    pub command: String,
    pub args: Vec<String>,
    pub ui_resource_uri: Option<String>,
    /// 同目录若存在桌面原生 `.exe`，支持顶沿一键「另开原生独立窗」
    pub standalone_exe: Option<String>,
}

/// Windows PE 图标缓存与版本元数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PeMetadata {
    pub file_description: Option<String>,
    pub product_name: Option<String>,
    pub file_version: Option<String>,
    pub company_name: Option<String>,
    pub icon_cache_path: Option<String>,
    /// 内联 PNG Data URL，便于前端直接零额外协议展示高清应用图标
    pub icon_data_url: Option<String>,
}

/// 应用目录只读发现的 README 文档内容 DTO（供应用介绍页渲染）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AppReadmeDto {
    pub found: bool,
    pub file_name: Option<String>,
    pub file_path: Option<String>,
    pub content: String,
    pub truncated: bool,
    pub modified_at: Option<i64>,
    pub is_plain_text: bool,
}

/// README 内联引用的同目录本地图片只读加载结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AppReadmeAssetDto {
    pub found: bool,
    pub mime: String,
    pub data_url: String,
}

/// 已聚合到本地清册中的单个应用档案。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub original_name: String,
    pub kind: AppKind,
    /// 聚合根目录（源码工程根、插件根或软件安装目录）
    pub root_path: String,
    /// 当前主入口路径（主 `.exe` 路径或 MCP 配置根）
    pub entry_path: String,
    /// 扫描出的全部候选 `.exe`，供一键切换
    pub candidate_exes: Vec<String>,
    pub profiles: Vec<LaunchProfile>,
    pub active_profile_id: Option<String>,
    pub build_config: Option<BuildConfig>,
    pub mcp: Option<McpMeta>,
    pub pe_meta: PeMetadata,
    pub group: String,
    pub tags: Vec<String>,
    pub note: String,
    pub pinned: bool,
    pub added_at: i64,
    pub last_launched_at: Option<i64>,
    pub last_opened_at: Option<i64>,
    /// 若项目根目录存在 `app-platform.toml`，记录其规范化绝对路径，表明该应用由文本清单驱动。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_path: Option<String>,
    /// 来自 `app-platform.toml` 的显式技术形态标签（如 `Tauri v2 + MCP`、`Node / TypeScript`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tech: Option<String>,
    /// 按产物标签记录最近一次构建成功验证时的源码状态签名（仅存于私有清册，绝不写入外部仓库），
    /// 解决增量构建按 SHA-256 命中缓存跳过重写产物后因 git merge/checkout 刷新文件时间戳导致的误报死循环。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub verified_artifact_sigs: BTreeMap<String, String>,
}

impl Default for AppEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            original_name: String::new(),
            kind: AppKind::DesktopExe,
            root_path: String::new(),
            entry_path: String::new(),
            candidate_exes: Vec::new(),
            profiles: Vec::new(),
            active_profile_id: None,
            build_config: None,
            mcp: None,
            pe_meta: PeMetadata::default(),
            group: "默认分组".to_string(),
            tags: Vec::new(),
            note: String::new(),
            pinned: false,
            added_at: 0,
            last_launched_at: None,
            last_opened_at: None,
            manifest_path: None,
            tech: None,
            verified_artifact_sigs: BTreeMap::new(),
        }
    }
}

impl AppEntry {
    /// 获取当前生效的启动方案（若未指定则回退第一个方案或按 `entry_path` 构造临时默认方案）。
    pub fn effective_profile(&self) -> LaunchProfile {
        if let Some(ref active_id) = self.active_profile_id
            && let Some(found) = self.profiles.iter().find(|p| p.id == *active_id)
        {
            return found.clone();
        }
        if let Some(first) = self.profiles.first() {
            return first.clone();
        }
        let exe_path = self
            .mcp
            .as_ref()
            .and_then(|m| m.standalone_exe.clone())
            .unwrap_or_else(|| self.entry_path.clone());
        LaunchProfile {
            id: "default".to_string(),
            name: "默认启动".to_string(),
            exe_path,
            args: Vec::new(),
            working_dir: Some(self.root_path.clone()),
            env: BTreeMap::new(),
            hide_console: false,
            ready_url: None,
            open_mode: ProfileOpenMode::None,
            links: Vec::new(),
        }
    }
}

/// 探测引擎对单个路径或父目录扫描产出的候选结果（用于前端导入确认预览）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedAppCandidate {
    pub suggested_name: String,
    pub kind: AppKind,
    pub root_path: String,
    pub entry_path: String,
    pub candidate_exes: Vec<String>,
    #[serde(default)]
    pub profiles: Vec<LaunchProfile>,
    pub build_config: Option<BuildConfig>,
    pub mcp: Option<McpMeta>,
    pub pe_meta: PeMetadata,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tech: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub reason: String,
    pub already_added: bool,
}

/// 场景工作集（支持多应用错峰批量启动与一键温和关闭）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkSet {
    pub id: String,
    pub name: String,
    pub description: String,
    pub app_ids: Vec<String>,
    pub stagger_ms: u64,
}

impl Default for WorkSet {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            app_ids: Vec::new(),
            stagger_ms: 450,
        }
    }
}

/// 落盘至 `%LOCALAPPDATA%\app-platform\registry.json` 的主清册数据结构。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppRegistryData {
    pub schema_version: u32,
    pub apps: Vec<AppEntry>,
    pub groups: Vec<String>,
    pub work_sets: Vec<WorkSet>,
}

impl Default for AppRegistryData {
    fn default() -> Self {
        Self {
            schema_version: 1,
            apps: Vec::new(),
            groups: vec![
                "默认分组".to_string(),
                "源码工程".to_string(),
                "桌面工具".to_string(),
                "效率插件".to_string(),
            ],
            work_sets: Vec::new(),
        }
    }
}
