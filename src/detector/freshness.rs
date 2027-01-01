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
use sha2::{Digest, Sha256};

use crate::detector::source_exe::{SourceTargetInfo, discover_source_targets};
use crate::model::{
    AppEntry, AppKind, ArtifactCheckItem, BuildConfig, BuildFreshnessStatus, BuildPreset,
    FreshnessInfo,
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

/// 智能推断该源码工程的全部可选构建方案（供前端下拉选择）：
/// - 双宿 `Tauri v2 + MCP` 默认方案为「MCP 服务 + 前端」（不强制构建耗时的桌面壳 Release），同时提供「仅 MCP 前端包（秒级）」「MCP 调试版（Debug 快编）」「全套构建（含桌面 Release）」「仅桌面 Release」；
/// - 纯 Node / Vite MCP 默认「MCP 前端包」；
/// - 纯 Tauri 源码默认「全套前后端 Release」，可选「仅前端」「仅 Rust 后端 Release」；
/// - Rust / CMake / .NET / Go 源码 EXE 默认 Release，可选 Debug。
pub fn infer_build_presets(
    root_dir: &Path,
    kind: AppKind,
    active_exe: Option<&Path>,
) -> Vec<BuildPreset> {
    if !root_dir.is_dir() {
        return Vec::new();
    }
    if let Ok(Some((_, manifest))) = crate::detector::manifest::load_manifest(root_dir)
        && !manifest.builds.is_empty()
    {
        return crate::detector::manifest::build_manifest_presets(root_dir, &manifest);
    }
    let root_norm = normalize_path_str(root_dir);
    let pkg = read_package_json_meta(root_dir);
    let ps_cmd = preferred_powershell_cmd().to_string();
    let has_release_script = root_dir.join("scripts/build-release.ps1").is_file();
    let script_caps = if has_release_script {
        inspect_build_release_ps1(root_dir)
    } else {
        BuildReleaseScriptCaps::default()
    };

    // 1. Tauri 源码工程（分为「双宿 Tauri + MCP」与「纯 Tauri 桌面源码」）
    if has_tauri_conf(root_dir) {
        let has_mcp = root_dir.join("mcp_config.json").is_file() || kind == AppKind::TauriMcp;
        if has_mcp {
            let mut presets = Vec::new();
            let mcp_bin = find_cargo_mcp_bin(root_dir);
            let mcp_ui_script = pkg.as_ref().and_then(|p| p.pick_mcp_ui_script());
            let desktop_ui_script = pkg.as_ref().and_then(|p| p.pick_desktop_ui_script());

            // 1a. 默认方案：MCP 服务 + MCP 前端包（跳过慢速桌面壳 Release）
            let mcp_default_cfg = if has_release_script && script_caps.has_skip_tauri {
                Some(ps_file_cfg(
                    &ps_cmd,
                    &root_norm,
                    &["scripts/build-release.ps1", "-SkipTauri"],
                ))
            } else if has_release_script && script_caps.has_target_mcp_server {
                Some(ps_file_cfg(
                    &ps_cmd,
                    &root_norm,
                    &["scripts/build-release.ps1", "-Target", "mcp-server"],
                ))
            } else if has_release_script
                && script_caps.target_is_array
                && script_caps.has_target_agy
                && script_caps.has_target_mcp
            {
                Some(ps_file_cfg(
                    &ps_cmd,
                    &root_norm,
                    &["scripts/build-release.ps1", "-Target", "agy,mcp"],
                ))
            } else if has_release_script
                && script_caps.has_target_ui
                && script_caps.has_target_mcp
            {
                Some(ps_chain_cfg(
                    &ps_cmd,
                    &root_norm,
                    &[
                        "& scripts/build-release.ps1 -Target ui".to_string(),
                        "& scripts/build-release.ps1 -Target mcp".to_string(),
                    ],
                ))
            } else if let Some(ref bin) = mcp_bin {
                let mut steps = Vec::new();
                if let Some(ref s) = mcp_ui_script {
                    steps.push(format!("npm run {s}"));
                }
                steps.push(bin.cargo_build_cmd(true));
                Some(if steps.len() == 1 {
                    BuildConfig {
                        command: "cargo".to_string(),
                        args: bin.cargo_build_args(true),
                        working_dir: Some(root_norm.clone()),
                    }
                } else {
                    ps_chain_cfg(&ps_cmd, &root_norm, &steps)
                })
            } else {
                mcp_ui_script.as_ref().map(|s| BuildConfig {
                    command: "npm".to_string(),
                    args: vec!["run".to_string(), s.clone()],
                    working_dir: Some(root_norm.clone()),
                })
            };

            if let Some(cfg) = mcp_default_cfg {
                presets.push(BuildPreset {
                    id: "mcp_default".to_string(),
                    label: "MCP 服务 + 前端（默认）".to_string(),
                    description: "仅构建右侧直显所需的 MCP 前端包与 Rust MCP 后端，跳过桌面壳 Release"
                        .to_string(),
                    is_default: true,
                    config: cfg,
                });
            }

            // 1b. 仅构建 MCP 前端包（秒级）
            let mcp_ui_only_cfg = if has_release_script && script_caps.has_target_mcp_ui {
                Some(ps_file_cfg(
                    &ps_cmd,
                    &root_norm,
                    &["scripts/build-release.ps1", "-Target", "mcp-ui"],
                ))
            } else {
                mcp_ui_script.as_ref().map(|s| BuildConfig {
                    command: "npm".to_string(),
                    args: vec!["run".to_string(), s.clone()],
                    working_dir: Some(root_norm.clone()),
                })
            };
            if let Some(cfg) = mcp_ui_only_cfg
                && presets.iter().all(|p| p.config != cfg)
            {
                presets.push(BuildPreset {
                    id: "mcp_ui".to_string(),
                    label: "仅 MCP 前端包（秒级）".to_string(),
                    description: "只改界面或样式时 1~3 秒重新生成单文件前端，不重编 Rust".to_string(),
                    is_default: presets.is_empty(),
                    config: cfg,
                });
            }

            // 1c. MCP 调试版（Debug 快编，跳过 LTO，配合 MCP 宿主 Debug 回退直接右侧直显）
            if let Some(ref bin) = mcp_bin {
                let mut steps = Vec::new();
                if let Some(ref s) = mcp_ui_script {
                    steps.push(format!("npm run {s}"));
                }
                steps.push(bin.cargo_build_cmd(false));
                let dbg_cfg = if steps.len() == 1 {
                    BuildConfig {
                        command: "cargo".to_string(),
                        args: bin.cargo_build_args(false),
                        working_dir: Some(root_norm.clone()),
                    }
                } else {
                    ps_chain_cfg(&ps_cmd, &root_norm, &steps)
                };
                presets.push(BuildPreset {
                    id: "mcp_debug".to_string(),
                    label: "MCP 调试版（Debug 快编）".to_string(),
                    description: "跳过 Release/LTO 优化快速编译 Debug 版 MCP 后端与前端，供右侧直显调试"
                        .to_string(),
                    is_default: false,
                    config: dbg_cfg,
                });
            }

            // 1d. 全套构建（前端 + MCP + 桌面 Release）
            let full_cfg = if has_release_script {
                Some(ps_file_cfg(
                    &ps_cmd,
                    &root_norm,
                    &["scripts/build-release.ps1"],
                ))
            } else {
                infer_dual_host_tauri_mcp_build_config(root_dir, pkg.as_ref())
                    .or_else(|| infer_standalone_tauri_full_build_config(root_dir, pkg.as_ref()))
                    .or_else(|| infer_fallback_tauri_build_config(root_dir, pkg.as_ref()))
            };
            if let Some(cfg) = full_cfg {
                presets.push(BuildPreset {
                    id: "full_all".to_string(),
                    label: "全套构建（前端 + MCP + 桌面 Release）".to_string(),
                    description: "一次把前端包、MCP 服务与独立桌面窗 Release 全部构建到最新"
                        .to_string(),
                    is_default: presets.is_empty(),
                    config: cfg,
                });
            }

            // 1e. 仅桌面 Release（独立窗）
            let desktop_only_cfg = if has_release_script
                && script_caps.target_is_array
                && script_caps.has_target_ui
                && script_caps.has_target_desktop
            {
                Some(ps_file_cfg(
                    &ps_cmd,
                    &root_norm,
                    &["scripts/build-release.ps1", "-Target", "ui,desktop"],
                ))
            } else if has_release_script
                && script_caps.has_target_ui
                && script_caps.has_target_desktop
            {
                Some(ps_chain_cfg(
                    &ps_cmd,
                    &root_norm,
                    &[
                        "& scripts/build-release.ps1 -Target ui".to_string(),
                        "& scripts/build-release.ps1 -Target desktop".to_string(),
                    ],
                ))
            } else if tauri_has_custom_protocol_feature(root_dir) {
                let mut steps = Vec::new();
                if let Some(ref s) = desktop_ui_script {
                    steps.push(format!("npm run {s}"));
                }
                steps.push(
                    "cargo build --release --manifest-path src-tauri/Cargo.toml --features custom-protocol"
                        .to_string(),
                );
                Some(ps_chain_cfg(&ps_cmd, &root_norm, &steps))
            } else {
                infer_fallback_tauri_build_config(root_dir, pkg.as_ref())
            };
            if let Some(cfg) = desktop_only_cfg
                && presets.iter().all(|p| p.config != cfg)
            {
                presets.push(BuildPreset {
                    id: "desktop_only".to_string(),
                    label: "仅桌面 Release（独立窗）".to_string(),
                    description: "仅构建「另开独立窗」使用的桌面端前端与 Tauri 外壳 Release"
                        .to_string(),
                    is_default: false,
                    config: cfg,
                });
            }

            return presets;
        }

        // 纯 Tauri v2 源码工程（无 MCP）
        let mut presets = Vec::new();
        let full_cfg = if has_release_script {
            Some(ps_file_cfg(
                &ps_cmd,
                &root_norm,
                &["scripts/build-release.ps1"],
            ))
        } else {
            infer_standalone_tauri_full_build_config(root_dir, pkg.as_ref())
                .or_else(|| infer_fallback_tauri_build_config(root_dir, pkg.as_ref()))
        };
        if let Some(cfg) = full_cfg {
            presets.push(BuildPreset {
                id: "full_all".to_string(),
                label: "全套前后端 Release（默认）".to_string(),
                description: "依次构建前端生产包与 Tauri Rust 桌面端 Release".to_string(),
                is_default: true,
                config: cfg,
            });
        }
        if let Some(ref s) = pkg.as_ref().and_then(|p| p.pick_desktop_ui_script()) {
            presets.push(BuildPreset {
                id: "ui_only".to_string(),
                label: "仅构建前端".to_string(),
                description: "仅重新打包桌面前端资源，不重编 Rust 后端".to_string(),
                is_default: false,
                config: BuildConfig {
                    command: "npm".to_string(),
                    args: vec!["run".to_string(), s.clone()],
                    working_dir: Some(root_norm.clone()),
                },
            });
        }
        if tauri_has_custom_protocol_feature(root_dir) {
            presets.push(BuildPreset {
                id: "rust_release".to_string(),
                label: "仅 Rust 后端 Release".to_string(),
                description: "直接编译 Tauri Rust 桌面 Release（需前端产物已存在）".to_string(),
                is_default: false,
                config: BuildConfig {
                    command: "cargo".to_string(),
                    args: vec![
                        "build".to_string(),
                        "--release".to_string(),
                        "--manifest-path".to_string(),
                        "src-tauri/Cargo.toml".to_string(),
                        "--features".to_string(),
                        "custom-protocol".to_string(),
                    ],
                    working_dir: Some(root_norm),
                },
            });
        }
        return presets;
    }

    // 2. 非 Tauri 但自带 scripts/build-release.ps1 的源码工程
    if has_release_script {
        return vec![BuildPreset {
            id: "release".to_string(),
            label: "Release 构建脚本（默认）".to_string(),
            description: "执行仓库根目录自带的 scripts/build-release.ps1".to_string(),
            is_default: true,
            config: ps_file_cfg(&ps_cmd, &root_norm, &["scripts/build-release.ps1"]),
        }];
    }

    // 3. Rust / Cargo 源码 EXE
    if root_dir.join("Cargo.toml").is_file() {
        let mut rel_args = vec!["build".to_string(), "--release".to_string()];
        let mut dbg_args = vec!["build".to_string()];
        if let Some(exe) = active_exe
            && exe
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            && let Some(stem) = exe.file_stem().and_then(|s| s.to_str())
        {
            let hints = collect_cargo_bin_names(root_dir);
            if hints.contains(&stem.to_ascii_lowercase()) {
                rel_args.push("--bin".to_string());
                rel_args.push(stem.to_string());
                dbg_args.push("--bin".to_string());
                dbg_args.push(stem.to_string());
            }
        }
        return vec![
            BuildPreset {
                id: "release".to_string(),
                label: "构建 Release（默认）".to_string(),
                description: "构建带优化的正式版 Release 可执行文件".to_string(),
                is_default: true,
                config: BuildConfig {
                    command: "cargo".to_string(),
                    args: rel_args,
                    working_dir: Some(root_norm.clone()),
                },
            },
            BuildPreset {
                id: "debug".to_string(),
                label: "构建 Debug（快速调试）".to_string(),
                description: "跳过优化快速编译 Debug 版本用于本地调试".to_string(),
                is_default: false,
                config: BuildConfig {
                    command: "cargo".to_string(),
                    args: dbg_args,
                    working_dir: Some(root_norm),
                },
            },
        ];
    }

    // 4. CMake
    if root_dir.join("CMakeLists.txt").is_file() {
        return vec![
            BuildPreset {
                id: "release".to_string(),
                label: "CMake Release（默认）".to_string(),
                description: "使用 CMake 构建 Release 目标".to_string(),
                is_default: true,
                config: BuildConfig {
                    command: "cmake".to_string(),
                    args: vec![
                        "--build".to_string(),
                        "build".to_string(),
                        "--config".to_string(),
                        "Release".to_string(),
                    ],
                    working_dir: Some(root_norm.clone()),
                },
            },
            BuildPreset {
                id: "debug".to_string(),
                label: "CMake Debug".to_string(),
                description: "使用 CMake 快速构建 Debug 目标".to_string(),
                is_default: false,
                config: BuildConfig {
                    command: "cmake".to_string(),
                    args: vec![
                        "--build".to_string(),
                        "build".to_string(),
                        "--config".to_string(),
                        "Debug".to_string(),
                    ],
                    working_dir: Some(root_norm),
                },
            },
        ];
    }

    // 5. .NET
    if has_file_with_ext(root_dir, "sln") || has_file_with_ext(root_dir, "csproj") {
        return vec![
            BuildPreset {
                id: "release".to_string(),
                label: ".NET Release（默认）".to_string(),
                description: "使用 dotnet 构建 Release 配置".to_string(),
                is_default: true,
                config: BuildConfig {
                    command: "dotnet".to_string(),
                    args: vec!["build".to_string(), "-c".to_string(), "Release".to_string()],
                    working_dir: Some(root_norm.clone()),
                },
            },
            BuildPreset {
                id: "debug".to_string(),
                label: ".NET Debug".to_string(),
                description: "使用 dotnet 构建 Debug 配置".to_string(),
                is_default: false,
                config: BuildConfig {
                    command: "dotnet".to_string(),
                    args: vec!["build".to_string(), "-c".to_string(), "Debug".to_string()],
                    working_dir: Some(root_norm),
                },
            },
        ];
    }

    // 6. Go
    if root_dir.join("go.mod").is_file() {
        return vec![BuildPreset {
            id: "release".to_string(),
            label: "Go 构建（默认）".to_string(),
            description: "执行 go build 编译可执行文件".to_string(),
            is_default: true,
            config: BuildConfig {
                command: "go".to_string(),
                args: vec!["build".to_string(), ".".to_string()],
                working_dir: Some(root_norm),
            },
        }];
    }

    // 7. Node / Vite MCP 或 Electron
    if let Some(p) = pkg
        && (p.is_electron || has_web_source_dir(root_dir) || kind == AppKind::TauriMcp)
        && let Some(script) = p.pick_web_build_script()
    {
        return vec![BuildPreset {
            id: "mcp_ui".to_string(),
            label: if kind == AppKind::TauriMcp {
                "MCP 前端包（默认）".to_string()
            } else {
                "前端生产构建（默认）".to_string()
            },
            description: format!("执行 npm run {script} 构建最新前端产物"),
            is_default: true,
            config: BuildConfig {
                command: "npm".to_string(),
                args: vec!["run".to_string(), script],
                working_dir: Some(root_norm),
            },
        }];
    }

    Vec::new()
}

/// 智能推断适合该源码工程与本机 Windows 环境的默认构建指令（双宿 Tauri+MCP 默认仅编 MCP 服务 + 前端）。
pub fn infer_recommended_build_config(
    root_dir: &Path,
    kind: AppKind,
    active_exe: Option<&Path>,
) -> Option<BuildConfig> {
    let presets = infer_build_presets(root_dir, kind, active_exe);
    presets
        .iter()
        .find(|p| p.is_default)
        .or_else(|| presets.first())
        .map(|p| p.config.clone())
}

fn ps_file_cfg(ps_cmd: &str, root_norm: &str, tail_args: &[&str]) -> BuildConfig {
    let mut args = vec![
        "-NoProfile".to_string(),
        "-ExecutionPolicy".to_string(),
        "Bypass".to_string(),
        "-File".to_string(),
    ];
    for a in tail_args {
        args.push((*a).to_string());
    }
    BuildConfig {
        command: ps_cmd.to_string(),
        args,
        working_dir: Some(root_norm.to_string()),
    }
}

fn ps_chain_cfg(ps_cmd: &str, root_norm: &str, steps: &[String]) -> BuildConfig {
    let mut script = String::new();
    for (idx, step) in steps.iter().enumerate() {
        if idx > 0 {
            script.push_str("; ");
        }
        script.push_str(step);
        if idx + 1 < steps.len() {
            script.push_str("; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }");
        } else {
            script.push_str("; exit $LASTEXITCODE");
        }
    }
    BuildConfig {
        command: ps_cmd.to_string(),
        args: vec![
            "-NoProfile".to_string(),
            "-ExecutionPolicy".to_string(),
            "Bypass".to_string(),
            "-Command".to_string(),
            script,
        ],
        working_dir: Some(root_norm.to_string()),
    }
}

#[derive(Debug, Default)]
struct BuildReleaseScriptCaps {
    has_skip_tauri: bool,
    target_is_array: bool,
    has_target_ui: bool,
    has_target_agy: bool,
    has_target_mcp: bool,
    has_target_mcp_ui: bool,
    has_target_mcp_server: bool,
    has_target_desktop: bool,
}

fn inspect_build_release_ps1(root_dir: &Path) -> BuildReleaseScriptCaps {
    let Ok(raw) = fs::read_to_string(root_dir.join("scripts/build-release.ps1")) else {
        return BuildReleaseScriptCaps::default();
    };
    let head: String = raw.lines().take(45).collect::<Vec<_>>().join("\n");
    let lower = head.to_ascii_lowercase();
    BuildReleaseScriptCaps {
        has_skip_tauri: lower.contains("$skiptauri"),
        target_is_array: lower.contains("[string[]]$target"),
        has_target_ui: lower.contains("'ui'") || lower.contains("\"ui\""),
        has_target_agy: lower.contains("'agy'") || lower.contains("\"agy\""),
        has_target_mcp: lower.contains("'mcp'") || lower.contains("\"mcp\""),
        has_target_mcp_ui: lower.contains("'mcp-ui'") || lower.contains("\"mcp-ui\""),
        has_target_mcp_server: lower.contains("'mcp-server'") || lower.contains("\"mcp-server\""),
        has_target_desktop: lower.contains("'desktop'") || lower.contains("\"desktop\""),
    }
}

fn infer_fallback_tauri_build_config(
    root_dir: &Path,
    pkg: Option<&PackageJsonMeta>,
) -> Option<BuildConfig> {
    let root_norm = normalize_path_str(root_dir);
    if let Some(p) = pkg {
        if let Some(val) = p.scripts.get("build:release")
            && (!val.trim_start().to_ascii_lowercase().starts_with("pwsh") || is_pwsh_available())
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
    None
}

/// 判断历史清册中存留的构建配置是否属于旧版自动探测产生的失效/次优默认值（便于启动时无痛自愈，不覆盖用户自定义命令）。
pub fn should_upgrade_legacy_build_config(
    root_dir: &Path,
    kind: AppKind,
    cfg: &BuildConfig,
) -> bool {
    if let Ok(Some((_, manifest))) = crate::detector::manifest::load_manifest(root_dir)
        && !manifest.builds.is_empty()
    {
        return false;
    }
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
        if kind == AppKind::TauriMcp
            && (root_dir.join("scripts/build-release.ps1").is_file()
                || (has_tauri_conf(root_dir) && find_cargo_mcp_bin(root_dir).is_some()))
        {
            return true;
        }
    }

    // 双宿 Tauri+MCP 旧版因未识别 src-tauri/Cargo.toml 遗留的纯前端默认构建（如 `npm run build:mcp`），
    // 若仓库实际含 Rust MCP 后端或 scripts/build-release.ps1，则无痛升级为同时构建前端+后端的默认方案
    let is_frontend_only_npm = cfg.command.eq_ignore_ascii_case("npm")
        && cfg.args.len() == 2
        && cfg.args[0] == "run"
        && matches!(
            cfg.args[1].as_str(),
            "build:mcp" | "build:agy" | "build:ui" | "build"
        );
    if is_frontend_only_npm
        && kind == AppKind::TauriMcp
        && has_tauri_conf(root_dir)
        && (root_dir.join("scripts/build-release.ps1").is_file()
            || find_cargo_mcp_bin(root_dir).is_some())
        && let Some(rec) = infer_recommended_build_config(root_dir, kind, None)
        && rec != *cfg
    {
        return true;
    }

    // 双宿 Tauri+MCP 旧版自动探测的全量 `scripts/build-release.ps1`（无 -Target / -SkipTauri）无痛切换为新的默认 MCP 方案
    let is_old_full_ps1 = (cfg.command.eq_ignore_ascii_case("powershell")
        || cfg.command.eq_ignore_ascii_case("pwsh"))
        && cfg.args
            == [
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                "scripts/build-release.ps1",
            ];
    if is_old_full_ps1
        && kind == AppKind::TauriMcp
        && let Some(rec) = infer_recommended_build_config(root_dir, kind, None)
        && rec.args != cfg.args
    {
        return true;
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

    // 最高优先级：若存在 `app-platform.toml` 声明式清单，完全按文本声明核验产物与构建方案，跳过启发式猜测
    if let Ok(Some((_, manifest))) = crate::detector::manifest::load_manifest(root_dir) {
        return crate::detector::manifest::check_manifest_freshness(app, &manifest);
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

    let build_presets = infer_build_presets(root_dir, app.kind, active_exe_opt);
    let recommended_build = build_presets
        .iter()
        .find(|p| p.is_default)
        .or_else(|| build_presets.first())
        .map(|p| p.config.clone());
    let source_version = read_source_declared_version(root_dir);
    let mut scopes = scan_source_scopes(root_dir);
    let git_info = inspect_git_source_state(root_dir, &mut scopes);

    let (mut artifacts, has_debug_only, primary_exe_for_version) =
        collect_expected_artifacts(root_dir, app, tech);

    // 逐项产物按各自真实依赖域判定是否过期；仅必选产物（!optional）决定整体是否过期
    let mut any_required_stale = false;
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
            let cur_sig =
                compute_artifact_scope_sig(item.scope, &scopes, &git_info, source_version.as_deref());
            let verified_fresh = app
                .verified_artifact_sigs
                .get(&item.item.label)
                .is_some_and(|saved| saved == &cur_sig);
            if !verified_fresh {
                item.item.is_stale = true;
                if !item.item.optional {
                    any_required_stale = true;
                    if file_newer && stale_trigger_file.is_none() {
                        stale_trigger_file = dep_file.map(ToString::to_string);
                    } else if git_newer {
                        stale_trigger_is_git = true;
                    }
                }
            }
        }
    }

    let has_required = artifacts.iter().any(|a| !a.item.optional);
    let is_required = |a: &ScopedArtifact| !has_required || !a.item.optional;

    let built_version = primary_exe_for_version
        .as_deref()
        .and_then(read_pe_file_version)
        .or_else(|| {
            if tech == "Tauri v2 + MCP" {
                None
            } else {
                app.pe_meta.file_version.clone()
            }
        });

    let version_mismatch = match (source_version.as_deref(), built_version.as_deref()) {
        (Some(src), Some(built)) => !versions_semantically_equal(src, built),
        _ => false,
    };

    let release_exists = !artifacts.is_empty()
        && artifacts
            .iter()
            .filter(|a| is_required(a))
            .all(|a| a.item.exists && a.item.is_release);

    let oldest_release_mtime = artifacts
        .iter()
        .filter(|a| is_required(a) && a.item.exists && a.item.is_release)
        .filter_map(|a| a.item.modified_at)
        .min();

    let all_src_mtime = scopes.all.mtime;
    let newest_source_file = stale_trigger_file.or_else(|| scopes.all.rel_path.clone());

    let status = if !release_exists {
        BuildFreshnessStatus::MissingRelease
    } else if any_required_stale || version_mismatch {
        BuildFreshnessStatus::Outdated
    } else {
        BuildFreshnessStatus::UpToDate
    };

    let source_is_newer = matches!(
        status,
        BuildFreshnessStatus::MissingRelease | BuildFreshnessStatus::Outdated
    );

    let required_total = artifacts.iter().filter(|a| is_required(a)).count();
    let missing_labels: Vec<String> = artifacts
        .iter()
        .filter(|a| is_required(a) && (!a.item.exists || !a.item.is_release))
        .map(|a| a.item.label.clone())
        .collect();
    let optional_desktop_pending = artifacts
        .iter()
        .any(|a| a.item.optional && (!a.item.exists || a.item.is_stale));

    let hint = build_freshness_hint(
        status,
        tech == "Tauri v2 + MCP",
        optional_desktop_pending,
        has_debug_only,
        &missing_labels,
        version_mismatch,
        source_version.as_deref(),
        built_version.as_deref(),
        newest_source_file.as_deref(),
        stale_trigger_is_git,
        git_info.head_short.as_deref(),
        required_total,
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
        build_presets,
    }
}

/// 在某次构建命令以退出码 `0` 成功后，按该构建命令实际涵盖的产物范围记录当前源码状态签名；
/// 当仓库增量构建脚本按 SHA-256 命中缓存跳过重写产物时，避免仅因 `git merge`/`checkout` 刷新了文件 mtime 而死循环报「待更新」。
/// 一旦后续源码文件 mtime、Git HEAD、脏文件或声明版本发生任何新变动，签名立即失配并重新触发提醒。
pub fn record_verified_build_signatures(app: &mut AppEntry, command_display: &str) {
    let root_dir = Path::new(&app.root_path);
    if !root_dir.is_dir() {
        return;
    }
    if let Ok(Some((_, manifest))) = crate::detector::manifest::load_manifest(root_dir) {
        crate::detector::manifest::record_manifest_verified_signatures(app, &manifest);
        return;
    }
    let Some(tech) = detect_source_project_tech(root_dir, app.kind) else {
        return;
    };
    let source_version = read_source_declared_version(root_dir);
    let mut scopes = scan_source_scopes(root_dir);
    let git_info = inspect_git_source_state(root_dir, &mut scopes);
    let (artifacts, _, _) = collect_expected_artifacts(root_dir, app, tech);
    let coverage = classify_build_command_coverage(command_display);

    for art in &artifacts {
        if !art.item.exists || !art.item.is_release {
            app.verified_artifact_sigs.remove(&art.item.label);
            continue;
        }
        let covered = match art.item.label.as_str() {
            "MCP 服务" => coverage.mcp_service,
            "MCP 前端包" => coverage.mcp_ui,
            "桌面 Release" => coverage.desktop,
            "前端构建产物" => coverage.mcp_ui || coverage.generic_release,
            _ => coverage.generic_release,
        };
        if covered {
            let sig =
                compute_artifact_scope_sig(art.scope, &scopes, &git_info, source_version.as_deref());
            app.verified_artifact_sigs
                .insert(art.item.label.clone(), sig);
        }
    }
}

#[derive(Debug, Default)]
struct BuildCommandCoverage {
    mcp_service: bool,
    mcp_ui: bool,
    desktop: bool,
    generic_release: bool,
}

fn classify_build_command_coverage(command_display: &str) -> BuildCommandCoverage {
    let low = command_display.trim().to_ascii_lowercase();
    if low.is_empty() {
        return BuildCommandCoverage::default();
    }

    // 显式纯 Debug 构建不得把 Release 二进制标为已验证（若前序同时跑了前端打包，仍只覆盖 MCP 前端包）
    let has_release_flag = low.contains("--release") || low.contains("-c release") || low.contains("--config release");
    let has_debug_only_cargo = low.contains("cargo build") && !has_release_flag && !low.contains("build-release.ps1");

    let mut cov = BuildCommandCoverage::default();

    if low.contains("build-release.ps1") {
        // 解析各仓库增量构建脚本参数：-SkipTauri / -Target <...>
        if low.contains("-skiptauri") {
            cov.mcp_service = true;
            cov.mcp_ui = true;
            cov.generic_release = true;
        } else if let Some(after_target) = low.split("-target").nth(1) {
            // 可能存在串联多个 `-Target`（如 `-Target ui; ... -Target mcp`）
            let has_ui = low.contains("-target ui") || low.contains("-target agy") || low.contains("agy,") || low.contains(",agy") || low.contains("ui,") || low.contains(",ui");
            let has_mcp_ui = low.contains("-target mcp-ui") || low.contains("-target mcp-server");
            let has_mcp = low.contains("-target mcp-server")
                || low.contains("-target mcp")
                || low.contains(",mcp")
                || low.contains("mcp,");
            let has_desktop = low.contains("-target desktop")
                || low.contains(",desktop")
                || low.contains("desktop,");
            let has_all = after_target.trim_start().starts_with("all");

            if has_all {
                cov.mcp_service = true;
                cov.mcp_ui = true;
                cov.desktop = true;
                cov.generic_release = true;
            } else {
                cov.mcp_ui = has_ui || has_mcp_ui;
                cov.mcp_service = has_mcp;
                cov.desktop = has_desktop;
                cov.generic_release = has_desktop || has_mcp;
            }
        } else {
            // 全量 build-release.ps1（无 -Target / -SkipTauri）
            cov.mcp_service = true;
            cov.mcp_ui = true;
            cov.desktop = true;
            cov.generic_release = true;
        }
        return cov;
    }

    // 前端构建指令
    if low.contains("build:all")
        || low.contains("build:agy")
        || low.contains("build:mcp")
        || low.contains("build:ui")
        || low.contains("vite build")
        || low.contains("npm run build")
    {
        cov.mcp_ui = true;
        cov.generic_release = true;
    }

    // 桌面 Release 指令（显式只编 `--bin *-mcp` 的 cargo 指令不应误标为已构建桌面端）
    let is_mcp_bin_only_cargo = has_release_flag
        && low.contains("--bin")
        && (low.contains("-mcp") || low.contains("_mcp"))
        && !low.contains("tauri:build")
        && !low.contains("tauri build")
        && !low.contains("tauri -- build")
        && !low.contains("custom-protocol");
    if low.contains("tauri:build")
        || low.contains("tauri build")
        || low.contains("tauri -- build")
        || (has_release_flag && low.contains("src-tauri/cargo.toml") && !is_mcp_bin_only_cargo)
    {
        cov.desktop = true;
        cov.generic_release = true;
    }

    // MCP Release 后端指令
    if !has_debug_only_cargo && has_release_flag {
        if low.contains("-mcp") || low.contains("_mcp") || !low.contains("src-tauri/cargo.toml") {
            cov.mcp_service = true;
        }
        cov.generic_release = true;
    }

    // Go 构建
    if low.contains("go build") {
        cov.generic_release = true;
    }

    cov
}

fn compute_artifact_scope_sig(
    scope: ArtifactScope,
    scopes: &SourceScopeTimes,
    git_info: &GitSourceState,
    source_version: Option<&str>,
) -> String {
    let (mtime, rel) = scopes.latest_for(scope);
    let ct = match scope {
        ArtifactScope::All | ArtifactScope::RustAndFrontend => git_info.source_commit_time,
        ArtifactScope::RustCore => git_info.rust_commit_time,
        ArtifactScope::Frontend => git_info.frontend_commit_time,
    };
    format!(
        "v={}|h={}|ct={}|mt={}|f={}|d={}",
        source_version.unwrap_or(""),
        git_info.head_short.as_deref().unwrap_or(""),
        ct.unwrap_or(0),
        mtime.unwrap_or(0),
        rel.unwrap_or(""),
        git_info.dirty_digest
    )
}

#[allow(clippy::too_many_arguments)]
fn build_freshness_hint(
    status: BuildFreshnessStatus,
    is_tauri_mcp: bool,
    optional_desktop_pending: bool,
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
    let action_name = if is_tauri_mcp {
        "构建 MCP 方案"
    } else {
        "构建 Release"
    };
    match status {
        BuildFreshnessStatus::NotApplicable => "普通应用，无需源码构建。".to_string(),
        BuildFreshnessStatus::MissingRelease => {
            if has_debug_only && missing_labels.len() == total_artifacts {
                format!("当前仅有 Debug 产物，尚未构建 Release 版本，点击「{action_name}」即可生成。")
            } else if !missing_labels.is_empty() && missing_labels.len() < total_artifacts {
                format!(
                    "核心构建产物不完整（缺少：{}），点击「{action_name}」即可补全。",
                    missing_labels.join("、")
                )
            } else if !missing_labels.is_empty() {
                format!(
                    "尚未构建核心产物（缺少：{}），点击「{action_name}」即可生成。",
                    missing_labels.join("、")
                )
            } else {
                format!("尚未找到已编译的核心产物，点击「{action_name}」即可生成。")
            }
        }
        BuildFreshnessStatus::Outdated => {
            if version_mismatch {
                format!(
                    "源码版本（v{}）与当前已构建版本（v{}）不一致，建议重新构建。",
                    source_version.unwrap_or("?"),
                    built_version.unwrap_or("?")
                )
            } else if let Some(file) = newest_source_file {
                format!("源码 {file} 在最近一次构建后有新改动，建议点击构建更新至最新。")
            } else if stale_trigger_is_git {
                if let Some(sha) = git_head_short {
                    format!("最新源码提交（{sha}）晚于当前构建产物，建议点击构建更新至最新。")
                } else {
                    "最新源码提交晚于当前构建产物，建议点击构建更新至最新。".to_string()
                }
            } else {
                "源码在最近一次构建后有更新，建议点击构建更新至最新。".to_string()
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
            let ver_tag = if tags.is_empty() {
                String::new()
            } else {
                format!("（{}）", tags.join(" · "))
            };
            if is_tauri_mcp && optional_desktop_pending {
                format!(
                    "MCP 服务与前端包已是最新{ver_tag}，可直接右侧直显；桌面 Release 为可选，需要独立窗时可下拉选择构建。"
                )
            } else if is_tauri_mcp {
                format!("MCP 服务、前端包与桌面 Release 均已是最新{ver_tag}，可直接右侧直显或另开独立窗。")
            } else {
                format!("当前 Release 构建已是最新版本{ver_tag}，可直接启动。")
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
    rust_in_src_tauri: bool,
    all: ScopedMtime,
    rust_core: ScopedMtime,
    frontend: ScopedMtime,
    rust_and_frontend: ScopedMtime,
}

impl SourceScopeTimes {
    fn new(rust_in_src_tauri: bool) -> Self {
        Self {
            rust_in_src_tauri,
            ..Default::default()
        }
    }

    fn record(&mut self, ts: i64, rel_path: &str) {
        self.all.update(ts, rel_path);
        let lower = rel_path.replace('\\', "/").to_ascii_lowercase();
        let is_tauri_shell = lower.starts_with("src-tauri/");
        let is_frontend = if self.rust_in_src_tauri {
            !is_tauri_shell && is_frontend_rel_path(&lower)
        } else {
            is_frontend_rel_path(&lower)
        };
        let is_rust_core = if self.rust_in_src_tauri {
            is_tauri_shell
                && !lower.starts_with("src-tauri/gen/")
                && !lower.starts_with("src-tauri/target/")
                && is_rust_file_or_manifest(&lower)
        } else {
            !is_tauri_shell && is_rust_core_rel_path(&lower)
        };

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

        // 1. 双宿 MCP 产物检查优先排在前面（必选：决定右侧直显是否就绪）
        let mut has_mcp_artifacts = false;
        if let Some(mcp_cmd) = read_mcp_command_from_disk(root_dir).or_else(|| {
            app.mcp.as_ref().map(|m| m.command.clone())
        }) {
            let mcp_html_expected = resolve_expected_mcp_html_bundle(root_dir);
            let embeds_html_in_bin = build_rs_embeds_mcp_html(root_dir);
            let mcp_exe_scope = if embeds_html_in_bin || mcp_html_expected.is_none() {
                ArtifactScope::RustAndFrontend
            } else {
                ArtifactScope::RustCore
            };

            if let Some(mcp_exe_path) = resolve_mcp_binary_target(root_dir, &mcp_cmd) {
                let exists = mcp_exe_path.is_file();
                let is_rel = !is_debug_path(&mcp_exe_path);
                let modified_at = if exists {
                    file_mtime_secs(&mcp_exe_path)
                } else {
                    None
                };
                if exists && is_rel && primary_exe.is_none() {
                    primary_exe = Some(mcp_exe_path.clone());
                }
                has_mcp_artifacts = true;
                out.push(ScopedArtifact {
                    item: ArtifactCheckItem {
                        label: "MCP 服务".to_string(),
                        path: normalize_path_str(&mcp_exe_path),
                        exists,
                        is_release: is_rel,
                        modified_at,
                        is_stale: !exists || !is_rel,
                        optional: false,
                    },
                    scope: mcp_exe_scope,
                });
            }

            if let Some((bundle, bundle_exists)) = mcp_html_expected {
                has_mcp_artifacts = true;
                out.push(ScopedArtifact {
                    item: ArtifactCheckItem {
                        label: "MCP 前端包".to_string(),
                        path: normalize_path_str(&bundle),
                        exists: bundle_exists,
                        is_release: true,
                        modified_at: if bundle_exists {
                            file_mtime_secs(&bundle)
                        } else {
                            None
                        },
                        is_stale: !bundle_exists,
                        optional: false,
                    },
                    scope: ArtifactScope::Frontend,
                });
            }
        }

        // 2. 桌面 Release EXE（双宿 Tauri+MCP 标记为 optional=true 不作强制要求，纯 Tauri 源码仍为必选）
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
            if !has_mcp_artifacts {
                primary_exe = Some(p.clone());
            }
            out.push(ScopedArtifact {
                item: ArtifactCheckItem {
                    label: "桌面 Release".to_string(),
                    path: hit.exe_path.clone(),
                    exists: true,
                    is_release: true,
                    modified_at: hit.modified_at.or_else(|| file_mtime_secs(&p)),
                    is_stale: false,
                    optional: has_mcp_artifacts,
                },
                scope: ArtifactScope::All,
            });
        } else {
            if !has_mcp_artifacts
                && debug_targets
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
                    optional: has_mcp_artifacts,
                },
                scope: ArtifactScope::All,
            });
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
                    optional: false,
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
                    optional: false,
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
                optional: false,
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
                optional: false,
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
                optional: false,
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

    // 若 mcp_config.json 通过 node 引导脚本拉起纯 Rust MCP 二进制（如 agy-scenes 或 src-tauri 独立工程），从 Cargo.toml 找 *-mcp bin
    if matches!(lower.as_str(), "node" | "node.exe")
        && let Some(mcp_bin) = find_cargo_mcp_bin(root_dir)
    {
        let exe_name = format!("{}.exe", mcp_bin.name);
        let candidates = [
            mcp_bin.release_exe_path.clone(),
            root_dir.join("target").join("release").join(&exe_name),
            root_dir
                .join("src-tauri")
                .join("target")
                .join("release")
                .join(&exe_name),
            root_dir.join("bin").join(&exe_name),
        ];
        if let Some(existing) = candidates.into_iter().find(|p| p.is_file()) {
            return Some(existing);
        }
        return Some(mcp_bin.release_exe_path);
    }

    None
}

#[derive(Debug, Clone)]
struct CargoMcpBin {
    name: String,
    /// 无根 `Cargo.toml` 时需通过 `--manifest-path src-tauri/Cargo.toml` 构建
    manifest_rel: Option<String>,
    /// 标准 Release 二进制产物路径
    release_exe_path: PathBuf,
}

impl CargoMcpBin {
    fn cargo_build_args(&self, release: bool) -> Vec<String> {
        let mut args = vec!["build".to_string()];
        if release {
            args.push("--release".to_string());
        }
        if let Some(ref manifest) = self.manifest_rel {
            args.push("--manifest-path".to_string());
            args.push(manifest.clone());
        }
        args.push("--bin".to_string());
        args.push(self.name.clone());
        args
    }

    fn cargo_build_cmd(&self, release: bool) -> String {
        format!("cargo {}", self.cargo_build_args(release).join(" "))
    }
}

fn rust_lives_in_src_tauri(root_dir: &Path) -> bool {
    !root_dir.join("Cargo.toml").is_file() && root_dir.join("src-tauri/Cargo.toml").is_file()
}

fn tauri_has_custom_protocol_feature(root_dir: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(root_dir.join("src-tauri/Cargo.toml")) else {
        return false;
    };
    let Ok(val) = toml::from_str::<toml::Value>(raw.trim_start_matches('\u{feff}')) else {
        return false;
    };
    val.get("features")
        .and_then(|f| f.get("custom-protocol"))
        .is_some()
}

fn infer_dual_host_tauri_mcp_build_config(
    root_dir: &Path,
    pkg: Option<&PackageJsonMeta>,
) -> Option<BuildConfig> {
    if !root_dir.join("mcp_config.json").is_file() {
        return None;
    }
    let mcp_bin = find_cargo_mcp_bin(root_dir)?;
    let has_custom_protocol = tauri_has_custom_protocol_feature(root_dir);
    if !has_custom_protocol && mcp_bin.manifest_rel.is_none() {
        return None;
    }

    let mut steps: Vec<String> = Vec::new();
    if let Some(p) = pkg {
        if p.scripts.contains_key("build:all") {
            steps.push("npm run build:all".to_string());
        } else {
            if p.scripts.contains_key("build:desktop") {
                steps.push("npm run build:desktop".to_string());
            } else if p.scripts.contains_key("build") {
                steps.push("npm run build".to_string());
            }
            if p.scripts.contains_key("build:agy") {
                steps.push("npm run build:agy".to_string());
            } else if p.scripts.contains_key("build:mcp") {
                steps.push("npm run build:mcp".to_string());
            }
        }
    }
    steps.push(mcp_bin.cargo_build_cmd(true));
    if has_custom_protocol {
        steps.push(
            "cargo build --release --manifest-path src-tauri/Cargo.toml --features custom-protocol"
                .to_string(),
        );
    } else {
        steps.push("cargo build --release --manifest-path src-tauri/Cargo.toml".to_string());
    }

    let mut script = String::new();
    for (idx, step) in steps.iter().enumerate() {
        if idx > 0 {
            script.push_str("; ");
        }
        script.push_str(step);
        if idx + 1 < steps.len() {
            script.push_str("; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }");
        } else {
            script.push_str("; exit $LASTEXITCODE");
        }
    }

    Some(BuildConfig {
        command: preferred_powershell_cmd().to_string(),
        args: vec![
            "-NoProfile".to_string(),
            "-ExecutionPolicy".to_string(),
            "Bypass".to_string(),
            "-Command".to_string(),
            script,
        ],
        working_dir: Some(normalize_path_str(root_dir)),
    })
}

/// 纯 Tauri v2 工程（无 `scripts/build-release.ps1` 与 MCP 二进制）的前后端全栈 Release 构建链。
fn infer_standalone_tauri_full_build_config(
    root_dir: &Path,
    pkg: Option<&PackageJsonMeta>,
) -> Option<BuildConfig> {
    if !tauri_has_custom_protocol_feature(root_dir) {
        return None;
    }
    let p = pkg?;
    let frontend_step = if p.scripts.contains_key("build:all") {
        "npm run build:all"
    } else if p.scripts.contains_key("build:desktop") {
        "npm run build:desktop"
    } else if p.scripts.contains_key("build") {
        "npm run build"
    } else {
        return None;
    };
    let rust_step =
        "cargo build --release --manifest-path src-tauri/Cargo.toml --features custom-protocol";
    let script = format!(
        "{frontend_step}; if ($LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }}; {rust_step}; exit $LASTEXITCODE"
    );
    Some(BuildConfig {
        command: preferred_powershell_cmd().to_string(),
        args: vec![
            "-NoProfile".to_string(),
            "-ExecutionPolicy".to_string(),
            "Bypass".to_string(),
            "-Command".to_string(),
            script,
        ],
        working_dir: Some(normalize_path_str(root_dir)),
    })
}

fn first_mcp_bin_in_toml(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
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

fn find_cargo_mcp_bin(root_dir: &Path) -> Option<CargoMcpBin> {
    let root_toml_path = root_dir.join("Cargo.toml");
    let mut root_is_workspace = false;
    if let Ok(raw) = fs::read_to_string(&root_toml_path)
        && let Ok(val) = toml::from_str::<toml::Value>(raw.trim_start_matches('\u{feff}'))
    {
        root_is_workspace = val.get("workspace").is_some();
        if let Some(bins) = val.get("bin").and_then(|b| b.as_array()) {
            for bin in bins {
                if let Some(name) = bin.get("name").and_then(|n| n.as_str())
                    && is_mcp_bin_stem(&name.to_ascii_lowercase())
                {
                    return Some(CargoMcpBin {
                        name: name.to_string(),
                        manifest_rel: None,
                        release_exe_path: root_dir
                            .join("target")
                            .join("release")
                            .join(format!("{name}.exe")),
                    });
                }
            }
        }
        if let Some(members) = val
            .get("workspace")
            .and_then(|w| w.get("members"))
            .and_then(|m| m.as_array())
        {
            for member in members {
                let Some(rel) = member.as_str() else {
                    continue;
                };
                if rel.contains('*') || rel == "." {
                    continue;
                }
                if let Some(name) = first_mcp_bin_in_toml(&root_dir.join(rel).join("Cargo.toml")) {
                    return Some(CargoMcpBin {
                        name: name.clone(),
                        manifest_rel: None,
                        release_exe_path: root_dir
                            .join("target")
                            .join("release")
                            .join(format!("{name}.exe")),
                    });
                }
            }
        }
    }

    // 兜底检查标准 Tauri v2 独立布局：无根 Cargo.toml，Rust MCP 二进制定义在 src-tauri/Cargo.toml
    let tauri_toml_path = root_dir.join("src-tauri/Cargo.toml");
    if let Some(name) = first_mcp_bin_in_toml(&tauri_toml_path) {
        if root_is_workspace {
            return Some(CargoMcpBin {
                name: name.clone(),
                manifest_rel: None,
                release_exe_path: root_dir
                    .join("target")
                    .join("release")
                    .join(format!("{name}.exe")),
            });
        }
        return Some(CargoMcpBin {
            name: name.clone(),
            manifest_rel: Some("src-tauri/Cargo.toml".to_string()),
            release_exe_path: root_dir
                .join("src-tauri")
                .join("target")
                .join("release")
                .join(format!("{name}.exe")),
        });
    }

    None
}

fn resolve_expected_mcp_html_bundle(root_dir: &Path) -> Option<(PathBuf, bool)> {
    let candidates = [
        root_dir.join("dist").join("agy-app.html"),
        root_dir.join("dist-mcp").join("index.html"),
        root_dir.join("dist-mcp").join("app.html"),
        root_dir.join("dist-agy").join("app.html"),
        root_dir.join("dist-agy").join("index.html"),
    ];
    if let Some(found) = candidates.into_iter().find(|p| p.is_file()) {
        return Some((found, true));
    }
    if root_dir.join("vite.mcp.config.ts").is_file() {
        return Some((root_dir.join("dist-mcp").join("index.html"), false));
    }
    if root_dir.join("vite.agy.config.ts").is_file() {
        return Some((root_dir.join("dist").join("agy-app.html"), false));
    }
    if let Some(pkg) = read_package_json_meta(root_dir) {
        if pkg.scripts.contains_key("build:mcp") {
            return Some((root_dir.join("dist-mcp").join("index.html"), false));
        }
        if pkg.scripts.contains_key("build:agy") {
            return Some((root_dir.join("dist").join("agy-app.html"), false));
        }
    }
    None
}

fn build_rs_embeds_mcp_html(root_dir: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(root_dir.join("build.rs")) else {
        return false;
    };
    let lower = raw.to_ascii_lowercase();
    lower.contains("dist-mcp") || lower.contains("agy-app.html")
}

/// 检测 `build.rs` 是否在编译期把 `games/` 嵌入 Rust 二进制；
/// 若未嵌入（如 `game-platform` 已解耦为运行时动态资产目录），则改 `games/**` 不应触发平台待构建提醒。
fn build_rs_embeds_games(root_dir: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(root_dir.join("build.rs")) else {
        return false;
    };
    raw.lines().any(|line| {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            return false;
        }
        let lower = trimmed.to_ascii_lowercase();
        lower.contains("rerun-if-changed=games") || lower.contains("embedded_builtin_files")
    })
}

fn is_games_rel_path(rel_path: &str) -> bool {
    let norm = rel_path.replace('\\', "/");
    let lower = norm.trim_start_matches("./").to_ascii_lowercase();
    lower == "games" || lower.starts_with("games/")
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
        if let Some(name) = bins
            .iter()
            .filter_map(|b| b.get("name").and_then(|n| n.as_str()))
            .find(|name| !is_mcp_bin_stem(&name.to_ascii_lowercase()))
        {
            return Some(name.to_string());
        }
        if let Some(name) = bins
            .iter()
            .filter_map(|b| b.get("name").and_then(|n| n.as_str()))
            .next()
        {
            return Some(name.to_string());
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
    fn pick_mcp_ui_script(&self) -> Option<String> {
        for key in ["build:agy", "build:mcp", "build:ui", "build:all", "build"] {
            if self.scripts.contains_key(key) {
                return Some(key.to_string());
            }
        }
        None
    }

    fn pick_desktop_ui_script(&self) -> Option<String> {
        for key in ["build:desktop", "build", "build:all"] {
            if self.scripts.contains_key(key) {
                return Some(key.to_string());
            }
        }
        None
    }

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
    let mut scopes = SourceScopeTimes::new(rust_lives_in_src_tauri(root_dir));

    const WATCH_FILES: &[&str] = &[
        "Cargo.toml",
        "Cargo.lock",
        "build.rs",
        "src-tauri/Cargo.toml",
        "src-tauri/Cargo.lock",
        "src-tauri/tauri.conf.json",
        "src-tauri/build.rs",
        "tauri.conf.json",
        "package.json",
        "tsconfig.json",
        "index.html",
        "app.html",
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
        "games",
        "shared",
        "src-tauri/src",
        "src-tauri/capabilities",
        "ui/src",
        "frontend/src",
        "web/src",
        "client/src",
        "server",
        "include",
    ];
    let embeds_games = build_rs_embeds_games(root_dir);
    let mut visited = 0usize;
    for rel_dir in WATCH_DIRS {
        if *rel_dir == "games" && !embeds_games {
            continue;
        }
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
            | "app.html"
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
    // build.rs 编译期嵌入 Rust 二进制的内置资产目录（如 game-platform 的 games/ 与 shared/）属于 Rust 核心域，
    // 不应误判为 MCP 前端单文件包过期
    if lower.starts_with("games/") || lower.starts_with("shared/") {
        return false;
    }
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
        "package.json" | "tsconfig.json" | "index.html" | "app.html"
    ) || file_name.starts_with("vite.")
    {
        return true;
    }
    const FRONTEND_EXTS: &[&str] = &[
        ".ts", ".tsx", ".js", ".jsx", ".css", ".scss", ".less", ".html", ".vue", ".svelte",
    ];
    FRONTEND_EXTS.iter().any(|ext| lower.ends_with(ext))
}

fn is_rust_file_or_manifest(lower: &str) -> bool {
    let file_name = lower.rsplit('/').next().unwrap_or(lower);
    matches!(file_name, "cargo.toml" | "cargo.lock" | "build.rs")
        || lower.ends_with(".rs")
        || lower.ends_with(".wgsl")
        || lower.ends_with(".glsl")
        || lower.ends_with(".hlsl")
}

fn is_rust_core_rel_path(lower: &str) -> bool {
    if lower.starts_with("src-tauri/") {
        return false;
    }
    lower == "cargo.toml"
        || lower == "cargo.lock"
        || lower == "build.rs"
        || lower.starts_with("games/")
        || lower.starts_with("shared/")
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
    dirty_digest: String,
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

    let embeds_games = build_rs_embeds_games(root_dir);

    // 2. 分别读取「源码总域 / Rust 核心 / 前端」的最新有效代码提交时间（彻底忽略 .agents/docs/*.md 及非内嵌动态资产 games/）
    let mut all_candidates = vec![
        "src",
        "crates",
        "shared",
        "build.rs",
        "src-tauri/src",
        "src-tauri/Cargo.toml",
        "src-tauri/Cargo.lock",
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
        "app.html",
        "vite.config.ts",
        "vite.desktop.config.ts",
        "vite.agy.config.ts",
        "vite.mcp.config.ts",
        "CMakeLists.txt",
        "go.mod",
        "mcp_config.json",
        "plugin.json",
    ];
    if embeds_games {
        all_candidates.push("games");
    }
    let all_paths = existing_rel_paths(root_dir, &all_candidates);
    state.source_commit_time = git_latest_commit_time_for_paths(root_dir, &all_paths);

    let rust_in_src_tauri = rust_lives_in_src_tauri(root_dir);
    let mut rust_candidates = if rust_in_src_tauri {
        vec![
            "src-tauri/src",
            "src-tauri/Cargo.toml",
            "src-tauri/Cargo.lock",
            "src-tauri/build.rs",
        ]
    } else {
        vec!["src", "crates", "shared", "build.rs", "Cargo.toml", "Cargo.lock"]
    };
    if embeds_games {
        rust_candidates.push("games");
    }
    let rust_paths = existing_rel_paths(root_dir, &rust_candidates);
    state.rust_commit_time = git_latest_commit_time_for_paths(root_dir, &rust_paths);

    let mut ui_candidates = vec![
        "ui/src",
        "ui/index.html",
        "frontend/src",
        "web/src",
        "client/src",
        "package.json",
        "tsconfig.json",
        "index.html",
        "app.html",
        "vite.config.ts",
        "vite.desktop.config.ts",
        "vite.agy.config.ts",
        "vite.mcp.config.ts",
    ];
    // 无根 Cargo.toml 的工程（如标准 Tauri v2 布局 agent-mgr 或纯 Node/Vite MCP），根目录 src/ 即前端源码目录
    if !root_dir.join("Cargo.toml").is_file() {
        ui_candidates.insert(0, "src");
    }
    let ui_paths = existing_rel_paths(root_dir, &ui_candidates);
    state.frontend_commit_time = git_latest_commit_time_for_paths(root_dir, &ui_paths);

    // 3. 只读扫描工作区脏改动，将未提交的源码改动直接纳入 mtime 与脏摘要（大型仓库即使触发遍历上限也能 100% 检出）
    let mut dirty_entries: Vec<String> = Vec::new();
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
            if !is_build_relevant_rel_path(rel) || (!embeds_games && is_games_rel_path(rel)) {
                continue;
            }
            state.dirty = true;
            let full = root_dir.join(rel);
            let md = fs::metadata(&full).ok();
            let size = md.as_ref().map(|m| m.len()).unwrap_or(0);
            let ts = md
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);
            if let Some(ts) = ts {
                scopes.record(ts, rel);
            }
            dirty_entries.push(format!("{}:{}:{}:{}", &line[..2], rel, size, ts.unwrap_or(0)));
        }
    }
    if !dirty_entries.is_empty() {
        dirty_entries.sort();
        let mut hasher = Sha256::new();
        for item in &dirty_entries {
            hasher.update(item.as_bytes());
            hasher.update(b"\n");
        }
        let hash = hasher.finalize();
        state.dirty_digest = format!("{:x}", hash)[..16].to_string();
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

        // 1. 桌面与 MCP 均未构建 -> MissingRelease（缺 MCP 服务），默认方案与全套方案齐全
        let info1 = check_app_freshness_full(&app);
        assert!(info1.is_source_project);
        assert_eq!(info1.project_tech, "Tauri v2 + MCP");
        assert_eq!(info1.status, BuildFreshnessStatus::MissingRelease);
        assert!(!info1.release_exists);
        assert_eq!(info1.artifacts.len(), 2);
        assert_eq!(info1.artifacts[0].label, "MCP 服务");
        assert!(!info1.artifacts[0].optional);
        assert_eq!(info1.artifacts[1].label, "桌面 Release");
        assert!(info1.artifacts[1].optional);
        let rec = info1.recommended_build.as_ref().unwrap();
        assert!(rec.args.iter().any(|a| a.contains("scripts/build-release.ps1")));

        // 2. 仅有桌面 Release，缺少 MCP 服务二进制 -> 仍判定 MissingRelease 并指出缺 MCP 服务
        fs::create_dir_all(root.join("target/release")).unwrap();
        fs::write(root.join("target/release/win-demo.exe"), b"MZ").unwrap();
        let info2 = check_app_freshness_full(&app);
        assert_eq!(info2.status, BuildFreshnessStatus::MissingRelease);
        assert!(info2.hint.contains("MCP 服务"));
        assert!(!info2.artifacts[0].exists);
        assert!(info2.artifacts[1].exists);

        // 3. 仅有 MCP 服务二进制（删除桌面 Release）且晚于源码 -> 仍判定 UpToDate（桌面 Release 不作强制要求！）
        fs::remove_file(root.join("target/release/win-demo.exe")).unwrap();
        fs::write(root.join("target/release/win-demo-mcp.exe"), b"MZ").unwrap();
        let info3 = check_app_freshness_full(&app);
        assert_eq!(info3.status, BuildFreshnessStatus::UpToDate);
        assert!(info3.release_exists);
        assert!(!info3.source_is_newer);
        assert!(info3.hint.contains("桌面 Release 为可选"));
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

        // 补齐 src-tauri/Cargo.toml custom-protocol 与 package.json build:all/build:agy 后：
        // - 默认方案（mcp_default）仅构 MCP 前端 + MCP 服务（跳过慢速桌面壳）；
        // - 全套方案（full_all）涵盖前端 + MCP + 桌面 Release；
        // - 另提供 仅 MCP 前端包、MCP Debug 快编、仅桌面 Release 等下拉方案；
        // - 自动自愈旧 tauri:build
        fs::write(
            root.join("src-tauri/Cargo.toml"),
            "[package]\nname = \"ash-editor-desktop\"\nversion = \"0.2.0\"\n\n[features]\ncustom-protocol = [\"tauri/custom-protocol\"]\n",
        )
        .unwrap();
        fs::write(
            root.join("package.json"),
            r#"{"name":"agy-scenes","version":"0.2.0","scripts":{"build:agy":"vite build --config vite.agy.config.ts","build:desktop":"vite build --config vite.desktop.config.ts","build:all":"npm run build:desktop && npm run build:agy","tauri:build":"tauri build"}}"#,
        )
        .unwrap();
        let presets = infer_build_presets(root, AppKind::TauriMcp, None);
        let default_p = presets.iter().find(|p| p.id == "mcp_default").unwrap();
        assert!(default_p.is_default);
        let default_cmd = default_p.config.args.last().unwrap();
        assert!(default_cmd.contains("npm run build:agy"));
        assert!(default_cmd.contains("cargo build --release --bin agy-scenes-mcp"));
        assert!(!default_cmd.contains("src-tauri/Cargo.toml"));

        let full_p = presets.iter().find(|p| p.id == "full_all").unwrap();
        let full_cmd = full_p.config.args.last().unwrap();
        assert!(full_cmd.contains("npm run build:all"));
        assert!(full_cmd.contains("cargo build --release --bin agy-scenes-mcp"));
        assert!(full_cmd.contains("src-tauri/Cargo.toml --features custom-protocol"));

        assert!(presets.iter().any(|p| p.id == "mcp_ui"));
        assert!(presets.iter().any(|p| p.id == "mcp_debug"));
        assert!(presets.iter().any(|p| p.id == "desktop_only"));

        let legacy = BuildConfig {
            command: "npm".to_string(),
            args: vec!["run".to_string(), "tauri:build".to_string()],
            working_dir: Some(normalize_path_str(root)),
        };
        assert!(should_upgrade_legacy_build_config(
            root,
            AppKind::TauriMcp,
            &legacy
        ));
    }

    #[test]
    fn maps_embedded_games_and_shared_to_rust_core_and_infers_standalone_tauri_fullstack() {
        assert!(!is_frontend_rel_path("games/island-jelly/src/ecosystem.js"));
        assert!(!is_frontend_rel_path("shared/gp-sdk.js"));
        assert!(is_rust_core_rel_path("games/island-jelly/src/ecosystem.js"));
        assert!(is_rust_core_rel_path("shared/gp-sdk.js"));
        assert!(is_rust_core_rel_path("build.rs"));

        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("src-tauri/src")).unwrap();
        fs::create_dir_all(root.join("ui/src")).unwrap();
        fs::write(
            root.join("src-tauri/tauri.conf.json"),
            r#"{"productName":"SoloTauri","mainBinaryName":"solo-tauri","version":"0.1.0"}"#,
        )
        .unwrap();
        fs::write(
            root.join("src-tauri/Cargo.toml"),
            "[package]\nname = \"solo-tauri\"\nversion = \"0.1.0\"\n\n[features]\ncustom-protocol = [\"tauri/custom-protocol\"]\n",
        )
        .unwrap();
        fs::write(
            root.join("package.json"),
            r#"{"name":"solo-tauri","version":"0.1.0","scripts":{"build":"vite build","tauri:build":"tauri build"}}"#,
        )
        .unwrap();
        let rec = infer_recommended_build_config(root, AppKind::TauriSource, None).unwrap();
        let cmd_str = rec.args.last().unwrap();
        assert!(cmd_str.contains("npm run build"));
        assert!(cmd_str.contains("src-tauri/Cargo.toml --features custom-protocol"));
    }

    #[test]
    fn verified_build_signature_clears_sha256_skip_false_stale_and_invalidates_on_new_edit() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("src-tauri/src")).unwrap();
        fs::create_dir_all(root.join("dist-mcp")).unwrap();
        fs::create_dir_all(root.join("target/release")).unwrap();
        fs::write(root.join("Cargo.toml"), "[workspace]\nmembers=[\".\",\"src-tauri\"]\n").unwrap();
        fs::write(
            root.join("src-tauri/tauri.conf.json"),
            r#"{"productName":"GP","mainBinaryName":"gp","version":"0.1.0"}"#,
        )
        .unwrap();
        fs::write(
            root.join("mcp_config.json"),
            r#"{"mcpServers":{"gp":{"command":"./target/release/gp-mcp.exe","args":[]}}}"#,
        )
        .unwrap();
        // 先生成旧时间戳产物，再修改源码文件模拟 git merge 后 SHA-256 增量跳过重写
        fs::write(root.join("target/release/gp-mcp.exe"), b"MZ").unwrap();
        fs::write(root.join("dist-mcp/index.html"), "<html></html>").unwrap();
        thread::sleep(Duration::from_secs(3));
        fs::write(root.join("src/lib.rs"), "pub fn v1() {}\n").unwrap();

        let mut app = make_tauri_mcp_entry(root, "./target/release/gp-mcp.exe");
        let stale = check_app_freshness_full(&app);
        assert_eq!(stale.status, BuildFreshnessStatus::Outdated);

        // 模拟 `scripts/build-release.ps1 -Target mcp-server` 命中 SHA-256 跳过并退出 0：记录签名后立刻转为 UpToDate
        record_verified_build_signatures(
            &mut app,
            "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build-release.ps1 -Target mcp-server",
        );
        let ok = check_app_freshness_full(&app);
        assert_eq!(ok.status, BuildFreshnessStatus::UpToDate);
        assert!(!ok.source_is_newer);

        // 后续用户再次修改源码文件 -> 签名立即失效，重新标为 Outdated
        thread::sleep(Duration::from_secs(2));
        fs::write(root.join("src/lib.rs"), "pub fn v2() {}\n").unwrap();
        let stale_again = check_app_freshness_full(&app);
        assert_eq!(stale_again.status, BuildFreshnessStatus::Outdated);
    }

    #[test]
    fn ignores_runtime_loaded_games_dir_unless_embedded_in_build_rs() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("src-tauri/src")).unwrap();
        fs::create_dir_all(root.join("dist-mcp")).unwrap();
        fs::create_dir_all(root.join("target/release")).unwrap();
        fs::create_dir_all(root.join("games/turbo-kart-rush")).unwrap();
        fs::write(root.join("Cargo.toml"), "[workspace]\nmembers=[\".\",\"src-tauri\"]\n").unwrap();
        fs::write(
            root.join("src-tauri/tauri.conf.json"),
            r#"{"productName":"GP","mainBinaryName":"gp","version":"0.1.0"}"#,
        )
        .unwrap();
        fs::write(
            root.join("mcp_config.json"),
            r#"{"mcpServers":{"gp":{"command":"./target/release/gp-mcp.exe","args":[]}}}"#,
        )
        .unwrap();
        fs::write(
            root.join("build.rs"),
            "// games/** 动态读盘加载，不再嵌入\nfn main() { println!(\"cargo:rerun-if-changed=shared/gp-sdk.js\"); }\n",
        )
        .unwrap();
        fs::write(root.join("src/lib.rs"), "pub fn ok() {}\n").unwrap();
        fs::write(root.join("dist-mcp/index.html"), "<html></html>").unwrap();
        fs::write(root.join("target/release/gp-mcp.exe"), b"MZ").unwrap();

        let app = make_tauri_mcp_entry(root, "./target/release/gp-mcp.exe");
        assert!(!build_rs_embeds_games(root));

        // 等待 3 秒后修改动态加载的 games/turbo-kart-rush/game.js -> 平台产物仍为 UpToDate
        thread::sleep(Duration::from_secs(3));
        fs::write(root.join("games/turbo-kart-rush/game.js"), "console.log('hot');\n").unwrap();
        let info_dynamic = check_app_freshness_full(&app);
        assert_eq!(info_dynamic.status, BuildFreshnessStatus::UpToDate);
        assert!(!info_dynamic.source_is_newer);

        // 若 build.rs 显式声明编译期嵌入 games -> 仍能识别 games/ 改动触发 Outdated
        fs::write(
            root.join("build.rs"),
            "fn main() { println!(\"cargo:rerun-if-changed=games\"); }\n",
        )
        .unwrap();
        assert!(build_rs_embeds_games(root));
        let info_embedded = check_app_freshness_full(&app);
        assert_eq!(info_embedded.status, BuildFreshnessStatus::Outdated);
    }

    #[test]
    fn supports_src_tauri_only_tauri_mcp_layout_for_presets_freshness_and_legacy_upgrade() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("src-tauri/src/bin")).unwrap();
        fs::create_dir_all(root.join("dist-mcp")).unwrap();
        fs::write(
            root.join("package.json"),
            r#"{"name":"agent-demo","version":"0.1.0","scripts":{"build":"vite build","build:mcp":"vite build --config vite.mcp.config.ts","tauri":"tauri"}}"#,
        )
        .unwrap();
        fs::write(root.join("src/App.tsx"), "export const App = () => null;\n").unwrap();
        fs::write(
            root.join("src-tauri/Cargo.toml"),
            "[package]\nname = \"agent-demo\"\nversion = \"0.1.0\"\n\n[[bin]]\nname = \"agent-demo\"\npath = \"src/main.rs\"\n\n[[bin]]\nname = \"agent-demo-mcp\"\npath = \"src/bin/demo_mcp.rs\"\n",
        )
        .unwrap();
        fs::write(
            root.join("src-tauri/tauri.conf.json"),
            r#"{"productName":"Agent Demo","version":"0.1.0"}"#,
        )
        .unwrap();
        fs::write(root.join("src-tauri/src/lib.rs"), "pub fn v1() {}\n").unwrap();
        fs::write(
            root.join("mcp_config.json"),
            r#"{"mcpServers":{"agent-demo":{"command":"node","args":["${PLUGIN_ROOT}/bin/launch-mcp.mjs"]}}}"#,
        )
        .unwrap();
        fs::write(root.join("dist-mcp/app.html"), "<html></html>").unwrap();

        // 1. 即使无根 Cargo.toml 且走 node，仍应准确识别缺失的 src-tauri/target/release/agent-demo-mcp.exe
        let app = make_tauri_mcp_entry(root, "node");
        let missing = check_app_freshness_full(&app);
        assert_eq!(missing.status, BuildFreshnessStatus::MissingRelease);
        assert!(
            missing
                .artifacts
                .iter()
                .any(|a| a.label == "MCP 服务" && !a.exists && a.path.ends_with(r"src-tauri\target\release\agent-demo-mcp.exe")),
            "artifacts={:?}",
            missing.artifacts
        );

        // 2. 推荐构建预设必须携带 --manifest-path src-tauri/Cargo.toml --bin agent-demo-mcp
        let presets = infer_build_presets(root, AppKind::TauriMcp, None);
        let def = presets.iter().find(|p| p.id == "mcp_default").unwrap();
        let def_cmd = def.config.args.last().unwrap();
        assert!(def_cmd.contains("npm run build:mcp"), "cmd={def_cmd}");
        assert!(
            def_cmd.contains("cargo build --release --manifest-path src-tauri/Cargo.toml --bin agent-demo-mcp"),
            "cmd={def_cmd}"
        );

        // 3. 遗留的纯前端 `npm run build:mcp` 应被判定需要自动升级
        let stale_frontend_only = BuildConfig {
            command: "npm".to_string(),
            args: vec!["run".to_string(), "build:mcp".to_string()],
            working_dir: Some(normalize_path_str(root)),
        };
        assert!(should_upgrade_legacy_build_config(
            root,
            AppKind::TauriMcp,
            &stale_frontend_only
        ));

        // 4. 仅编 --bin agent-demo-mcp 时只覆盖 MCP 服务，不应误标为已构桌面端
        let cov = classify_build_command_coverage(
            "cargo build --release --manifest-path src-tauri/Cargo.toml --bin agent-demo-mcp",
        );
        assert!(cov.mcp_service);
        assert!(!cov.desktop);

        // 5. 补齐 MCP 产物后应转 UpToDate；修改 src-tauri/src/lib.rs 必须触发 MCP 服务过期
        fs::create_dir_all(root.join("src-tauri/target/release")).unwrap();
        fs::write(
            root.join("src-tauri/target/release/agent-demo-mcp.exe"),
            b"MZ",
        )
        .unwrap();
        let fresh = check_app_freshness_full(&app);
        assert_eq!(fresh.status, BuildFreshnessStatus::UpToDate);

        thread::sleep(Duration::from_secs(3));
        fs::write(root.join("src-tauri/src/lib.rs"), "pub fn v2() {}\n").unwrap();
        let rust_stale = check_app_freshness_full(&app);
        assert_eq!(rust_stale.status, BuildFreshnessStatus::Outdated);
        assert!(
            rust_stale
                .artifacts
                .iter()
                .any(|a| a.label == "MCP 服务" && a.is_stale)
        );
    }
}
