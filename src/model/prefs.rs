//! 用户界面偏好、主题、原生缩放与多屏安全窗口边界模型。

use serde::{Deserialize, Serialize};

pub const MIN_UI_ZOOM: f64 = 0.8;
pub const MAX_UI_ZOOM: f64 = 1.5;
pub const DEFAULT_UI_ZOOM: f64 = 1.0;
pub const DEFAULT_UPDATE_PROXY: &str = "https://gh-proxy.com/";

/// 自动更新通道：稳定版仅接收正式版本，测试版同时接收预发布版本（如 `0.2.0-beta.1`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
}

/// 自动更新下载线路策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpdateRoute {
    /// 优先 GitHub 直连，失败时自动回退加速代理（私有仓库自动启用鉴权 API）
    #[default]
    Auto,
    /// 仅连接 GitHub 官方接口与下载地址
    Direct,
    /// 仅通过配置的 HTTPS 加速代理访问公开 Release
    Proxy,
}

impl UpdateRoute {
    pub fn uses_proxy(self) -> bool {
        matches!(self, Self::Auto | Self::Proxy)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeId {
    #[default]
    Light,
    Dark,
    /// 浅白模式（兼容读取历史配置中的 `warm_beige`）
    #[serde(alias = "warm_beige")]
    CleanWhite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MainView {
    #[default]
    Workbench,
    Manage,
    Processes,
    Overview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SidebarFilter {
    #[default]
    All,
    Pinned,
    Running,
    Embedded,
    LocalService,
    SourceExe,
    DesktopExe,
    Tauri,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SidebarSort {
    #[default]
    Default,
    RunningFirst,
    Recent,
    NameAsc,
    Group,
}

/// 右侧 MCP 内嵌服务 `${PLUGIN_DATA}` 数据目录策略：
/// - `ShareNative`（默认）：对齐 Antigravity 宿主将 `${PLUGIN_DATA}` 展开为空，
///   让双宿应用回落各自原生数据目录，与独立桌面窗口共享同一份序列化数据。
/// - `IsolatedSandbox`：按应用 ID 分配 `%LOCALAPPDATA%\app-platform\mcp-data\<app_id>\` 隔离沙箱目录。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum McpDataDirMode {
    #[default]
    ShareNative,
    IsolatedSandbox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExitProcessPolicy {
    /// 默认：保留独立运行应用，仅清理平台托管的 MCP 后台服务
    #[default]
    KeepExternalStopManaged,
    /// 退出时向平台启动的受管应用逐一发送温和关闭（WM_CLOSE）
    GracefulClosePlatformLaunched,
}

/// 平台偏好设置（`preferences.json`，带 `default` 保证向前平滑兼容）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppPreferences {
    pub theme: ThemeId,
    pub ui_zoom: f64,
    pub sidebar_width: f32,
    pub sidebar_collapsed: bool,
    pub window_x: Option<f32>,
    pub window_y: Option<f32>,
    pub window_width: f32,
    pub window_height: f32,
    pub maximized: bool,
    pub active_view: MainView,
    pub selected_app_id: Option<String>,
    pub sidebar_filter: SidebarFilter,
    pub sidebar_sort: SidebarSort,
    pub exit_process_policy: ExitProcessPolicy,
    pub minimize_to_tray: bool,
    pub mcp_keepalive_limit: usize,
    pub mcp_data_dir_mode: McpDataDirMode,
    pub poll_interval_ms: u64,
    pub auto_check_updates: bool,
    pub auto_download_updates: bool,
    pub update_notify: bool,
    pub show_whats_new_after_update: bool,
    pub update_channel: UpdateChannel,
    pub update_route: UpdateRoute,
    pub update_proxy: String,
    pub dismissed_update_version: Option<String>,
    pub last_seen_version: Option<String>,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            theme: ThemeId::Light,
            ui_zoom: DEFAULT_UI_ZOOM,
            sidebar_width: 296.0,
            sidebar_collapsed: false,
            window_x: None,
            window_y: None,
            window_width: 1320.0,
            window_height: 840.0,
            maximized: false,
            active_view: MainView::Workbench,
            selected_app_id: None,
            sidebar_filter: SidebarFilter::All,
            sidebar_sort: SidebarSort::Default,
            exit_process_policy: ExitProcessPolicy::KeepExternalStopManaged,
            minimize_to_tray: false,
            mcp_keepalive_limit: 5,
            mcp_data_dir_mode: McpDataDirMode::ShareNative,
            poll_interval_ms: 1500,
            auto_check_updates: true,
            auto_download_updates: true,
            update_notify: true,
            show_whats_new_after_update: true,
            update_channel: UpdateChannel::Stable,
            update_route: UpdateRoute::Auto,
            update_proxy: DEFAULT_UPDATE_PROXY.to_string(),
            dismissed_update_version: None,
            last_seen_version: None,
        }
    }
}

/// 将缩放比例钳位到 80%–150% 并保留两位小数，非法 NaN/Inf 自动回退 1.0。
pub fn clamp_ui_zoom(zoom: f64) -> f64 {
    if !zoom.is_finite() {
        return DEFAULT_UI_ZOOM;
    }
    ((zoom.clamp(MIN_UI_ZOOM, MAX_UI_ZOOM)) * 100.0).round() / 100.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SafeWindowBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// 校正多屏拔插后的窗口坐标与尺寸，确保窗口始终落在可见显示器内。
pub fn sanitize_window_bounds(
    prefs: &AppPreferences,
    displays: &[DisplayRect],
) -> SafeWindowBounds {
    let default_w = prefs.window_width.clamp(880.0, 2560.0);
    let default_h = prefs.window_height.clamp(560.0, 1600.0);

    let Some(primary) = displays.first().copied() else {
        return SafeWindowBounds {
            x: prefs.window_x.unwrap_or(100.0).max(0.0),
            y: prefs.window_y.unwrap_or(80.0).max(0.0),
            width: default_w,
            height: default_h,
        };
    };

    let width = default_w.min(primary.width.max(880.0));
    let height = default_h.min(primary.height.max(560.0));

    if let (Some(sx), Some(sy)) = (prefs.window_x, prefs.window_y) {
        let on_some_display = displays.iter().any(|d| {
            let overlap_x = (sx + width).min(d.x + d.width) - sx.max(d.x);
            let overlap_y = (sy + height).min(d.y + d.height) - sy.max(d.y);
            overlap_x >= 160.0 && overlap_y >= 120.0
        });
        if on_some_display {
            return SafeWindowBounds {
                x: sx,
                y: sy,
                width,
                height,
            };
        }
    }

    SafeWindowBounds {
        x: primary.x + ((primary.width - width) * 0.5).max(0.0),
        y: primary.y + ((primary.height - height) * 0.5).max(0.0),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_zoom_safely() {
        assert_eq!(clamp_ui_zoom(0.5), 0.8);
        assert_eq!(clamp_ui_zoom(1.30001), 1.3);
        assert_eq!(clamp_ui_zoom(2.5), 1.5);
        assert_eq!(clamp_ui_zoom(f64::NAN), 1.0);
        assert_eq!(clamp_ui_zoom(f64::INFINITY), 1.0);
    }

    #[test]
    fn centers_window_when_saved_coords_offscreen() {
        let prefs = AppPreferences {
            window_x: Some(5000.0),
            window_y: Some(3000.0),
            window_width: 1200.0,
            window_height: 800.0,
            ..Default::default()
        };
        let displays = [DisplayRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        }];
        let safe = sanitize_window_bounds(&prefs, &displays);
        assert_eq!(safe.width, 1200.0);
        assert_eq!(safe.height, 800.0);
        assert!((safe.x - 360.0).abs() < 1.0);
        assert!((safe.y - 140.0).abs() < 1.0);
    }

    #[test]
    fn serializes_and_deserializes_manage_view_compatibly() {
        let json = serde_json::to_string(&MainView::Manage).unwrap();
        assert_eq!(json, r#""manage""#);
        let parsed: MainView = serde_json::from_str(r#""manage""#).unwrap();
        assert_eq!(parsed, MainView::Manage);
    }

    #[test]
    fn defaults_mcp_data_dir_mode_to_share_native_for_legacy_prefs() {
        let parsed: AppPreferences = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert_eq!(parsed.mcp_data_dir_mode, McpDataDirMode::ShareNative);
        assert_eq!(serde_json::to_string(&SidebarFilter::Pinned).unwrap(), r#""pinned""#);
        assert_eq!(serde_json::to_string(&SidebarSort::Group).unwrap(), r#""group""#);
        assert_eq!(
            serde_json::to_string(&McpDataDirMode::IsolatedSandbox).unwrap(),
            r#""isolated_sandbox""#
        );
    }

    #[test]
    fn serializes_clean_white_and_compat_deserializes_legacy_warm_beige() {
        assert_eq!(
            serde_json::to_string(&ThemeId::CleanWhite).unwrap(),
            r#""clean_white""#
        );
        let from_new: AppPreferences = serde_json::from_str(r#"{"theme":"clean_white"}"#).unwrap();
        assert_eq!(from_new.theme, ThemeId::CleanWhite);
        let from_legacy: AppPreferences =
            serde_json::from_str(r#"{"theme":"warm_beige"}"#).unwrap();
        assert_eq!(from_legacy.theme, ThemeId::CleanWhite);
    }

    #[test]
    fn defaults_update_preferences_for_legacy_json() {
        let parsed: AppPreferences = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert!(parsed.auto_check_updates);
        assert!(parsed.auto_download_updates);
        assert!(parsed.update_notify);
        assert!(parsed.show_whats_new_after_update);
        assert_eq!(parsed.update_channel, UpdateChannel::Stable);
        assert_eq!(parsed.update_route, UpdateRoute::Auto);
        assert_eq!(parsed.update_proxy, DEFAULT_UPDATE_PROXY);
        assert_eq!(parsed.dismissed_update_version, None);
        assert_eq!(parsed.last_seen_version, None);
    }
}
