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

/// 只读提取应用根目录（及可选兜底目录）README 的一级标题（`# ...` 或 Setext `===`），
/// 自动剥离 YAML Frontmatter、HTML 注释、图片徽章/Markdown 链接与装饰标记。
pub fn extract_readme_title(root_path: &Path, fallback_root: Option<&Path>) -> Option<String> {
    let dto = read_app_readme(root_path, fallback_root);
    if !dto.found || dto.content.trim().is_empty() {
        return None;
    }
    extract_h1_from_readme_text(&dto.content, dto.is_plain_text)
}

/// 按统一命名口径推导应用显示名：优先 README 一级标题，无则取主 `.exe` 文件名（去后缀），
/// 两者均缺失时才回退传入标签或目录名。
pub fn resolve_preferred_app_name(
    root_path: &Path,
    fallback_root: Option<&Path>,
    primary_exe: Option<&Path>,
    fallback_label: Option<&str>,
) -> String {
    if let Some(name) = resolve_readme_or_exe_name(root_path, fallback_root, primary_exe) {
        return name;
    }
    if let Some(fb) = fallback_label.map(str::trim).filter(|s| !s.is_empty()) {
        return fb.to_string();
    }
    root_path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("App")
        .to_string()
}

/// 仅按「README 标题 → 主 `.exe` 文件名」两级规则解析应用名；两者皆无时返回 `None`（供已有清册安全自动升级）。
pub fn resolve_readme_or_exe_name(
    root_path: &Path,
    fallback_root: Option<&Path>,
    primary_exe: Option<&Path>,
) -> Option<String> {
    if let Some(title) = extract_readme_title(root_path, fallback_root) {
        return Some(title);
    }
    primary_exe
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        })
        .and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// 从 README 正文提取首个有效一级标题并清洗内联 Markdown 语法。
pub fn extract_h1_from_readme_text(content: &str, is_plain_text: bool) -> Option<String> {
    let text = content.strip_prefix('\u{feff}').unwrap_or(content);
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;

    // 跳过开头的空行
    while i < lines.len() && lines[i].trim().is_empty() {
        i += 1;
    }

    // 跳过开头可选 YAML Frontmatter (`--- ... ---`)
    if i < lines.len() && lines[i].trim() == "---" {
        let mut j = i + 1;
        while j < lines.len() {
            let t = lines[j].trim();
            if t == "---" || t == "..." {
                i = j + 1;
                break;
            }
            j += 1;
        }
    }

    if is_plain_text {
        for line in &lines[i..] {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                return clean_heading_text(trimmed);
            }
        }
        return None;
    }

    let mut in_fence = false;
    let mut in_html_comment = false;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if in_html_comment {
            if trimmed.contains("-->") {
                in_html_comment = false;
            }
            i += 1;
            continue;
        }
        if trimmed.starts_with("<!--") {
            if !trimmed.contains("-->") {
                in_html_comment = true;
            }
            i += 1;
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            i += 1;
            continue;
        }
        if in_fence || trimmed.is_empty() {
            i += 1;
            continue;
        }

        // ATX 一级标题：`# 标题`（严格不匹配 `##`）
        if let Some(rest) = trimmed.strip_prefix('#')
            && !rest.starts_with('#')
            && rest.starts_with([' ', '\t'])
        {
            let without_closing = rest.trim().trim_end_matches('#').trim();
            if let Some(cleaned) = clean_heading_text(without_closing) {
                return Some(cleaned);
            }
        }

        // Setext 一级标题：正文行 + `===`
        if i + 1 < lines.len() {
            let next_trim = lines[i + 1].trim();
            if next_trim.len() >= 3 && next_trim.chars().all(|c| c == '=')
                && let Some(cleaned) = clean_heading_text(trimmed)
            {
                return Some(cleaned);
            }
        }

        i += 1;
    }

    None
}

fn clean_heading_text(raw: &str) -> Option<String> {
    // 1. 剥离嵌套图片链接 [![alt](img)](url) -> alt，与普通图片 ![alt](img) -> alt，以及链接 [text](url) -> text
    let mut s = raw.to_string();
    s = unwrap_markdown_links_and_images(&s);
    // 2. 去掉内联 HTML 标签
    s = strip_html_tags(&s);
    // 3. 去掉行内反引号与星号强调（保留下划线，避免误伤 ash_renderer 等标识符）
    s = s.replace(['`', '*'], "");
    // 4. 合并多余空白并裁边
    let collapsed: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return None;
    }
    // 避免把超长整句标题直接塞进窄侧栏，按字符边界温和截断
    let capped: String = trimmed.chars().take(60).collect();
    Some(capped.trim().to_string())
}

fn unwrap_markdown_links_and_images(input: &str) -> String {
    let mut current = input.to_string();
    // 最多展开 3 层（足以处理 [![alt](img)](url)）
    for _ in 0..3 {
        let mut out = String::with_capacity(current.len());
        let bytes = current.as_bytes();
        let mut i = 0usize;
        let mut changed = false;
        while i < bytes.len() {
            let is_img = bytes[i] == b'!' && i + 1 < bytes.len() && bytes[i + 1] == b'[';
            let is_link = bytes[i] == b'[';
            if is_img || is_link {
                let open_bracket = if is_img { i + 1 } else { i };
                if let Some((label, after_paren)) =
                    find_markdown_bracket_paren(&current, open_bracket)
                {
                    out.push_str(label);
                    i = after_paren;
                    changed = true;
                    continue;
                }
            }
            let ch = current[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        current = out;
        if !changed {
            break;
        }
    }
    current
}

fn find_markdown_bracket_paren(s: &str, open_bracket: usize) -> Option<(&str, usize)> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = open_bracket;
    let mut close_bracket = None;
    while i < bytes.len() {
        match bytes[i] {
            b'[' => depth += 1,
            b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close_bracket = Some(i);
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let cb = close_bracket?;
    if cb + 1 >= bytes.len() || bytes[cb + 1] != b'(' {
        return None;
    }
    let mut p_depth = 0usize;
    let mut j = cb + 1;
    while j < bytes.len() {
        match bytes[j] {
            b'(' => p_depth += 1,
            b')' => {
                p_depth = p_depth.saturating_sub(1);
                if p_depth == 0 {
                    return Some((&s[open_bracket + 1..cb], j + 1));
                }
            }
            _ => {}
        }
        j += 1;
    }
    None
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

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

    #[test]
    fn extracts_readme_h1_title_and_falls_back_to_exe_stem() {
        let tmp = TempDir::new().unwrap();
        let app1 = tmp.path().join("projects-mgr");
        fs::create_dir_all(&app1).unwrap();
        fs::write(app1.join("README.md"), "\u{feff}# 开发平台\n\n> 简介").unwrap();
        assert_eq!(extract_readme_title(&app1, None).as_deref(), Some("开发平台"));
        assert_eq!(
            resolve_preferred_app_name(&app1, None, Some(Path::new("projects-mgr.exe")), Some("fallback")),
            "开发平台"
        );

        // 嵌套图片徽章标题与 YAML Frontmatter
        let badge_md = "---\ntitle: ignore\n---\n\n# [![Bevy](https://bevy.org/logo.svg)](https://bevy.org)\n";
        assert_eq!(extract_h1_from_readme_text(badge_md, false).as_deref(), Some("Bevy"));

        // 无 README 时优先取主 exe 文件名而非英文目录名
        let app2 = tmp.path().join("some-english-folder");
        fs::create_dir_all(&app2).unwrap();
        let exe2 = app2.join("ash_renderer.exe");
        fs::write(&exe2, b"MZ").unwrap();
        assert_eq!(
            resolve_preferred_app_name(&app2, None, Some(&exe2), Some("some-english-folder")),
            "ash_renderer"
        );
    }
}
