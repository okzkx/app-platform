//! 应用智能探测引擎：
//! - 优先读取项目根目录 `app-platform.toml` 声明式清单（文本驱动单源真相，零框架猜测）；
//! - 未提供清单时兼容既有回退探测（MCP / Tauri / 源码 EXE / 普通桌面软件 `.exe` 与 `.lnk`），严禁向目标目录写入私有文件。

pub mod desktop_exe;
pub mod freshness;
pub mod manifest;
pub mod source_exe;
pub mod tauri_detect;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::model::{AppEntry, AppKind, DetectedAppCandidate, LaunchProfile};
use crate::storage::{
    make_stable_id, normalize_path_str, path_compare_key, resolve_preferred_app_name,
};

/// 对单个用户选定路径（目录、`.exe` 或 `.lnk` 快捷方式）执行智能识别。
pub fn detect_path(
    raw_path: &Path,
    existing_keys: &HashSet<String>,
) -> Result<DetectedAppCandidate> {
    let resolved = resolve_input_path(raw_path)?;
    if !resolved.exists() {
        bail!("目标路径不存在：{}", resolved.display());
    }

    if resolved.is_file() {
        return detect_file(&resolved, existing_keys);
    }

    detect_directory(&resolved, existing_keys)
}

/// 批量扫描父目录下的直接子目录，筛选出真实可聚合的应用（自动跳过隐藏目录与构建缓存）。
pub fn scan_parent_directory(
    parent_dir: &Path,
    existing_keys: &HashSet<String>,
) -> Result<Vec<DetectedAppCandidate>> {
    if !parent_dir.is_dir() {
        bail!("扫描目标不是有效目录：{}", parent_dir.display());
    }

    let mut out = Vec::new();
    let entries = fs::read_dir(parent_dir)
        .with_context(|| format!("读取目录失败：{}", parent_dir.display()))?;

    for item in entries.flatten() {
        let path = item.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if should_skip_scan_dir(name) {
            continue;
        }
        if let Ok(candidate) = detect_directory(&path, existing_keys) {
            out.push(candidate);
        }
    }

    out.sort_by(|a, b| {
        kind_sort_rank(a.kind)
            .cmp(&kind_sort_rank(b.kind))
            .then_with(|| a.suggested_name.to_lowercase().cmp(&b.suggested_name.to_lowercase()))
    });
    Ok(out)
}

/// 将探测候选转换为可持久化入册的 `AppEntry`。
pub fn candidate_to_entry(candidate: &DetectedAppCandidate, group: Option<&str>) -> AppEntry {
    let root_norm = normalize_path_str(&candidate.root_path);
    let entry_norm = normalize_path_str(&candidate.entry_path);
    let id = make_stable_id(
        "app",
        &format!("{}|{}", path_compare_key(&root_norm), path_compare_key(&entry_norm)),
    );

    let default_exe = if candidate.kind == AppKind::TauriMcp {
        candidate
            .mcp
            .as_ref()
            .and_then(|m| m.standalone_exe.clone())
            .unwrap_or_default()
    } else {
        entry_norm.clone()
    };

    let mut profiles = candidate.profiles.clone();
    if profiles.is_empty() && !default_exe.is_empty() && default_exe.to_ascii_lowercase().ends_with(".exe") {
        let work_dir = if candidate.kind == AppKind::SourceExe || candidate.kind == AppKind::TauriSource {
            Some(root_norm.clone())
        } else {
            Path::new(&default_exe).parent().map(normalize_path_str)
        };
        profiles.push(LaunchProfile {
            id: "default".to_string(),
            name: if candidate.kind == AppKind::SourceExe {
                "Release 默认".to_string()
            } else {
                "默认启动".to_string()
            },
            exe_path: default_exe,
            args: Vec::new(),
            working_dir: work_dir,
            env: Default::default(),
            hide_console: false,
            ready_url: None,
            open_mode: Default::default(),
            links: Vec::new(),
        });
    }

    let auto_group = group
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .or_else(|| candidate.group.as_deref().map(str::trim).filter(|g| !g.is_empty()))
        .unwrap_or(match candidate.kind {
            AppKind::SourceExe | AppKind::TauriSource => "源码工程",
            AppKind::TauriMcp => "效率插件",
            AppKind::LocalService => "本地服务",
            AppKind::DesktopExe => "桌面工具",
        });

    AppEntry {
        id,
        name: candidate.suggested_name.clone(),
        original_name: candidate.suggested_name.clone(),
        kind: candidate.kind,
        root_path: root_norm,
        entry_path: entry_norm,
        candidate_exes: candidate.candidate_exes.clone(),
        active_profile_id: profiles.first().map(|p| p.id.clone()),
        profiles,
        build_config: candidate.build_config.clone(),
        mcp: candidate.mcp.clone(),
        pe_meta: candidate.pe_meta.clone(),
        group: auto_group.to_string(),
        tags: Vec::new(),
        note: String::new(),
        pinned: false,
        added_at: chrono::Utc::now().timestamp(),
        last_launched_at: None,
        last_opened_at: None,
        manifest_path: candidate.manifest_path.clone(),
        tech: candidate.tech.clone(),
        verified_artifact_sigs: Default::default(),
    }
}

fn kind_sort_rank(kind: AppKind) -> u8 {
    match kind {
        AppKind::TauriMcp => 0,
        AppKind::LocalService => 1,
        AppKind::SourceExe => 2,
        AppKind::TauriSource => 3,
        AppKind::DesktopExe => 4,
    }
}

fn should_skip_scan_dir(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with('.')
        || matches!(
            lower.as_str(),
            "node_modules" | "target" | "dist" | "build" | "__pycache__" | "$recycle.bin"
                | "system volume information"
        )
}

fn resolve_input_path(raw: &Path) -> Result<PathBuf> {
    let trimmed = raw.to_string_lossy().trim().trim_matches('"').to_string();
    if trimmed.is_empty() {
        bail!("路径不能为空");
    }
    let path = PathBuf::from(&trimmed);
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        && let Some(target) = desktop_exe::resolve_lnk_target(&path)
    {
        return Ok(target);
    }
    Ok(path)
}

fn detect_file(
    file_path: &Path,
    existing_keys: &HashSet<String>,
) -> Result<DetectedAppCandidate> {
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    if !ext.eq_ignore_ascii_case("exe") {
        bail!("仅支持选择文件夹、.exe 可执行文件或 .lnk 快捷方式");
    }

    let norm_exe = normalize_path_str(file_path);
    let parent_dir = file_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    // 若所选 .exe 位于 Cargo/CMake 构建产物目录下，仍归类为源码 EXE 并保留用户显式挑选的目标
    if let Some(source_root) = find_enclosing_source_root(file_path) {
        let root_norm = normalize_path_str(&source_root);
        let suggested = resolve_preferred_app_name(&source_root, None, Some(file_path), None);
        let all_exes = source_exe::discover_source_exes(&source_root);
        let mut candidate_exes = vec![norm_exe.clone()];
        for exe in all_exes {
            if !candidate_exes
                .iter()
                .any(|c| path_compare_key(c) == path_compare_key(&exe))
            {
                candidate_exes.push(exe);
            }
        }
        let already = is_already_added(existing_keys, &root_norm, &norm_exe);
        return Ok(DetectedAppCandidate {
            suggested_name: suggested,
            kind: AppKind::SourceExe,
            root_path: root_norm,
            entry_path: norm_exe,
            candidate_exes,
            profiles: Vec::new(),
            build_config: source_exe::infer_build_config(&source_root, file_path),
            mcp: None,
            pe_meta: Default::default(),
            manifest_path: None,
            tech: None,
            group: None,
            reason: "已选定源码工程内的可执行产物".to_string(),
            already_added: already,
        });
    }

    let root_norm = normalize_path_str(&parent_dir);
    let stem = resolve_preferred_app_name(&parent_dir, None, Some(file_path), None);
    let mut candidate_exes = vec![norm_exe.clone()];
    for extra in desktop_exe::scan_desktop_exes(&parent_dir) {
        if !candidate_exes
            .iter()
            .any(|c| path_compare_key(c) == path_compare_key(&extra))
        {
            candidate_exes.push(extra);
        }
    }
    let already = is_already_added(existing_keys, &root_norm, &norm_exe);

    Ok(DetectedAppCandidate {
        suggested_name: stem,
        kind: AppKind::DesktopExe,
        root_path: root_norm,
        entry_path: norm_exe,
        candidate_exes,
        profiles: Vec::new(),
        build_config: None,
        mcp: None,
        pe_meta: Default::default(),
        manifest_path: None,
        tech: None,
        group: None,
        reason: "直接选定 Windows 可执行程序".to_string(),
        already_added: already,
    })
}

fn find_enclosing_source_root(exe_path: &Path) -> Option<PathBuf> {
    let mut cur = exe_path.parent()?;
    for _ in 0..4 {
        if cur.join("Cargo.toml").is_file() || cur.join("CMakeLists.txt").is_file() {
            return Some(cur.to_path_buf());
        }
        cur = cur.parent()?;
    }
    None
}

fn detect_directory(
    dir: &Path,
    existing_keys: &HashSet<String>,
) -> Result<DetectedAppCandidate> {
    let root_norm = normalize_path_str(dir);

    // 0. 最高优先级：文本驱动 `app-platform.toml` 声明式清单（零框架猜测）
    if let Some(mut cand) = manifest::detect_from_manifest(dir)? {
        cand.already_added = is_already_added(existing_keys, &cand.root_path, &cand.entry_path);
        return Ok(cand);
    }

    // 1. 兼容回退：已接入 SEP-1865 MCP App 协议的 Tauri / 插件应用
    if let Some(mut cand) = tauri_detect::detect_tauri_mcp(dir) {
        cand.already_added = is_already_added(existing_keys, &cand.root_path, &cand.entry_path);
        return Ok(cand);
    }

    // 2. 兼容回退：未接入 MCP 的自有源码 Tauri 应用
    if let Some(mut cand) = tauri_detect::detect_tauri_source(dir) {
        cand.already_added = is_already_added(existing_keys, &cand.root_path, &cand.entry_path);
        return Ok(cand);
    }

    // 3. 兼容回退：带源码 EXE 工程（Cargo / CMake / .NET / Go / Electron）
    if let Some(mut cand) = source_exe::detect_source_exe(dir) {
        cand.already_added = is_already_added(existing_keys, &cand.root_path, &cand.entry_path);
        return Ok(cand);
    }

    // 4. 兼容回退：普通无源码桌面软件目录（严格只读，过滤卸载程序/更新器）
    if let Some(mut cand) = desktop_exe::detect_desktop_dir(dir) {
        cand.already_added = is_already_added(existing_keys, &cand.root_path, &cand.entry_path);
        return Ok(cand);
    }

    bail!("在目录 {root_norm} 中未检测到 app-platform.toml 清单、可运行的 EXE、源码工程或 MCP 配置")
}

fn is_already_added(existing_keys: &HashSet<String>, root: &str, entry: &str) -> bool {
    let composite = format!("{}|{}", path_compare_key(root), path_compare_key(entry));
    existing_keys.contains(&composite) || existing_keys.contains(&path_compare_key(root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn detects_simulated_four_app_kinds() {
        let tmp = TempDir::new().unwrap();
        let empty = HashSet::new();

        // 1. SourceExe (Cargo workspace with release binary)
        let src_dir = tmp.path().join("my_engine");
        fs::create_dir_all(src_dir.join("target/release")).unwrap();
        fs::write(
            src_dir.join("Cargo.toml"),
            "[workspace]\nmembers = [\"renderer\"]\n",
        )
        .unwrap();
        fs::create_dir_all(src_dir.join("renderer")).unwrap();
        fs::write(
            src_dir.join("renderer/Cargo.toml"),
            "[package]\nname = \"ash_renderer\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(src_dir.join("target/release/ash_renderer.exe"), vec![0u8; 4096]).unwrap();
        fs::write(src_dir.join("target/release/build-script-build.exe"), vec![0u8; 512]).unwrap();
        let c1 = detect_path(&src_dir, &empty).unwrap();
        assert_eq!(c1.kind, AppKind::SourceExe);
        assert!(c1.entry_path.ends_with("ash_renderer.exe"));
        assert!(!c1.candidate_exes.iter().any(|p| p.contains("build-script")));

        // 2. TauriMcp
        let mcp_dir = tmp.path().join("my_mcp_app");
        fs::create_dir_all(mcp_dir.join("src-tauri")).unwrap();
        fs::write(
            mcp_dir.join("mcp_config.json"),
            r#"{"mcpServers":{"demo":{"command":"./target/release/demo-mcp.exe","args":["--mcp"]}}}"#,
        )
        .unwrap();
        fs::write(
            mcp_dir.join("plugin.json"),
            r#"{"id":"demo","name":"Demo Studio"}"#,
        )
        .unwrap();
        let c2 = detect_path(&mcp_dir, &empty).unwrap();
        assert_eq!(c2.kind, AppKind::TauriMcp);
        assert_eq!(c2.suggested_name, "Demo Studio");
        assert!(c2.mcp.is_some());

        // 3. TauriSource (without mcp_config.json)
        let tauri_dir = tmp.path().join("my_tauri_only");
        fs::create_dir_all(tauri_dir.join("src-tauri")).unwrap();
        fs::write(
            tauri_dir.join("src-tauri/tauri.conf.json"),
            r#"{"productName":"Feishu Helper"}"#,
        )
        .unwrap();
        let c3 = detect_path(&tauri_dir, &empty).unwrap();
        assert_eq!(c3.kind, AppKind::TauriSource);
        assert_eq!(c3.suggested_name, "Feishu Helper");

        // 4. DesktopExe (filters Uninstall.exe)
        let desk_dir = tmp.path().join("Everything");
        fs::create_dir_all(&desk_dir).unwrap();
        fs::write(desk_dir.join("Uninstall.exe"), vec![0u8; 200_000]).unwrap();
        fs::write(desk_dir.join("Everything.exe"), vec![0u8; 100_000]).unwrap();
        let c4 = detect_path(&desk_dir, &empty).unwrap();
        assert_eq!(c4.kind, AppKind::DesktopExe);
        assert!(c4.entry_path.ends_with("Everything.exe"));
    }

    #[test]
    fn detects_real_local_samples_if_present() {
        let empty = HashSet::new();

        let bevy = Path::new(r"F:\okzkx\bevy");
        if bevy.is_dir() {
            let c = detect_path(bevy, &empty).unwrap();
            assert_eq!(c.kind, AppKind::SourceExe);
            assert!(
                c.entry_path.to_ascii_lowercase().ends_with("ash_renderer.exe"),
                "expected ash_renderer.exe, got {}",
                c.entry_path
            );
        }

        let everything = Path::new(r"C:\Program Files\Everything");
        if everything.is_dir() {
            let c = detect_path(everything, &empty).unwrap();
            assert_eq!(c.kind, AppKind::DesktopExe);
            assert!(
                c.entry_path.to_ascii_lowercase().ends_with("everything.exe"),
                "expected Everything.exe, got {}",
                c.entry_path
            );
        }

        let projects_mgr = Path::new(r"F:\okzkx\projects-mgr");
        if projects_mgr.is_dir() {
            let c = detect_path(projects_mgr, &empty).unwrap();
            assert_eq!(c.kind, AppKind::TauriMcp);
            assert!(c.mcp.is_some());
        }

        let feishu = Path::new(r"F:\okzkx\feishu-claude-app");
        if feishu.is_dir() && feishu.join("src-tauri/tauri.conf.json").is_file() {
            let c = detect_path(feishu, &empty).unwrap();
            assert!(
                matches!(c.kind, AppKind::TauriSource | AppKind::TauriMcp),
                "unexpected kind {:?}",
                c.kind
            );
        }
    }
}
