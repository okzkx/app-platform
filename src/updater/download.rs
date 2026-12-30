//! 支持 HTTP Range / If-Range / 尾部重叠校验的断点续传下载器与 SHA-256 完整性校验（参考 Argus `partial.rs`）。

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ureq::Agent;

use crate::updater::sources::describe_ureq_error;

/// 安装包安全体积上限（256 MiB），在开始读取前及流式读取期间强制校验。
pub const MAX_INSTALLER_BYTES: u64 = 256 * 1024 * 1024;
const PART_HEADER_LIMIT: u64 = 4096;
const OVERLAP_BYTES: usize = 16 * 1024;
const CHUNK_SIZE: usize = 32 * 1024;
const PROGRESS_THROTTLE: Duration = Duration::from_millis(180);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartHeader {
    offer_key: String,
    total: Option<u64>,
    source_key: String,
    etag: Option<String>,
}

/// 下载任务输入参数。
pub struct DownloadRequest<'a> {
    pub url: &'a str,
    pub offer_key: &'a str,
    pub part_path: &'a Path,
    pub expected_sha256: Option<&'a str>,
    pub auth_token: Option<&'a str>,
    pub accept_octet_stream: bool,
    pub cancel: &'a AtomicBool,
}

/// 完成下载并校验通过的产物结果。
#[derive(Debug, Clone)]
pub struct DownloadOutput {
    pub bytes: Vec<u8>,
    pub sha256: String,
    pub resumed: bool,
}

#[derive(Debug)]
pub enum DownloadError {
    Cancelled,
    ChecksumMismatch { expected: String, actual: String },
    Failed(String),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "下载已取消"),
            Self::ChecksumMismatch { expected, actual } => {
                write!(f, "安装包 SHA-256 校验失败（期望 {expected}，实际 {actual}）")
            }
            Self::Failed(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for DownloadError {}

/// 计算字节切片的 64 位小写十六进制 SHA-256 摘要。
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// 流式计算本地文件的 64 位小写十六进制 SHA-256 摘要。
pub fn sha256_file_hex(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("读取文件失败：{}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

fn is_valid_strong_etag(raw: &str) -> bool {
    raw.len() <= 256
        && raw.starts_with('"')
        && raw.ends_with('"')
        && raw.len() >= 2
        && raw[1..raw.len() - 1]
            .bytes()
            .all(|c| c == b'!' || (0x23..=0x7e).contains(&c))
}

struct PartialCheckpoint {
    path: PathBuf,
    header: PartHeader,
    bytes: Vec<u8>,
}

impl PartialCheckpoint {
    fn open(path: &Path, offer_key: &str) -> Self {
        if let Some((header, bytes)) = Self::read_existing(path, offer_key) {
            return Self {
                path: path.to_path_buf(),
                header,
                bytes,
            };
        }
        let cp = Self {
            path: path.to_path_buf(),
            header: PartHeader {
                offer_key: offer_key.to_string(),
                ..Default::default()
            },
            bytes: Vec::new(),
        };
        cp.clear_disk();
        cp
    }

    fn read_existing(path: &Path, offer_key: &str) -> Option<(PartHeader, Vec<u8>)> {
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > PART_HEADER_LIMIT + MAX_INSTALLER_BYTES {
            return None;
        }
        let mut reader = BufReader::new(File::open(path).ok()?);
        let mut line = Vec::new();
        Read::by_ref(&mut reader)
            .take(PART_HEADER_LIMIT)
            .read_until(b'\n', &mut line)
            .ok()?;
        if !line.ends_with(b"\n") {
            return None;
        }
        let header: PartHeader = serde_json::from_slice(&line).ok()?;
        if header.offer_key != offer_key {
            return None;
        }
        if header.total.is_some_and(|t| t > MAX_INSTALLER_BYTES) {
            return None;
        }
        if header
            .etag
            .as_deref()
            .is_some_and(|v| !is_valid_strong_etag(v))
        {
            return None;
        }
        let mut bytes = Vec::new();
        reader
            .take(MAX_INSTALLER_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.is_empty()
            || bytes.len() as u64 > MAX_INSTALLER_BYTES
            || header.total.is_some_and(|t| t < bytes.len() as u64)
        {
            return None;
        }
        Some((header, bytes))
    }

    fn is_complete(&self) -> bool {
        !self.bytes.is_empty() && self.header.total == Some(self.bytes.len() as u64)
    }

    fn clear_all(&mut self) {
        self.bytes.clear();
        self.header.total = None;
        self.header.etag = None;
        self.header.source_key.clear();
        self.clear_disk();
    }

    fn clear_disk(&self) {
        let _ = fs::remove_file(&self.path);
    }

    /// 原子重写检查点文件头与已有前缀，并返回用于流式追加的文件句柄。
    fn rewrite_and_open_append(&self) -> Option<File> {
        let parent = self.path.parent()?;
        fs::create_dir_all(parent).ok()?;
        let tmp = self.path.with_extension("part.tmp");
        {
            let mut f = File::create(&tmp).ok()?;
            let hdr = serde_json::to_vec(&self.header).ok()?;
            f.write_all(&hdr).ok()?;
            f.write_all(b"\n").ok()?;
            f.write_all(&self.bytes).ok()?;
            f.flush().ok()?;
        }
        if fs::rename(&tmp, &self.path).is_err() {
            let _ = fs::remove_file(&self.path);
            fs::rename(&tmp, &self.path).ok()?;
        }
        OpenOptions::new().append(true).open(&self.path).ok()
    }
}

fn parse_content_range(raw: &str) -> Option<(u64, u64, u64)> {
    let rest = raw.trim().strip_prefix("bytes ")?;
    let (range_part, total_part) = rest.split_once('/')?;
    let (start_s, end_s) = range_part.split_once('-')?;
    let start = start_s.parse::<u64>().ok()?;
    let end = end_s.parse::<u64>().ok()?;
    let total = total_part.parse::<u64>().ok()?;
    if start > end || end >= total {
        return None;
    }
    Some((start, end, total))
}

/// 执行带断点续传、取消响应与 SHA-256 校验的安装包流式下载。
pub fn download_with_resume<F>(
    agent: &Agent,
    req: &DownloadRequest<'_>,
    mut on_progress: F,
) -> std::result::Result<DownloadOutput, DownloadError>
where
    F: FnMut(u64, Option<u64>),
{
    let mut part = PartialCheckpoint::open(req.part_path, req.offer_key);

    // 若上次中断恰好已下完完整字节且通过校验，直接复用免重下
    if part.is_complete() {
        let actual = sha256_hex(&part.bytes);
        if req.expected_sha256.is_none_or(|exp| exp == actual) {
            let bytes = std::mem::take(&mut part.bytes);
            part.clear_disk();
            return Ok(DownloadOutput {
                bytes,
                sha256: actual,
                resumed: true,
            });
        }
        part.clear_all();
    }

    let source_key = sha256_hex(req.url.as_bytes());
    let mut restarted = false;

    loop {
        if req.cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }

        let existing_len = part.bytes.len();
        let same_source_etag = if existing_len > 0 && part.header.source_key == source_key {
            part.header.etag.clone()
        } else {
            None
        };

        // 跨线路续传无相同 ETag 时回退 16 KiB 重叠区做字节比对，防切源拼接损坏
        let range_start = if existing_len == 0 {
            0usize
        } else if same_source_etag.is_some() {
            existing_len
        } else {
            existing_len.saturating_sub(OVERLAP_BYTES.min(existing_len.div_ceil(2)))
        };

        let mut http_req = agent
            .get(req.url)
            .header("Accept-Encoding", "identity");
        if req.accept_octet_stream {
            http_req = http_req.header("Accept", "application/octet-stream");
            http_req = http_req.header("X-GitHub-Api-Version", "2022-11-28");
        }
        if let Some(tok) = req.auth_token {
            http_req = http_req.header("Authorization", &format!("Bearer {tok}"));
        }
        if range_start > 0 {
            http_req = http_req.header("Range", &format!("bytes={range_start}-"));
            if let Some(tag) = &same_source_etag {
                http_req = http_req.header("If-Range", tag);
            }
        }

        let resp = http_req
            .call()
            .map_err(|e| DownloadError::Failed(describe_ureq_error(&e)))?;
        let status = resp.status().as_u16();

        if status == 416 && existing_len > 0 && !restarted {
            part.clear_all();
            restarted = true;
            continue;
        }
        if status != 200 && status != 206 {
            return Err(DownloadError::Failed(format!(
                "安装包下载返回异常状态码 HTTP {status}"
            )));
        }

        let content_length = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());
        let resp_etag = resp
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .filter(|s| is_valid_strong_etag(s))
            .map(str::to_string);

        let (resumed, total) = if status == 206 && range_start > 0 {
            let range_hdr = resp
                .headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range);
            let Some((srv_start, srv_end, srv_total)) = range_hdr else {
                if !restarted {
                    part.clear_all();
                    restarted = true;
                    continue;
                }
                return Err(DownloadError::Failed("服务器返回了无效的 Content-Range 头".to_string()));
            };
            let bad_range = srv_start != range_start as u64
                || srv_total <= existing_len as u64
                || srv_total > MAX_INSTALLER_BYTES
                || srv_end != srv_total - 1
                || part.header.total.is_some_and(|t| t != srv_total);
            if bad_range {
                if !restarted {
                    part.clear_all();
                    restarted = true;
                    continue;
                }
                return Err(DownloadError::Failed("断点续传分段校验不一致".to_string()));
            }
            (true, Some(srv_total))
        } else {
            if content_length.is_some_and(|len| len > MAX_INSTALLER_BYTES || len == 0) {
                return Err(DownloadError::Failed("远端安装包体积超出安全限制".to_string()));
            }
            part.bytes.clear();
            (false, content_length)
        };

        part.header.total = total;
        part.header.source_key = source_key.clone();
        part.header.etag = resp_etag;

        let mut append_file = part.rewrite_and_open_append();
        let mut cursor = if resumed { range_start } else { 0usize };
        let limit = total.unwrap_or(MAX_INSTALLER_BYTES) as usize;
        let mut reader = resp.into_body().into_reader();
        let mut buf = [0u8; CHUNK_SIZE];
        let mut last_report = Instant::now() - PROGRESS_THROTTLE;
        on_progress(part.bytes.len() as u64, total);

        let stream_res: std::result::Result<(), DownloadError> = loop {
            if req.cancel.load(Ordering::Relaxed) {
                break Err(DownloadError::Cancelled);
            }
            match reader.read(&mut buf) {
                Ok(0) => {
                    if part.bytes.is_empty()
                        || total.is_some_and(|t| part.bytes.len() as u64 != t)
                    {
                        break Err(DownloadError::Failed("下载连接意外中断，未接收完整文件".to_string()));
                    }
                    break Ok(());
                }
                Ok(n) => {
                    let chunk = &buf[..n];
                    if chunk.len() > limit.saturating_sub(cursor) {
                        break Err(DownloadError::Failed("下载体积超出预期上限".to_string()));
                    }
                    let overlap = part.bytes.len().saturating_sub(cursor).min(chunk.len());
                    if overlap > 0 && part.bytes[cursor..cursor + overlap] != chunk[..overlap] {
                        break Err(DownloadError::Failed("续传重叠区校验不一致".to_string()));
                    }
                    let tail = &chunk[overlap..];
                    part.bytes.extend_from_slice(tail);
                    cursor += chunk.len();
                    if !tail.is_empty()
                        && let Some(file) = append_file.as_mut()
                        && file.write_all(tail).is_err()
                    {
                        append_file = None;
                    }
                    if last_report.elapsed() >= PROGRESS_THROTTLE {
                        last_report = Instant::now();
                        on_progress(part.bytes.len() as u64, total);
                    }
                }
                Err(e) => {
                    break Err(DownloadError::Failed(format!("读取安装包数据流失败：{e}")));
                }
            }
        };

        drop(append_file);

        if let Err(err) = stream_res {
            if matches!(err, DownloadError::Cancelled) {
                return Err(err);
            }
            if resumed && !restarted {
                part.clear_all();
                restarted = true;
                continue;
            }
            return Err(err);
        }

        on_progress(part.bytes.len() as u64, total);

        let actual_sha = sha256_hex(&part.bytes);
        if let Some(expected) = req.expected_sha256
            && expected != actual_sha
        {
            part.clear_all();
            // 续传前缀损坏时自动干净重下一次，避免误杀健康远端包
            if resumed && !restarted {
                restarted = true;
                continue;
            }
            return Err(DownloadError::ChecksumMismatch {
                expected: expected.to_string(),
                actual: actual_sha,
            });
        }

        let bytes = std::mem::take(&mut part.bytes);
        part.clear_disk();
        return Ok(DownloadOutput {
            bytes,
            sha256: actual_sha,
            resumed,
        });
    }
}

/// 原子写入安装包缓存文件（先写 `.partial` 再重命名，防半截文件污染）。
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("创建更新缓存目录失败：{}", parent.display()))?;
    }
    let tmp = path.with_extension("partial");
    fs::write(&tmp, bytes).with_context(|| format!("写入临时缓存失败：{}", tmp.display()))?;
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path).with_context(|| format!("落盘更新文件失败：{}", path.display()))?;
    }
    Ok(())
}

/// 校验本地已缓存安装包存在且 SHA-256 匹配预期。
pub fn verify_cached_file(path: &Path, expected_sha256: Option<&str>) -> Result<u64> {
    let meta = fs::metadata(path).with_context(|| format!("找不到缓存安装包：{}", path.display()))?;
    if !meta.is_file() || meta.len() == 0 {
        bail!("缓存安装包无效或为空文件");
    }
    if let Some(expected) = expected_sha256 {
        let actual = sha256_file_hex(path)?;
        if actual != expected.to_ascii_lowercase() {
            bail!("缓存安装包校验和不匹配，文件可能已被修改");
        }
    }
    Ok(meta.len())
}
