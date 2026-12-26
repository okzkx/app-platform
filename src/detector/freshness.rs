//! 源码工程统一识别、版本/新鲜度精准检测与智能构建指令推断引擎。
//! - 支持全量源码工程形态：Tauri v2 + MCP 双宿工程、Tauri v2 源码工程、Rust/Cargo、CMake、.NET、Go、Electron 与 Node/Vite MCP；
//! - 按依赖作用域分别核验桌面 Release、MCP 服务二进制与 MCP 前端包，避免增量构建跳过未改模块时产生误报；
//! - 严格过滤 `.agents/`、`docs/`、`*.md` 与 `src-tauri/gen/`，绝不因纯文档提交或自动生成 schema 误报源码过期；
//! - 所有文件与 Git 检查均为严格只读，且带文件数上限防大型 monorepo（如 Bevy）阻塞。

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;

use serde_json::Value;

use crate::detector::source_exe::{SourceTargetInfo, discover_source_targets};
use crate::model::{
    AppEntry, AppKind, ArtifactCheckItem, BuildConfig, BuildFreshnessStatus, FreshnessInfo,
};
use crate::storage::{normalize_path_str, read_pe_file_version};

const MAX_SOURCE_WALK_FILES: usize = 5_000;

/// 检测本机 PATH 中是否安装了 PowerShell 7（`pwsh`），结果进程内缓存。
pub fn is_pwsh_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| find_executable_in_path("pwsh"))
}

/// 检查给定可执行文件名是否存在于当前进程 `PATH` 中（纯文件系统查找，不拉起外部进程）。
pub fn find_executable_in_path(name: &str) -> bool {
    let Some(path_env) = std::env::var_os("PATH") else {
        return false;
    };
    let candidates: Vec<String> = if cfg!(target_os = "windows") {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".exe") || lower.ends_with(".cmd") || lower.ends_with(".bat") {
            vec![name.to_string()]
        } else {
            vec![format!("{name}.exe"), format!("{name}.cmd"), name.to_string()]
        }
    } else {
        vec![name.to_string()]
    };

    for dir in std::env::split_paths(&path_env) {
        for cand in &candidates {
            if dir.join(cand).is_file() {
                return true;
            }
        }
    }
    false
}

/// 返回本机可用的 PowerShell 命令名（优先 `pwsh`，未安装时安全回退 `powershell`）。
pub fn preferred_powershell_cmd() -> &'static str {
    if is_pwsh_available() {
        "pwsh"
    } else {
        "powershell"
    }
}

/// 判断目录是否包含 Tauri 配置文件。
pub fn has_tauri_conf(dir: &Path) -> bool {
    dir.join("src-tauri/tauri.conf.json").is_file() || dir.join("tauri.conf.json").is_file()
}

/// 判断目录是否为可构建的源码工程并返回技术形态标签（普通无源码软件与纯预编译二进制插件返回 `None`）。
pub fn detect_source_project_tech(root_dir: &Path, kind: AppKind) -> Option<&'static str> {
    if !root_dir.is_dir() {
        return None;
    }
    let is_tauri = has_tauri_conf(root_dir);
    let has_mcp = root_dir.join("mcp_config.json").is_file() || kind == AppKind::TauriMcp;
    if is_tauri {
        return Some(if has_mcp {
            "Tauri v2 + MCP"
        } else {
            "Tauri v2"
        });
    }
    if root_dir.join("Cargo.toml").is_file() {
        return Some("Rust / Cargo");
    }
    if root_dir.join("CMakeLists.txt").is_file() {
        return Some("C / C++ (CMake)");
    }
    if has_file_with_ext(root_dir, "sln") || has_file_with_ext(root_dir, "csproj") {
        return Some(".NET");
    }
    if root_dir.join("go.mod").is_file() {
        return Some("Go");
    }
    let pkg = read_package_json_meta(root_dir);
    if let Some(pkg) = pkg {
        if pkg.is_electron {
            return Some("Node / Electron");
        }
        if pkg.pick_web_build_script().is_some() && has_web_source_dir(root_dir) {
            return Some(if has_mcp {
                "Node / Vite MCP"
            } else {
                "Node / Vite"
            });
        }
    }
    None
}

/// 智能推断适合该源码工程与本机 Windows 环境的默认 Release 构建指令。
pub fn infer_recommended_build_config(
    root_dir: &Path,
    kind: AppKind,
    active_exe: Option<&Path>,
) -> Option<BuildConfig> {
    if !root_dir.is_dir() {
        return None;
    }
    let root_norm = normalize_path_str(root_dir);

    // 1. 优先识别仓库自带统一 Release 增量构建脚本（覆盖 projects-mgr / game-platform / win-software-mgr / render-cat / app-platform）
    if root_dir.join("scripts/build-release.ps1").is_file() {
        return Some(BuildConfig {
            command: preferred_powershell_cmd().to_string(),
            args: vec![
                "-NoProfile".to_string(),
                "-ExecutionPolicy".to_string(),
                "Bypass".to_string(),
                "-File".to_string(),
                "scripts/build-release.ps1".to_string(),
            ],
            working_dir: Some(root_norm),
        });
    }

    let pkg = read_package_json_meta(root_dir);

    // 2. Tauri 源码工程（含 Tauri + MCP 与纯 Tauri 源码）
    if has_tauri_conf(root_dir) {
        if let Some(ref p) = pkg {
            if let Some(val) = p.scripts.get("build:release")
                && (!val.trim_start().to_ascii_lowercase().starts_with("pwsh")
                    || is_pwsh_available())
            {
                return Some(BuildConfig {
                    command: "npm".to_string(),
                    args: vec!["run".to_string(), "build:release".to_string()],
                    working_dir: Some(root_norm),
                });
            }
            if p.scripts.contains_key("tauri:build") {
                return Some(BuildConfig {
                    command: "npm".to_string(),
                    args: vec!["run".to_string(), "tauri:build".to_string()],
                    working_dir: Some(root_norm),
                });
            }
            if p.scripts.contains_key("tauri") {
                return Some(BuildConfig {
                    command: "npm".to_string(),
                    args: vec![
                        "run".to_string(),
                        "tauri".to_string(),
                        "--".to_string(),
                        "build".to_string(),
                    ],
                    working_dir: Some(root_norm),
                });
            }
            if p.has_tauri_cli {
                return Some(BuildConfig {
                    command: "npx".to_string(),
                    args: vec!["tauri".to_string(), "build".to_string()],
                    working_dir: Some(root_norm),
                });
            }
        }
        if root_dir.join("src-tauri/Cargo.toml").is_file() {
            if root_dir.join("Cargo.toml").is_file() {
                return Some(BuildConfig {
                    command: "cargo".to_string(),
                    args: vec![
                        "build".to_string(),
                        "--release".to_string(),
                        "--manifest-path".to_string(),
                        "src-tauri/Cargo.toml".to_string(),
                    ],
                    working_dir: Some(root_norm),
                });
            }
            return Some(BuildConfig {
                command: "cargo".to_string(),
                args: vec!["build".to_string(), "--release".to_string()],
                working_dir: Some(normalize_path_str(root_dir.join("src-tauri"))),
            });
        }
    }

    // 3. Rust / Cargo 工程（始终默认构建 Release）
    if root_dir.join("Cargo.toml").is_file() {
        let mut args = vec!["build".to_string(), "--release".to_string()];
        if let Some(exe) = active_exe
            && exe
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            && let Some(stem) = exe.file_stem().and_then(|s| s.to_str())
        {
            let hints = collect_cargo_bin_names(root_dir);
            if hints.contains(&stem.to_ascii_lowercase()) {
                args.push("--bin".to_string());
                args.push(stem.to_string());
            }
        }
        return Some(BuildConfig {
            command: "cargo".to_string(),
            args,
            working_dir: Some(root_norm),
        });
    }

    // 4. CMake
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

    // 5. .NET
    if has_file_with_ext(root_dir, "sln") || has_file_with_ext(root_dir, "csproj") {
        return Some(BuildConfig {
            command: "dotnet".to_string(),
            args: vec!["build".to_string(), "-c".to_string(), "Release".to_string()],
            working_dir: Some(root_norm),
        });
    }

    // 6. Go
    if root_dir.join("go.mod").is_file() {
        return Some(BuildConfig {
            command: "go".to_string(),
            args: vec!["build".to_string(), ".".to_string()],
            working_dir: Some(root_norm),
        });
    }

    // 7. Node / Vite MCP 或 Electron
    if let Some(p) = pkg
        && (p.is_electron || has_web_source_dir(root_dir) || kind == AppKind::TauriMcp)
        && let Some(script) = p.pick_web_build_script()
    {
        return Some(BuildConfig {
            command: "npm".to_string(),
            args: vec!["run".to_string(), script],
            working_dir: Some(root_norm),
        });
    }

    None
}

/// 判断历史清册中存留的构建配置是否属于旧版自动探测产生的失效/次优默认值（便于启动时无痛自愈，不覆盖用户自定义命令）。
pub fn should_upgrade_legacy_build_config(
    root_dir: &Path,
    kind: AppKind,
    cfg: &BuildConfig,
) -> bool {
    let is_default_tauri_build = cfg.command.eq_ignore_ascii_case("npm")
        && cfg.args.len() == 2
        && cfg.args[0] == "run"
        && cfg.args[1] == "tauri:build";

    if is_default_tauri_build {
        let pkg = read_package_json_meta(root_dir);
        let script_exists = pkg
            .as_ref()
            .is_some_and(|p| p.scripts.contains_key("tauri:build"));
        if !script_exists {
            return true;
        }
        // 既有 TauriMcp 条目此前无法在前端编辑构建命令，且仓库带有统一 build-release.ps1（同时编译桌面与 MCP）
        if kind == AppKind::TauriMcp && root_dir.join("scripts/build-release.ps1").is_file() {
            return true;
        }
    }

    // 若构建命令写成 pwsh 但本机未安装 pwsh，直接升级为本机可用 PowerShell
    (cfg.command.eq_ignore_ascii_case("pwsh") || cfg.command.eq_ignore_ascii_case("pwsh.exe"))
        && !is_pwsh_available()
}

/// 对任意应用执行完整的源码工程版本新鲜度与 Release 产物核验。
pub fn check_app_freshness_full(app: &AppEntry) -> FreshnessInfo {
    let root_dir = Path::new(&app.root_path);
    if !root_dir.is_dir() {
        return FreshnessInfo {
            exe_exists: Path::new(&app.effective_profile().exe_path).is_file(),
            status: BuildFreshnessStatus::NotApplicable,
            is_source_project: false,
            hint: "应用目录不存在或暂不可访问。".to_string(),
            ..Default::default()
        };
    }

    let Some(tech) = detect_source_project_tech(root_dir, app.kind) else {
        let exe_path = PathBuf::from(app.effective_profile().exe_path);
        let exe_exists = exe_path.is_file();
        return FreshnessInfo {
            exe_exists,
            exe_modified_at: file_mtime_secs(&exe_path),
            status: BuildFreshnessStatus::NotApplicable,
            is_source_project: false,
            hint: "普通软件或纯二进制插件，无需源码构建。".to_string(),
            ..Default::default()
        };
    };

    let active_exe_str = app.effective_profile().exe_path;
    let active_exe_opt = if active_exe_str.trim().is_empty() {
        None
    } else {
        Some(Path::new(&active_exe_str))
    };

    let recommended_build = infer_recommended_build_config(root_dir, app.kind, active_exe_opt);
    let source_version = read_source_declared_version(root_dir);
    let mut scopes = scan_source_scopes(root_dir);
    let git_info = inspect_git_source_state(root_dir, &mut scopes);

    let (mut artifacts, has_debug_only, primary_exe_for_version) =
        collect_expected_artifacts(root_dir, app, tech);

    // 逐项产物按各自真实依赖域判定是否过期
    let mut any_stale = false;
    let mut stale_trigger_file: Option<String> = None;
    let mut stale_trigger_is_git = false;

    for item in &mut artifacts {
        if !item.item.exists || !item.item.is_release {
            item.item.is_stale = true;
            continue;
        }
        let Some(art_mtime) = item.item.modified_at else {
            continue;
        };
        let (dep_mtime, dep_file) = scopes.latest_for(item.scope);
        let file_newer = dep_mtime.is_some_and(|src| src > art_mtime + 2);
        let git_newer = match item.scope {
            ArtifactScope::All | ArtifactScope::RustAndFrontend => git_info
                .source_commit_time
                .is_some_and(|ct| ct > art_mtime + 2),
            ArtifactScope::RustCore => git_info
                .rust_commit_time
                .is_some_and(|ct| ct > art_mtime + 2),
            ArtifactScope::Frontend => git_info
                .frontend_commit_time
                .is_some_and(|ct| ct > art_mtime + 2),
        };

        if file_newer || git_newer {
            item.item.is_stale = true;
            any_stale = true;
            if file_newer && stale_trigger_file.is_none() {
                stale_trigger_file = dep_file.map(ToString::to_string);
            } else if git_newer {
                stale_trigger_is_git = true;
            }
        }
    }

    let built_version = primary_exe_for_version
        .as_deref()
        .and_then(read_pe_file_version)
        .or_else(|| app.pe_meta.file_version.clone());

    let version_mismatch = match (source_version.as_deref(), built_version.as_deref()) {
        (Some(src), Some(built)) => !versions_semantically_equal(src, built),
        _ => false,
    };

    let release_exists = !artifacts.is_empty()
        && artifacts
            .iter()
            .all(|a| a.item.exists && a.item.is_release);

    let oldest_release_mtime = artifacts
        .iter()
        .filter(|a| a.item.exists && a.item.is_release)
        .filter_map(|a| a.item.modified_at)
        .min();

    let all_src_mtime = scopes.all.mtime;
    let newest_source_file = stale_trigger_file.or_else(|| scopes.all.rel_path.clone());

    let status = if !release_exists {
        BuildFreshnessStatus::MissingRelease
    } else if any_stale || version_mismatch {
        BuildFreshnessStatus::Outdated
    } else {
        BuildFreshnessStatus::UpToDate
    };

    let source_is_newer = matches!(
        status,
        BuildFreshnessStatus::MissingRelease | BuildFreshnessStatus::Outdated
    );

    let missing_labels: Vec<String> = artifacts
        .iter()
        .filter(|a| !a.item.exists || !a.item.is_release)
        .map(|a| a.item.label.clone())
        .collect();

    let hint = build_freshness_hint(
        status,
        has_debug_only,
        &missing_labels,
        version_mismatch,
        source_version.as_deref(),
        built_version.as_deref(),
        newest_source_file.as_deref(),
        stale_trigger_is_git,
        git_info.head_short.as_deref(),
        artifacts.len(),
    );

    FreshnessInfo {
        exe_exists: release_exists,
        exe_modified_at: oldest_release_mtime,
        source_modified_at: all_src_mtime.or(git_info.source_commit_time),
        source_is_newer,
        hint,
        status,
        is_source_project: true,
        project_tech: tech.to_string(),
        release_exists,
        has_debug_only,
        source_version,
        built_version,
        version_mismatch,
        newest_source_file,
        git_head_short: git_info.head_short,
        git_head_time: git_info.source_commit_time.or(git_info.head_time),
        git_dirty: git_info.dirty,
        artifacts: artifacts.into_iter().map(|a| a.item).collect(),
        recommended_build,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_freshness_hint(
    status: BuildFreshnessStatus,
    has_debug_only: bool,
    missing_labels: &[String],
    version_mismatch: bool,
    source_version: Option<&str>,
    built_version: Option<&str>,
    newest_source_file: Option<&str>,
    stale_trigger_is_git: bool,
    git_head_short: Option<&str>,
    total_artifacts: usize,
) -> String {
    match status {
        BuildFreshnessStatus::NotApplicable => "普通应用，无需源码构建。".to_string(),
        BuildFreshnessStatus::MissingRelease => {
            if has_debug_only && missing_labels.len() == total_artifacts {
                "当前仅有 Debug 产物，尚未构建 Release 版本，点击「构建 Release」即可生成。".to_string()
            } else if !missing_labels.is_empty() && missing_labels.len() < total_artifacts {
                format!(
                    "Release 产物不完整（缺少：{}），点击「构建 Release」即可一键补全。",
                    missing_labels.join("、")
                )
            } else if !missing_labels.is_empty() {
                format!(
                    "尚未构建 Release 产物（缺少：{}），点击「构建 Release」即可生成。",
                    missing_labels.join("、")
                )
            } else {
                "尚未找到已编译的 Release 产物，点击「构建 Release」即可生成。".to_string()
            }
        }
        BuildFreshnessStatus::Outdated => {
            if version_mismatch {
                format!(
                    "源码版本（v{}）与当前已构建版本（v{}）不一致，建议点击「重新构建 Release」。",
                    source_version.unwrap_or("?"),
                    built_version.unwrap_or("?")
                )
            } else if let Some(file) = newest_source_file {
                format!("源码 {file} 在最近一次 Release 构建后有新改动，建议点击「重新构建 Release」。")
            } else if stale_trigger_is_git {
                if let Some(sha) = git_head_short {
                    format!("最新源码提交（{sha}）晚于当前 Release 构建产物，建议点击「重新构建 Release」。")
                } else {
                    "最新源码提交晚于当前 Release 构建产物，建议点击「重新构建 Release」。".to_string()
                }
            } else {
                "源码在最近一次构建后有更新，建议点击「重新构建 Release」。".to_string()
            }
        }
        BuildFreshnessStatus::UpToDate => {
            let mut tags = Vec::new();
            if let Some(v) = source_version {
                tags.push(format!("v{v}"));
            }
            if let Some(sha) = git_head_short {
                tags.push(format!("HEAD {sha}"));
            }
            if tags.is_empty() {
                "当前 Release 构建已是最新版本，可直接启动或右侧直显。".to_string()
            } else {
                format!(
                    "当前 Release 构建已是最新版本（{}），可直接启动或右侧直显。",
                    tags.join(" · ")
                )
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArtifactScope {
    All,
    RustCore,
    Frontend,
    RustAndFrontend,
}

struct ScopedArtifact {
    item: ArtifactCheckItem,
    scope: ArtifactScope,
}

#[derive(Debug, Default)]
struct ScopedMtime {
    mtime: Option<i64>,
    rel_path: Option<String>,
}

impl ScopedMtime {
    fn update(&mut self, ts: i64, rel: &str) {
        if self.mtime.is_none_or(|cur| ts > cur) {
            self.mtime = Some(ts);
            self.rel_path = Some(rel.to_string());
        }
    }
}

#[derive(Debug, Default)]
struct SourceScopeTimes {
    all: ScopedMtime,
    rust_core: ScopedMtime,
    frontend: ScopedMtime,
    rust_and_frontend: ScopedMtime,
}

impl SourceScopeTimes {
    fn record(&mut self, ts: i64, rel_path: &str) {
        self.all.update(ts, rel_path);
        let lower = rel_path.replace('\\', "/").to_ascii_lowercase();
        let is_tauri_shell = lower.starts_with("src-tauri/");
        let is_frontend = is_frontend_rel_path(&lower);
        let is_rust_core = !is_tauri_shell && is_rust_core_rel_path(&lower);

        if is_rust_core {
            self.rust_core.update(ts, rel_path);
            self.rust_and_frontend.update(ts, rel_path);
        }
        if is_frontend {
            self.frontend.update(ts, rel_path);
            self.rust_and_frontend.update(ts, rel_path);
        }
    }

    fn latest_for(&self, scope: ArtifactScope) -> (Option<i64>, Option<&str>) {
        let slot = match scope {
            ArtifactScope::All => &self.all,
            ArtifactScope::RustCore => &self.rust_core,
            ArtifactScope::Frontend => &self.frontend,
            ArtifactScope::RustAndFrontend => &self.rust_and_frontend,
        };
        (slot.mtime, slot.rel_path.as_deref())
    }
}

fn collect_expected_artifacts(
    root_dir: &Path,
    app: &AppEntry,
    tech: &str,
) -> (Vec<ScopedArtifact>, bool, Option<PathBuf>) {
    let targets = discover_source_targets(root_dir);
    let mut out = Vec::new();
    let mut has_debug_only = false;
    let mut primary_exe: Option<PathBuf> = None;

    if has_tauri_conf(root_dir) {
        let tauri_meta = read_tauri_conf_details(root_dir);
        let preferred_desktop_names = collect_tauri_desktop_bin_candidates(root_dir, &tauri_meta);

        let release_targets: Vec<&SourceTargetInfo> = targets
            .iter()
            .filter(|t| t.profile_kind == "release")
            .collect();
        let debug_targets: Vec<&SourceTargetInfo> = targets
            .iter()
            .filter(|t| t.profile_kind == "debug")
            .collect();

        // 1. 桌面 Release EXE
        let desktop_hit = release_targets
            .iter()
            .find(|t| {
                let stem = t.name.to_ascii_lowercase();
                !is_mcp_bin_stem(&stem) && preferred_desktop_names.contains(&stem)
            })
            .or_else(|| {
                release_targets.iter().find(|t| {
                    let stem = t.name.to_ascii_lowercase();
                    !is_mcp_bin_stem(&stem)
                        && !stem.ends_with("-cli")
                        && !stem.ends_with("_cli")
                        && !stem.ends_with("-worker")
                        && !stem.ends_with("_worker")
                })
            })
            .or_else(|| {
                release_targets
                    .iter()
                    .find(|t| !is_mcp_bin_stem(&t.name.to_ascii_lowercase()))
            });

        if let Some(hit) = desktop_hit {
            let p = PathBuf::from(&hit.exe_path);
            primary_exe = Some(p.clone());
            out.push(ScopedArtifact {
                item: ArtifactCheckItem {
                    label: "桌面 Release".to_string(),
                    path: hit.exe_path.clone(),
                    exists: true,
                    is_release: true,
                    modified_at: hit.modified_at.or_else(|| file_mtime_secs(&p)),
                    is_stale: false,
                },
                scope: ArtifactScope::All,
            });
        } else {
            if debug_targets
                .iter()
                .any(|t| !is_mcp_bin_stem(&t.name.to_ascii_lowercase()))
            {
                has_debug_only = true;
            }
            let expected_name = tauri_meta
                .main_binary_name
                .clone()
                .or_else(|| first_tauri_cargo_bin_name(root_dir))
                .or_else(|| {
                    root_dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(ToString::to_string)
                })
                .unwrap_or_else(|| "app".to_string());
            let expected_path = expected_tauri_release_exe_path(root_dir, &expected_name);
            out.push(ScopedArtifact {
                item: ArtifactCheckItem {
                    label: "桌面 Release".to_string(),
                    path: normalize_path_str(&expected_path),
                    exists: false,
                    is_release: true,
                    modified_at: None,
                    is_stale: true,
                },
                scope: ArtifactScope::All,
            });
        }

        // 2. 双宿 MCP 产物检查（如有 mcp_config.json）
        if let Some(mcp_cmd) = read_mcp_command_from_disk(root_dir).or_else(|| {
            app.mcp.as_ref().map(|m| m.command.clone())
        }) {
            let mcp_html_bundle = find_existing_mcp_html_bundle(root_dir);
            let mcp_exe_scope = if mcp_html_bundle.is_some() {
                ArtifactScope::RustCore
            } else {
                ArtifactScope::RustAndFrontend
            };

            if let Some(mcp_exe_path) = resolve_mcp_binary_target(root_dir, &mcp_cmd) {
                let exists = mcp_exe_path.is_file();
                let is_rel = !is_debug_path(&mcp_exe_path);
                let modified_at = if exists {
                    file_mtime_secs(&mcp_exe_path)
                } else {
                    None
                };
                out.push(ScopedArtifact {
                    item: ArtifactCheckItem {
                        label: "MCP 服务".to_string(),
                        path: normalize_path_str(&mcp_exe_path),
                        exists,
                        is_release: is_rel,
                        modified_at,
                        is_stale: !exists || !is_rel,
                    },
                    scope: mcp_exe_scope,
                });
            }

            if let Some(bundle) = mcp_html_bundle {
                out.push(ScopedArtifact {
                    item: ArtifactCheckItem {
                        label: "MCP 前端包".to_string(),
                        path: normalize_path_str(&bundle),
                        exists: true,
                        is_release: true,
                        modified_at: file_mtime_secs(&bundle),
                        is_stale: false,
                    },
                    scope: ArtifactScope::Frontend,
                });
            }
        }

        return (out, has_debug_only, primary_exe);
    }

    // 纯 Node / Vite MCP 或前端工程（无 src-tauri、无 Cargo.toml）
    if tech == "Node / Vite MCP" || tech == "Node / Vite" {
        if let Some(bundle) = find_existing_web_bundle(root_dir) {
            out.push(ScopedArtifact {
                item: ArtifactCheckItem {
                    label: "前端构建产物".to_string(),
                    path: normalize_path_str(&bundle),
                    exists: true,
                    is_release: true,
                    modified_at: file_mtime_secs(&bundle),
                    is_stale: false,
                },
                scope: ArtifactScope::Frontend,
            });
        } else {
            out.push(ScopedArtifact {
                item: ArtifactCheckItem {
                    label: "前端构建产物".to_string(),
                    path: normalize_path_str(root_dir.join("dist").join("index.html")),
                    exists: false,
                    is_release: true,
                    modified_at: None,
                    is_stale: true,
                },
                scope: ArtifactScope::Frontend,
            });
        }
        return (out, false, None);
    }

    // 常规源码 EXE 工程（Rust / Cargo / CMake / .NET / Go / Electron）
    let is_go = root_dir.join("go.mod").is_file();
    let release_targets: Vec<&SourceTargetInfo> = targets
        .iter()
        .filter(|t| t.profile_kind == "release" || (is_go && t.profile_kind == "other"))
        .collect();
    let active_exe = PathBuf::from(app.effective_profile().exe_path);

    if active_exe.is_file()
        && active_exe
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        && !is_debug_path(&active_exe)
    {
        primary_exe = Some(active_exe.clone());
        out.push(ScopedArtifact {
            item: ArtifactCheckItem {
                label: "Release 主程序".to_string(),
                path: normalize_path_str(&active_exe),
                exists: true,
                is_release: true,
                modified_at: file_mtime_secs(&active_exe),
                is_stale: false,
            },
            scope: ArtifactScope::All,
        });
    } else if let Some(primary) = release_targets.first() {
        let p = PathBuf::from(&primary.exe_path);
        primary_exe = Some(p.clone());
        out.push(ScopedArtifact {
            item: ArtifactCheckItem {
                label: "Release 主程序".to_string(),
                path: primary.exe_path.clone(),
                exists: true,
                is_release: true,
                modified_at: primary.modified_at.or_else(|| file_mtime_secs(&p)),
                is_stale: false,
            },
            scope: ArtifactScope::All,
        });
    } else {
        has_debug_only = targets.iter().any(|t| t.profile_kind == "debug")
            || (active_exe.is_file() && is_debug_path(&active_exe));
        let expected_path = expected_source_release_exe_path(root_dir, &active_exe);
        out.push(ScopedArtifact {
            item: ArtifactCheckItem {
                label: "Release 主程序".to_string(),
                path: normalize_path_str(&expected_path),
                exists: false,
                is_release: true,
                modified_at: None,
                is_stale: true,
            },
            scope: ArtifactScope::All,
        });
    }

    (out, has_debug_only, primary_exe)
}

fn expected_tauri_release_exe_path(root_dir: &Path, bin_name: &str) -> PathBuf {
    let file_name = if bin_name.to_ascii_lowercase().ends_with(".exe") {
        bin_name.to_string()
    } else {
        format!("{bin_name}.exe")
    };
    let root_is_workspace = fs::read_to_string(root_dir.join("Cargo.toml"))
        .map(|s| s.contains("[workspace]"))
        .unwrap_or(false);
    if root_is_workspace {
        root_dir.join("target").join("release").join(file_name)
    } else {
        root_dir
            .join("src-tauri")
            .join("target")
            .join("release")
            .join(file_name)
    }
}

fn expected_source_release_exe_path(root_dir: &Path, active_exe: &Path) -> PathBuf {
    let active_str = normalize_path_str(active_exe);
    let lower = active_str.to_ascii_lowercase();
    if let Some(pos) = lower.find(r"\target\debug\") {
        let rebuilt = format!(
            "{}\\target\\release\\{}",
            &active_str[..pos],
            &active_str[pos + r"\target\debug\".len()..]
        );
        return PathBuf::from(rebuilt);
    }
    let fallback_name = active_exe
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && active_exe.extension().is_some())
        .or_else(|| root_dir.file_name().and_then(|n| n.to_str()))
        .unwrap_or("app");
    if root_dir.join("Cargo.toml").is_file() {
        return root_dir
            .join("target")
            .join("release")
            .join(format!("{fallback_name}.exe"));
    }
    if root_dir.join("CMakeLists.txt").is_file() {
        return root_dir
            .join("build")
            .join("Release")
            .join(format!("{fallback_name}.exe"));
    }
    root_dir.join(format!("{fallback_name}.exe"))
}

fn is_debug_path(path: &Path) -> bool {
    let lower = normalize_path_str(path).to_ascii_lowercase();
    lower.contains(r"\target\debug\")
        || lower.contains(r"\build\debug\")
        || lower.contains(r"\bin\debug\")
}

fn is_mcp_bin_stem(lower_stem: &str) -> bool {
    lower_stem.ends_with("-mcp") || lower_stem.ends_with("_mcp")
}

fn read_mcp_command_from_disk(root_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(root_dir.join("mcp_config.json")).ok()?;
    let json: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let servers = json.get("mcpServers")?.as_object()?;
    let (_, cfg) = servers.iter().next()?;
    cfg.get("command")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn resolve_mcp_binary_target(root_dir: &Path, raw_cmd: &str) -> Option<PathBuf> {
    let trimmed = raw_cmd.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with(".exe") {
        let expanded = trimmed
            .replace("${PLUGIN_ROOT}", &normalize_path_str(root_dir))
            .replace("${pluginRoot}", &normalize_path_str(root_dir));
        let p = Path::new(&expanded);
        if p.is_absolute() {
            return Some(p.to_path_buf());
        }
        let cleaned = expanded.trim_start_matches("./").trim_start_matches(".\\");
        return Some(root_dir.join(cleaned));
    }

    // 若 mcp_config.json 通过 node 引导脚本拉起纯 Rust MCP 二进制（如 agy-scenes），从根 Cargo.toml 找 *-mcp bin
    if matches!(lower.as_str(), "node" | "node.exe")
        && let Some(mcp_bin) = find_cargo_mcp_bin_name(root_dir)
    {
        let target_rel = root_dir
            .join("target")
            .join("release")
            .join(format!("{mcp_bin}.exe"));
        if target_rel.is_file() {
            return Some(target_rel);
        }
        let bin_dir = root_dir.join("bin").join(format!("{mcp_bin}.exe"));
        if bin_dir.is_file() {
            return Some(bin_dir);
        }
        return Some(target_rel);
    }

    None
}

fn find_cargo_mcp_bin_name(root_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(root_dir.join("Cargo.toml")).ok()?;
    let val: toml::Value = toml::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    if let Some(bins) = val.get("bin").and_then(|b| b.as_array()) {
        for bin in bins {
            if let Some(name) = bin.get("name").and_then(|n| n.as_str())
                && is_mcp_bin_stem(&name.to_ascii_lowercase())
            {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn find_existing_mcp_html_bundle(root_dir: &Path) -> Option<PathBuf> {
    let candidates = [
        root_dir.join("dist").join("agy-app.html"),
        root_dir.join("dist-mcp").join("index.html"),
        root_dir.join("dist-mcp").join("app.html"),
        root_dir.join("dist-agy").join("app.html"),
        root_dir.join("dist-agy").join("index.html"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn find_existing_web_bundle(root_dir: &Path) -> Option<PathBuf> {
    let candidates = [
        root_dir.join("dist").join("index.html"),
        root_dir.join("dist").join("app.html"),
        root_dir.join("dist").join("agy-app.html"),
        root_dir.join("dist-mcp").join("index.html"),
        root_dir.join("dist-mcp").join("app.html"),
        root_dir.join("dist-agy").join("app.html"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

#[derive(Debug, Default)]
struct TauriConfDetails {
    main_binary_name: Option<String>,
    product_name: Option<String>,
    version: Option<String>,
}

fn read_tauri_conf_details(dir: &Path) -> TauriConfDetails {
    let candidates = [
        dir.join("src-tauri/tauri.conf.json"),
        dir.join("tauri.conf.json"),
    ];
    for path in candidates {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
            continue;
        };
        let main_binary_name = json
            .get("mainBinaryName")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let product_name = json
            .get("productName")
            .and_then(Value::as_str)
            .or_else(|| {
                json.get("package")
                    .and_then(|p| p.get("productName"))
                    .and_then(Value::as_str)
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let version = json
            .get("version")
            .and_then(Value::as_str)
            .or_else(|| {
                json.get("package")
                    .and_then(|p| p.get("version"))
                    .and_then(Value::as_str)
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        return TauriConfDetails {
            main_binary_name,
            product_name,
            version,
        };
    }
    TauriConfDetails::default()
}

fn first_tauri_cargo_bin_name(root_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(root_dir.join("src-tauri/Cargo.toml")).ok()?;
    let val: toml::Value = toml::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    if let Some(bins) = val.get("bin").and_then(|b| b.as_array()) {
        for b in bins {
            if let Some(name) = b.get("name").and_then(|n| n.as_str()) {
                return Some(name.to_string());
            }
        }
    }
    val.get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .map(ToString::to_string)
}

fn collect_tauri_desktop_bin_candidates(
    root_dir: &Path,
    meta: &TauriConfDetails,
) -> HashSet<String> {
    let mut names = HashSet::new();
    for item in [
        meta.main_binary_name.as_deref(),
        meta.product_name.as_deref(),
        first_tauri_cargo_bin_name(root_dir).as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        let lower = item.to_ascii_lowercase();
        names.insert(lower.clone());
        names.insert(lower.replace('-', "_"));
        names.insert(lower.replace(' ', "-"));
    }
    names
}

fn read_source_declared_version(root_dir: &Path) -> Option<String> {
    let tauri = read_tauri_conf_details(root_dir);
    if tauri.version.is_some() {
        return tauri.version;
    }
    for toml_path in [
        root_dir.join("src-tauri/Cargo.toml"),
        root_dir.join("Cargo.toml"),
    ] {
        if let Ok(raw) = fs::read_to_string(&toml_path)
            && let Ok(val) = toml::from_str::<toml::Value>(raw.trim_start_matches('\u{feff}'))
            && let Some(ver) = val
                .get("package")
                .and_then(|p| p.get("version"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            return Some(ver.to_string());
        }
    }
    if let Some(pkg) = read_package_json_meta(root_dir)
        && pkg.version.is_some()
    {
        return pkg.version;
    }
    None
}

/// 语义版本号等价判断：比较前 3 段数字 `(major, minor, patch)`，兼容 Windows PE `0.1.0.0` 与 Cargo `0.1.0-dev`。
pub fn versions_semantically_equal(a: &str, b: &str) -> bool {
    let Some(pa) = parse_version_triplet(a) else {
        return true;
    };
    let Some(pb) = parse_version_triplet(b) else {
        return true;
    };
    pa == pb
}

fn parse_version_triplet(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+', ' '])
        .next()?;
    let nums: Vec<u32> = clean
        .split('.')
        .filter(|s| !s.is_empty())
        .map(|part| part.parse::<u32>().ok())
        .collect::<Option<Vec<_>>>()?;
    if nums.len() < 2 {
        return None;
    }
    Some((
        nums[0],
        nums[1],
        nums.get(2).copied().unwrap_or(0),
    ))
}

#[derive(Debug, Default)]
struct PackageJsonMeta {
    version: Option<String>,
    scripts: HashMap<String, String>,
    has_tauri_cli: bool,
    is_electron: bool,
}

impl PackageJsonMeta {
    fn pick_web_build_script(&self) -> Option<String> {
        let priority = [
            "build:release",
            "build:all",
            "build:ui",
            "build:mcp",
            "build:agy",
            "build",
        ];
        for key in priority {
            if let Some(cmd) = self.scripts.get(key) {
                if key == "build:release"
                    && cmd.trim_start().to_ascii_lowercase().starts_with("pwsh")
                    && !is_pwsh_available()
                {
                    continue;
                }
                return Some(key.to_string());
            }
        }
        None
    }
}

fn read_package_json_meta(dir: &Path) -> Option<PackageJsonMeta> {
    let raw = fs::read_to_string(dir.join("package.json")).ok()?;
    let json: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let version = json
        .get("version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let mut scripts = HashMap::new();
    if let Some(obj) = json.get("scripts").and_then(Value::as_object) {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                scripts.insert(k.clone(), s.to_string());
            }
        }
    }
    let has_dep = |name: &str| {
        json.get("dependencies")
            .and_then(|d| d.get(name))
            .is_some()
            || json
                .get("devDependencies")
                .and_then(|d| d.get(name))
                .is_some()
    };
    let has_tauri_cli = has_dep("@tauri-apps/cli");
    let is_electron = has_dep("electron")
        && (dir.join("dist").join("win-unpacked").is_dir() || has_dep("electron-builder"));
    Some(PackageJsonMeta {
        version,
        scripts,
        has_tauri_cli,
        is_electron,
    })
}

fn has_web_source_dir(dir: &Path) -> bool {
    ["src", "ui", "frontend", "web", "client", "server"]
        .iter()
        .any(|name| dir.join(name).is_dir())
}

fn collect_cargo_bin_names(dir: &Path) -> HashSet<String> {
    let mut names = HashSet::new();
    let Ok(raw) = fs::read_to_string(dir.join("Cargo.toml")) else {
        return names;
    };
    let Ok(val) = toml::from_str::<toml::Value>(raw.trim_start_matches('\u{feff}')) else {
        return names;
    };
    let mut extract = |v: &toml::Value| {
        if let Some(name) = v
            .get("package")
            .and_then(|p| p.get("name"))
            .and_then(|n| n.as_str())
        {
            names.insert(name.to_ascii_lowercase());
            names.insert(name.replace('-', "_").to_ascii_lowercase());
        }
        if let Some(bins) = v.get("bin").and_then(|b| b.as_array()) {
            for b in bins {
                if let Some(name) = b.get("name").and_then(|n| n.as_str()) {
                    names.insert(name.to_ascii_lowercase());
                }
            }
        }
    };
    extract(&val);
    if let Some(members) = val
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(|m| m.as_array())
    {
        for m in members {
            let Some(rel) = m.as_str() else {
                continue;
            };
            if rel.contains('*') {
                continue;
            }
            if let Ok(sub_raw) = fs::read_to_string(dir.join(rel).join("Cargo.toml"))
                && let Ok(sub_val) =
                    toml::from_str::<toml::Value>(sub_raw.trim_start_matches('\u{feff}'))
            {
                extract(&sub_val);
            }
        }
    }
    names
}

fn scan_source_scopes(root_dir: &Path) -> SourceScopeTimes {
    let mut scopes = SourceScopeTimes::default();

    const WATCH_FILES: &[&str] = &[
        "Cargo.toml",
        "Cargo.lock",
        "src-tauri/Cargo.toml",
        "src-tauri/tauri.conf.json",
        "src-tauri/build.rs",
        "tauri.conf.json",
        "package.json",
        "tsconfig.json",
        "index.html",
        "ui/index.html",
        "vite.config.ts",
        "vite.config.js",
        "vite.config.mts",
        "vite.desktop.config.ts",
        "vite.agy.config.ts",
        "vite.mcp.config.ts",
        "CMakeLists.txt",
        "go.mod",
        "mcp_config.json",
        "plugin.json",
    ];
    for rel in WATCH_FILES {
        let p = root_dir.join(rel);
        if let Some(ts) = file_mtime_secs(&p) {
            scopes.record(ts, rel);
        }
    }

    const WATCH_DIRS: &[&str] = &[
        "src",
        "crates",
        "src-tauri/src",
        "src-tauri/capabilities",
        "ui/src",
        "frontend/src",
        "web/src",
        "client/src",
        "server",
        "include",
    ];
    let mut visited = 0usize;
    for rel_dir in WATCH_DIRS {
        let dir = root_dir.join(rel_dir);
        if dir.is_dir() {
            walk_source_dir(&dir, root_dir, 0, 6, &mut visited, &mut scopes);
        }
        if visited >= MAX_SOURCE_WALK_FILES {
            break;
        }
    }

    scopes
}

fn walk_source_dir(
    dir: &Path,
    root_dir: &Path,
    depth: usize,
    max_depth: usize,
    visited: &mut usize,
    scopes: &mut SourceScopeTimes,
) {
    if depth > max_depth || *visited >= MAX_SOURCE_WALK_FILES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for item in entries.flatten() {
        if *visited >= MAX_SOURCE_WALK_FILES {
            return;
        }
        let path = item.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if path.is_dir() {
            if matches!(
                lower.as_str(),
                "target"
                    | "node_modules"
                    | ".git"
                    | "dist"
                    | "dist-mcp"
                    | "dist-agy"
                    | "dist-desktop"
                    | "build"
                    | "out"
                    | "gen"
                    | ".vite"
                    | ".agents"
                    | "docs"
                    | "plans"
                    | "__pycache__"
                    | "obj"
            ) {
                continue;
            }
            walk_source_dir(&path, root_dir, depth + 1, max_depth, visited, scopes);
        } else {
            *visited += 1;
            let rel = path
                .strip_prefix(root_dir)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| name.to_string());
            if is_build_relevant_rel_path(&rel)
                && let Ok(md) = item.metadata()
                && let Ok(t) = md.modified()
                && let Ok(dur) = t.duration_since(UNIX_EPOCH)
            {
                scopes.record(dur.as_secs() as i64, &rel);
            }
        }
    }
}

/// 严格区分「影响构建产物的源码/配置」与「文档/自动生成 schema」，防止纯文档提交或 gen 文件引起误报。
pub fn is_build_relevant_rel_path(rel_path: &str) -> bool {
    let norm = rel_path.replace('\\', "/");
    let lower = norm.trim_start_matches("./").to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    // 排除纯文档、步骤目录、产物目录与 Tauri 自动生成 schema
    for ignored_prefix in [
        ".agents/",
        ".git/",
        "docs/",
        "plans/",
        "target/",
        "node_modules/",
        "dist/",
        "dist-mcp/",
        "dist-agy/",
        "dist-desktop/",
        "build/",
        "out/",
        "src-tauri/gen/",
        "src-tauri/target/",
        ".vite/",
    ] {
        if lower.starts_with(ignored_prefix) {
            return false;
        }
    }
    if lower.ends_with(".md") || lower.ends_with(".txt") || lower.ends_with(".bak") {
        return false;
    }

    // 明确的构建配置文件
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    if matches!(
        file_name,
        "cargo.toml"
            | "cargo.lock"
            | "package.json"
            | "tsconfig.json"
            | "tauri.conf.json"
            | "cmakelists.txt"
            | "go.mod"
            | "go.sum"
            | "mcp_config.json"
            | "plugin.json"
            | "index.html"
    ) {
        return true;
    }
    if lower.starts_with("src-tauri/capabilities/") && lower.ends_with(".json") {
        return true;
    }

    const CODE_EXTS: &[&str] = &[
        ".rs", ".toml", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts", ".css",
        ".scss", ".less", ".html", ".vue", ".svelte", ".c", ".cc", ".cpp", ".cxx", ".h", ".hpp",
        ".wgsl", ".glsl", ".hlsl", ".cs", ".csproj", ".sln", ".go", ".cmake", ".ico", ".icns",
    ];
    CODE_EXTS.iter().any(|ext| lower.ends_with(ext))
}

fn is_frontend_rel_path(lower: &str) -> bool {
    if lower.starts_with("ui/")
        || lower.starts_with("frontend/")
        || lower.starts_with("web/")
        || lower.starts_with("client/")
    {
        return true;
    }
    let file_name = lower.rsplit('/').next().unwrap_or(lower);
    if matches!(
        file_name,
        "package.json" | "tsconfig.json" | "index.html"
    ) || file_name.starts_with("vite.")
    {
        return true;
    }
    const FRONTEND_EXTS: &[&str] = &[
        ".ts", ".tsx", ".js", ".jsx", ".css", ".scss", ".less", ".html", ".vue", ".svelte",
    ];
    FRONTEND_EXTS.iter().any(|ext| lower.ends_with(ext))
}

fn is_rust_core_rel_path(lower: &str) -> bool {
    if lower.starts_with("src-tauri/") {
        return false;
    }
    lower == "cargo.toml"
        || lower == "cargo.lock"
        || lower.ends_with(".rs")
        || lower.ends_with("cargo.toml")
        || lower.ends_with(".wgsl")
        || lower.ends_with(".glsl")
        || lower.ends_with(".hlsl")
}

#[derive(Debug, Default)]
struct GitSourceState {
    head_short: Option<String>,
    head_time: Option<i64>,
    source_commit_time: Option<i64>,
    rust_commit_time: Option<i64>,
    frontend_commit_time: Option<i64>,
    dirty: bool,
}

fn inspect_git_source_state(root_dir: &Path, scopes: &mut SourceScopeTimes) -> GitSourceState {
    if !root_dir.join(".git").exists() {
        return GitSourceState::default();
    }

    let mut state = GitSourceState::default();

    // 1. 读取 HEAD 短哈希与提交时间
    if let Some(out) = run_git_readonly(root_dir, &["log", "-1", "--format=%ct\x1f%h"]) {
        let mut parts = out.trim().split('\x1f');
        if let Some(ts_str) = parts.next()
            && let Ok(ts) = ts_str.parse::<i64>()
        {
            state.head_time = Some(ts);
        }
        if let Some(sha) = parts.next()
            && !sha.is_empty()
        {
            state.head_short = Some(sha.to_string());
        }
    }

    // 2. 分别读取「源码总域 / Rust 核心 / 前端」的最新有效代码提交时间（彻底忽略 .agents/docs/*.md）
    let all_paths = existing_rel_paths(
        root_dir,
        &[
            "src",
            "crates",
            "src-tauri/src",
            "src-tauri/Cargo.toml",
            "src-tauri/tauri.conf.json",
            "src-tauri/build.rs",
            "src-tauri/capabilities",
            "ui/src",
            "ui/index.html",
            "frontend/src",
            "web/src",
            "client/src",
            "server",
            "include",
            "Cargo.toml",
            "Cargo.lock",
            "package.json",
            "tsconfig.json",
            "index.html",
            "vite.config.ts",
            "vite.desktop.config.ts",
            "vite.agy.config.ts",
            "vite.mcp.config.ts",
            "CMakeLists.txt",
            "go.mod",
            "mcp_config.json",
            "plugin.json",
        ],
    );
    state.source_commit_time = git_latest_commit_time_for_paths(root_dir, &all_paths);

    let rust_paths = existing_rel_paths(root_dir, &["src", "crates", "Cargo.toml", "Cargo.lock"]);
    state.rust_commit_time = git_latest_commit_time_for_paths(root_dir, &rust_paths);

    let ui_paths = existing_rel_paths(
        root_dir,
        &[
            "ui/src",
            "ui/index.html",
            "frontend/src",
            "web/src",
            "client/src",
            "package.json",
            "tsconfig.json",
            "index.html",
            "vite.config.ts",
            "vite.desktop.config.ts",
            "vite.agy.config.ts",
            "vite.mcp.config.ts",
        ],
    );
    state.frontend_commit_time = git_latest_commit_time_for_paths(root_dir, &ui_paths);

    // 3. 只读扫描工作区脏改动，将未提交的源码改动直接纳入 mtime（大型仓库即使触发遍历上限也能 100% 检出）
    if let Some(status_out) =
        run_git_readonly(root_dir, &["status", "--porcelain", "--untracked-files=normal"])
    {
        for line in status_out.lines() {
            if line.len() < 4 {
                continue;
            }
            let raw_rel = line[3..].trim();
            // 处理重命名 "old -> new"
            let rel = raw_rel
                .rsplit_once(" -> ")
                .map(|(_, r)| r)
                .unwrap_or(raw_rel)
                .trim_matches('"');
            if !is_build_relevant_rel_path(rel) {
                continue;
            }
            state.dirty = true;
            let full = root_dir.join(rel);
            if let Some(ts) = file_mtime_secs(&full) {
                scopes.record(ts, rel);
            }
        }
    }

    state
}

fn existing_rel_paths<'a>(root_dir: &Path, candidates: &[&'a str]) -> Vec<&'a str> {
    candidates
        .iter()
        .copied()
        .filter(|rel| root_dir.join(rel).exists())
        .collect()
}

fn git_latest_commit_time_for_paths(root_dir: &Path, rel_paths: &[&str]) -> Option<i64> {
    if rel_paths.is_empty() {
        return None;
    }
    let mut args: Vec<&str> = vec!["log", "-1", "--format=%ct", "--"];
    args.extend_from_slice(rel_paths);
    run_git_readonly(root_dir, &args)?
        .trim()
        .parse::<i64>()
        .ok()
}

fn run_git_readonly(root_dir: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(root_dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn file_mtime_secs(path: &Path) -> Option<i64> {
    let md = fs::metadata(path).ok()?;
    if !md.is_file() {
        return None;
    }
    md.modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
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
    use crate::model::McpMeta;
    use std::thread;
    use std::time::Duration;
    use tempfile::TempDir;

    fn make_tauri_mcp_entry(root: &Path, mcp_cmd: &str) -> AppEntry {
        AppEntry {
            id: "app_tauri_test".to_string(),
            name: "Demo Tauri".to_string(),
            original_name: "Demo Tauri".to_string(),
            kind: AppKind::TauriMcp,
            root_path: normalize_path_str(root),
            entry_path: normalize_path_str(root),
            mcp: Some(McpMeta {
                config_path: normalize_path_str(root.join("mcp_config.json")),
                server_name: "demo".to_string(),
                plugin_root: normalize_path_str(root),
                command: mcp_cmd.to_string(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn detects_missing_release_and_partial_missing_mcp_binary_for_tauri_mcp() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("src-tauri/src")).unwrap();
        fs::create_dir_all(root.join("ui/src")).unwrap();
        fs::create_dir_all(root.join("scripts")).unwrap();
        fs::write(root.join("Cargo.toml"), "[workspace]\nmembers=[\".\",\"src-tauri\"]\n").unwrap();
        fs::write(
            root.join("src-tauri/tauri.conf.json"),
            r#"{"productName":"WinDemo","mainBinaryName":"win-demo","version":"0.2.0"}"#,
        )
        .unwrap();
        fs::write(
            root.join("mcp_config.json"),
            r#"{"mcpServers":{"demo":{"command":"./target/release/win-demo-mcp.exe","args":[]}}}"#,
        )
        .unwrap();
        fs::write(root.join("scripts/build-release.ps1"), "# release script\n").unwrap();
        fs::write(root.join("ui/src/App.tsx"), "export const App = () => null;\n").unwrap();

        let app = make_tauri_mcp_entry(root, "./target/release/win-demo-mcp.exe");

        // 1. 桌面与 MCP 均未构建 -> MissingRelease，且推荐构建指令命中 scripts/build-release.ps1
        let info1 = check_app_freshness_full(&app);
        assert!(info1.is_source_project);
        assert_eq!(info1.project_tech, "Tauri v2 + MCP");
        assert_eq!(info1.status, BuildFreshnessStatus::MissingRelease);
        assert!(!info1.release_exists);
        assert_eq!(info1.artifacts.len(), 2);
        assert!(info1.artifacts.iter().all(|a| !a.exists));
        let rec = info1.recommended_build.as_ref().unwrap();
        assert!(rec.args.iter().any(|a| a.contains("scripts/build-release.ps1")));

        // 2. 仅有桌面 Release，缺少 MCP 服务二进制（还原 win-software-mgr 现状）-> 仍判定 MissingRelease 并指出缺 MCP 服务
        fs::create_dir_all(root.join("target/release")).unwrap();
        fs::write(root.join("target/release/win-demo.exe"), b"MZ").unwrap();
        let info2 = check_app_freshness_full(&app);
        assert_eq!(info2.status, BuildFreshnessStatus::MissingRelease);
        assert!(info2.hint.contains("MCP 服务"));
        assert!(info2.artifacts[0].exists);
        assert!(!info2.artifacts[1].exists);

        // 3. 补全 MCP 二进制且晚于源码 -> UpToDate
        fs::write(root.join("target/release/win-demo-mcp.exe"), b"MZ").unwrap();
        let info3 = check_app_freshness_full(&app);
        assert_eq!(info3.status, BuildFreshnessStatus::UpToDate);
        assert!(info3.release_exists);
        assert!(!info3.source_is_newer);
    }

    #[test]
    fn distinguishes_debug_only_and_ignores_docs_or_gen_changes() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::write(root.join("Cargo.toml"), "[package]\nname = \"solo\"\nversion = \"0.1.0\"\n").unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(root.join("target/debug/solo.exe"), b"MZ").unwrap();

        let app = AppEntry {
            id: "app_solo".to_string(),
            name: "solo".to_string(),
            kind: AppKind::SourceExe,
            root_path: normalize_path_str(root),
            entry_path: normalize_path_str(root.join("target/debug/solo.exe")),
            ..Default::default()
        };

        // 仅有 Debug -> MissingRelease 且 has_debug_only=true，推荐命令仍为 cargo build --release
        let info_dbg = check_app_freshness_full(&app);
        assert_eq!(info_dbg.status, BuildFreshnessStatus::MissingRelease);
        assert!(info_dbg.has_debug_only);
        assert!(
            info_dbg
                .recommended_build
                .as_ref()
                .unwrap()
                .args
                .contains(&"--release".to_string())
        );

        // 补齐 Release 后写文档与 src-tauri/gen 不应触发过期
        fs::create_dir_all(root.join("target/release")).unwrap();
        fs::write(root.join("target/release/solo.exe"), b"MZ").unwrap();
        assert!(!is_build_relevant_rel_path(".agents/steps/5/README.md"));
        assert!(!is_build_relevant_rel_path("src-tauri/gen/schemas/desktop-schema.json"));
        assert!(is_build_relevant_rel_path("src-tauri/tauri.conf.json"));
        assert!(is_build_relevant_rel_path("ui/src/App.tsx"));

        let info_ok = check_app_freshness_full(&app);
        assert_eq!(info_ok.status, BuildFreshnessStatus::UpToDate);

        // 等待 3 秒后修改 src/main.rs -> Outdated 并指出具体变动文件
        thread::sleep(Duration::from_secs(3));
        fs::write(root.join("src/main.rs"), "fn main() { println!(\"v2\"); }\n").unwrap();
        let info_stale = check_app_freshness_full(&app);
        assert_eq!(info_stale.status, BuildFreshnessStatus::Outdated);
        assert_eq!(info_stale.newest_source_file.as_deref(), Some("src/main.rs"));
    }

    #[test]
    fn infers_node_vite_mcp_build_script_and_upgrades_broken_tauri_build_default() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("dist")).unwrap();
        fs::write(
            root.join("package.json"),
            r#"{"name":"art-studio","version":"1.0.0","scripts":{"build:ui":"vite build","start":"node server/index.mjs"}}"#,
        )
        .unwrap();
        fs::write(
            root.join("mcp_config.json"),
            r#"{"mcpServers":{"art":{"command":"node","args":["server/index.mjs"]}}}"#,
        )
        .unwrap();
        fs::write(root.join("src/index.ts"), "export {};\n").unwrap();
        fs::write(root.join("dist/index.html"), "<html></html>").unwrap();

        let rec = infer_recommended_build_config(root, AppKind::TauriMcp, None).unwrap();
        assert_eq!(rec.command, "npm");
        assert_eq!(rec.args, vec!["run", "build:ui"]);

        let old_broken = BuildConfig {
            command: "npm".to_string(),
            args: vec!["run".to_string(), "tauri:build".to_string()],
            working_dir: Some(normalize_path_str(root)),
        };
        assert!(should_upgrade_legacy_build_config(
            root,
            AppKind::TauriMcp,
            &old_broken
        ));

        let app = make_tauri_mcp_entry(root, "node");
        let fresh = check_app_freshness_full(&app);
        assert!(fresh.is_source_project);
        assert_eq!(fresh.project_tech, "Node / Vite MCP");
        assert_eq!(fresh.status, BuildFreshnessStatus::UpToDate);
    }

    #[test]
    fn compares_semantic_versions_ignoring_pe_fourth_zero() {
        assert!(versions_semantically_equal("0.1.0", "0.1.0.0"));
        assert!(versions_semantically_equal("v0.2.0-dev", "0.2.0.0"));
        assert!(!versions_semantically_equal("0.2.0", "0.1.0.0"));
    }

    #[test]
    fn detects_node_launched_cargo_mcp_bin_missing_in_tauri_workspace() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("src-tauri/src")).unwrap();
        fs::create_dir_all(root.join("dist")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\".\", \"src-tauri\"]\nresolver = \"2\"\n\n[package]\nname = \"agy-scenes\"\nversion = \"0.2.0\"\n\n[[bin]]\nname = \"agy-scenes-mcp\"\npath = \"src/bin/agy_scenes_mcp.rs\"\n",
        )
        .unwrap();
        fs::write(
            root.join("src-tauri/tauri.conf.json"),
            r#"{"productName":"Ash Editor","mainBinaryName":"ash-editor","version":"0.2.0"}"#,
        )
        .unwrap();
        fs::write(
            root.join("mcp_config.json"),
            r#"{"mcpServers":{"agy-scenes":{"command":"node","args":["${PLUGIN_ROOT}/scripts/launch-mcp.mjs"]}}}"#,
        )
        .unwrap();
        fs::write(root.join("dist/agy-app.html"), "<html></html>").unwrap();

        let app = make_tauri_mcp_entry(root, "node");
        let info = check_app_freshness_full(&app);
        assert_eq!(info.status, BuildFreshnessStatus::MissingRelease);
        assert!(
            info.artifacts.iter().any(|a| a.label == "MCP 服务" && !a.exists),
            "expected missing MCP 服务 artifact, got {:?}",
            info.artifacts
        );
    }
}
