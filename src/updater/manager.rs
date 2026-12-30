//! 自动更新编排管理器：后台定时检查、跨重启缓存恢复、多源回退下载、通道切换清理与事件广播。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::model::{AppPreferences, UpdateChannel, UpdateRoute};
use crate::storage::{RegistryStore, atomic_write_utf8};
use crate::updater::download::{
    DownloadError, DownloadRequest, atomic_write_bytes, download_with_resume, sha256_hex,
    verify_cached_file,
};
use crate::updater::installer::{
    LaunchInstallerOutcome, detect_is_portable, launch_verified_installer, open_https_url,
};
use crate::updater::sources::{
    FetchError, GITHUB_API_BASE, GitHubApiQuery, REPO_NAME, REPO_OWNER, REPO_URL, UpdateAuthStatus,
    build_http_agent, build_sources, clear_custom_token, fetch_manifest_via_url,
    fetch_offer_via_github_api, inspect_auth_status, normalize_proxy, resolve_runtime_token,
    save_custom_token,
};
use crate::updater::state::{
    ReadyInstaller, ReleaseEntry, UpdateInner, UpdateInstallResult, UpdateOffer, UpdatePhase,
    UpdateStatus, channel_accepts_version, is_newer_version, ranks_above,
    sanitize_installer_filename,
};

pub type UpdateEventCallback = Arc<dyn Fn(UpdateStatus) + Send + Sync>;

const UPDATES_SUBDIR: &str = "updates";
const PENDING_FILE: &str = "pending.json";
const PARTIAL_FILE: &str = "update-download.part";

const FIRST_CHECK_DELAY: Duration = Duration::from_secs(45);
const CHECK_INTERVAL_MS: i64 = 24 * 3600 * 1000;
const RETRY_INTERVAL_MS: i64 = 6 * 3600 * 1000;
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(18);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PendingRecord {
    version: String,
    channel: UpdateChannel,
    filename: String,
    sha256: Option<String>,
    size: u64,
    pub_date: Option<i64>,
    releases: Vec<ReleaseEntry>,
    source_label: Option<String>,
    release_url: String,
}

#[derive(Debug, Clone, Default)]
pub struct UpdaterEndpointOverride {
    /// 仅用于本地集成测试：覆盖直连清单 URL（允许 HTTP）。
    pub manifest_url: Option<String>,
    /// 仅用于本地集成测试：覆盖 GitHub API 根地址（允许 HTTP）。
    pub api_base: Option<String>,
    pub allow_http: bool,
}

#[derive(Clone)]
pub struct UpdateManager {
    data_dir: PathBuf,
    current_version: String,
    inner: Arc<Mutex<UpdateInner>>,
    cancel_download: Arc<AtomicBool>,
    stop_worker: Arc<AtomicBool>,
    worker_started: Arc<AtomicBool>,
    callback: Arc<Mutex<Option<UpdateEventCallback>>>,
    endpoint_override: Arc<Mutex<UpdaterEndpointOverride>>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

impl UpdateManager {
    pub fn new(data_dir: PathBuf) -> Self {
        Self::with_version(
            data_dir,
            env!("CARGO_PKG_VERSION").to_string(),
            detect_is_portable(),
        )
    }

    pub fn with_version(data_dir: PathBuf, current_version: String, portable: bool) -> Self {
        Self {
            data_dir,
            current_version: current_version.clone(),
            inner: Arc::new(Mutex::new(UpdateInner::new(current_version, portable))),
            cancel_download: Arc::new(AtomicBool::new(false)),
            stop_worker: Arc::new(AtomicBool::new(false)),
            worker_started: Arc::new(AtomicBool::new(false)),
            callback: Arc::new(Mutex::new(None)),
            endpoint_override: Arc::new(Mutex::new(UpdaterEndpointOverride::default())),
        }
    }

    pub fn set_endpoint_override(&self, ov: UpdaterEndpointOverride) {
        if let Ok(mut guard) = self.endpoint_override.lock() {
            *guard = ov;
        }
    }

    pub fn set_event_callback(&self, cb: UpdateEventCallback) {
        if let Ok(mut guard) = self.callback.lock() {
            *guard = Some(cb);
        }
    }

    pub fn current_version(&self) -> &str {
        &self.current_version
    }

    pub fn status(&self) -> UpdateStatus {
        self.inner
            .lock()
            .map(|g| g.snapshot())
            .unwrap_or_default()
    }

    pub fn auth_status(&self) -> UpdateAuthStatus {
        inspect_auth_status(&self.data_dir)
    }

    pub fn save_token(&self, token: &str) -> Result<UpdateAuthStatus> {
        save_custom_token(&self.data_dir, token)
    }

    pub fn clear_token(&self) -> Result<UpdateAuthStatus> {
        clear_custom_token(&self.data_dir)
    }

    fn emit_current(&self) {
        let snap = self.status();
        let cb = self.callback.lock().ok().and_then(|g| g.clone());
        if let Some(cb) = cb {
            cb(snap);
        }
    }

    fn updates_dir(&self) -> PathBuf {
        self.data_dir.join(UPDATES_SUBDIR)
    }

    fn partial_path(&self) -> PathBuf {
        self.data_dir.join(PARTIAL_FILE)
    }

    fn discard_cache(&self) {
        let _ = fs::remove_file(self.partial_path());
        let dir = self.updates_dir();
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
    }

    /// 启动时恢复并复验上次缓存在磁盘上的安装包；若已完成升级或失效则自动清理。
    pub fn restore_pending(&self, channel: UpdateChannel) -> UpdateStatus {
        let dir = self.updates_dir();
        let pending_path = dir.join(PENDING_FILE);
        let Ok(raw) = fs::read_to_string(&pending_path) else {
            if dir.exists() {
                self.discard_cache();
            }
            return self.status();
        };

        let parsed = serde_json::from_str::<PendingRecord>(&raw).ok();
        let Some(rec) = parsed.filter(|p| {
            p.channel == channel
                && channel_accepts_version(channel, &p.version)
                && is_newer_version(&p.version, &self.current_version)
                && sanitize_installer_filename(&p.version, crate::updater::sources::INSTALLER_ARCH)
                    .is_some()
                && !p.filename.contains('/')
                && !p.filename.contains('\\')
        }) else {
            self.discard_cache();
            return self.status();
        };

        let installer_path = dir.join(&rec.filename);
        let Ok(size) = verify_cached_file(&installer_path, rec.sha256.as_deref()) else {
            self.discard_cache();
            return self.status();
        };

        if let Ok(mut inner) = self.inner.lock()
            && inner.status.state == UpdatePhase::Idle
        {
            inner.ready = Some(ReadyInstaller {
                version: rec.version.clone(),
                path: installer_path.clone(),
                sha256: rec.sha256.clone(),
                size,
                filename: rec.filename.clone(),
            });
            inner.status = UpdateStatus {
                state: UpdatePhase::Ready,
                current_version: self.current_version.clone(),
                version: Some(rec.version),
                releases: rec.releases,
                pub_date: rec.pub_date,
                received: size,
                total: Some(size),
                error: None,
                checked_at: None,
                source: rec.source_label,
                portable: inner.status.portable,
                sha256: rec.sha256,
                verified: true,
                installer_name: Some(rec.filename),
                installer_path: Some(installer_path.display().to_string()),
                release_url: Some(rec.release_url),
                checks_ended: 0,
            };
        }
        self.emit_current();
        self.status()
    }

    /// 启动后台自动检查线程（先恢复本地缓存，启动约 45 秒后首检，之后每 24 小时检查，失败 6 小时重试）。
    pub fn start_background_loop(&self, store: Arc<RegistryStore>) {
        if self.worker_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let mgr = self.clone();
        let _ = thread::Builder::new()
            .name("ap-updater".to_string())
            .spawn(move || {
                if let Ok(prefs) = store.load_preferences() {
                    mgr.restore_pending(prefs.update_channel);
                }

                // 延迟首检，同时每 500ms 响应退出信号确保平台秒级干净退出
                let delay_steps = (FIRST_CHECK_DELAY.as_millis() / 500).max(1);
                for _ in 0..delay_steps {
                    if mgr.stop_worker.load(Ordering::Relaxed) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(500));
                }

                while !mgr.stop_worker.load(Ordering::Relaxed) {
                    if let Ok(prefs) = store.load_preferences()
                        && prefs.auto_check_updates
                    {
                        let due = mgr
                            .inner
                            .lock()
                            .map(|g| now_ms() >= g.next_check_ms)
                            .unwrap_or(false);
                        if due {
                            let _ = mgr.check_now(&prefs, None);
                        }
                    }

                    // 每小时唤醒判断是否到期，保持可快速响应关闭
                    for _ in 0..7200 {
                        if mgr.stop_worker.load(Ordering::Relaxed) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(500));
                    }
                }
            });
    }

    pub fn stop(&self) {
        self.stop_worker.store(true, Ordering::SeqCst);
        self.cancel_download.store(true, Ordering::SeqCst);
    }

    /// 偏好保存后同步联动：切换通道清空旧通道候选；切换代理/线路时取消当前阻塞下载。
    pub fn on_preferences_changed(&self, old: &AppPreferences, new: &AppPreferences) {
        if old.update_channel != new.update_channel {
            self.cancel_download.store(true, Ordering::SeqCst);
            let forgot = self
                .inner
                .lock()
                .map(|mut g| g.reset_for_channel_change())
                .unwrap_or(false);
            if forgot {
                self.discard_cache();
                self.emit_current();
            }
        } else if old.update_route != new.update_route || old.update_proxy != new.update_proxy {
            self.cancel_download.store(true, Ordering::SeqCst);
        }
    }

    /// 立即执行一次更新检查（可选自动后台下载）。
    pub fn check_now(
        &self,
        prefs: &AppPreferences,
        auto_download_override: Option<bool>,
    ) -> UpdateStatus {
        let begun = {
            let Ok(mut inner) = self.inner.lock() else {
                return self.status();
            };
            let prev_state = inner.status.state;
            let gen_opt = inner.begin_check();
            let changed = inner.status.state != prev_state;
            (gen_opt, changed)
        };
        if begun.1 {
            self.emit_current();
        }
        let Some(mut generation) = begun.0 else {
            return self.status();
        };

        let auto_download = auto_download_override.unwrap_or(prefs.auto_download_updates);
        loop {
            self.run_check_pass(prefs, generation, auto_download);
            let next_gen = self
                .inner
                .lock()
                .ok()
                .and_then(|mut g| g.end_check(generation));
            self.emit_current();
            match next_gen {
                Some(g) => generation = g,
                None => break,
            }
        }
        self.status()
    }

    fn run_check_pass(&self, prefs: &AppPreferences, generation: u64, auto_download: bool) {
        let quiet = {
            let Ok(mut inner) = self.inner.lock() else {
                return;
            };
            if !inner.is_current(generation) {
                return;
            }
            let has_ready = inner.ready.is_some();
            if !has_ready {
                inner.status.state = UpdatePhase::Checking;
                inner.status.error = None;
            }
            has_ready
        };
        if !quiet {
            self.emit_current();
        }

        let ov = self
            .endpoint_override
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let discovery = self.discover_latest(prefs, &ov);
        let now = now_ms();

        let (source_label, offer_opt) = match discovery {
            Ok(found) => found,
            Err(err_msg) => {
                if let Ok(mut inner) = self.inner.lock()
                    && inner.is_current(generation)
                {
                    inner.next_check_ms = now + RETRY_INTERVAL_MS;
                    if inner.ready.is_none() {
                        inner.status.state = UpdatePhase::Error;
                        inner.status.error = Some(err_msg);
                        inner.status.checked_at = Some(now);
                    }
                }
                self.emit_current();
                return;
            }
        };

        let Some(offer) = offer_opt else {
            let mut had_ready = false;
            if let Ok(mut inner) = self.inner.lock()
                && inner.is_current(generation)
            {
                had_ready = inner.ready.take().is_some();
                inner.offer = None;
                inner.next_check_ms = now + CHECK_INTERVAL_MS;
                inner.status = UpdateStatus {
                    state: UpdatePhase::UpToDate,
                    current_version: self.current_version.clone(),
                    checked_at: Some(now),
                    source: Some(source_label),
                    portable: inner.status.portable,
                    ..Default::default()
                };
            }
            let _ = fs::remove_file(self.partial_path());
            if had_ready {
                self.discard_cache();
            }
            self.emit_current();
            return;
        };

        // 检查是否命中同一已验证缓存，或旧缓存来自已撤回的更高版本
        let mut need_download = false;
        let mut withdrawn_old = false;
        if let Ok(mut inner) = self.inner.lock() {
            if !inner.is_current(generation) {
                return;
            }
            inner.next_check_ms = now + CHECK_INTERVAL_MS;
            if inner
                .ready
                .as_ref()
                .is_some_and(|r| ranks_above(&r.version, &offer.version))
            {
                inner.ready = None;
                withdrawn_old = true;
            }

            let same_ready = inner.ready.as_ref().is_some_and(|r| {
                r.version == offer.version
                    && (offer.expected_sha256.is_none() || r.sha256 == offer.expected_sha256)
            });

            inner.offer = Some(offer.clone());
            if same_ready {
                if let Some(r) = inner.ready.clone() {
                    inner.status = UpdateStatus {
                        state: UpdatePhase::Ready,
                        current_version: self.current_version.clone(),
                        version: Some(offer.version.clone()),
                        releases: offer.releases.clone(),
                        pub_date: offer.pub_date,
                        received: r.size,
                        total: Some(r.size),
                        error: None,
                        checked_at: Some(now),
                        source: Some(source_label),
                        portable: inner.status.portable,
                        sha256: r.sha256,
                        verified: true,
                        installer_name: Some(r.filename),
                        installer_path: Some(r.path.display().to_string()),
                        release_url: Some(offer.release_url.clone()),
                        checks_ended: 0,
                    };
                }
            } else {
                need_download = auto_download;
                inner.status = UpdateStatus {
                    state: if auto_download {
                        UpdatePhase::Downloading
                    } else {
                        UpdatePhase::Available
                    },
                    current_version: self.current_version.clone(),
                    version: Some(offer.version.clone()),
                    releases: offer.releases.clone(),
                    pub_date: offer.pub_date,
                    received: 0,
                    total: offer.size,
                    error: None,
                    checked_at: Some(now),
                    source: Some(source_label),
                    portable: inner.status.portable,
                    sha256: offer.expected_sha256.clone(),
                    verified: false,
                    installer_name: Some(offer.filename.clone()),
                    installer_path: None,
                    release_url: Some(offer.release_url.clone()),
                    checks_ended: 0,
                };
            }
        }
        if withdrawn_old {
            self.discard_cache();
        }
        self.emit_current();

        if need_download {
            let _ = self.download_offer_internal(prefs, generation, &offer, &ov);
        }
    }

    fn discover_latest(
        &self,
        prefs: &AppPreferences,
        ov: &UpdaterEndpointOverride,
    ) -> Result<(String, Option<UpdateOffer>), String> {
        let https_only = !ov.allow_http;
        let agent = build_http_agent(https_only, MANIFEST_TIMEOUT);

        // 本地集成测试覆写直连清单地址
        if let Some(custom_manifest) = ov.manifest_url.as_deref() {
            let parsed = url::Url::parse(custom_manifest)
                .map_err(|e| format!("测试清单地址无效：{e}"))?;
            return match fetch_manifest_via_url(
                &agent,
                &parsed,
                &self.current_version,
                prefs.update_channel,
                "MockServer",
                ov.allow_http,
            ) {
                Ok(opt) => Ok(("MockServer".to_string(), opt)),
                Err(e) => Err(e.to_user_message()),
            };
        }

        // 本地集成测试覆写 GitHub API 根地址
        if let Some(custom_api) = ov.api_base.as_deref() {
            let token = resolve_runtime_token(&self.data_dir).map(|(t, _)| t);
            return match fetch_offer_via_github_api(
                &agent,
                &GitHubApiQuery {
                    api_base: custom_api,
                    owner: REPO_OWNER,
                    repo: REPO_NAME,
                    current_version: &self.current_version,
                    channel: prefs.update_channel,
                    token: token.as_deref(),
                    allow_http: ov.allow_http,
                },
            ) {
                Ok(opt) => Ok(("GitHub API".to_string(), opt)),
                Err(e) => Err(e.to_user_message()),
            };
        }

        let mut failures: Vec<String> = Vec::new();
        let mut saw_not_found = false;

        // 1. 按所选线路（Direct / Proxy / Auto）尝试公开清单 latest.json / beta.json
        let sources = build_sources(prefs.update_route, &prefs.update_proxy);
        for src in &sources {
            let url = match src.manifest_url(prefs.update_channel) {
                Ok(u) => u,
                Err(e) => {
                    failures.push(format!("{}：{}", src.label(), e));
                    continue;
                }
            };
            match fetch_manifest_via_url(
                &agent,
                &url,
                &self.current_version,
                prefs.update_channel,
                &src.label(),
                false,
            ) {
                Ok(opt) => return Ok((src.label(), opt)),
                Err(FetchError::NotFound) => {
                    saw_not_found = true;
                    failures.push(format!("{}：未找到公开清单（404）", src.label()));
                }
                Err(e) => {
                    failures.push(format!("{}：{}", src.label(), e.to_user_message()));
                }
            }
        }

        // 2. 公开清单 404（如私有仓库或仅发布普通 Release 资产）时自动尝试 GitHub Releases API
        if prefs.update_route != UpdateRoute::Proxy || saw_not_found {
            let token = resolve_runtime_token(&self.data_dir).map(|(t, _)| t);
            match fetch_offer_via_github_api(
                &agent,
                &GitHubApiQuery {
                    api_base: GITHUB_API_BASE,
                    owner: REPO_OWNER,
                    repo: REPO_NAME,
                    current_version: &self.current_version,
                    channel: prefs.update_channel,
                    token: token.as_deref(),
                    allow_http: false,
                },
            ) {
                Ok(opt) => return Ok(("GitHub API".to_string(), opt)),
                Err(FetchError::NotFound) if token.is_none() => {
                    return Err(
                        "未找到可公开访问的 Release（仓库可能为私有）。请登录本机 gh CLI，或在更新设置中填入只读 GitHub 访问令牌。".to_string(),
                    );
                }
                Err(e) => {
                    failures.push(format!("GitHub API：{}", e.to_user_message()));
                }
            }
        }

        Err(failures.join("；"))
    }

    /// 手动下载当前已发现的新版本（若尚未检查则先检查并下载）。
    pub fn download_now(&self, prefs: &AppPreferences) -> Result<UpdateStatus> {
        let (offer_opt, generation) = {
            let inner = self
                .inner
                .lock()
                .map_err(|_| anyhow::anyhow!("更新状态锁异常"))?;
            if inner.status.state == UpdatePhase::Ready {
                return Ok(inner.snapshot());
            }
            if inner.status.state == UpdatePhase::Downloading
                || inner.status.state == UpdatePhase::Installing
            {
                return Ok(inner.snapshot());
            }
            (inner.offer.clone(), inner.generation)
        };

        let Some(offer) = offer_opt else {
            return Ok(self.check_now(prefs, Some(true)));
        };

        let ov = self
            .endpoint_override
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        self.download_offer_internal(prefs, generation, &offer, &ov)?;
        Ok(self.status())
    }

    pub fn cancel_download(&self) -> UpdateStatus {
        self.cancel_download.store(true, Ordering::SeqCst);
        if let Ok(mut inner) = self.inner.lock()
            && inner.status.state == UpdatePhase::Downloading
        {
            inner.status.state = UpdatePhase::Available;
            inner.status.error = Some("下载已暂停，再次点击下载可从断点续传".to_string());
        }
        self.emit_current();
        self.status()
    }

    fn download_offer_internal(
        &self,
        prefs: &AppPreferences,
        generation: u64,
        offer: &UpdateOffer,
        ov: &UpdaterEndpointOverride,
    ) -> Result<()> {
        self.cancel_download.store(false, Ordering::SeqCst);

        if let Ok(mut inner) = self.inner.lock() {
            if !inner.is_current(generation) {
                return Ok(());
            }
            inner.status.state = UpdatePhase::Downloading;
            inner.status.error = None;
            inner.status.total = offer.size;
        }
        self.emit_current();

        let https_only = !ov.allow_http;
        let agent = build_http_agent(https_only, DOWNLOAD_TIMEOUT);
        let token = if offer.use_api_asset_download {
            resolve_runtime_token(&self.data_dir).map(|(t, _)| t)
        } else {
            None
        };

        let candidate_urls: Vec<(String, String, bool)> = if offer.use_api_asset_download || ov.allow_http {
            vec![(
                offer.source_label.clone(),
                offer.download_url.clone(),
                offer.use_api_asset_download,
            )]
        } else {
            build_sources(prefs.update_route, &prefs.update_proxy)
                .into_iter()
                .filter_map(|s| {
                    s.artifact_url(&offer.download_url)
                        .ok()
                        .map(|u| (s.label(), u.to_string(), false))
                })
                .collect()
        };

        if candidate_urls.is_empty() {
            let msg = "当前下载线路没有可用的合法安装包地址".to_string();
            self.mark_download_failed(generation, msg.clone());
            bail!("{msg}");
        }

        let offer_key = sha256_hex(
            format!(
                "{}|{}|{}|{}",
                offer.version,
                offer.filename,
                offer.expected_sha256.as_deref().unwrap_or(""),
                match prefs.update_channel {
                    UpdateChannel::Stable => "stable",
                    UpdateChannel::Beta => "beta",
                }
            )
            .as_bytes(),
        );
        let part_path = self.partial_path();

        let mut failures: Vec<String> = Vec::new();
        for (label, url, is_api_asset) in candidate_urls {
            let req = DownloadRequest {
                url: &url,
                offer_key: &offer_key,
                part_path: &part_path,
                expected_sha256: offer.expected_sha256.as_deref(),
                auth_token: if is_api_asset { token.as_deref() } else { None },
                accept_octet_stream: is_api_asset,
                cancel: &self.cancel_download,
            };

            let res = download_with_resume(&agent, &req, |received, total| {
                if let Ok(mut inner) = self.inner.lock()
                    && inner.is_current(generation)
                {
                    inner.status.state = UpdatePhase::Downloading;
                    inner.status.source = Some(label.clone());
                    inner.status.received = received;
                    if total.is_some() {
                        inner.status.total = total;
                    }
                }
                self.emit_current();
            });

            match res {
                Ok(output) => {
                    let target_dir = self.updates_dir();
                    let target_path = target_dir.join(&offer.filename);
                    if let Err(e) = atomic_write_bytes(&target_path, &output.bytes) {
                        let msg = format!("写入更新缓存失败：{e}");
                        self.mark_download_failed(generation, msg.clone());
                        bail!("{msg}");
                    }
                    let size = output.bytes.len() as u64;
                    let pending = PendingRecord {
                        version: offer.version.clone(),
                        channel: prefs.update_channel,
                        filename: offer.filename.clone(),
                        sha256: Some(output.sha256.clone()),
                        size,
                        pub_date: offer.pub_date,
                        releases: offer.releases.clone(),
                        source_label: Some(label.clone()),
                        release_url: offer.release_url.clone(),
                    };
                    let pending_json =
                        serde_json::to_string_pretty(&pending).context("序列化待安装记录失败")?;
                    atomic_write_utf8(&target_dir.join(PENDING_FILE), &pending_json)?;

                    // 清理同一目录中历史旧版安装包残留
                    if let Ok(entries) = fs::read_dir(&target_dir) {
                        for entry in entries.flatten() {
                            let name = entry.file_name();
                            if name != offer.filename.as_str() && name != PENDING_FILE {
                                let _ = fs::remove_file(entry.path());
                            }
                        }
                    }

                    let mut kept = false;
                    if let Ok(mut inner) = self.inner.lock()
                        && inner.is_current(generation)
                    {
                        kept = true;
                        inner.ready = Some(ReadyInstaller {
                            version: offer.version.clone(),
                            path: target_path.clone(),
                            sha256: Some(output.sha256.clone()),
                            size,
                            filename: offer.filename.clone(),
                        });
                        inner.status = UpdateStatus {
                            state: UpdatePhase::Ready,
                            current_version: self.current_version.clone(),
                            version: Some(offer.version.clone()),
                            releases: offer.releases.clone(),
                            pub_date: offer.pub_date,
                            received: size,
                            total: Some(size),
                            error: None,
                            checked_at: inner.status.checked_at,
                            source: Some(label),
                            portable: inner.status.portable,
                            sha256: Some(output.sha256),
                            verified: true,
                            installer_name: Some(offer.filename.clone()),
                            installer_path: Some(target_path.display().to_string()),
                            release_url: Some(offer.release_url.clone()),
                            checks_ended: 0,
                        };
                    }
                    if !kept {
                        self.discard_cache();
                    }
                    self.emit_current();
                    return Ok(());
                }
                Err(DownloadError::Cancelled) => {
                    if let Ok(mut inner) = self.inner.lock()
                        && inner.is_current(generation)
                    {
                        inner.status.state = UpdatePhase::Available;
                        inner.status.error = Some("下载已暂停，再次点击下载可从断点续传".to_string());
                    }
                    self.emit_current();
                    return Ok(());
                }
                Err(DownloadError::ChecksumMismatch { expected, actual }) => {
                    let msg = format!(
                        "安装包完整性校验失败（SHA-256 不匹配：期望 {}…，实际 {}…）",
                        &expected[..12.min(expected.len())],
                        &actual[..12.min(actual.len())]
                    );
                    self.mark_download_failed(generation, msg.clone());
                    bail!("{msg}");
                }
                Err(DownloadError::Failed(reason)) => {
                    failures.push(format!("{label}：{reason}"));
                }
            }
        }

        let err_msg = format!("安装包下载失败：{}", failures.join("；"));
        self.mark_download_failed(generation, err_msg.clone());
        bail!("{err_msg}");
    }

    fn mark_download_failed(&self, generation: u64, msg: String) {
        if let Ok(mut inner) = self.inner.lock()
            && inner.is_current(generation)
        {
            inner.next_check_ms = now_ms() + RETRY_INTERVAL_MS;
            if inner.ready.is_none() {
                inner.status.state = UpdatePhase::Error;
                inner.status.error = Some(msg);
            }
        }
        self.emit_current();
    }

    /// 复验并启动已就绪安装包；遵循 `/tauri` 规范，UAC 取消直接返回绝不二次弹窗。
    pub fn install_now(&self) -> UpdateInstallResult {
        let (ready_opt, portable) = {
            let Ok(mut inner) = self.inner.lock() else {
                return UpdateInstallResult {
                    started: false,
                    cancelled: false,
                    should_exit: false,
                    message: "更新状态锁异常".to_string(),
                };
            };
            (inner.begin_install(), inner.status.portable)
        };

        let Some(ready) = ready_opt else {
            return UpdateInstallResult {
                started: false,
                cancelled: false,
                should_exit: false,
                message: "当前没有已校验就绪的安装包可启动".to_string(),
            };
        };
        self.emit_current();

        match launch_verified_installer(&ready, portable) {
            LaunchInstallerOutcome::Started(res) => {
                if portable
                    && let Ok(mut inner) = self.inner.lock()
                {
                    // 便携版拉起交互式安装向导后允许用户继续留在原界面，恢复 Ready 态
                    inner.status.state = UpdatePhase::Ready;
                }
                self.emit_current();
                res
            }
            LaunchInstallerOutcome::Cancelled(res) => {
                if let Ok(mut inner) = self.inner.lock() {
                    inner.finish_install_failed(false, None);
                }
                self.emit_current();
                res
            }
            LaunchInstallerOutcome::Corrupted(msg) => {
                if let Ok(mut inner) = self.inner.lock() {
                    inner.finish_install_failed(true, Some(msg.clone()));
                }
                self.discard_cache();
                self.emit_current();
                UpdateInstallResult {
                    started: false,
                    cancelled: false,
                    should_exit: false,
                    message: msg,
                }
            }
            LaunchInstallerOutcome::Failed(msg) => {
                if let Ok(mut inner) = self.inner.lock() {
                    inner.finish_install_failed(false, Some(msg.clone()));
                }
                self.emit_current();
                UpdateInstallResult {
                    started: false,
                    cancelled: false,
                    should_exit: false,
                    message: msg,
                }
            }
        }
    }

    pub fn open_release_page(&self) -> Result<()> {
        let url = self
            .inner
            .lock()
            .ok()
            .and_then(|g| g.status.release_url.clone())
            .unwrap_or_else(|| format!("{REPO_URL}/releases"));
        open_https_url(&url)
    }

    pub fn installer_cache_path(&self) -> Option<PathBuf> {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.ready.as_ref().map(|r| r.path.clone()))
    }

    /// 校验并规范化代理输入供前端或 CLI 实时验证。
    pub fn validate_proxy(raw: &str) -> Result<String> {
        normalize_proxy(raw)
    }
}

/// 解析仓库或本地内嵌的中文更新日志（按 `## [x.y.z]` / `## vX.Y.Z` 分段），供「查看本版本更新」使用。
pub fn parse_changelog_markdown(markdown: &str) -> Vec<ReleaseEntry> {
    let mut entries: Vec<ReleaseEntry> = Vec::new();
    let mut current_ver: Option<String> = None;
    let mut current_date = String::new();
    let mut current_lines: Vec<String> = Vec::new();

    let flush = |entries: &mut Vec<ReleaseEntry>,
                 ver: &mut Option<String>,
                 date: &mut String,
                 lines: &mut Vec<String>| {
        if let Some(v) = ver.take() {
            entries.push(ReleaseEntry {
                version: v,
                date: std::mem::take(date),
                notes: lines.join("\n").trim().to_string(),
            });
            lines.clear();
        }
    };

    for line in markdown.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("## ") {
            let clean = rest.trim();
            // 支持 `## [0.2.0] - 2026-12-30` 或 `## v0.2.0 (2026-12-30)` 或 `## 0.2.0`
            let mut parts = clean.split_whitespace();
            let first = parts
                .next()
                .unwrap_or_default()
                .trim_matches(|c| matches!(c, '[' | ']' | 'v' | 'V'));
            if crate::updater::state::parse_semver(first).is_some() {
                flush(
                    &mut entries,
                    &mut current_ver,
                    &mut current_date,
                    &mut current_lines,
                );
                current_ver = Some(first.to_string());
                let date_token = clean
                    .split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == '—')
                    .find(|tok| tok.len() == 10 && tok.chars().nth(4) == Some('-') && tok.chars().nth(7) == Some('-'))
                    .unwrap_or_default();
                current_date = date_token.to_string();
                continue;
            }
        }
        if current_ver.is_some() {
            current_lines.push(line.to_string());
        }
    }
    flush(
        &mut entries,
        &mut current_ver,
        &mut current_date,
        &mut current_lines,
    );
    entries
}

/// 读取当前内置版本说明（若无外部文件则兜底提供当前版本基础摘要）。
pub fn default_current_release_notes(version: &str) -> Vec<ReleaseEntry> {
    let changelog_candidates = [
        Path::new("CHANGELOG.md").to_path_buf(),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("CHANGELOG.md")))
            .unwrap_or_default(),
    ];
    for cand in changelog_candidates {
        if cand.is_file()
            && let Ok(text) = fs::read_to_string(&cand)
        {
            let parsed = parse_changelog_markdown(&text);
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    vec![ReleaseEntry {
        version: version.to_string(),
        date: String::new(),
        notes: "### 当前版本亮点\n\n- 完整支持源码 EXE、SEP-1865 MCP 右侧直显与普通桌面软件聚合管理\n- 标配暖纸浅色、深色模式与浅白模式三套主题及 80%–150% 原生缩放\n- 内置参考 Argus 的自动发现更新、断点续传下载与 SHA-256 校验安装体系"
            .to_string(),
    }]
}
