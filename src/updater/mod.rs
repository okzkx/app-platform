//! 纯 Rust 自动更新模块（零 Tauri 耦合）：覆盖状态机、多源路由与私有仓库鉴权、断点续传、SHA-256 校验与安全安装拉起。

pub mod download;
pub mod installer;
pub mod manager;
pub mod sources;
pub mod state;

pub use download::{sha256_file_hex, sha256_hex};
pub use installer::{detect_is_portable, is_installed_executable, open_https_url};
pub use manager::{
    UpdateEventCallback, UpdateManager, UpdaterEndpointOverride, default_current_release_notes,
    parse_changelog_markdown,
};
pub use sources::{
    PROXY_PRESETS, REPO_NAME, REPO_OWNER, REPO_URL, ReleaseSource, UpdateAuthSource,
    UpdateAuthStatus, normalize_proxy,
};
pub use state::{
    ReleaseEntry, UpdateInstallResult, UpdateOffer, UpdatePhase, UpdateStatus,
    channel_accepts_version, is_newer_version, ranks_above,
};
