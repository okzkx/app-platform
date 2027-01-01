//! 按需用户触发的源码工程后台构建执行器（绝不后台静默自动编译）：
//! - Windows 下严格附加 `CREATE_NO_WINDOW` 防闪黑窗；
//! - `stdout`/`stderr` 通过原始字节无损解码（UTF-8 + Windows `CP_ACP`/GBK）实时汇入同一应用环形日志流，杜绝非 UTF-8 触发管道断流（BrokenPipe）；
//! - 64 位 Windows 下若系统默认 rustup 工具链误指向旧版 32 位 `i686` 且本机已装 `stable-x86_64-pc-windows-msvc`，在不覆盖仓库 `rust-toolchain.toml` 与外部 `RUSTUP_TOOLCHAIN` 的前提下自动切换 64 位稳定版；
//! - 若仓库含 `package.json` 且缺失 `node_modules` 或已声明依赖，构建前自动执行 `npm install --no-package-lock` 补齐依赖且绝不污染 `package-lock.json`；
//! - 取消构建使用 `taskkill /PID <pid> /T /F` 整树清理，杜绝残留 `cargo`/`rustc`/`npm` 子进程。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::detector::freshness::{
    infer_recommended_build_config, is_pwsh_available, preferred_powershell_cmd,
};
use crate::launcher::{AppLauncher, LogStream, spawn_log_pump};
use crate::model::{AppEntry, BuildConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildJobState {
    Idle,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildJobSnapshot {
    pub app_id: String,
    pub state: BuildJobState,
    pub pid: Option<u32>,
    pub command_display: String,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub exit_code: Option<i32>,
    pub message: String,
}

impl BuildJobSnapshot {
    pub fn idle(app_id: &str) -> Self {
        Self {
            app_id: app_id.to_string(),
            state: BuildJobState::Idle,
            pid: None,
            command_display: String::new(),
            started_at: None,
            finished_at: None,
            exit_code: None,
            message: String::new(),
        }
    }
}

#[derive(Clone, Default)]
pub struct BuildRunner {
    jobs: Arc<Mutex<HashMap<String, BuildJobSnapshot>>>,
}

impl BuildRunner {
    pub fn new() -> Self {
        Self {
            jobs: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn get_status(&self, app_id: &str) -> BuildJobSnapshot {
        self.jobs
            .lock()
            .ok()
            .and_then(|g| g.get(app_id).cloned())
            .unwrap_or_else(|| BuildJobSnapshot::idle(app_id))
    }

    /// 按需启动一次构建任务（同一应用防重入）。
    pub fn start_build(
        &self,
        app: &AppEntry,
        override_cfg: Option<BuildConfig>,
        launcher: &AppLauncher,
    ) -> Result<BuildJobSnapshot> {
        let cfg = override_cfg
            .or_else(|| app.build_config.clone())
            .or_else(|| {
                let exe = app.effective_profile().exe_path;
                let exe_opt = if exe.trim().is_empty() {
                    None
                } else {
                    Some(Path::new(&exe))
                };
                infer_recommended_build_config(Path::new(&app.root_path), app.kind, exe_opt)
            })
            .with_context(|| format!("应用「{}」未配置可用的构建命令", app.name))?;
        let raw_program = cfg.command.trim();
        if raw_program.is_empty() {
            bail!("构建命令不能为空");
        }
        // Windows 下若指令写为 pwsh 但本机未安装 PowerShell 7，自动安全回退系统 powershell.exe
        let (program, fell_back_ps) = if cfg!(target_os = "windows")
            && (raw_program.eq_ignore_ascii_case("pwsh")
                || raw_program.eq_ignore_ascii_case("pwsh.exe"))
            && !is_pwsh_available()
        {
            (preferred_powershell_cmd().to_string(), true)
        } else {
            (raw_program.to_string(), false)
        };

        let work_dir = cfg
            .working_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .or_else(|| {
                let r = PathBuf::from(&app.root_path);
                if r.is_dir() { Some(r) } else { None }
            });

        let command_display = if cfg.args.is_empty() {
            program.clone()
        } else {
            format!("{} {}", program, cfg.args.join(" "))
        };

        let rustup_override = work_dir
            .as_deref()
            .and_then(detect_x86_64_rustup_override);

        let missing_node_deps = work_dir
            .as_deref()
            .filter(|_| command_needs_node_deps(&program, &cfg.args))
            .map(find_missing_node_deps)
            .unwrap_or_default();

        // 防重入检查并占位 Running 状态
        let snap = BuildJobSnapshot {
            app_id: app.id.clone(),
            state: BuildJobState::Running,
            pid: None,
            command_display: command_display.clone(),
            started_at: Some(Utc::now().timestamp()),
            finished_at: None,
            exit_code: None,
            message: if missing_node_deps.is_empty() {
                format!("正在执行构建：{command_display}")
            } else {
                format!("正在补齐前端依赖并构建：{command_display}")
            },
        };
        {
            let mut guard = self.jobs.lock().map_err(|_| anyhow::anyhow!("锁异常"))?;
            if let Some(cur) = guard.get(&app.id)
                && cur.state == BuildJobState::Running
            {
                bail!(
                    "应用「{}」正在构建中（PID {:?}），请先等待或取消",
                    app.name,
                    cur.pid
                );
            }
            guard.insert(app.id.clone(), snap.clone());
        }

        if fell_back_ps {
            launcher.push_log(
                &app.id,
                LogStream::System,
                "[环境适配] 本机未检测到 pwsh，已自动回退使用 Windows PowerShell 执行构建脚本",
            );
        }
        if let Some((ref old_tc, ref new_tc)) = rustup_override {
            launcher.push_log(
                &app.id,
                LogStream::System,
                format!(
                    "[环境适配] 检测到本机默认 Rust 工具链为 32 位（{old_tc}）且仓库未固定 rust-toolchain.toml，已自动切换使用 {new_tc}"
                ),
            );
        }

        // 若无需前置补齐依赖，直接在当前线程同步 spawn 以便立即把真实 PID 写入快照并返回 spawn 异常
        if missing_node_deps.is_empty() {
            let mut cmd = build_os_command(&program, &cfg.args);
            if let Some(ref wd) = work_dir {
                cmd.current_dir(wd);
            }
            if let Some((_, ref tc)) = rustup_override {
                cmd.env("RUSTUP_TOOLCHAIN", tc);
            }
            configure_build_stdio(&mut cmd);

            let child = match cmd
                .spawn()
                .with_context(|| format!("启动构建命令失败：{command_display}"))
            {
                Ok(c) => c,
                Err(err) => {
                    if let Ok(mut guard) = self.jobs.lock() {
                        guard.remove(&app.id);
                    }
                    return Err(err);
                }
            };
            let pid = child.id();
            let mut started_snap = snap;
            started_snap.pid = Some(pid);
            if let Ok(mut guard) = self.jobs.lock() {
                guard.insert(app.id.clone(), started_snap.clone());
            }

            launcher.push_log(
                &app.id,
                LogStream::System,
                format!("[构建开始] PID {pid} -> {command_display}"),
            );

            let jobs_wait = Arc::clone(&self.jobs);
            let l_wait = launcher.clone();
            let id_wait = app.id.clone();
            thread::spawn(move || {
                wait_and_finalize_child(child, jobs_wait, l_wait, id_wait);
            });

            return Ok(started_snap);
        }

        // 需要先自动补齐缺失的 node_modules 依赖，再启动主构建命令（全程在后台线程推进并实时回填当前 PID 以支持随时取消）
        let jobs_bg = Arc::clone(&self.jobs);
        let launcher_bg = launcher.clone();
        let app_id_bg = app.id.clone();
        let args_bg = cfg.args.clone();
        thread::spawn(move || {
            let missing_preview = missing_node_deps.join("、");
            launcher_bg.push_log(
                &app_id_bg,
                LogStream::System,
                format!(
                    "[环境适配] 检测到前端依赖缺失（{missing_preview}），先自动执行 npm install --no-package-lock 补全依赖（不修改 package-lock.json）..."
                ),
            );

            let mut install_cmd = build_os_command(
                "npm",
                &["install".to_string(), "--no-package-lock".to_string()],
            );
            if let Some(ref wd) = work_dir {
                install_cmd.current_dir(wd);
            }
            configure_build_stdio(&mut install_cmd);

            let install_child = match install_cmd.spawn() {
                Ok(c) => c,
                Err(err) => {
                    mark_build_failed(
                        &jobs_bg,
                        &launcher_bg,
                        &app_id_bg,
                        None,
                        format!("自动安装前端依赖失败（无法启动 npm）：{err}"),
                    );
                    return;
                }
            };

            let install_pid = install_child.id();
            if is_cancelled_or_update_pid(&jobs_bg, &app_id_bg, Some(install_pid)) {
                kill_pid_tree(install_pid);
                return;
            }

            let (install_ok, install_code, install_err) =
                run_child_and_drain(install_child, &launcher_bg, &app_id_bg);

            if is_cancelled(&jobs_bg, &app_id_bg) {
                return;
            }
            if !install_ok {
                let tail = install_err
                    .map(|s| format!("：{s}"))
                    .unwrap_or_default();
                mark_build_failed(
                    &jobs_bg,
                    &launcher_bg,
                    &app_id_bg,
                    install_code,
                    format!(
                        "自动补齐前端依赖失败（退出码 {:?}）{tail}",
                        install_code
                    ),
                );
                return;
            }

            launcher_bg.push_log(
                &app_id_bg,
                LogStream::System,
                "[环境适配] 前端依赖补全完成，开始执行 Release 构建命令...",
            );

            let mut main_cmd = build_os_command(&program, &args_bg);
            if let Some(ref wd) = work_dir {
                main_cmd.current_dir(wd);
            }
            if let Some((_, ref tc)) = rustup_override {
                main_cmd.env("RUSTUP_TOOLCHAIN", tc);
            }
            configure_build_stdio(&mut main_cmd);

            let main_child = match main_cmd.spawn() {
                Ok(c) => c,
                Err(err) => {
                    mark_build_failed(
                        &jobs_bg,
                        &launcher_bg,
                        &app_id_bg,
                        None,
                        format!("启动构建命令失败：{command_display}（{err}）"),
                    );
                    return;
                }
            };
            let main_pid = main_child.id();
            if is_cancelled_or_update_pid(&jobs_bg, &app_id_bg, Some(main_pid)) {
                kill_pid_tree(main_pid);
                return;
            }
            if let Ok(mut guard) = jobs_bg.lock()
                && let Some(entry) = guard.get_mut(&app_id_bg)
            {
                entry.message = format!("正在执行构建：{command_display}");
            }
            launcher_bg.push_log(
                &app_id_bg,
                LogStream::System,
                format!("[构建开始] PID {main_pid} -> {command_display}"),
            );

            wait_and_finalize_child(main_child, jobs_bg, launcher_bg, app_id_bg);
        });

        Ok(snap)
    }

    /// 取消正在运行中的构建任务并按整棵进程树清理。
    pub fn cancel_build(&self, app_id: &str, launcher: &AppLauncher) -> Result<BuildJobSnapshot> {
        let pid_opt = {
            let mut guard = self.jobs.lock().map_err(|_| anyhow::anyhow!("锁异常"))?;
            let Some(entry) = guard.get_mut(app_id) else {
                return Ok(BuildJobSnapshot::idle(app_id));
            };
            if entry.state != BuildJobState::Running {
                return Ok(entry.clone());
            }
            entry.state = BuildJobState::Cancelled;
            entry.message = "用户已取消构建".to_string();
            entry.finished_at = Some(Utc::now().timestamp());
            entry.pid.take()
        };

        if let Some(pid) = pid_opt {
            kill_pid_tree(pid);
            launcher.push_log(
                app_id,
                LogStream::System,
                format!("[构建已取消] 已整树清理构建进程 PID {pid}"),
            );
        }

        Ok(self.get_status(app_id))
    }
}

fn configure_build_stdio(cmd: &mut Command) {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn is_cancelled(jobs: &Arc<Mutex<HashMap<String, BuildJobSnapshot>>>, app_id: &str) -> bool {
    jobs.lock()
        .ok()
        .and_then(|g| g.get(app_id).map(|e| e.state == BuildJobState::Cancelled))
        .unwrap_or(false)
}

fn is_cancelled_or_update_pid(
    jobs: &Arc<Mutex<HashMap<String, BuildJobSnapshot>>>,
    app_id: &str,
    pid: Option<u32>,
) -> bool {
    if let Ok(mut guard) = jobs.lock()
        && let Some(entry) = guard.get_mut(app_id)
    {
        if entry.state == BuildJobState::Cancelled {
            return true;
        }
        entry.pid = pid;
    }
    false
}

fn run_child_and_drain(
    mut child: std::process::Child,
    launcher: &AppLauncher,
    app_id: &str,
) -> (bool, Option<i32>, Option<String>) {
    let last_stderr: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let out_handle = child.stdout.take().map(|stdout| {
        spawn_log_pump(
            stdout,
            launcher.clone(),
            app_id.to_string(),
            LogStream::Stdout,
            None,
        )
    });
    let err_handle = child.stderr.take().map(|stderr| {
        spawn_log_pump(
            stderr,
            launcher.clone(),
            app_id.to_string(),
            LogStream::Stderr,
            Some(Arc::clone(&last_stderr)),
        )
    });

    let exit = child.wait();
    if let Some(h) = out_handle {
        let _ = h.join();
    }
    if let Some(h) = err_handle {
        let _ = h.join();
    }

    let err_tail = last_stderr.lock().ok().and_then(|g| g.clone());
    match exit {
        Ok(status) => (status.success(), status.code(), err_tail),
        Err(err) => (false, None, Some(err.to_string())),
    }
}

fn wait_and_finalize_child(
    child: std::process::Child,
    jobs: Arc<Mutex<HashMap<String, BuildJobSnapshot>>>,
    launcher: AppLauncher,
    app_id: String,
) {
    let (ok, exit_code, err_tail) = run_child_and_drain(child, &launcher, &app_id);
    let now = Utc::now().timestamp();
    if let Ok(mut guard) = jobs.lock()
        && let Some(entry) = guard.get_mut(&app_id)
    {
        if entry.state == BuildJobState::Cancelled {
            entry.finished_at = Some(now);
            entry.pid = None;
            return;
        }
        entry.exit_code = exit_code;
        entry.finished_at = Some(now);
        entry.pid = None;
        if ok {
            entry.state = BuildJobState::Succeeded;
            entry.message = "构建成功完成".to_string();
            launcher.push_log(&app_id, LogStream::System, "[构建完成] 成功（退出码 0）");
        } else {
            let tail = err_tail
                .as_deref()
                .map(|s| format!("：{s}"))
                .unwrap_or_default();
            entry.state = BuildJobState::Failed;
            entry.message = format!("构建失败（退出码 {:?}）{tail}", exit_code);
            launcher.push_log(
                &app_id,
                LogStream::Stderr,
                format!("[构建失败] 退出码 {:?}", exit_code),
            );
        }
    }
}

fn mark_build_failed(
    jobs: &Arc<Mutex<HashMap<String, BuildJobSnapshot>>>,
    launcher: &AppLauncher,
    app_id: &str,
    exit_code: Option<i32>,
    message: String,
) {
    let now = Utc::now().timestamp();
    if let Ok(mut guard) = jobs.lock()
        && let Some(entry) = guard.get_mut(app_id)
    {
        if entry.state == BuildJobState::Cancelled {
            entry.finished_at = Some(now);
            entry.pid = None;
            return;
        }
        entry.state = BuildJobState::Failed;
        entry.exit_code = exit_code;
        entry.finished_at = Some(now);
        entry.pid = None;
        entry.message = message.clone();
    }
    launcher.push_log(app_id, LogStream::Stderr, format!("[构建失败] {message}"));
}

/// 在 64 位 Windows 上，若系统默认 rustup 工具链误指向 32 位 `i686` 且本机已装 64 位 `stable-x86_64-pc-windows-msvc`，
/// 在尊重仓库 `rust-toolchain.toml`、外部 `RUSTUP_TOOLCHAIN` 与 rustup 目录覆盖的前提下，返回自动切换建议。
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn detect_x86_64_rustup_override(work_dir: &Path) -> Option<(String, String)> {
    const TARGET_TC: &str = "stable-x86_64-pc-windows-msvc";

    // 若调用环境已显式指定 RUSTUP_TOOLCHAIN，则完全尊重
    if std::env::var("RUSTUP_TOOLCHAIN")
        .ok()
        .is_some_and(|v| !v.trim().is_empty())
    {
        return None;
    }

    // 仅针对含 Cargo.toml 的 Rust / Tauri 工程
    let is_rust = work_dir.join("Cargo.toml").is_file()
        || work_dir.join("src-tauri/Cargo.toml").is_file();
    if !is_rust {
        return None;
    }

    // 若仓库自己声明了 rust-toolchain.toml / rust-toolchain，则完全尊重仓库配置
    if has_repo_rust_toolchain_file(work_dir) {
        return None;
    }

    let rustup_home = std::env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".rustup")))?;
    let x64_dir = rustup_home.join("toolchains").join(TARGET_TC);
    if !x64_dir.is_dir() {
        return None;
    }

    let settings_raw = fs::read_to_string(rustup_home.join("settings.toml")).ok()?;
    let (default_tc, has_dir_override) = parse_rustup_settings(&settings_raw, work_dir);
    if has_dir_override {
        return None;
    }
    let default_tc = default_tc?;
    if default_tc.to_ascii_lowercase().contains("i686") {
        Some((default_tc, TARGET_TC.to_string()))
    } else {
        None
    }
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
fn detect_x86_64_rustup_override(_work_dir: &Path) -> Option<(String, String)> {
    None
}

fn has_repo_rust_toolchain_file(work_dir: &Path) -> bool {
    let mut candidates = vec![
        work_dir.join("rust-toolchain.toml"),
        work_dir.join("rust-toolchain"),
    ];
    if work_dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("src-tauri"))
        && let Some(parent) = work_dir.parent()
    {
        candidates.push(parent.join("rust-toolchain.toml"));
        candidates.push(parent.join("rust-toolchain"));
    }
    candidates.into_iter().any(|p| p.is_file())
}

fn parse_rustup_settings(raw: &str, work_dir: &Path) -> (Option<String>, bool) {
    let Ok(val) = toml::from_str::<toml::Value>(raw.trim_start_matches('\u{feff}')) else {
        return (None, false);
    };
    let default_tc = val
        .get("default_toolchain")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let norm_wd = work_dir
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    let has_override = val
        .get("overrides")
        .and_then(|o| o.as_table())
        .is_some_and(|tbl| {
            tbl.keys().any(|k| {
                let norm_k = k
                    .replace('/', "\\")
                    .trim_end_matches('\\')
                    .to_ascii_lowercase();
                !norm_k.is_empty() && (norm_wd == norm_k || norm_wd.starts_with(&format!("{norm_k}\\")))
            })
        });

    (default_tc, has_override)
}

/// 判断构建指令是否可能调用 npm/vite/tauri 等前端工具链。
fn command_needs_node_deps(program: &str, args: &[String]) -> bool {
    let stem = Path::new(program)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(program)
        .to_ascii_lowercase();
    if matches!(stem.as_str(), "npm" | "npx" | "pnpm" | "yarn" | "node") {
        return true;
    }
    if matches!(stem.as_str(), "powershell" | "pwsh") {
        // 统一 build-release.ps1 或串行 -Command 构建脚本通常会先跑 npm run build*
        return args.iter().any(|a| {
            let low = a.to_ascii_lowercase();
            low.ends_with(".ps1")
                || low.contains("npm ")
                || low.contains("vite")
                || low.contains("tauri")
        });
    }
    false
}

/// 快速检查仓库 `package.json` 声明的依赖是否已安装在 `node_modules/` 中（< 1ms 纯文件系统探测）。
/// 若仓库使用 pnpm / yarn（含 `pnpm-lock.yaml` / `yarn.lock`），跳过 `npm install` 补装以防破坏 workspace 依赖树。
pub(crate) fn find_missing_node_deps(work_dir: &Path) -> Vec<String> {
    if work_dir.join("pnpm-lock.yaml").is_file()
        || work_dir.join("pnpm-workspace.yaml").is_file()
        || work_dir.join("yarn.lock").is_file()
    {
        return Vec::new();
    }
    let pkg_path = work_dir.join("package.json");
    let Ok(raw) = fs::read_to_string(&pkg_path) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };

    let mut declared = Vec::new();
    for section in ["dependencies", "devDependencies"] {
        if let Some(obj) = json.get(section).and_then(Value::as_object) {
            for key in obj.keys() {
                if !key.trim().is_empty() {
                    declared.push(key.clone());
                }
            }
        }
    }
    if declared.is_empty() {
        return Vec::new();
    }

    let nm_dir = work_dir.join("node_modules");
    if !nm_dir.is_dir() {
        return vec!["node_modules".to_string()];
    }

    declared.sort();
    declared.dedup();
    let mut missing = Vec::new();
    for pkg in declared {
        let mut pkg_dir = nm_dir.clone();
        for seg in pkg.split('/') {
            pkg_dir.push(seg);
        }
        if !pkg_dir.join("package.json").is_file() {
            missing.push(pkg);
            if missing.len() >= 6 {
                break;
            }
        }
    }
    missing
}

/// 在 Windows 上自动兼容 `npm`/`pnpm`/`yarn`/`npx` 等 `.cmd` 脚本命令，以及缺失 `pwsh` 时回退 `powershell`，其他命令直接执行。
pub(crate) fn build_os_command(program: &str, args: &[String]) -> Command {
    let effective_prog: &str = if cfg!(target_os = "windows")
        && (program.eq_ignore_ascii_case("pwsh") || program.eq_ignore_ascii_case("pwsh.exe"))
    {
        preferred_powershell_cmd()
    } else {
        program
    };
    #[cfg(target_os = "windows")]
    {
        let lower = effective_prog.to_ascii_lowercase();
        if matches!(lower.as_str(), "npm" | "npx" | "pnpm" | "yarn")
            || lower.ends_with(".cmd")
            || lower.ends_with(".bat")
        {
            let mut cmd = Command::new("cmd.exe");
            cmd.arg("/C").arg(effective_prog).args(args);
            return cmd;
        }
    }
    let mut cmd = Command::new(effective_prog);
    cmd.args(args);
    cmd
}

pub fn kill_pid_tree(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill.exe")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = pid;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AppKind;
    use tempfile::TempDir;

    #[test]
    fn runs_build_command_to_success_and_streams_logs() {
        let launcher = AppLauncher::new();
        let runner = BuildRunner::new();
        let app = AppEntry {
            id: "app_b1".to_string(),
            name: "BuildDemo".to_string(),
            kind: AppKind::SourceExe,
            root_path: r"C:\Windows\System32".to_string(),
            build_config: Some(BuildConfig {
                command: "cmd.exe".to_string(),
                args: vec!["/C".to_string(), "echo BUILD_STEP_OK".to_string()],
                working_dir: Some(r"C:\Windows\System32".to_string()),
            }),
            ..Default::default()
        };

        runner.start_build(&app, None, &launcher).unwrap();
        for _ in 0..40 {
            let st = runner.get_status("app_b1");
            if st.state == BuildJobState::Succeeded {
                let logs = launcher.get_logs("app_b1", None, 50);
                assert!(logs.lines.iter().any(|l| l.text.contains("BUILD_STEP_OK")));
                return;
            }
            thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("构建未在预期时间内完成：{:?}", runner.get_status("app_b1"));
    }

    #[test]
    fn handles_powershell_chinese_output_and_large_stdout_without_broken_pipe() {
        let launcher = AppLauncher::new();
        let runner = BuildRunner::new();
        let app = AppEntry {
            id: "app_b_ps".to_string(),
            name: "PsGbkDemo".to_string(),
            kind: AppKind::SourceExe,
            root_path: r"C:\Windows\System32".to_string(),
            build_config: Some(BuildConfig {
                command: "powershell".to_string(),
                args: vec![
                    "-NoProfile".to_string(),
                    "-ExecutionPolicy".to_string(),
                    "Bypass".to_string(),
                    "-Command".to_string(),
                    "Write-Host '[增量构建] 中文首行'; 1..250 | ForEach-Object { Write-Output ('LINE_' + $_ + '_' + ('X' * 80)) }; Write-Host '[增量构建] 全部完成'".to_string(),
                ],
                working_dir: Some(r"C:\Windows\System32".to_string()),
            }),
            ..Default::default()
        };

        runner.start_build(&app, None, &launcher).unwrap();
        for _ in 0..100 {
            let st = runner.get_status("app_b_ps");
            if st.state != BuildJobState::Running {
                assert_eq!(st.state, BuildJobState::Succeeded, "status={st:?}");
                let logs = launcher.get_logs("app_b_ps", None, 400);
                assert!(
                    logs.lines.iter().any(|l| l.text.contains("LINE_250_")),
                    "应完整收到 250 行大输出而绝不断流"
                );
                assert!(
                    logs.lines.iter().any(|l| l.text.contains("全部完成")),
                    "应无损解码 PowerShell GBK 中文输出"
                );
                return;
            }
            thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("PowerShell 中文大输出构建超时：{:?}", runner.get_status("app_b_ps"));
    }

    #[test]
    fn cancels_running_build_cleanly() {
        let launcher = AppLauncher::new();
        let runner = BuildRunner::new();
        let app = AppEntry {
            id: "app_b2".to_string(),
            name: "SlowBuild".to_string(),
            kind: AppKind::SourceExe,
            root_path: r"C:\Windows\System32".to_string(),
            build_config: Some(BuildConfig {
                command: "cmd.exe".to_string(),
                args: vec!["/C".to_string(), "ping -n 10 127.0.0.1 >nul".to_string()],
                working_dir: Some(r"C:\Windows\System32".to_string()),
            }),
            ..Default::default()
        };

        let started = runner.start_build(&app, None, &launcher).unwrap();
        assert_eq!(started.state, BuildJobState::Running);
        let cancelled = runner.cancel_build("app_b2", &launcher).unwrap();
        assert_eq!(cancelled.state, BuildJobState::Cancelled);
        assert!(cancelled.pid.is_none());
    }

    #[test]
    fn detects_missing_node_modules_and_missing_scoped_packages() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::write(
            root.join("package.json"),
            r#"{"dependencies":{"@tauri-apps/api":"^2.5.0","react":"^19.0.0"},"devDependencies":{"vite":"^6.0.0"}}"#,
        )
        .unwrap();

        assert_eq!(find_missing_node_deps(root), vec!["node_modules".to_string()]);

        fs::create_dir_all(root.join("node_modules/react")).unwrap();
        fs::write(root.join("node_modules/react/package.json"), "{}").unwrap();
        fs::create_dir_all(root.join("node_modules/vite")).unwrap();
        fs::write(root.join("node_modules/vite/package.json"), "{}").unwrap();

        assert_eq!(
            find_missing_node_deps(root),
            vec!["@tauri-apps/api".to_string()]
        );

        fs::create_dir_all(root.join("node_modules/@tauri-apps/api")).unwrap();
        fs::write(
            root.join("node_modules/@tauri-apps/api/package.json"),
            "{}",
        )
        .unwrap();
        assert!(find_missing_node_deps(root).is_empty());
    }

    #[test]
    fn parses_rustup_settings_default_toolchain_and_overrides() {
        let raw = r#"
default_toolchain = "stable-i686-pc-windows-msvc"
profile = "default"

[overrides]
"D:\\Workspace\\SpecialRepo" = "nightly-x86_64-pc-windows-msvc"
"#;
        let (tc1, ov1) = parse_rustup_settings(raw, Path::new(r"D:\Workspace\NormalRepo"));
        assert_eq!(tc1.as_deref(), Some("stable-i686-pc-windows-msvc"));
        assert!(!ov1);

        let (_, ov2) = parse_rustup_settings(raw, Path::new(r"D:\Workspace\SpecialRepo"));
        assert!(ov2);
    }
}
