//! 路径规范化安全工具、UTF-8 无 BOM 原子落盘与 `.bak` 自动自愈读取器。

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

/// 解析平台私有数据目录（默认 `%LOCALAPPDATA%\app-platform`，支持 `--state-dir` 测试隔离）。
pub fn resolve_app_data_dir(override_dir: Option<&Path>) -> Result<PathBuf> {
    let dir = match override_dir {
        Some(custom) => custom.to_path_buf(),
        None => dirs::data_local_dir()
            .context("无法获取系统 LocalAppData 目录")?
            .join("app-platform"),
    };
    fs::create_dir_all(&dir)
        .with_context(|| format!("创建应用私有数据目录失败：{}", dir.display()))?;
    Ok(dir)
}

/// 规范化路径文本：去除 Windows `\\?\` 扩展前缀与末尾冗余斜杠，统一反斜杠风格。
pub fn normalize_path_str(raw: impl AsRef<Path>) -> String {
    let mut s = raw.as_ref().to_string_lossy().trim().to_string();
    if let Some(stripped) = s.strip_prefix(r"\\?\UNC\") {
        s = format!(r"\\{stripped}");
    } else if let Some(stripped) = s.strip_prefix(r"\\?\") {
        s = stripped.to_string();
    }
    if cfg!(target_os = "windows") {
        s = s.replace('/', "\\");
        while s.len() > 3 && s.ends_with('\\') {
            s.pop();
        }
    } else {
        while s.len() > 1 && s.ends_with('/') {
            s.pop();
        }
    }
    s
}

/// 用于去重与跨启动源路径匹配的统一比较键（Windows 下不区分大小写且去 `\\?\`）。
pub fn path_compare_key(raw: impl AsRef<Path>) -> String {
    let norm = normalize_path_str(raw);
    if cfg!(target_os = "windows") {
        norm.to_ascii_lowercase()
    } else {
        norm
    }
}

/// 基于规范化路径生成稳定 16 位十六进制 ID（同一路径重扫/重加始终得到可预测 ID）。
pub fn make_stable_id(prefix: &str, seed: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(seed.as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("{prefix}_{hex}")
}

/// 安全越界拦截：校验目标路径经词法/规范化解析后严格位于 `base_dir` 内部，拒绝 `..` 越权跳出。
pub fn validate_path_within_dir(base_dir: &Path, candidate: &Path) -> Result<PathBuf> {
    let base_canon = fs::canonicalize(base_dir)
        .with_context(|| format!("基准目录不存在或不可访问：{}", base_dir.display()))?;

    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base_canon.join(candidate)
    };

    // 先做纯词法折叠拦截尚未创建的路径中的 `..` 逃逸
    let mut normalized = PathBuf::new();
    for comp in joined.components() {
        match comp {
            Component::ParentDir => {
                if !normalized.pop() {
                    bail!("路径越界拦截：禁止使用上级目录逃逸 {}", candidate.display());
                }
            }
            Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }

    let resolved = if normalized.exists() {
        fs::canonicalize(&normalized).unwrap_or(normalized)
    } else {
        normalized
    };

    let base_key = path_compare_key(&base_canon);
    let target_key = path_compare_key(&resolved);
    let sep = if cfg!(target_os = "windows") { '\\' } else { '/' };

    let inside = target_key == base_key
        || target_key
            .strip_prefix(&base_key)
            .is_some_and(|rest| rest.starts_with(sep));

    if !inside {
        bail!(
            "路径越界拦截：目标 {} 不在允许目录 {} 内",
            resolved.display(),
            base_canon.display()
        );
    }

    Ok(resolved)
}

/// 构造主文件对应的 `.bak` 备份路径。
pub fn backup_path_for(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".bak");
    PathBuf::from(os)
}

/// 原子写入 UTF-8 无 BOM 文件：写临时文件 -> 备份旧主文件至 `.bak` -> 替换主文件。
pub fn atomic_write_utf8(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("创建父目录失败：{}", parent.display()))?;
    }

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("state.json");
    let tmp_path = path.with_file_name(format!(".{file_name}.tmp.{pid}.{nanos}"));

    // 严格写 UTF-8 无 BOM
    let clean = content.strip_prefix('\u{feff}').unwrap_or(content);
    fs::write(&tmp_path, clean.as_bytes())
        .with_context(|| format!("写入临时文件失败：{}", tmp_path.display()))?;

    // 先保留旧版到 .bak（确保断电或写坏时自动回退恢复）
    if path.is_file() {
        let bak = backup_path_for(path);
        let _ = fs::copy(path, &bak);
    }

    // Windows 上 rename 覆盖已有目标前先安全替换
    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        if path.exists() {
            let _ = fs::remove_file(path);
            fs::rename(&tmp_path, path).with_context(|| {
                format!(
                    "原子替换目标文件失败（原错：{rename_err}）：{}",
                    path.display()
                )
            })?;
        } else {
            let _ = fs::remove_file(&tmp_path);
            return Err(rename_err)
                .with_context(|| format!("原子替换目标文件失败：{}", path.display()));
        }
    }

    Ok(())
}

#[derive(Debug, Clone)]
pub struct LoadOutcome<T> {
    pub data: T,
    pub recovered_from_backup: bool,
    pub used_default: bool,
}

/// 读取 JSON 配置：主文件损坏时自动从 `.bak` 恢复并重写主文件；两者均不存在时回退默认值。
pub fn read_json_with_bak_recovery<T: DeserializeOwned + Default>(
    path: &Path,
) -> Result<LoadOutcome<T>> {
    if path.is_file()
        && let Ok(raw) = fs::read_to_string(path)
    {
        let trimmed = raw.trim_start_matches('\u{feff}');
        if let Ok(parsed) = serde_json::from_str::<T>(trimmed) {
            return Ok(LoadOutcome {
                data: parsed,
                recovered_from_backup: false,
                used_default: false,
            });
        }
    }

    let bak = backup_path_for(path);
    if bak.is_file()
        && let Ok(raw) = fs::read_to_string(&bak)
    {
        let trimmed = raw.trim_start_matches('\u{feff}');
        if let Ok(parsed) = serde_json::from_str::<T>(trimmed) {
            let _ = atomic_write_utf8(path, trimmed);
            return Ok(LoadOutcome {
                data: parsed,
                recovered_from_backup: true,
                used_default: false,
            });
        }
    }

    Ok(LoadOutcome {
        data: T::default(),
        recovered_from_backup: false,
        used_default: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};
    use tempfile::TempDir;

    #[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    struct SampleDoc {
        value: String,
    }

    #[test]
    fn normalizes_windows_extended_prefix_and_case() {
        let p = r"\\?\F:\okzkx\bevy\target\release\ash_renderer.exe";
        let norm = normalize_path_str(p);
        assert_eq!(norm, r"F:\okzkx\bevy\target\release\ash_renderer.exe");
        assert_eq!(
            path_compare_key(p),
            path_compare_key(r"f:/okzkx/BEVY/target/release/ash_renderer.exe")
        );
    }

    #[test]
    fn atomic_write_creates_backup_and_recovers_on_corruption() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("registry.json");

        atomic_write_utf8(&file, r#"{"value":"v1"}"#).unwrap();
        atomic_write_utf8(&file, r#"{"value":"v2"}"#).unwrap();
        assert!(backup_path_for(&file).is_file());

        // 模拟主文件损坏
        fs::write(&file, "{broken json").unwrap();
        let outcome: LoadOutcome<SampleDoc> = read_json_with_bak_recovery(&file).unwrap();
        assert!(outcome.recovered_from_backup);
        assert_eq!(outcome.data.value, "v1");
    }

    #[test]
    fn blocks_path_traversal_outside_base_dir() {
        let tmp = TempDir::new().unwrap();
        let sub = tmp.path().join("safe");
        fs::create_dir_all(&sub).unwrap();
        let ok = validate_path_within_dir(&sub, Path::new("icons/app.png"));
        assert!(ok.is_ok());

        let escaped = validate_path_within_dir(&sub, Path::new("../../outside.txt"));
        assert!(escaped.is_err());
    }
}
