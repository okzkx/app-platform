//! GitHub Releases 更新源路由、代理校验、清单解析与私有仓库安全鉴权（参考 Argus `sources.rs`）。

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ureq::Agent;
use ureq::config::RedirectAuthHeaders;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use url::Url;

use crate::model::{UpdateChannel, UpdateRoute};
use crate::storage::atomic_write_utf8;
use crate::updater::state::{
    ReleaseEntry, UpdateOffer, channel_accepts_version, is_newer_version, parse_semver,
    sanitize_installer_filename,
};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const REPO_OWNER: &str = "okzkx";
pub const REPO_NAME: &str = "app-platform";
pub const REPO_URL: &str = "https://github.com/okzkx/app-platform";
pub const GITHUB_API_BASE: &str = "https://api.github.com";

/// 常见公开 GitHub 加速代理预设（参考 Argus，用户也可填写自定义 HTTPS 前缀）。
pub const PROXY_PRESETS: &[&str] = &["https://gh-proxy.com/", "https://gh-proxy.org/"];

/// 当前目标平台架构名与清单键。
pub const INSTALLER_ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else {
    "x64"
};

pub const MANIFEST_TARGETS: &[&str] = if cfg!(target_arch = "aarch64") {
    &["windows-aarch64-nsis", "windows-aarch64"]
} else {
    &["windows-x86_64-nsis", "windows-x86_64"]
};

const MAX_MANIFEST_BYTES: usize = 2 * 1024 * 1024;
const AUTH_FILE_NAME: &str = "updater-auth.json";

/// 可用的更新来源类型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseSource {
    GitHub,
    Proxy(String),
    GitHubApi,
}

impl ReleaseSource {
    pub fn label(&self) -> String {
        match self {
            Self::GitHub => "GitHub".to_string(),
            Self::GitHubApi => "GitHub API".to_string(),
            Self::Proxy(prefix) => Url::parse(prefix)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_else(|| "加速代理".to_string()),
        }
    }

    pub fn manifest_url(&self, channel: UpdateChannel) -> Result<Url> {
        let file = match channel {
            UpdateChannel::Stable => "latest.json",
            UpdateChannel::Beta => "beta.json",
        };
        let upstream = format!("{REPO_URL}/releases/latest/download/{file}");
        match self {
            Self::GitHub => Url::parse(&upstream).context("构造 GitHub 清单地址失败"),
            Self::Proxy(prefix) => apply_proxy_prefix(&upstream, prefix),
            Self::GitHubApi => {
                Url::parse(&format!("{GITHUB_API_BASE}/repos/{REPO_OWNER}/{REPO_NAME}/releases"))
                    .context("构造 GitHub Releases API 地址失败")
            }
        }
    }

    pub fn artifact_url(&self, original: &str) -> Result<Url> {
        match self {
            Self::GitHub => {
                let parsed = Url::parse(original).context("安装包下载地址格式无效")?;
                if !is_github_download_host(&parsed) {
                    bail!("直连线路拒绝跳转到非 GitHub 域名");
                }
                Ok(parsed)
            }
            Self::Proxy(prefix) => apply_proxy_prefix(original, prefix),
            Self::GitHubApi => Url::parse(original).context("API 资产下载地址无效"),
        }
    }
}

/// 私有仓库可选凭据来源（绝不向前端或日志输出明文 Token）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateAuthSource {
    None,
    Saved,
    Env,
    GhCli,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAuthStatus {
    pub has_token: bool,
    pub source: UpdateAuthSource,
    pub hint: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedAuthFile {
    token: String,
}

/// 管理 `%LOCALAPPDATA%\app-platform\updater-auth.json` 中的可选个人只读令牌。
pub fn auth_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join(AUTH_FILE_NAME)
}

pub fn save_custom_token(data_dir: &Path, raw_token: &str) -> Result<UpdateAuthStatus> {
    let trimmed = raw_token.trim();
    if trimmed.is_empty() {
        return clear_custom_token(data_dir);
    }
    if trimmed.len() < 8 || trimmed.chars().any(char::is_whitespace) {
        bail!("GitHub 令牌格式无效，请粘贴完整的个人访问令牌");
    }
    let payload = SavedAuthFile {
        token: trimmed.to_string(),
    };
    let json = serde_json::to_string_pretty(&payload)?;
    atomic_write_utf8(&auth_file_path(data_dir), &json)?;
    Ok(inspect_auth_status(data_dir))
}

pub fn clear_custom_token(data_dir: &Path) -> Result<UpdateAuthStatus> {
    let path = auth_file_path(data_dir);
    if path.exists() {
        fs::remove_file(&path).with_context(|| format!("删除令牌文件失败：{}", path.display()))?;
    }
    Ok(inspect_auth_status(data_dir))
}

fn read_saved_token(data_dir: &Path) -> Option<String> {
    let path = auth_file_path(data_dir);
    let raw = fs::read_to_string(path).ok()?;
    let parsed: SavedAuthFile = serde_json::from_str(&raw).ok()?;
    let trimmed = parsed.token.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn read_env_token() -> Option<String> {
    for key in ["APP_PLATFORM_GITHUB_TOKEN", "GITHUB_TOKEN", "GH_TOKEN"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// 仅在访问私有仓库 API 且用户未手工配置令牌时，尝试静默读取本机已登录的 `gh` 凭据（仅驻留内存，绝不写日志）。
fn probe_gh_cli_token() -> Option<String> {
    let mut cmd = Command::new("gh");
    cmd.args(["auth", "token"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let token = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if token.is_empty() { None } else { Some(token) }
}

/// 查询当前可用鉴权来源摘要（仅返回来源类型与中文提示，绝不返回明文 Token）。
pub fn inspect_auth_status(data_dir: &Path) -> UpdateAuthStatus {
    if read_saved_token(data_dir).is_some() {
        return UpdateAuthStatus {
            has_token: true,
            source: UpdateAuthSource::Saved,
            hint: "已保存个人访问令牌，可直接访问私有或公开 GitHub Release".to_string(),
        };
    }
    if read_env_token().is_some() {
        return UpdateAuthStatus {
            has_token: true,
            source: UpdateAuthSource::Env,
            hint: "已自动检测环境变量中的 GitHub 令牌".to_string(),
        };
    }
    if probe_gh_cli_token().is_some() {
        return UpdateAuthStatus {
            has_token: true,
            source: UpdateAuthSource::GhCli,
            hint: "已自动复用本机 gh CLI 登录态（兼容私有仓库）".to_string(),
        };
    }
    UpdateAuthStatus {
        has_token: false,
        source: UpdateAuthSource::None,
        hint: "公开仓库直连无需令牌；若仓库为私有，可登录 gh CLI 或在下方填入只读令牌".to_string(),
    }
}

/// 按优先级解析内存中的可用 GitHub Token（已保存令牌 > 环境变量 > 本机 `gh`）。
pub fn resolve_runtime_token(data_dir: &Path) -> Option<(String, UpdateAuthSource)> {
    if let Some(t) = read_saved_token(data_dir) {
        return Some((t, UpdateAuthSource::Saved));
    }
    if let Some(t) = read_env_token() {
        return Some((t, UpdateAuthSource::Env));
    }
    if let Some(t) = probe_gh_cli_token() {
        return Some((t, UpdateAuthSource::GhCli));
    }
    None
}

/// 校验并规范化加速代理前缀：强制 HTTPS、有合法域名、不含 query/fragment，统一补末尾 `/`。
pub fn normalize_proxy(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|_| anyhow::anyhow!("代理地址格式无效，请输入完整 https:// 前缀"))?;
    if parsed.scheme() != "https" || parsed.host_str().is_none() {
        bail!("加速代理必须使用 https:// 协议并包含有效主机名");
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        bail!("加速代理前缀不能包含查询参数（?）或锚点（#）");
    }
    Ok(if trimmed.ends_with('/') {
        trimmed.to_string()
    } else {
        format!("{trimmed}/")
    })
}

fn apply_proxy_prefix(target_url: &str, proxy_prefix: &str) -> Result<Url> {
    let norm = normalize_proxy(proxy_prefix)?;
    Url::parse(&format!("{norm}{target_url}")).context("拼接加速代理地址失败")
}

fn is_github_download_host(url: &Url) -> bool {
    matches!(
        url.host_str(),
        Some("github.com")
            | Some("api.github.com")
            | Some("objects.githubusercontent.com")
            | Some("release-assets.githubusercontent.com")
    )
}

/// 按用户线路偏好构建尝试顺序（Auto：GitHub 直连 → 首选代理 → 备用预设代理）。
pub fn build_sources(route: UpdateRoute, proxy: &str) -> Vec<ReleaseSource> {
    let chosen = normalize_proxy(proxy).unwrap_or_else(|_| PROXY_PRESETS[0].to_string());
    match route {
        UpdateRoute::Direct => vec![ReleaseSource::GitHub],
        UpdateRoute::Proxy => vec![ReleaseSource::Proxy(chosen)],
        UpdateRoute::Auto => {
            let mut list = vec![ReleaseSource::GitHub, ReleaseSource::Proxy(chosen.clone())];
            for preset in PROXY_PRESETS {
                if *preset != chosen {
                    list.push(ReleaseSource::Proxy((*preset).to_string()));
                }
            }
            list
        }
    }
}

#[allow(deprecated)]
fn shared_crypto_provider() -> Arc<rustls::crypto::CryptoProvider> {
    static PROVIDER: OnceLock<Arc<rustls::crypto::CryptoProvider>> = OnceLock::new();
    Arc::clone(PROVIDER.get_or_init(|| Arc::new(rustls::crypto::ring::default_provider())))
}

/// 构建纯 Rust HTTP 客户端（启用 Windows 系统代理与系统根证书校验，跨主机重定向自动剥离 Authorization）。
pub fn build_http_agent(https_only: bool, timeout_global: Duration) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(shared_crypto_provider())
        .build();

    Agent::config_builder()
        .tls_config(tls)
        .https_only(https_only)
        .http_status_as_error(false)
        .redirect_auth_headers(RedirectAuthHeaders::SameHost)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .timeout_global(Some(timeout_global))
        .user_agent(concat!("app-platform/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

/// 解析 `latest.json` / `beta.json` 清单内容，若无更高版本返回 `Ok(None)`。
pub fn parse_manifest_offer(
    raw: &Value,
    current_version: &str,
    channel: UpdateChannel,
    source_label: &str,
    allow_http: bool,
) -> Result<Option<UpdateOffer>> {
    let version = raw
        .get("version")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("更新清单缺少 version 字段"))?
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    if parse_semver(&version).is_none() {
        bail!("更新清单中的版本号格式无效：{version}");
    }
    if !channel_accepts_version(channel, &version) {
        bail!("当前稳定版通道忽略预发布清单版本：{version}");
    }
    if !is_newer_version(&version, current_version) {
        return Ok(None);
    }

    let platforms = raw
        .get("platforms")
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow::anyhow!("更新清单缺少 platforms 字段"))?;
    let entry = MANIFEST_TARGETS
        .iter()
        .find_map(|k| platforms.get(*k))
        .ok_or_else(|| anyhow::anyhow!("更新清单未包含当前架构（{INSTALLER_ARCH}）的安装包"))?;

    let download_url = entry
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("更新清单缺少安装包下载地址"))?
        .trim()
        .to_string();
    let parsed_url = Url::parse(&download_url).context("安装包下载地址格式无效")?;
    if !allow_http && parsed_url.scheme() != "https" {
        bail!("拒绝使用非 HTTPS 安装包下载地址");
    }

    let filename = entry
        .get("filename")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains('/') && !s.contains('\\'))
        .map(str::to_string)
        .or_else(|| sanitize_installer_filename(&version, INSTALLER_ARCH))
        .ok_or_else(|| anyhow::anyhow!("无法解析安全的安装包文件名"))?;

    let expected_sha256 = entry
        .get("sha256")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()));

    let size = entry.get("size").and_then(Value::as_u64);
    let pub_date = raw
        .get("pub_date")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.timestamp_millis());

    let mut releases: Vec<ReleaseEntry> = raw
        .get("releases")
        .and_then(|v| serde_json::from_value::<Vec<ReleaseEntry>>(v.clone()).ok())
        .unwrap_or_default();
    if releases.is_empty() {
        let notes = raw
            .get("notes")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        let date_str = raw
            .get("pub_date")
            .and_then(Value::as_str)
            .map(|s| s.chars().take(10).collect::<String>())
            .unwrap_or_default();
        if !notes.is_empty() {
            releases.push(ReleaseEntry {
                version: version.clone(),
                date: date_str,
                notes,
            });
        }
    }

    let release_url = raw
        .get("release_url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("{REPO_URL}/releases/tag/v{version}"));

    Ok(Some(UpdateOffer {
        version,
        pub_date,
        releases,
        download_url,
        use_api_asset_download: false,
        filename,
        expected_sha256,
        size,
        release_url,
        source_label: source_label.to_string(),
    }))
}

/// 从 `SHA256SUMS.txt` 内容解析文件名到 64 位小写十六进制 SHA-256 的映射。
pub fn parse_sha256sums(content: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else { continue };
        let Some(name_raw) = parts.next() else { continue };
        let hash_lower = hash.to_ascii_lowercase();
        let name = name_raw.trim_start_matches('*');
        if hash_lower.len() == 64 && hash_lower.chars().all(|c| c.is_ascii_hexdigit()) {
            map.insert(name.to_string(), hash_lower);
        }
    }
    map
}

fn read_limited_body(resp: ureq::http::Response<ureq::Body>, limit: usize) -> Result<Vec<u8>> {
    let mut reader = resp.into_body().into_reader().take((limit + 1) as u64);
    let mut buf = Vec::new();
    reader.read_to_end(&mut buf)?;
    if buf.len() > limit {
        bail!("远端清单体积超过安全上限");
    }
    Ok(buf)
}

/// 通过直连或加速代理拉取 `latest.json` / `beta.json`（返回 `(status_code, Option<Offer>)`）。
pub fn fetch_manifest_via_url(
    agent: &Agent,
    url: &Url,
    current_version: &str,
    channel: UpdateChannel,
    source_label: &str,
    allow_http: bool,
) -> std::result::Result<Option<UpdateOffer>, FetchError> {
    let resp = agent
        .get(url.as_str())
        .header("Accept", "application/json")
        .call()
        .map_err(|e| FetchError::Network(describe_ureq_error(&e)))?;

    let status = resp.status().as_u16();
    if status == 404 {
        return Err(FetchError::NotFound);
    }
    if status == 401 || status == 403 {
        return Err(FetchError::Unauthorized(status));
    }
    if status != 200 {
        return Err(FetchError::HttpStatus(status));
    }

    let bytes = read_limited_body(resp, MAX_MANIFEST_BYTES)
        .map_err(|e| FetchError::InvalidData(e.to_string()))?;
    let raw: Value = serde_json::from_slice(&bytes)
        .map_err(|e| FetchError::InvalidData(format!("解析更新清单 JSON 失败：{e}")))?;

    parse_manifest_offer(&raw, current_version, channel, source_label, allow_http)
        .map_err(|e| FetchError::InvalidData(e.to_string()))
}

#[derive(Debug, Clone)]
pub enum FetchError {
    NotFound,
    Unauthorized(u16),
    HttpStatus(u16),
    Network(String),
    InvalidData(String),
}

impl FetchError {
    pub fn to_user_message(&self) -> String {
        match self {
            Self::NotFound => "未找到已发布的更新清单（HTTP 404）".to_string(),
            Self::Unauthorized(code) => format!("访问受限（HTTP {code}），请检查仓库权限或令牌"),
            Self::HttpStatus(code) => format!("远端服务器返回异常状态码 HTTP {code}"),
            Self::Network(msg) => msg.clone(),
            Self::InvalidData(msg) => msg.clone(),
        }
    }
}

pub fn describe_ureq_error(err: &ureq::Error) -> String {
    match err {
        ureq::Error::Timeout(_) => "连接或读取超时，请稍后重试或切换下载线路".to_string(),
        ureq::Error::HostNotFound => "域名解析失败，请检查网络连接或代理设置".to_string(),
        ureq::Error::ConnectionFailed => "无法连接到更新服务器，请检查网络或尝试加速代理".to_string(),
        ureq::Error::Tls(msg) => format!("HTTPS 证书握手失败：{msg}"),
        ureq::Error::TooManyRedirects => "重定向次数过多，已中止请求".to_string(),
        other => format!("网络请求失败：{other}"),
    }
}

/// GitHub Releases API 查询参数。
pub struct GitHubApiQuery<'a> {
    pub api_base: &'a str,
    pub owner: &'a str,
    pub repo: &'a str,
    pub current_version: &'a str,
    pub channel: UpdateChannel,
    pub token: Option<&'a str>,
    pub allow_http: bool,
}

/// 通过 GitHub Releases REST API 发现最新版本（同时支持公开仓库与带 Token 鉴权的私有仓库）。
pub fn fetch_offer_via_github_api(
    agent: &Agent,
    query: &GitHubApiQuery<'_>,
) -> std::result::Result<Option<UpdateOffer>, FetchError> {
    let GitHubApiQuery {
        api_base,
        owner,
        repo,
        current_version,
        channel,
        token,
        allow_http,
    } = *query;
    let url = format!("{}/repos/{owner}/{repo}/releases?per_page=15", api_base.trim_end_matches('/'));
    let mut req = agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(tok) = token {
        req = req.header("Authorization", &format!("Bearer {tok}"));
    }

    let resp = req
        .call()
        .map_err(|e| FetchError::Network(describe_ureq_error(&e)))?;
    let status = resp.status().as_u16();
    if status == 404 {
        return Err(FetchError::NotFound);
    }
    if status == 401 || status == 403 {
        return Err(FetchError::Unauthorized(status));
    }
    if status != 200 {
        return Err(FetchError::HttpStatus(status));
    }

    let bytes = read_limited_body(resp, MAX_MANIFEST_BYTES)
        .map_err(|e| FetchError::InvalidData(e.to_string()))?;
    let list: Vec<Value> = serde_json::from_slice(&bytes)
        .map_err(|e| FetchError::InvalidData(format!("解析 GitHub Release 列表失败：{e}")))?;

    // 过滤草稿并按 SemVer 选出符合通道规则的最新版本
    let mut best: Option<(semver::Version, &Value)> = None;
    let mut all_matching_entries: Vec<(semver::Version, ReleaseEntry)> = Vec::new();
    for item in &list {
        if item.get("draft").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        let is_prerelease = item
            .get("prerelease")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if channel == UpdateChannel::Stable && is_prerelease {
            continue;
        }
        let Some(tag) = item.get("tag_name").and_then(Value::as_str) else {
            continue;
        };
        let clean = tag.trim().trim_start_matches(['v', 'V']);
        let Some(ver) = parse_semver(clean) else {
            continue;
        };
        if !channel_accepts_version(channel, clean) {
            continue;
        }
        let date = item
            .get("published_at")
            .and_then(Value::as_str)
            .map(|s| s.chars().take(10).collect::<String>())
            .unwrap_or_default();
        let notes = item
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if is_newer_version(clean, current_version) {
            all_matching_entries.push((
                ver.clone(),
                ReleaseEntry {
                    version: clean.to_string(),
                    date,
                    notes,
                },
            ));
        }
        if best.as_ref().is_none_or(|(b, _)| ver > *b) {
            best = Some((ver, item));
        }
    }

    let Some((best_ver, release)) = best else {
        return Ok(None);
    };
    let best_ver_str = best_ver.to_string();
    if !is_newer_version(&best_ver_str, current_version) {
        return Ok(None);
    }

    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    // 1. 优先尝试读取同 Release 附带的 latest.json / beta.json 清单（带结构化多版本日志与 SHA-256）
    let manifest_name = match channel {
        UpdateChannel::Stable => "latest.json",
        UpdateChannel::Beta => "beta.json",
    };
    let mut manifest_offer: Option<UpdateOffer> = None;
    if let Some(manifest_asset) = assets
        .iter()
        .find(|a| a.get("name").and_then(Value::as_str) == Some(manifest_name))
        && let Some(asset_api_url) = manifest_asset.get("url").and_then(Value::as_str)
    {
        let mut mreq = agent
            .get(asset_api_url)
            .header("Accept", "application/octet-stream")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(tok) = token {
            mreq = mreq.header("Authorization", &format!("Bearer {tok}"));
        }
        if let Ok(mresp) = mreq.call()
            && mresp.status().as_u16() == 200
            && let Ok(mbytes) = read_limited_body(mresp, MAX_MANIFEST_BYTES)
            && let Ok(mval) = serde_json::from_slice::<Value>(&mbytes)
            && let Ok(Some(offer)) = parse_manifest_offer(
                &mval,
                current_version,
                channel,
                "GitHub API",
                allow_http,
            )
        {
            manifest_offer = Some(offer);
        }
    }

    // 2. 定位当前架构对应的 NSIS 安装包资产，私有仓库使用 API asset url 下载
    let installer_asset = assets.iter().find(|a| {
        let Some(name) = a.get("name").and_then(Value::as_str) else {
            return false;
        };
        let lower = name.to_ascii_lowercase();
        lower.ends_with("-setup.exe") && lower.contains(INSTALLER_ARCH)
    });

    let Some(installer_asset) = installer_asset else {
        if let Some(offer) = manifest_offer {
            return Ok(Some(offer));
        }
        return Err(FetchError::InvalidData(format!(
            "Release v{best_ver_str} 未包含 {INSTALLER_ARCH} Windows 安装包资产"
        )));
    };

    let filename = installer_asset
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let size = installer_asset.get("size").and_then(Value::as_u64);
    let use_api_asset_download = token.is_some();
    let download_url = if use_api_asset_download {
        installer_asset
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    } else {
        installer_asset
            .get("browser_download_url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };

    if let Some(mut offer) = manifest_offer {
        if use_api_asset_download && !download_url.is_empty() {
            offer.download_url = download_url;
            offer.use_api_asset_download = true;
        }
        if offer.size.is_none() {
            offer.size = size;
        }
        return Ok(Some(offer));
    }

    // 3. 若未附带清单，尝试读取 SHA256SUMS.txt 校验和资产
    let mut expected_sha256: Option<String> = None;
    if let Some(sum_asset) = assets
        .iter()
        .find(|a| a.get("name").and_then(Value::as_str) == Some("SHA256SUMS.txt"))
        && let Some(sum_url) = sum_asset.get("url").and_then(Value::as_str)
    {
        let mut sreq = agent
            .get(sum_url)
            .header("Accept", "application/octet-stream")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(tok) = token {
            sreq = sreq.header("Authorization", &format!("Bearer {tok}"));
        }
        if let Ok(sresp) = sreq.call()
            && sresp.status().as_u16() == 200
            && let Ok(sbytes) = read_limited_body(sresp, 256 * 1024)
        {
            let text = String::from_utf8_lossy(&sbytes);
            expected_sha256 = parse_sha256sums(&text).remove(&filename);
        }
    }

    all_matching_entries.sort_by(|a, b| b.0.cmp(&a.0));
    let releases: Vec<ReleaseEntry> = all_matching_entries.into_iter().map(|(_, e)| e).collect();
    let pub_date = release
        .get("published_at")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.timestamp_millis());
    let release_url = release
        .get("html_url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("{REPO_URL}/releases/tag/v{best_ver_str}"));

    Ok(Some(UpdateOffer {
        version: best_ver_str,
        pub_date,
        releases,
        download_url,
        use_api_asset_download,
        filename,
        expected_sha256,
        size,
        release_url,
        source_label: "GitHub API".to_string(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_normalizes_proxy_prefixes() {
        assert_eq!(
            normalize_proxy(" https://gh-proxy.com ").unwrap(),
            "https://gh-proxy.com/"
        );
        assert_eq!(
            normalize_proxy("https://mirror.example.org/gh/").unwrap(),
            "https://mirror.example.org/gh/"
        );
        assert!(normalize_proxy("http://gh-proxy.com/").is_err());
        assert!(normalize_proxy("https://gh-proxy.com/?url=").is_err());
        assert!(normalize_proxy("https://gh-proxy.com/#hash").is_err());
        assert!(normalize_proxy("not-a-url").is_err());
    }

    #[test]
    fn builds_source_order_per_route() {
        assert_eq!(
            build_sources(UpdateRoute::Direct, PROXY_PRESETS[0]),
            vec![ReleaseSource::GitHub]
        );
        assert_eq!(
            build_sources(UpdateRoute::Proxy, "https://custom.example"),
            vec![ReleaseSource::Proxy("https://custom.example/".to_string())]
        );
        let auto = build_sources(UpdateRoute::Auto, PROXY_PRESETS[1]);
        assert_eq!(auto[0], ReleaseSource::GitHub);
        assert_eq!(auto[1], ReleaseSource::Proxy(PROXY_PRESETS[1].to_string()));
        assert_eq!(auto[2], ReleaseSource::Proxy(PROXY_PRESETS[0].to_string()));
    }

    #[test]
    fn parses_manifest_and_enforces_https_and_channel() {
        let sha = "a".repeat(64);
        let manifest = serde_json::json!({
            "version": "0.2.0",
            "pub_date": "2026-12-30T12:00:00Z",
            "releases": [
                { "version": "0.2.0", "date": "2026-12-30", "notes": "### 新功能\n- 自动更新" }
            ],
            "platforms": {
                "windows-x86_64-nsis": {
                    "url": "https://github.com/okzkx/app-platform/releases/download/v0.2.0/app-platform_0.2.0_x64-setup.exe",
                    "sha256": sha,
                    "size": 12345678,
                    "filename": "app-platform_0.2.0_x64-setup.exe"
                }
            }
        });
        let offer = parse_manifest_offer(&manifest, "0.1.0", UpdateChannel::Stable, "GitHub", false)
            .unwrap()
            .unwrap();
        assert_eq!(offer.version, "0.2.0");
        assert_eq!(offer.expected_sha256.as_deref(), Some(sha.as_str()));
        assert_eq!(offer.releases.len(), 1);

        // 同版本返回 None
        assert!(
            parse_manifest_offer(&manifest, "0.2.0", UpdateChannel::Stable, "GitHub", false)
                .unwrap()
                .is_none()
        );

        // 稳定通道拒绝预发布版本
        let beta_manifest = serde_json::json!({
            "version": "0.3.0-beta.1",
            "platforms": {
                "windows-x86_64-nsis": {
                    "url": "https://github.com/okzkx/app-platform/releases/download/v0.3.0-beta.1/app-platform_0.3.0-beta.1_x64-setup.exe"
                }
            }
        });
        assert!(
            parse_manifest_offer(&beta_manifest, "0.2.0", UpdateChannel::Stable, "GitHub", false)
                .is_err()
        );
        assert!(
            parse_manifest_offer(&beta_manifest, "0.2.0", UpdateChannel::Beta, "GitHub", false)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn parses_sha256sums_correctly() {
        let h1 = "0123456789abcdef".repeat(4);
        let h2 = "fedcba9876543210".repeat(4);
        let raw = format!("{h1}  app-platform_0.2.0_x64-setup.exe\n{h2} *app-platform_0.2.0_x64.exe\n");
        let parsed = parse_sha256sums(&raw);
        assert_eq!(
            parsed.get("app-platform_0.2.0_x64-setup.exe").map(String::as_str),
            Some(h1.as_str())
        );
        assert_eq!(
            parsed.get("app-platform_0.2.0_x64.exe").map(String::as_str),
            Some(h2.as_str())
        );
    }
}
