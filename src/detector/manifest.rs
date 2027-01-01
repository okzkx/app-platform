//! `app-platform.toml` 声明式文本驱动清单解析器与确定性新鲜度核验引擎（`schema = "app-platform/v1"`）。
//! - 任何本地工程只要在根目录放置 `app-platform.toml`，即跳过一切框架/脚本猜测，以文本为唯一真相驱动识别、启动、构建与产物核验；
//! - 支持 Tauri + MCP 双宿、源码 EXE、Node/Python/Go 全栈本地服务与自定义工具；
//! - 严格只读访问目标目录，绝不向被聚合工程写入任何私有状态。

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::detector::freshness::preferred_powershell_cmd;
use crate::model::{
    AppEntry, AppKind, AppLink, ArtifactCheckItem, BuildConfig, BuildFreshnessStatus, BuildPreset,
    DetectedAppCandidate, FreshnessInfo, LaunchProfile, McpMeta, ProfileOpenMode,
};
use crate::storage::{normalize_path_str, path_compare_key, resolve_preferred_app_name};

pub const MANIFEST_FILE_NAME: &str = "app-platform.toml";
const MAX_WATCH_SCAN_FILES: usize = 4_000;

/// 根目录 `app-platform.toml` 顶层声明模型。
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct AppPlatformManifest {
    pub schema: Option<String>,
    pub name: Option<String>,
    pub kind: Option<AppKind>,
    pub group: Option<String>,
    pub tech: Option<String>,
    pub readme: Option<String>,
    pub icon: Option<String>,
    pub mcp: Option<ManifestMcp>,
    pub profiles: Vec<ManifestProfile>,
    pub builds: Vec<ManifestBuild>,
    pub artifacts: Vec<ManifestArtifact>,
}

/// `[mcp]` 节：SEP-1865 MCP 右侧直显配置。
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct ManifestMcp {
    pub server_name: Option<String>,
    pub command: String,
    pub args: Vec<String>,
    pub standalone_exe: Option<String>,
    pub plugin_id: Option<String>,
    pub env: BTreeMap<String, String>,
}

/// `[[profiles]]` 节：应用启动方案（支持 `.exe` 或任意 `PATH` 命令 + 本地服务 URL）。
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct ManifestProfile {
    pub id: Option<String>,
    pub name: String,
    #[serde(alias = "exe", alias = "exe_path")]
    pub command: String,
    pub args: Vec<String>,
    pub working_dir: Option<String>,
    pub env: BTreeMap<String, String>,
    pub hide_console: Option<bool>,
    pub ready_url: Option<String>,
    pub open_mode: Option<ProfileOpenMode>,
    pub links: Vec<AppLink>,
}

/// `[[builds]]` 节：按需构建方案。
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct ManifestBuild {
    pub id: Option<String>,
    pub label: String,
    pub description: Option<String>,
    pub command: String,
    pub args: Vec<String>,
    pub working_dir: Option<String>,
    pub default: bool,
}

/// `[[artifacts]]` 节：显式声明的产物新鲜度跟踪条目。
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct ManifestArtifact {
    pub label: String,
    pub path: String,
    pub watch: Vec<String>,
    pub optional: bool,
}

/// 只读加载根目录 `app-platform.toml`；若文件不存在返回 `Ok(None)`，存在但格式非法则返回明确错误。
pub fn load_manifest(dir: &Path) -> Result<Option<(PathBuf, AppPlatformManifest)>> {
    let manifest_path = dir.join(MANIFEST_FILE_NAME);
    if !manifest_path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&manifest_path)
        .with_context(|| format!("读取清单失败：{}", manifest_path.display()))?;
    let manifest: AppPlatformManifest = toml::from_str(raw.trim_start_matches('\u{feff}'))
        .with_context(|| format!("解析 {} 格式失败", manifest_path.display()))?;

    if let Some(ref schema) = manifest.schema {
        let trimmed = schema.trim();
        if !trimmed.is_empty() && trimmed != "app-platform/v1" {
            bail!(
                "{} 声明了暂不支持的 schema「{trimmed}」（当前支持 app-platform/v1）",
                manifest_path.display()
            );
        }
    }
    Ok(Some((manifest_path, manifest)))
}

/// 若清单声明了 `icon` 相对路径且目标存在，返回规范化路径。
pub fn resolve_manifest_icon_path(dir: &Path) -> Option<PathBuf> {
    let (_, manifest) = load_manifest(dir).ok()??;
    let rel = manifest.icon.as_deref()?.trim();
    if rel.is_empty() {
        return None;
    }
    let p = resolve_rel_path(dir, rel);
    if p.is_file() { Some(p) } else { None }
}

/// 若清单声明了 `readme` 相对路径且目标存在，返回规范化路径。
pub fn resolve_manifest_readme_path(dir: &Path) -> Option<PathBuf> {
    let (_, manifest) = load_manifest(dir).ok()??;
    let rel = manifest.readme.as_deref()?.trim();
    if rel.is_empty() {
        return None;
    }
    let p = resolve_rel_path(dir, rel);
    if p.is_file() { Some(p) } else { None }
}

/// 基于根目录 `app-platform.toml` 生成完整探测候选（零猜测、确定性高优先级）。
pub fn detect_from_manifest(dir: &Path) -> Result<Option<DetectedAppCandidate>> {
    let Some((manifest_path, manifest)) = load_manifest(dir)? else {
        return Ok(None);
    };
    let root_norm = normalize_path_str(dir);
    let manifest_norm = normalize_path_str(&manifest_path);

    let mcp_meta = build_mcp_meta(dir, &manifest_norm, manifest.mcp.as_ref());
    let mut profiles = build_launch_profiles(dir, &manifest);

    // 若声明了 [mcp] 与 standalone_exe 且未手写 profiles，自动补一条「独立桌面窗」默认启动方案
    if profiles.is_empty()
        && let Some(ref mcp) = mcp_meta
        && let Some(ref exe) = mcp.standalone_exe
    {
        profiles.push(LaunchProfile {
            id: "standalone".to_string(),
            name: "独立桌面窗".to_string(),
            exe_path: exe.clone(),
            args: Vec::new(),
            working_dir: Some(root_norm.clone()),
            env: BTreeMap::new(),
            hide_console: false,
            ready_url: None,
            open_mode: ProfileOpenMode::None,
            links: Vec::new(),
        });
    }

    let kind = infer_manifest_kind(&manifest, mcp_meta.is_some(), &profiles);
    let candidate_exes = collect_manifest_exes(dir, &manifest, mcp_meta.as_ref(), &profiles);

    let entry_path = if kind == AppKind::TauriMcp {
        root_norm.clone()
    } else if let Some(first_prof) = profiles.first() {
        if !first_prof.exe_path.trim().is_empty() {
            first_prof.exe_path.clone()
        } else {
            root_norm.clone()
        }
    } else {
        candidate_exes
            .first()
            .cloned()
            .unwrap_or_else(|| root_norm.clone())
    };

    let primary_exe_for_name = mcp_meta
        .as_ref()
        .and_then(|m| m.standalone_exe.as_deref())
        .or_else(|| candidate_exes.first().map(String::as_str))
        .map(Path::new);

    let suggested_name = manifest
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| resolve_preferred_app_name(dir, None, primary_exe_for_name, None));

    let build_presets = build_manifest_presets(dir, &manifest);
    let build_config = build_presets
        .iter()
        .find(|p| p.is_default)
        .or_else(|| build_presets.first())
        .map(|p| p.config.clone());

    let tech = manifest
        .tech
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let group = manifest
        .group
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let mut highlights = Vec::new();
    if mcp_meta.is_some() {
        highlights.push("右侧 MCP 直显".to_string());
    }
    if !profiles.is_empty() {
        highlights.push(format!("{} 套启动方案", profiles.len()));
    }
    if !build_presets.is_empty() {
        highlights.push(format!("{} 套构建方案", build_presets.len()));
    }
    if !manifest.artifacts.is_empty() {
        highlights.push(format!("{} 项产物核验", manifest.artifacts.len()));
    }
    let summary = if highlights.is_empty() {
        "文本清单".to_string()
    } else {
        highlights.join(" · ")
    };

    Ok(Some(DetectedAppCandidate {
        suggested_name,
        kind,
        root_path: root_norm,
        entry_path,
        candidate_exes,
        profiles,
        build_config,
        mcp: mcp_meta,
        pe_meta: Default::default(),
        manifest_path: Some(manifest_norm),
        tech,
        group,
        reason: format!("已读取 app-platform.toml 声明式清单（{summary}）"),
        already_added: false,
    }))
}

/// 将清单 `[[builds]]` 转换为前端与构建器通用的 `Vec<BuildPreset>`（自动处理 `pwsh` -> `powershell` 回退）。
pub fn build_manifest_presets(dir: &Path, manifest: &AppPlatformManifest) -> Vec<BuildPreset> {
    let ps_cmd = preferred_powershell_cmd();
    let has_explicit_default = manifest.builds.iter().any(|b| b.default);
    let mut presets = Vec::with_capacity(manifest.builds.len());

    for (idx, item) in manifest.builds.iter().enumerate() {
        let raw_cmd = item.command.trim();
        if raw_cmd.is_empty() {
            continue;
        }
        let command = if cfg!(target_os = "windows")
            && (raw_cmd.eq_ignore_ascii_case("pwsh") || raw_cmd.eq_ignore_ascii_case("pwsh.exe"))
        {
            ps_cmd.to_string()
        } else {
            raw_cmd.to_string()
        };
        let work_dir = resolve_working_dir(dir, item.working_dir.as_deref());
        let id = item
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("build_{}", idx + 1));
        let label = if item.label.trim().is_empty() {
            id.clone()
        } else {
            item.label.trim().to_string()
        };
        let description = item
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("{} {}", command, item.args.join(" ")).trim().to_string());
        let is_default = if has_explicit_default {
            item.default
        } else {
            idx == 0
        };

        presets.push(BuildPreset {
            id,
            label,
            description,
            is_default,
            config: BuildConfig {
                command,
                args: item.args.clone(),
                working_dir: Some(work_dir),
            },
        });
    }
    presets
}

/// 基于 `app-platform.toml` 的 `[[builds]]` 与 `[[artifacts]]` 执行确定性新鲜度检查（零框架猜测）。
pub fn check_manifest_freshness(app: &AppEntry, manifest: &AppPlatformManifest) -> FreshnessInfo {
    let root_dir = Path::new(&app.root_path);
    let build_presets = build_manifest_presets(root_dir, manifest);
    let recommended_build = build_presets
        .iter()
        .find(|p| p.is_default)
        .or_else(|| build_presets.first())
        .map(|p| p.config.clone());

    let project_tech = manifest
        .tech
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| app.kind.label().to_string());

    if build_presets.is_empty() && manifest.artifacts.is_empty() {
        return FreshnessInfo {
            exe_exists: true,
            status: BuildFreshnessStatus::NotApplicable,
            is_source_project: false,
            project_tech,
            hint: "清单未声明构建产物，可直接按启动方案运行。".to_string(),
            ..Default::default()
        };
    }

    if manifest.artifacts.is_empty() {
        return FreshnessInfo {
            exe_exists: true,
            status: BuildFreshnessStatus::UpToDate,
            is_source_project: true,
            project_tech,
            release_exists: true,
            recommended_build,
            build_presets,
            hint: "已加载 app-platform.toml 构建方案，可按需点击执行构建。".to_string(),
            ..Default::default()
        };
    }

    let mut artifacts = Vec::with_capacity(manifest.artifacts.len());
    let mut any_required_missing = false;
    let mut any_required_stale = false;
    let mut missing_labels = Vec::new();
    let mut latest_src_mtime: Option<i64> = None;
    let mut latest_src_file: Option<String> = None;
    let mut oldest_art_mtime: Option<i64> = None;

    let has_required = manifest.artifacts.iter().any(|a| !a.optional);

    for decl in &manifest.artifacts {
        let abs = resolve_rel_path(root_dir, &decl.path);
        let exists = abs.is_file();
        let modified_at = file_mtime_secs(&abs);
        let norm_path = normalize_path_str(&abs);
        let is_release = !norm_path.to_ascii_lowercase().contains(r"\target\debug\");

        let (watch_mtime, watch_file) = scan_watch_paths(root_dir, &decl.watch);
        if let Some(m) = watch_mtime
            && latest_src_mtime.is_none_or(|cur| m > cur)
        {
            latest_src_mtime = Some(m);
            latest_src_file = watch_file.clone();
        }

        let is_required = !has_required || !decl.optional;
        let mut is_stale = false;
        if !exists || !is_release {
            is_stale = true;
            if is_required {
                any_required_missing = true;
                missing_labels.push(decl.label.clone());
            }
        } else {
            if let Some(am) = modified_at {
                if is_required {
                    oldest_art_mtime = Some(oldest_art_mtime.map_or(am, |cur| cur.min(am)));
                }
                if watch_mtime.is_some_and(|sm| sm > am + 2) {
                    let cur_sig = compute_watch_sig(watch_mtime, watch_file.as_deref());
                    let verified = app
                        .verified_artifact_sigs
                        .get(&decl.label)
                        .is_some_and(|saved| saved == &cur_sig);
                    if !verified {
                        is_stale = true;
                        if is_required {
                            any_required_stale = true;
                        }
                    }
                }
            }
        }

        artifacts.push(ArtifactCheckItem {
            label: decl.label.clone(),
            path: norm_path,
            exists,
            is_release,
            modified_at,
            is_stale,
            optional: decl.optional,
        });
    }

    let release_exists = !any_required_missing;
    let status = if any_required_missing {
        BuildFreshnessStatus::MissingRelease
    } else if any_required_stale {
        BuildFreshnessStatus::Outdated
    } else {
        BuildFreshnessStatus::UpToDate
    };

    let hint = match status {
        BuildFreshnessStatus::MissingRelease => {
            format!(
                "清单声明的必需产物缺失：{}，可点击「执行构建」生成。",
                missing_labels.join("、")
            )
        }
        BuildFreshnessStatus::Outdated => {
            if let Some(ref f) = latest_src_file {
                format!("监控源码有新改动（{f}），可按需点击「构建更新」。")
            } else {
                "监控源码在最近一次构建后有新改动，可按需点击「构建更新」。".to_string()
            }
        }
        BuildFreshnessStatus::UpToDate => {
            let opt_pending = artifacts.iter().any(|a| a.optional && (!a.exists || a.is_stale));
            if opt_pending {
                "核心产物已是最新（可选产物可按需下拉切换构建方案更新）。".to_string()
            } else {
                "app-platform.toml 声明的全部必需产物已是最新。".to_string()
            }
        }
        BuildFreshnessStatus::NotApplicable => "无需源码构建。".to_string(),
    };

    FreshnessInfo {
        exe_exists: release_exists,
        exe_modified_at: oldest_art_mtime,
        source_modified_at: latest_src_mtime,
        source_is_newer: matches!(
            status,
            BuildFreshnessStatus::MissingRelease | BuildFreshnessStatus::Outdated
        ),
        hint,
        status,
        is_source_project: true,
        project_tech,
        release_exists,
        has_debug_only: false,
        source_version: None,
        built_version: None,
        version_mismatch: false,
        newest_source_file: latest_src_file,
        git_head_short: None,
        git_head_time: None,
        git_dirty: false,
        artifacts,
        recommended_build,
        build_presets,
    }
}

/// 构建成功后记录 `app-platform.toml` 已存在产物的源码签名，避免增量构建跳过重写时误报过期。
pub fn record_manifest_verified_signatures(app: &mut AppEntry, manifest: &AppPlatformManifest) {
    let root_dir = Path::new(&app.root_path);
    for decl in &manifest.artifacts {
        let abs = resolve_rel_path(root_dir, &decl.path);
        if !abs.is_file() {
            continue;
        }
        let (watch_mtime, watch_file) = scan_watch_paths(root_dir, &decl.watch);
        let sig = compute_watch_sig(watch_mtime, watch_file.as_deref());
        app.verified_artifact_sigs.insert(decl.label.clone(), sig);
    }
}

/// 将 `app-platform.toml` 最新配置热同步回已入册的 `AppEntry`（保留用户自定义别名、分组、备注、置顶与额外手工方案）。
pub fn sync_entry_from_manifest(app: &mut AppEntry, root_path: &Path) -> bool {
    let Ok(Some(cand)) = detect_from_manifest(root_path) else {
        return false;
    };
    let mut changed = false;

    if app.manifest_path != cand.manifest_path {
        app.manifest_path = cand.manifest_path.clone();
        changed = true;
    }
    if app.tech != cand.tech {
        app.tech = cand.tech.clone();
        changed = true;
    }
    if app.kind != cand.kind {
        app.kind = cand.kind;
        changed = true;
    }
    if app.mcp != cand.mcp {
        app.mcp = cand.mcp.clone();
        changed = true;
    }
    if app.candidate_exes != cand.candidate_exes {
        app.candidate_exes = cand.candidate_exes.clone();
        changed = true;
    }

    let user_kept_default = app.name == app.original_name || app.original_name.trim().is_empty();
    if user_kept_default && app.name != cand.suggested_name {
        app.name = cand.suggested_name.clone();
        changed = true;
    }
    if app.original_name != cand.suggested_name {
        app.original_name = cand.suggested_name.clone();
        changed = true;
    }

    // 同步清单声明的启动方案（保留用户以 `prof_` / `target_` 手工添加的自定义方案）
    if !cand.profiles.is_empty() {
        let manifest_ids: HashSet<String> = cand.profiles.iter().map(|p| p.id.clone()).collect();
        let mut merged = cand.profiles.clone();
        for old_prof in &app.profiles {
            if !manifest_ids.contains(&old_prof.id)
                && (old_prof.id.starts_with("prof_") || old_prof.id.starts_with("target_"))
            {
                merged.push(old_prof.clone());
            }
        }
        if app.profiles != merged {
            app.profiles = merged;
            changed = true;
        }
        let active_valid = app
            .active_profile_id
            .as_deref()
            .is_some_and(|aid| app.profiles.iter().any(|p| p.id == aid));
        if !active_valid {
            app.active_profile_id = app.profiles.first().map(|p| p.id.clone());
            changed = true;
        }
    }

    if app.entry_path != cand.entry_path && app.kind != AppKind::DesktopExe {
        app.entry_path = cand.entry_path.clone();
        changed = true;
    }

    if cand.build_config.is_some() && app.build_config != cand.build_config {
        app.build_config = cand.build_config.clone();
        changed = true;
    }

    changed
}

fn infer_manifest_kind(
    manifest: &AppPlatformManifest,
    has_mcp: bool,
    profiles: &[LaunchProfile],
) -> AppKind {
    if let Some(explicit) = manifest.kind {
        return explicit;
    }
    if has_mcp {
        return AppKind::TauriMcp;
    }
    let has_service_profile = profiles.iter().any(|p| {
        p.ready_url.is_some()
            || !p.links.is_empty()
            || p.open_mode != ProfileOpenMode::None
            || (!p.exe_path.trim().is_empty() && !p.exe_path.to_ascii_lowercase().ends_with(".exe"))
    });
    if has_service_profile {
        return AppKind::LocalService;
    }
    if !manifest.builds.is_empty() || !manifest.artifacts.is_empty() {
        return AppKind::SourceExe;
    }
    AppKind::DesktopExe
}

fn build_mcp_meta(
    dir: &Path,
    manifest_norm: &str,
    mcp_decl: Option<&ManifestMcp>,
) -> Option<McpMeta> {
    let decl = mcp_decl?;
    let cmd = decl.command.trim();
    if cmd.is_empty() {
        return None;
    }
    let root_norm = normalize_path_str(dir);
    let server_name = decl
        .server_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            dir.file_name()
                .and_then(|n| n.to_str())
                .map(ToString::to_string)
        })
        .unwrap_or_else(|| "mcp-server".to_string());

    let standalone_exe = decl
        .standalone_exe
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|rel| normalize_path_str(resolve_rel_path(dir, rel)));

    Some(McpMeta {
        config_path: manifest_norm.to_string(),
        server_name,
        plugin_root: root_norm,
        plugin_id: decl.plugin_id.clone(),
        command: cmd.to_string(),
        args: decl.args.clone(),
        ui_resource_uri: None,
        standalone_exe,
    })
}

fn build_launch_profiles(dir: &Path, manifest: &AppPlatformManifest) -> Vec<LaunchProfile> {
    let mut out = Vec::with_capacity(manifest.profiles.len());
    for (idx, p) in manifest.profiles.iter().enumerate() {
        let cmd_raw = p.command.trim();
        if cmd_raw.is_empty() {
            continue;
        }
        let exe_path = resolve_command_or_rel_path(dir, cmd_raw);
        let working_dir = Some(resolve_working_dir(dir, p.working_dir.as_deref()));
        let is_exe_file = exe_path.to_ascii_lowercase().ends_with(".exe");
        let hide_console = p.hide_console.unwrap_or(!is_exe_file);
        let id = p
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("profile_{}", idx + 1));
        let name = if p.name.trim().is_empty() {
            id.clone()
        } else {
            p.name.trim().to_string()
        };
        let ready_url = p
            .ready_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let open_mode = p.open_mode.unwrap_or_else(|| {
            if ready_url.is_some() {
                ProfileOpenMode::Browser
            } else {
                ProfileOpenMode::None
            }
        });
        let links: Vec<AppLink> = p
            .links
            .iter()
            .filter(|l| !l.label.trim().is_empty() && !l.url.trim().is_empty())
            .map(|l| AppLink {
                label: l.label.trim().to_string(),
                url: l.url.trim().to_string(),
            })
            .collect();

        out.push(LaunchProfile {
            id,
            name,
            exe_path,
            args: p.args.clone(),
            working_dir,
            env: p.env.clone(),
            hide_console,
            ready_url,
            open_mode,
            links,
        });
    }
    out
}

fn collect_manifest_exes(
    dir: &Path,
    manifest: &AppPlatformManifest,
    mcp_meta: Option<&McpMeta>,
    profiles: &[LaunchProfile],
) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut exes = Vec::new();
    let mut push = |p: String| {
        if p.to_ascii_lowercase().ends_with(".exe") && seen.insert(path_compare_key(&p)) {
            exes.push(p);
        }
    };
    if let Some(mcp) = mcp_meta
        && let Some(ref exe) = mcp.standalone_exe
    {
        push(exe.clone());
    }
    for prof in profiles {
        push(prof.exe_path.clone());
    }
    for art in &manifest.artifacts {
        if art.path.to_ascii_lowercase().ends_with(".exe") {
            push(normalize_path_str(resolve_rel_path(dir, &art.path)));
        }
    }
    exes
}

fn resolve_command_or_rel_path(root: &Path, raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with("./")
        || trimmed.starts_with(".\\")
        || trimmed.starts_with("../")
        || trimmed.starts_with("..\\")
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return normalize_path_str(resolve_rel_path(root, trimmed));
    }
    trimmed.to_string()
}

fn resolve_working_dir(root: &Path, raw: Option<&str>) -> String {
    let Some(val) = raw.map(str::trim).filter(|s| !s.is_empty() && *s != ".") else {
        return normalize_path_str(root);
    };
    normalize_path_str(resolve_rel_path(root, val))
}

pub(crate) fn resolve_rel_path(root: &Path, rel: &str) -> PathBuf {
    let cleaned = rel.trim().trim_start_matches("./").trim_start_matches(".\\");
    let p = Path::new(cleaned);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    }
}

fn file_mtime_secs(path: &Path) -> Option<i64> {
    fs::metadata(path)
        .ok()
        .filter(|m| m.is_file())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
}

fn compute_watch_sig(mtime: Option<i64>, rel_file: Option<&str>) -> String {
    format!("m={}|f={}", mtime.unwrap_or(0), rel_file.unwrap_or(""))
}

fn scan_watch_paths(root_dir: &Path, watch: &[String]) -> (Option<i64>, Option<String>) {
    let targets: Vec<PathBuf> = if watch.is_empty() {
        [
            "src",
            "ui/src",
            "src-tauri/src",
            "apps",
            "packages",
            "Cargo.toml",
            "package.json",
        ]
        .iter()
        .map(|rel| root_dir.join(rel))
        .filter(|p| p.exists())
        .collect()
    } else {
        watch
            .iter()
            .map(|rel| resolve_rel_path(root_dir, rel))
            .filter(|p| p.exists())
            .collect()
    };

    let mut latest_mtime: Option<i64> = None;
    let mut latest_file: Option<String> = None;
    let mut visited = 0usize;

    for target in targets {
        if visited >= MAX_WATCH_SCAN_FILES {
            break;
        }
        if target.is_file() {
            visited += 1;
            update_latest(root_dir, &target, &mut latest_mtime, &mut latest_file);
        } else if target.is_dir() {
            walk_watch_dir(
                root_dir,
                &target,
                0,
                7,
                &mut visited,
                &mut latest_mtime,
                &mut latest_file,
            );
        }
    }

    (latest_mtime, latest_file)
}

fn walk_watch_dir(
    root_dir: &Path,
    dir: &Path,
    depth: usize,
    max_depth: usize,
    visited: &mut usize,
    latest_mtime: &mut Option<i64>,
    latest_file: &mut Option<String>,
) {
    if depth > max_depth || *visited >= MAX_WATCH_SCAN_FILES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if *visited >= MAX_WATCH_SCAN_FILES {
            return;
        }
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if path.is_dir() {
            if matches!(
                lower.as_str(),
                "target" | "node_modules" | ".git" | ".agents" | "dist" | "dist-mcp"
                    | "dist-release" | "build" | "out" | "local-assets"
            ) {
                continue;
            }
            walk_watch_dir(
                root_dir,
                &path,
                depth + 1,
                max_depth,
                visited,
                latest_mtime,
                latest_file,
            );
        } else if !lower.ends_with(".md") && !lower.ends_with(".log") {
            *visited += 1;
            update_latest(root_dir, &path, latest_mtime, latest_file);
        }
    }
}

fn update_latest(
    root_dir: &Path,
    file: &Path,
    latest_mtime: &mut Option<i64>,
    latest_file: &mut Option<String>,
) {
    if let Some(m) = file_mtime_secs(file)
        && latest_mtime.is_none_or(|cur| m > cur)
    {
        *latest_mtime = Some(m);
        let rel = file
            .strip_prefix(root_dir)
            .ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| file.to_string_lossy().into_owned());
        *latest_file = Some(rel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn parses_local_service_manifest_and_checks_declared_artifacts() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("apps/server/src")).unwrap();
        fs::create_dir_all(root.join("dist-release/server")).unwrap();
        fs::write(root.join("apps/server/src/index.ts"), "export const v = 1;\n").unwrap();
        fs::write(
            root.join(MANIFEST_FILE_NAME),
            r#"
schema = "app-platform/v1"
name = "MapleHeart"
group = "游戏工程"
tech = "Node / TypeScript"

[[profiles]]
id = "dev"
name = "开发模式（含 Editor）"
command = "pnpm"
args = ["dev"]
hide_console = true
ready_url = "http://127.0.0.1:5173/studio"
open_mode = "embed"
links = [
  { label = "打开 Editor", url = "http://127.0.0.1:5173/studio" },
  { label = "进入游戏", url = "http://127.0.0.1:5173/" },
]

[[builds]]
id = "game"
label = "导出纯净游戏包"
command = "pnpm"
args = ["build:game"]
default = true

[[artifacts]]
label = "纯净服务端"
path = "dist-release/server/index.mjs"
watch = ["apps/server/src"]
"#,
        )
        .unwrap();

        let cand = detect_from_manifest(root).unwrap().unwrap();
        assert_eq!(cand.suggested_name, "MapleHeart");
        assert_eq!(cand.kind, AppKind::LocalService);
        assert_eq!(cand.group.as_deref(), Some("游戏工程"));
        assert_eq!(cand.profiles.len(), 1);
        assert_eq!(cand.profiles[0].exe_path, "pnpm");
        assert_eq!(cand.profiles[0].open_mode, ProfileOpenMode::Embed);
        assert_eq!(cand.profiles[0].links.len(), 2);
        assert_eq!(cand.build_config.as_ref().unwrap().command, "pnpm");

        let mut entry = crate::detector::candidate_to_entry(&cand, None);
        let (_, manifest) = load_manifest(root).unwrap().unwrap();

        // 产物不存在 -> MissingRelease
        let f1 = check_manifest_freshness(&entry, &manifest);
        assert_eq!(f1.status, BuildFreshnessStatus::MissingRelease);

        // 生成产物并晚于源码 -> UpToDate
        fs::write(root.join("dist-release/server/index.mjs"), "// built\n").unwrap();
        record_manifest_verified_signatures(&mut entry, &manifest);
        let f2 = check_manifest_freshness(&entry, &manifest);
        assert_eq!(f2.status, BuildFreshnessStatus::UpToDate);
    }

    #[test]
    fn parses_tauri_mcp_manifest_without_heuristics() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::write(
            root.join(MANIFEST_FILE_NAME),
            r#"
schema = "app-platform/v1"
name = "开发平台"
group = "效率插件"
tech = "Tauri v2 + MCP"

[mcp]
server_name = "projects-mgr"
command = "./target/release/projects-mgr-mcp.exe"
args = ["--mcp", "--plugin-root=${PLUGIN_ROOT}", "--data_dir=${PLUGIN_DATA}"]
standalone_exe = "./target/release/projects-mgr.exe"

[[builds]]
id = "mcp_default"
label = "MCP 服务 + 前端"
command = "pwsh"
args = ["-File", "scripts/build-release.ps1", "-Target", "agy,mcp"]
default = true
"#,
        )
        .unwrap();

        let cand = detect_from_manifest(root).unwrap().unwrap();
        assert_eq!(cand.kind, AppKind::TauriMcp);
        assert_eq!(cand.suggested_name, "开发平台");
        let mcp = cand.mcp.as_ref().unwrap();
        assert_eq!(mcp.server_name, "projects-mgr");
        assert!(mcp.standalone_exe.as_ref().unwrap().ends_with("projects-mgr.exe"));
        assert_eq!(cand.profiles.len(), 1);
    }
}
