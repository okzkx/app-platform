//! 带源码 EXE 工程深度探测器（Cargo Workspace / CMake / .NET / Go / Electron），
//! 自动扫描构建产物目录并过滤 `build-script-*` 与测试产物，优先命中 Release 主二进制，并提供轻量源码新鲜度检测。

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::model::{
    AppKind, BuildConfig, BuildFreshnessStatus, DetectedAppCandidate, FreshnessInfo,
};
use crate::storage::{normalize_path_str, path_compare_key};

/// 源码工程发现的单个可执行构建目标明细。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTargetInfo {
    pub exe_path: String,
    pub name: String,
    pub profile_kind: String, // "release" | "debug" | "other"
    pub size_bytes: u64,
    pub modified_at: Option<i64>,
    pub is_primary: bool,
}

/// 判断目录是否为受支持的源码工程并构造候选档案。
pub fn detect_source_exe(dir: &Path) -> Option<DetectedAppCandidate> {
    let has_cargo = dir.join("Cargo.toml").is_file();
    let has_cmake = dir.join("CMakeLists.txt").is_file();
    let has_go = dir.join("go.mod").is_file();
    let has_dotnet = has_file_with_ext(dir, "sln") || has_file_with_ext(dir, "csproj");
    let has_electron = has_electron_package(dir);

    if !(has_cargo || has_cmake || has_go || has_dotnet || has_electron) {
        return None;
    }

    let root_norm = normalize_path_str(dir);
    let targets = discover_source_targets(dir);
    let candidate_exes: Vec<String> = targets.iter().map(|t| t.exe_path.clone()).collect();
    let primary_exe = candidate_exes.first().cloned();
    let dir_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("SourceApp")
        .to_string();

    let suggested_name = primary_exe
        .as_deref()
        .and_then(|p| Path::new(p).file_stem().and_then(|s| s.to_str()))
        .map(|stem| {
            if dir_name.eq_ignore_ascii_case(stem) {
                dir_name.clone()
            } else {
                format!("{dir_name} ({stem})")
            }
        })
        .unwrap_or(dir_name);

    let entry_path = primary_exe.clone().unwrap_or_else(|| root_norm.clone());
    let build_config = primary_exe
        .as_deref()
        .and_then(|p| infer_build_config(dir, Path::new(p)))
        .or_else(|| infer_default_build_config(dir));

    let tech = if has_cargo {
        "Rust / Cargo"
    } else if has_cmake {
        "C / C++ (CMake)"
    } else if has_dotnet {
        ".NET"
    } else if has_electron {
        "Node / Electron"
    } else {
        "Go"
    };

    let reason = if let Some(ref exe) = primary_exe {
        let name = Path::new(exe)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(exe);
        format!(
            "检测到 {tech} 源码工程，已自动锁定主构建产物 {name}（共 {} 个可选目标）",
            candidate_exes.len()
        )
    } else {
        format!("检测到 {tech} 源码工程（暂未找到已编译 .exe，可在指挥卡一键构建后启动）")
    };

    Some(DetectedAppCandidate {
        suggested_name,
        kind: AppKind::SourceExe,
        root_path: root_norm,
        entry_path,
        candidate_exes,
        build_config,
        mcp: None,
        pe_meta: Default::default(),
        reason,
        already_added: false,
    })
}

/// 扫描源码工程全部常见构建目录并返回排序后的目标路径列表。
pub fn discover_source_exes(dir: &Path) -> Vec<String> {
    discover_source_targets(dir)
        .into_iter()
        .map(|t| t.exe_path)
        .collect()
}

/// 深度发现源码工程中的 Release / Debug / 平台目录构建产物并附带元数据。
pub fn discover_source_targets(dir: &Path) -> Vec<SourceTargetInfo> {
    let preferred_names = collect_cargo_bin_hints(dir);

    let mut search_dirs: Vec<(PathBuf, i32, &'static str)> = vec![
        (dir.join("target").join("release"), 110, "release"),
        (
            dir.join("target")
                .join("x86_64-pc-windows-msvc")
                .join("release"),
            105,
            "release",
        ),
        (
            dir.join("src-tauri").join("target").join("release"),
            100,
            "release",
        ),
        (dir.join("build").join("Release"), 95, "release"),
        (dir.join("dist").join("win-unpacked"), 92, "release"),
        (dir.join("bin").join("Release"), 88, "release"),
        (dir.join("target").join("debug"), 60, "debug"),
        (
            dir.join("target")
                .join("x86_64-pc-windows-msvc")
                .join("debug"),
            58,
            "debug",
        ),
        (
            dir.join("src-tauri").join("target").join("debug"),
            55,
            "debug",
        ),
        (dir.join("build").join("Debug"), 50, "debug"),
        (dir.join("bin").join("Debug"), 45, "debug"),
        (dir.join("build"), 40, "other"),
        (dir.to_path_buf(), 30, "other"),
    ];

    // 动态展开 CMake `out/build/*/Release` 与 .NET `bin/Release/net*`
    let out_build = dir.join("out").join("build");
    if let Ok(entries) = fs::read_dir(&out_build) {
        for item in entries.flatten() {
            let sub = item.path();
            if sub.is_dir() {
                search_dirs.push((sub.join("Release"), 90, "release"));
                search_dirs.push((sub.join("Debug"), 48, "debug"));
                search_dirs.push((sub, 42, "other"));
            }
        }
    }
    for cfg_name in [("Release", 86, "release"), ("Debug", 44, "debug")] {
        let base = dir.join("bin").join(cfg_name.0);
        if let Ok(entries) = fs::read_dir(&base) {
            for item in entries.flatten() {
                if item.path().is_dir() {
                    search_dirs.push((item.path(), cfg_name.1, cfg_name.2));
                }
            }
        }
    }

    let mut seen = HashSet::new();
    let mut scored: Vec<(i32, u64, SourceTargetInfo)> = Vec::new();

    for (cand_dir, base_score, profile_kind) in search_dirs {
        if !cand_dir.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&cand_dir) else {
            continue;
        };
        for item in entries.flatten() {
            let p = item.path();
            if !p.is_file() {
                continue;
            }
            let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("exe") {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if is_noise_build_exe(stem) {
                continue;
            }

            let norm = normalize_path_str(&p);
            let key = path_compare_key(&norm);
            if !seen.insert(key) {
                continue;
            }

            let mut score = base_score;
            let stem_lower = stem.to_ascii_lowercase();
            if preferred_names.contains(&stem_lower) {
                score += 45;
            }
            if stem_lower.ends_with("-mcp") || stem_lower.ends_with("_mcp") {
                score -= 25;
            }
            if let Some(dir_name) = dir.file_name().and_then(|n| n.to_str())
                && stem_lower == dir_name.to_ascii_lowercase()
            {
                score += 20;
            }

            let md = item.metadata().ok();
            let size_bytes = md.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified_at = md
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);

            scored.push((
                score,
                size_bytes,
                SourceTargetInfo {
                    exe_path: norm,
                    name: stem.to_string(),
                    profile_kind: profile_kind.to_string(),
                    size_bytes,
                    modified_at,
                    is_primary: false,
                },
            ));
        }
    }

    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.exe_path.cmp(&b.2.exe_path))
    });

    let mut targets: Vec<SourceTargetInfo> = scored.into_iter().map(|(_, _, t)| t).collect();
    if let Some(first) = targets.first_mut() {
        first.is_primary = true;
    }
    targets
}

/// 轻量源码新鲜度检测：快速比较关键源码目录最新修改时间与目标 `.exe` 修改时间（绝不自动编译）。
pub fn check_source_freshness(root_dir: &Path, exe_path: &Path) -> FreshnessInfo {
    let exe_meta = fs::metadata(exe_path).ok();
    let exe_exists = exe_meta.as_ref().is_some_and(|m| m.is_file());
    let exe_modified_at = exe_meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);

    let source_modified_at = find_latest_source_mtime(root_dir);

    if !exe_exists {
        return FreshnessInfo {
            exe_exists: false,
            exe_modified_at: None,
            source_modified_at,
            source_is_newer: true,
            hint: "目标 .exe 尚未编译或已被清理，可点击「构建 Release」生成产物。".to_string(),
            status: BuildFreshnessStatus::MissingRelease,
            is_source_project: true,
            release_exists: false,
            ..Default::default()
        };
    }

    let source_is_newer = match (source_modified_at, exe_modified_at) {
        (Some(src), Some(exe)) => src > exe + 2,
        _ => false,
    };

    let hint = if source_is_newer {
        "源码在最近一次编译后有新改动，如需运行最新代码可按需点击「重新构建」。".to_string()
    } else {
        "当前编译产物已是最新，可直接一键启动。".to_string()
    };

    FreshnessInfo {
        exe_exists,
        exe_modified_at,
        source_modified_at,
        source_is_newer,
        hint,
        status: if source_is_newer {
            BuildFreshnessStatus::Outdated
        } else {
            BuildFreshnessStatus::UpToDate
        },
        is_source_project: true,
        release_exists: exe_exists,
        ..Default::default()
    }
}

fn find_latest_source_mtime(root_dir: &Path) -> Option<i64> {
    let mut latest: Option<i64> = None;
    let watch_roots = [
        root_dir.join("src"),
        root_dir.join("crates"),
        root_dir.join("src-tauri").join("src"),
        root_dir.join("ui").join("src"),
        root_dir.join("include"),
    ];
    let watch_files = [
        root_dir.join("Cargo.toml"),
        root_dir.join("CMakeLists.txt"),
        root_dir.join("go.mod"),
        root_dir.join("package.json"),
    ];

    for f in watch_files {
        if let Ok(md) = fs::metadata(f)
            && md.is_file()
            && let Ok(t) = md.modified()
            && let Ok(dur) = t.duration_since(UNIX_EPOCH)
        {
            let secs = dur.as_secs() as i64;
            latest = Some(latest.map_or(secs, |cur| cur.max(secs)));
        }
    }

    for dir in watch_roots {
        if dir.is_dir() {
            walk_source_mtime(&dir, 0, 5, &mut latest);
        }
    }
    latest
}

fn walk_source_mtime(dir: &Path, depth: usize, max_depth: usize, latest: &mut Option<i64>) {
    if depth > max_depth {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for item in entries.flatten() {
        let path = item.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if path.is_dir() {
            if matches!(
                lower.as_str(),
                "target" | "node_modules" | ".git" | "dist" | "build" | "out"
            ) {
                continue;
            }
            walk_source_mtime(&path, depth + 1, max_depth, latest);
        } else if is_source_code_file(&lower)
            && let Ok(md) = item.metadata()
            && let Ok(t) = md.modified()
            && let Ok(dur) = t.duration_since(UNIX_EPOCH)
        {
            let secs = dur.as_secs() as i64;
            *latest = Some(latest.map_or(secs, |cur| cur.max(secs)));
        }
    }
}

fn is_source_code_file(lower_name: &str) -> bool {
    const EXTS: &[&str] = &[
        ".rs", ".toml", ".c", ".cc", ".cpp", ".cxx", ".h", ".hpp", ".wgsl", ".glsl", ".hlsl",
        ".ts", ".tsx", ".js", ".jsx", ".css", ".cs", ".go", ".cmake",
    ];
    EXTS.iter().any(|ext| lower_name.ends_with(ext))
}

/// 根据源码工程类型和目标 `.exe` 推断合理的默认按需构建命令。
pub fn infer_build_config(root_dir: &Path, exe_path: &Path) -> Option<BuildConfig> {
    let root_norm = normalize_path_str(root_dir);
    if root_dir.join("Cargo.toml").is_file() {
        let stem = exe_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let is_debug = exe_path
            .to_string_lossy()
            .to_ascii_lowercase()
            .contains(r"\target\debug\");
        let mut args = vec!["build".to_string()];
        if !is_debug {
            args.push("--release".to_string());
        }
        let bin_hints = collect_cargo_bin_hints(root_dir);
        if !stem.is_empty() && bin_hints.contains(&stem.to_ascii_lowercase()) {
            args.push("--bin".to_string());
            args.push(stem.to_string());
        }
        return Some(BuildConfig {
            command: "cargo".to_string(),
            args,
            working_dir: Some(root_norm),
        });
    }
    infer_default_build_config(root_dir)
}

fn infer_default_build_config(root_dir: &Path) -> Option<BuildConfig> {
    let root_norm = normalize_path_str(root_dir);
    if root_dir.join("Cargo.toml").is_file() {
        return Some(BuildConfig {
            command: "cargo".to_string(),
            args: vec!["build".to_string(), "--release".to_string()],
            working_dir: Some(root_norm),
        });
    }
    if root_dir.join("CMakeLists.txt").is_file() {
        return Some(BuildConfig {
            command: "cmake".to_string(),
            args: vec![
                "--build".to_string(),
                "build".to_string(),
                "--config".to_string(),
                "Release".to_string(),
            ],
            working_dir: Some(root_norm),
        });
    }
    if root_dir.join("go.mod").is_file() {
        return Some(BuildConfig {
            command: "go".to_string(),
            args: vec!["build".to_string(), ".".to_string()],
            working_dir: Some(root_norm),
        });
    }
    if has_file_with_ext(root_dir, "sln") || has_file_with_ext(root_dir, "csproj") {
        return Some(BuildConfig {
            command: "dotnet".to_string(),
            args: vec!["build".to_string(), "-c".to_string(), "Release".to_string()],
            working_dir: Some(root_norm),
        });
    }
    if has_electron_package(root_dir) {
        return Some(BuildConfig {
            command: "npm".to_string(),
            args: vec!["run".to_string(), "build".to_string()],
            working_dir: Some(root_norm),
        });
    }
    None
}

fn has_electron_package(dir: &Path) -> bool {
    let pkg = dir.join("package.json");
    let Ok(raw) = fs::read_to_string(&pkg) else {
        return false;
    };
    raw.contains("\"electron\"") && (dir.join("dist").join("win-unpacked").is_dir() || raw.contains("electron-builder"))
}

/// 解析根目录及 Workspace 子成员的 `Cargo.toml`，收集潜在的包名和 `[[bin]]` 名称用于打分加权。
fn collect_cargo_bin_hints(dir: &Path) -> HashSet<String> {
    let mut hints = HashSet::new();
    let root_toml = dir.join("Cargo.toml");
    let Ok(raw) = fs::read_to_string(&root_toml) else {
        return hints;
    };
    let Ok(val) = raw.parse::<toml::Value>() else {
        return hints;
    };

    extract_cargo_manifest_names(&val, &mut hints);

    if let Some(members) = val
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(|m| m.as_array())
    {
        for member in members {
            let Some(rel) = member.as_str() else {
                continue;
            };
            if rel.contains('*') {
                if let Some(prefix) = rel.strip_suffix("/*") {
                    let base = dir.join(prefix);
                    if let Ok(entries) = fs::read_dir(base) {
                        for e in entries.flatten() {
                            let sub_toml = e.path().join("Cargo.toml");
                            if let Ok(sub_raw) = fs::read_to_string(sub_toml)
                                && let Ok(sub_val) = sub_raw.parse::<toml::Value>()
                            {
                                extract_cargo_manifest_names(&sub_val, &mut hints);
                            }
                        }
                    }
                }
                continue;
            }
            let sub_toml = dir.join(rel).join("Cargo.toml");
            if let Ok(sub_raw) = fs::read_to_string(sub_toml)
                && let Ok(sub_val) = sub_raw.parse::<toml::Value>()
            {
                extract_cargo_manifest_names(&sub_val, &mut hints);
            }
        }
    }

    hints
}

fn extract_cargo_manifest_names(val: &toml::Value, hints: &mut HashSet<String>) {
    if let Some(name) = val
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
    {
        hints.insert(name.to_ascii_lowercase());
        hints.insert(name.replace('-', "_").to_ascii_lowercase());
    }
    if let Some(bins) = val.get("bin").and_then(|b| b.as_array()) {
        for bin in bins {
            if let Some(name) = bin.get("name").and_then(|n| n.as_str()) {
                hints.insert(name.to_ascii_lowercase());
            }
        }
    }
}

/// 过滤构建脚本、单元测试哈希产物与常见卸载/安装辅助器。
pub fn is_noise_build_exe(stem: &str) -> bool {
    let lower = stem.to_ascii_lowercase();
    if lower.starts_with("build-script-")
        || lower.starts_with("build_script_")
        || lower.starts_with("unins")
        || lower.starts_with("uninstall")
        || lower.contains("vcredist")
        || lower.contains("crashpad")
        || lower.ends_with("-setup")
        || lower.ends_with("_setup")
    {
        return true;
    }
    if let Some((_, suffix)) = lower.rsplit_once('-')
        && suffix.len() == 16
        && suffix.chars().all(|c| c.is_ascii_hexdigit())
    {
        return true;
    }
    false
}

fn has_file_with_ext(dir: &Path, ext: &str) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        e.path().is_file()
            && e.path()
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case(ext))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn discovers_release_and_debug_targets_and_filters_cargo_test_hashes() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("target/release")).unwrap();
        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo_app\"\n").unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(root.join("target/release/demo_app.exe"), vec![0u8; 2048]).unwrap();
        fs::write(root.join("target/debug/demo_app.exe"), vec![0u8; 4096]).unwrap();
        fs::write(
            root.join("target/debug/demo_app-0123456789abcdef.exe"),
            vec![0u8; 4096],
        )
        .unwrap();
        fs::write(
            root.join("target/debug/build-script-build.exe"),
            vec![0u8; 1024],
        )
        .unwrap();

        let targets = discover_source_targets(root);
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].profile_kind, "release");
        assert!(targets[0].is_primary);
        assert_eq!(targets[1].profile_kind, "debug");

        let fresh = check_source_freshness(root, Path::new(&targets[0].exe_path));
        assert!(fresh.exe_exists);
        assert!(fresh.source_modified_at.is_some());

        let missing = check_source_freshness(root, &root.join("target/release/nonexistent.exe"));
        assert!(!missing.exe_exists);
        assert!(missing.source_is_newer);
    }

    #[test]
    fn discovers_cmake_multi_targets() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::write(root.join("CMakeLists.txt"), "project(MyTool)\n").unwrap();
        fs::create_dir_all(root.join("build/Release")).unwrap();
        fs::write(root.join("build/Release/MyTool.exe"), vec![0u8; 1024]).unwrap();

        let cand = detect_source_exe(root).unwrap();
        assert_eq!(cand.kind, AppKind::SourceExe);
        assert!(cand.entry_path.ends_with("MyTool.exe"));
        assert_eq!(cand.build_config.as_ref().unwrap().command, "cmake");
    }
}
