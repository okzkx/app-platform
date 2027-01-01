//! `app-platform` 核心领域模型导出。

pub mod app;
pub mod prefs;
pub mod process;

pub use app::{
    AppEntry, AppKind, AppLink, AppReadmeAssetDto, AppReadmeDto, AppRegistryData,
    ArtifactCheckItem, BuildConfig, BuildFreshnessStatus, BuildPreset, DetectedAppCandidate,
    FreshnessInfo, LaunchProfile, McpMeta, PeMetadata, ProfileOpenMode, UrlReadinessDto, WorkSet,
};
pub use prefs::{
    AppPreferences, DEFAULT_UPDATE_PROXY, DisplayRect, ExitProcessPolicy, MainView, McpDataDirMode,
    SafeWindowBounds, SidebarFilter, SidebarSort, ThemeId, UpdateChannel, UpdateRoute,
    clamp_ui_zoom, sanitize_window_bounds,
};
pub use process::{
    AppRuntimeSnapshot, LaunchSource, ProcessActionResult, ProcessEventRecord, ProcessNodeDto,
    RuntimeOverviewSnapshot, RuntimeStatus,
};
