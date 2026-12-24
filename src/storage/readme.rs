//! 应用目录 README 文档与同目录本地图片只读安全读取器（零写入、强越界防护、UTF-8 边界截断）。

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result, bail};
use base64::Engine as _;

use crate::model::{AppReadmeAssetDto, AppReadmeDto};
use crate::storage::atomic::{normalize_path_str, path_compare_key, validate_path_within_dir};

/// 单个 README 最大读取字节数（512 KiB，防止超大文本拖慢渲染）。
pub const MAX_README_BYTES: usize = 512 * 1024;
/// 单个内联图片最大字节数（4 MiB）。
pub const MAX_README_ASSET_BYTES: usize = 4 * 1024 * 1024;

/// 按优先级只读查找并读取应用根目录（及可选兜底根目录）下的 README 文档。
pub fn read_app_readme(root_path: &Path, fallback_root: Option<&Path>) -> AppReadmeDto {
    let primary_dir = resolve_base_dir(root_path);
    if let Some(found) = primary_dir.as_deref().and_then(find_best_readme_in_dir) {
        return load_readme_file(&found);
    }

    if let Some(fb) = fallback_root.and_then(resolve_base_dir) {
        let same = primary_dir
            .as_deref()
            .is_some_and(|p| path_compare_key(p) == path_compare_key(&fb));
        if !same && let Some(found) = find_best_readme_in_dir(&fb) {
            return load_readme_file(&found);
        }
    }

    AppReadmeDto::default()
}

/// 只读加载 README 中引用的本地相对图片，转为 `data:<mime>;base64,...`。
///
/// 安全红线：
/// 1. 拒绝外链、协议串与绝对路径；
/// 2. 经 `validate_path_within_dir` 严格校验解析路径位于应用根目录内部，拦截 `..` 穿越；
/// 3. 仅允许白名单常见图片扩展名且体积不超过 `MAX_README_ASSET_BYTES`。
pub fn read_app_readme_asset(
    root_path: &Path,
    fallback_root: Option<&Path>,
    relative_src: &str,
) -> Result<AppReadmeAssetDto> {
    let trimmed = relative_src.trim();
    if trimmed.is_empty() {
        return Ok(AppReadmeAssetDto::default());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("data:")
        || lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("mailto:")
        || lower.starts_with("file:")
    {
        bail!("安全拦截：不允许通过本地图片接口加载外部协议地址");
    }

    // 剥离 query 与 fragment 并解码常见 URL 转义（如空格 %20）
    let clean_raw = trimmed
        .split('#')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .trim();
    let decoded = percent_decode_utf8(clean_raw);
    let rel_clean = decoded.trim_start_matches("./").trim_start_matches(".\\");
    if rel_clean.is_empty() {
        return Ok(AppReadmeAssetDto::default());
    }
    let rel_path = Path::new(rel_clean);
    if rel_path.is_absolute()
        || rel_clean.starts_with('/')
        || rel_clean.starts_with('\\')
        || (rel_clean.len() >= 2 && rel_clean.as_bytes()[1] == b':')
    {
        bail!("安全拦截：README 图片仅允许使用应用目录内相对路径");
    }

    let Some(mime) = image_mime_from_path(rel_path) else {
        bail!("不支持的图片格式：{rel_clean}");
    };

    let mut allowed_dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = resolve_base_dir(root_path) {
        allowed_dirs.push(d);
    }
    if let Some(d) = fallback_root.and_then(resolve_base_dir)
        && !allowed_dirs
            .iter()
            .any(|x| path_compare_key(x) == path_compare_key(&d))
    {
        allowed_dirs.push(d);
    }
    if allowed_dirs.is_empty() {
        return Ok(AppReadmeAssetDto::default());
    }

    let mut resolved_file: Option<PathBuf> = None;
    let mut last_err: Option<anyhow::Error> = None;
    for base in &allowed_dirs {
        match validate_path_within_dir(base, rel_path) {
            Ok(p) if p.is_file() => {
                resolved_file = Some(p);
                break;
            }
            Ok(_) => {}
            Err(e) => {
                last_err = Some(e);
            }
        }
    }

    let Some(target) = resolved_file else {
        if let Some(err) = last_err {
            return Err(err);
        }
        return Ok(AppReadmeAssetDto::default());
    };

    let meta = fs::metadata(&target)
        .with_context(|| format!("读取图片元数据失败：{}", target.display()))?;
    if meta.len() as usize > MAX_README_ASSET_BYTES {
        bail!("图片体积超过上限（最大 4 MB）：{}", target.display());
    }

    let bytes =
        fs::read(&target).with_context(|| format!("读取图片文件失败：{}", target.display()))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(AppReadmeAssetDto {
        found: true,
        mime: mime.to_string(),
        data_url: format!("data:{mime};base64,{b64}"),
    })
}

fn resolve_base_dir(raw: &Path) -> Option<PathBuf> {
    if raw.as_os_str().is_empty() {
        return None;
    }
    if raw.is_dir() {
        return Some(raw.to_path_buf());
    }
    if raw.is_file() {
        return raw.parent().map(Path::to_path_buf);
    }
    None
}

fn find_best_readme_in_dir(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<(u32, String, PathBuf)> = None;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let score = readme_priority(&name);
        if score == 0 {
            continue;
        }
        let lower_name = name.to_ascii_lowercase();
        let replace = match &best {
            None => true,
            Some((best_score, best_name, _)) => {
                score > *best_score || (score == *best_score && lower_name < *best_name)
            }
        };
        if replace {
            best = Some((score, lower_name, path));
        }
    }

    best.map(|(_, _, p)| p)
}

fn readme_priority(file_name: &str) -> u32 {
    let lower = file_name.to_ascii_lowercase();
    match lower.as_str() {
        "readme.md" => 100,
        "readme.zh-cn.md" | "readme.zh.md" | "readme_zh.md" | "readme_cn.md" | "readme-zh.md" => {
            95
        }
        "readme.markdown" | "readme.mdx" => 90,
        "readme.txt" | "readme" => 70,
        _ => {
            if !lower.starts_with("readme") {
                return 0;
            }
            if lower.ends_with(".md") || lower.ends_with(".markdown") || lower.ends_with(".mdx") {
                85
            } else if lower.ends_with(".txt") {
                60
            } else {
                0
            }
        }
    }
}

fn load_readme_file(path: &Path) -> AppReadmeDto {
    let Ok(mut file) = File::open(path) else {
        return AppReadmeDto::default();
    };

    let mut buf = Vec::new();
    let limit = (MAX_README_BYTES + 1) as u64;
    if file.by_ref().take(limit).read_to_end(&mut buf).is_err() {
        return AppReadmeDto::default();
    }

    let truncated = buf.len() > MAX_README_BYTES;
    if truncated {
        buf.truncate(MAX_README_BYTES);
        trim_incomplete_utf8_tail(&mut buf);
    }

    let raw_text = String::from_utf8_lossy(&buf);
    let content = raw_text
        .strip_prefix('\u{feff}')
        .unwrap_or(&raw_text)
        .to_string();

    let modified_at = fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string);
    let lower_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let is_plain_text = !matches!(lower_ext.as_str(), "md" | "markdown" | "mdx");

    AppReadmeDto {
        found: true,
        file_name,
        file_path: Some(normalize_path_str(path)),
        content,
        truncated,
        modified_at,
        is_plain_text,
    }
}

/// 在按字节截断后裁掉末尾不完整的 UTF-8 多字节字符，防止出现损坏字符。
fn trim_incomplete_utf8_tail(buf: &mut Vec<u8>) {
    let len = buf.len();
    if len == 0 {
        return;
    }
    // 最多向前跳过 3 个 UTF-8 续字节（10xxxxxx），定位最后一个字符的首字节
    let mut start = len - 1;
    let mut back = 0;
    while back < 3 && start > 0 && (buf[start] & 0xC0) == 0x80 {
        start -= 1;
        back += 1;
    }
    if let Err(err) = std::str::from_utf8(&buf[start..])
        && err.error_len().is_none()
    {
        buf.truncate(start);
    }
}

fn image_mime_from_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "svg" => Some("image/svg+xml"),
        "ico" => Some("image/x-icon"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn picks_readme_md_with_priority_and_strips_bom() {
        let tmp = TempDir::new().unwrap();
        fs::write(tmp.path().join("README.txt"), "plain text").unwrap();
        fs::write(tmp.path().join("README.md"), "\u{feff}# 标题\n\n介绍正文").unwrap();

        let dto = read_app_readme(tmp.path(), None);
        assert!(dto.found);
        assert_eq!(dto.file_name.as_deref(), Some("README.md"));
        assert!(!dto.is_plain_text);
        assert!(!dto.truncated);
        assert_eq!(dto.content, "# 标题\n\n介绍正文");
    }

    #[test]
    fn falls_back_to_plugin_root_and_plain_text_readme() {
        let empty = TempDir::new().unwrap();
        let plugin = TempDir::new().unwrap();
        fs::write(plugin.path().join("README.txt"), "纯文本说明").unwrap();

        let dto = read_app_readme(empty.path(), Some(plugin.path()));
        assert!(dto.found);
        assert_eq!(dto.file_name.as_deref(), Some("README.txt"));
        assert!(dto.is_plain_text);
        assert_eq!(dto.content, "纯文本说明");
    }

    #[test]
    fn returns_not_found_when_directory_has_no_readme() {
        let tmp = TempDir::new().unwrap();
        fs::write(tmp.path().join("notes.md"), "not a readme").unwrap();

        let dto = read_app_readme(tmp.path(), None);
        assert!(!dto.found);
        assert!(dto.content.is_empty());
    }

    #[test]
    fn truncates_oversized_readme_at_utf8_boundary() {
        let tmp = TempDir::new().unwrap();
        // 每个汉字占 3 字节，构造超过 512 KiB 的文档验证不切裂多字节字符
        let big = "中".repeat(MAX_README_BYTES / 3 + 200);
        fs::write(tmp.path().join("README.md"), &big).unwrap();

        let dto = read_app_readme(tmp.path(), None);
        assert!(dto.found);
        assert!(dto.truncated);
        assert!(dto.content.len() <= MAX_README_BYTES);
        assert!(!dto.content.contains('\u{fffd}'));
    }

    #[test]
    fn loads_relative_image_asset_and_blocks_traversal() {
        let tmp = TempDir::new().unwrap();
        let app_dir = tmp.path().join("my-app");
        let assets_dir = app_dir.join("assets");
        fs::create_dir_all(&assets_dir).unwrap();
        // 最小 PNG 头样例
        let png_bytes = [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        fs::write(assets_dir.join("preview shot.png"), png_bytes).unwrap();
        fs::write(tmp.path().join("secret.png"), png_bytes).unwrap();

        let ok = read_app_readme_asset(&app_dir, None, "./assets/preview%20shot.png?v=1").unwrap();
        assert!(ok.found);
        assert_eq!(ok.mime, "image/png");
        assert!(ok.data_url.starts_with("data:image/png;base64,"));

        // 越界目录穿越必须被安全拦截
        let err = read_app_readme_asset(&app_dir, None, "../secret.png").unwrap_err();
        assert!(err.to_string().contains("越界"));

        // 外链与非法格式必须拒绝
        assert!(read_app_readme_asset(&app_dir, None, "https://example.com/a.png").is_err());
        assert!(read_app_readme_asset(&app_dir, None, "./assets/run.exe").is_err());
    }
}
