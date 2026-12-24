//! 带源码 EXE 工程探测器（Cargo Workspace / CMake / .NET / Go 等），
//! 自动扫描构建产物目录并过滤 `build-script-*` 与测试产物，优先命中 Release 主二进制。

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{AppKind, BuildConfig, DetectedAppCandidate};
use crate::storage::{normalize_path_str, path_compare_key};

/// 判断目录是否为受支持的源码工程并构造候选档案。
pub fn detect_source_exe(dir: &Path) -> Option<DetectedAppCandidate> {
    let has_cargo = dir.join("Cargo.toml").is_file();
    let has_cmake = dir.join("CMakeLists.txt").is_file();
    let has_go = dir.join("go.mod").is_file();
    let has_dotnet = has_file_with_ext(dir, "sln") || has_file_with_ext(dir, "csproj");

    if !(has_cargo || has_cmake || has_go || has_dotnet) {
        return None;
    }

    let root_norm = normalize_path_str(dir);
    let candidate_exes = discover_source_exes(dir);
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

    let entry_path = primary_exe
        .clone()
        .unwrap_or_else(|| root_norm.clone());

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
    } else {
        "Go"
    };

    let reason = if let Some(ref exe) = primary_exe {
        let name = Path::new(exe)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(exe);
        format!("检测到 {tech} 源码工程，已自动锁定构建产物 {name}")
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

/// 扫描源码工程常见构建产物目录并按优先级排序返回全部可用 `.exe`。
pub fn discover_source_exes(dir: &Path) -> Vec<String> {
    let preferred_names = collect_cargo_bin_hints(dir);

    let search_dirs: Vec<(PathBuf, i32)> = vec![
        (dir.join("target").join("release"), 100),
        (dir.join("src-tauri").join("target").join("release"), 95),
        (dir.join("build").join("Release"), 90),
        (dir.join("out").join("build").join("x64-Release"), 85),
        (dir.join("target").join("debug"), 60),
        (dir.join("src-tauri").join("target").join("debug"), 55),
        (dir.join("build").join("Debug"), 50),
        (dir.join("build"), 45),
        (dir.join("bin").join("Release"), 80),
        (dir.join("bin").join("Debug"), 40),
        (dir.to_path_buf(), 30),
    ];

    let mut seen = HashSet::new();
    let mut scored: Vec<(i32, u64, String)> = Vec::new();

    for (cand_dir, base_score) in search_dirs {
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
                score += 40;
            }
            if stem_lower.ends_with("-mcp") || stem_lower.ends_with("_mcp") {
                score -= 25;
            }
            if let Some(dir_name) = dir.file_name().and_then(|n| n.to_str())
                && stem_lower == dir_name.to_ascii_lowercase()
            {
                score += 20;
            }

            let size = item.metadata().map(|m| m.len()).unwrap_or(0);
            scored.push((score, size, norm));
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)).then_with(|| a.2.cmp(&b.2)));
    scored.into_iter().map(|(_, _, p)| p).collect()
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
    None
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
                // 轻量展开如 `crates/*` 单层通配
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
    // Cargo 测试二进制通常带 16 位十六进制后缀：foo-a1b2c3d4e5f60789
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
