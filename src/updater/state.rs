//! 自动更新状态模型与线程安全状态机（参考 Argus `update_state.rs`）。

use std::path::PathBuf;

use semver::Version;
use serde::{Deserialize, Serialize};

/// 单条版本发布日志（按最新优先排序）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseEntry {
    pub version: String,
    /// `YYYY-MM-DD` 格式发布日期（缺失时可为空串）。
    #[serde(default)]
    pub date: String,
    /// 版本变更说明（Markdown）。
    #[serde(default)]
    pub notes: String,
}

/// 自动更新生命周期阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdatePhase {
    Disabled,
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Ready,
    Installing,
    Error,
}

impl UpdatePhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Idle => "idle",
            Self::Checking => "checking",
            Self::UpToDate => "upToDate",
            Self::Available => "available",
            Self::Downloading => "downloading",
            Self::Ready => "ready",
            Self::Installing => "installing",
            Self::Error => "error",
        }
    }
}

/// 对前端与 CLI 暴露的实时更新状态快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateStatus {
    pub state: UpdatePhase,
    pub current_version: String,
    pub version: Option<String>,
    pub releases: Vec<ReleaseEntry>,
    /// 发布日期（Unix 毫秒时间戳）。
    pub pub_date: Option<i64>,
    pub received: u64,
    pub total: Option<u64>,
    pub error: Option<String>,
    /// 最近一次完成检查的时间（Unix 毫秒时间戳）。
    pub checked_at: Option<i64>,
    /// 本次命中或下载所用的线路来源（如 `"GitHub"`、`"GitHub API"`、`"gh-proxy.com"`）。
    pub source: Option<String>,
    /// `true` 表示当前为绿色便携版或开发目录运行；`false` 表示已通过 NSIS 安装器安装。
    pub portable: bool,
    /// 预期安装包 SHA-256 十六进制摘要（64 位小写）。
    pub sha256: Option<String>,
    /// 本地已缓存安装包是否已通过 SHA-256 完整性校验。
    pub verified: bool,
    /// 安装包文件名（如 `app-platform_0.2.0_x64-setup.exe`）。
    pub installer_name: Option<String>,
    /// 已就绪安装包在本地缓存中的路径（仅展示或供打开目录使用）。
    pub installer_path: Option<String>,
    /// 对应 GitHub Release 网页地址。
    pub release_url: Option<String>,
    /// 启动以来已结束的检查次数，供前端可靠判断单次手动检查何时结束。
    pub checks_ended: u64,
}

impl Default for UpdateStatus {
    fn default() -> Self {
        Self {
            state: UpdatePhase::Idle,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            version: None,
            releases: Vec::new(),
            pub_date: None,
            received: 0,
            total: None,
            error: None,
            checked_at: None,
            source: None,
            portable: true,
            sha256: None,
            verified: false,
            installer_name: None,
            installer_path: None,
            release_url: None,
            checks_ended: 0,
        }
    }
}

/// 更新检查命中的远端安装包元信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateOffer {
    pub version: String,
    pub pub_date: Option<i64>,
    pub releases: Vec<ReleaseEntry>,
    pub download_url: String,
    /// 若通过 GitHub Releases API 私有资产接口下载，附加 `Accept: application/octet-stream` 与鉴权头。
    pub use_api_asset_download: bool,
    pub filename: String,
    pub expected_sha256: Option<String>,
    pub size: Option<u64>,
    pub release_url: String,
    pub source_label: String,
}

/// 本地已下载并验签/校验通过的安装包记录。
#[derive(Debug, Clone)]
pub struct ReadyInstaller {
    pub version: String,
    pub path: PathBuf,
    pub sha256: Option<String>,
    pub size: u64,
    pub filename: String,
}

/// 启动安装程序的结果；区分用户主动取消 UAC 提权与真实失败，避免二次重复弹窗。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateInstallResult {
    pub started: bool,
    pub cancelled: bool,
    pub should_exit: bool,
    pub message: String,
}

/// 状态机内部可变状态（统一在单个互斥锁下流转）。
pub struct UpdateInner {
    pub status: UpdateStatus,
    pub offer: Option<UpdateOffer>,
    pub ready: Option<ReadyInstaller>,
    pub next_check_ms: i64,
    pub generation: u64,
    checking_gen: Option<u64>,
    queued_recheck: bool,
    ended_checks: u64,
}

impl UpdateInner {
    pub fn new(current_version: String, portable: bool) -> Self {
        Self {
            status: UpdateStatus {
                current_version,
                portable,
                ..Default::default()
            },
            offer: None,
            ready: None,
            next_check_ms: 0,
            generation: 0,
            checking_gen: None,
            queued_recheck: false,
            ended_checks: 0,
        }
    }

    pub fn snapshot(&self) -> UpdateStatus {
        UpdateStatus {
            checks_ended: self.ended_checks,
            ..self.status.clone()
        }
    }

    /// 切换更新通道时重置当前候选与已下载缓存（正在安装时不打断）。
    pub fn reset_for_channel_change(&mut self) -> bool {
        if matches!(
            self.status.state,
            UpdatePhase::Disabled | UpdatePhase::Installing
        ) {
            return false;
        }
        self.generation += 1;
        self.queued_recheck = false;
        self.offer = None;
        self.ready = None;
        self.next_check_ms = 0;
        self.status = UpdateStatus {
            state: UpdatePhase::Idle,
            current_version: self.status.current_version.clone(),
            portable: self.status.portable,
            ..Default::default()
        };
        true
    }

    /// 发起一次检查：同代检查运行中则复用，旧代运行中则登记下一轮续检。
    pub fn begin_check(&mut self) -> Option<u64> {
        if matches!(
            self.status.state,
            UpdatePhase::Disabled | UpdatePhase::Installing
        ) {
            return None;
        }
        if let Some(running) = self.checking_gen {
            if running != self.generation {
                self.queued_recheck = true;
                self.status.state = UpdatePhase::Checking;
            }
            return None;
        }
        self.checking_gen = Some(self.generation);
        Some(self.generation)
    }

    /// 结束一次检查，如期间有新一轮通道检查排队则返回新代数继续执行。
    pub fn end_check(&mut self, generation: u64) -> Option<u64> {
        self.ended_checks += 1;
        if self.queued_recheck && self.generation != generation {
            self.queued_recheck = false;
            self.checking_gen = Some(self.generation);
            return Some(self.generation);
        }
        self.queued_recheck = false;
        self.checking_gen = None;
        None
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.generation == generation && self.status.state != UpdatePhase::Installing
    }

    pub fn begin_install(&mut self) -> Option<ReadyInstaller> {
        let ready = self
            .ready
            .clone()
            .filter(|_| self.status.state == UpdatePhase::Ready)?;
        self.status.state = UpdatePhase::Installing;
        self.status.error = None;
        Some(ready)
    }

    pub fn finish_install_failed(&mut self, corrupted: bool, error: Option<String>) {
        if self.status.state != UpdatePhase::Installing {
            return;
        }
        if corrupted {
            self.ready = None;
            self.next_check_ms = 0;
            self.status.verified = false;
            self.status.installer_path = None;
            self.status.state = UpdatePhase::Error;
        } else {
            self.status.state = UpdatePhase::Ready;
        }
        self.status.error = error;
    }
}

/// 解析版本号（自动去除前导 `v` / `V`）。
pub fn parse_semver(raw: &str) -> Option<Version> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    Version::parse(clean).ok()
}

/// 判断 `candidate` 是否严格高于 `current`。
pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    match (parse_semver(candidate), parse_semver(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// 按 SemVer 优先级比较 `a` 是否高于 `b`（忽略构建元数据，用于识别已撤回的更高版本）。
pub fn ranks_above(a: &str, b: &str) -> bool {
    match (parse_semver(a), parse_semver(b)) {
        (Some(va), Some(vb)) => va.cmp_precedence(&vb).is_gt(),
        _ => false,
    }
}

/// 判断更新通道是否接受该版本（稳定版拒绝带 prerelease 的版本，测试版全部接收）。
pub fn channel_accepts_version(
    channel: crate::model::UpdateChannel,
    version: &str,
) -> bool {
    let Some(parsed) = parse_semver(version) else {
        return false;
    };
    match channel {
        crate::model::UpdateChannel::Stable => parsed.pre.is_empty(),
        crate::model::UpdateChannel::Beta => true,
    }
}

/// 校验安装文件名安全性（仅允许安全版本字符，防止路径穿越）。
pub fn sanitize_installer_filename(version: &str, arch: &str) -> Option<String> {
    let clean = version.trim().trim_start_matches(['v', 'V']);
    if clean.is_empty()
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
    {
        return None;
    }
    Some(format!("app-platform_{clean}_{arch}-setup.exe"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::UpdateChannel;

    #[test]
    fn compares_semver_and_filters_prereleases_by_channel() {
        assert!(is_newer_version("0.2.0", "0.1.0"));
        assert!(is_newer_version("v0.2.0", "0.1.0"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.2.0-beta.1", "0.2.0"));
        assert!(is_newer_version("0.2.0-beta.2", "0.2.0-beta.1"));

        assert!(channel_accepts_version(UpdateChannel::Stable, "0.2.0"));
        assert!(!channel_accepts_version(
            UpdateChannel::Stable,
            "0.2.0-beta.1"
        ));
        assert!(channel_accepts_version(UpdateChannel::Beta, "0.2.0-beta.1"));
        assert!(channel_accepts_version(UpdateChannel::Beta, "0.2.0"));
    }

    #[test]
    fn state_machine_deduplicates_checks_and_requeues_after_reset() {
        let mut inner = UpdateInner::new("0.1.0".into(), false);
        let g0 = inner.begin_check().unwrap();
        assert_eq!(g0, 0);
        // 同代并发检查被去重
        assert_eq!(inner.begin_check(), None);
        // 切换通道递增代数
        assert!(inner.reset_for_channel_change());
        assert!(!inner.is_current(g0));
        // 新通道再次发起检查会排队
        assert_eq!(inner.begin_check(), None);
        assert_eq!(inner.status.state, UpdatePhase::Checking);
        // 旧检查结束后返回新代数
        let g1 = inner.end_check(g0).unwrap();
        assert_eq!(g1, 1);
        assert_eq!(inner.end_check(g1), None);
        assert_eq!(inner.snapshot().checks_ended, 2);
    }

    #[test]
    fn rejects_unsafe_installer_version_names() {
        assert_eq!(
            sanitize_installer_filename("0.2.0-beta.1", "x64").as_deref(),
            Some("app-platform_0.2.0-beta.1_x64-setup.exe")
        );
        assert_eq!(sanitize_installer_filename("../evil", "x64"), None);
        assert_eq!(sanitize_installer_filename("0.2.0\\a", "x64"), None);
        assert_eq!(sanitize_installer_filename("", "x64"), None);
    }
}
