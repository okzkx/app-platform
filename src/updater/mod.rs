//! 纯 Rust 自动更新模块（零 Tauri 耦合）：覆盖状态机、多源路由与私有仓库鉴权、断点续传、SHA-256 校验与安全安装拉起。

pub mod sources;
pub mod state;

pub use sources::{
    PROXY_PRESETS, REPO_NAME, REPO_OWNER, REPO_URL, ReleaseSource, UpdateAuthSource,
    UpdateAuthStatus, normalize_proxy,
};
pub use state::{
    ReleaseEntry, UpdateInstallResult, UpdateOffer, UpdatePhase, UpdateStatus,
    channel_accepts_version, is_newer_version, ranks_above,
};
