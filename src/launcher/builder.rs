//! 按需用户触发的源码工程后台构建执行器（绝不后台静默自动编译）：
//! - Windows 下严格附加 `CREATE_NO_WINDOW` 防闪黑窗；
//! - `stdout`/`stderr` 实时汇入同一应用环形日志流；
//! - 取消构建使用 `taskkill /PID <pid> /T /F` 整树清理，杜绝残留 `cargo`/`rustc` 子进程。

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::detector::freshness::{
    infer_recommended_build_config, is_pwsh_available, preferred_powershell_cmd,
};
use crate::launcher::{AppLauncher, LogStream};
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
            (preferred_powershell_cmd(), true)
        } else {
            (raw_program, false)
        };

        // 防重入检查
        {
            let guard = self.jobs.lock().map_err(|_| anyhow::anyhow!("锁异常"))?;
            if let Some(cur) = guard.get(&app.id)
                && cur.state == BuildJobState::Running
            {
                bail!("应用「{}」正在构建中（PID {:?}），请先等待或取消", app.name, cur.pid);
            }
        }

        let work_dir = cfg
            .working_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(Path::new)
            .filter(|p| p.is_dir())
            .or_else(|| {
                let r = Path::new(&app.root_path);
                if r.is_dir() { Some(r) } else { None }
            });

        let command_display = if cfg.args.is_empty() {
            program.to_string()
        } else {
            format!("{} {}", program, cfg.args.join(" "))
        };

        let mut cmd = build_os_command(program, &cfg.args);
        if let Some(wd) = work_dir {
            cmd.current_dir(wd);
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .with_context(|| format!("启动构建命令失败：{command_display}"))?;
        let pid = child.id();

        let snap = BuildJobSnapshot {
            app_id: app.id.clone(),
            state: BuildJobState::Running,
            pid: Some(pid),
            command_display: command_display.clone(),
            started_at: Some(Utc::now().timestamp()),
            finished_at: None,
            exit_code: None,
            message: format!("正在执行构建：{command_display}"),
        };

        if let Ok(mut guard) = self.jobs.lock() {
            guard.insert(app.id.clone(), snap.clone());
        }

        if fell_back_ps {
            launcher.push_log(
                &app.id,
                LogStream::System,
                "[环境适配] 本机未检测到 pwsh，已自动回退使用 Windows PowerShell 执行构建脚本",
            );
        }
        launcher.push_log(
            &app.id,
            LogStream::System,
            format!("[构建开始] PID {pid} -> {command_display}"),
        );

        if let Some(stdout) = child.stdout.take() {
            let l = launcher.clone();
            let id = app.id.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    l.push_log(&id, LogStream::Stdout, line);
                }
            });
        }

        if let Some(stderr) = child.stderr.take() {
            let l = launcher.clone();
            let id = app.id.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    l.push_log(&id, LogStream::Stderr, line);
                }
            });
        }

        let jobs_wait = Arc::clone(&self.jobs);
        let l_wait = launcher.clone();
        let id_wait = app.id.clone();
        thread::spawn(move || {
            let exit = child.wait();
            let now = Utc::now().timestamp();
            if let Ok(mut guard) = jobs_wait.lock()
                && let Some(entry) = guard.get_mut(&id_wait)
            {
                if entry.state == BuildJobState::Cancelled {
                    entry.finished_at = Some(now);
                    entry.pid = None;
                    return;
                }
                match exit {
                    Ok(status) => {
                        entry.exit_code = status.code();
                        entry.finished_at = Some(now);
                        entry.pid = None;
                        if status.success() {
                            entry.state = BuildJobState::Succeeded;
                            entry.message = "构建成功完成".to_string();
                            l_wait.push_log(&id_wait, LogStream::System, "[构建完成] 成功（退出码 0）");
                        } else {
                            entry.state = BuildJobState::Failed;
                            entry.message = format!(
                                "构建失败（退出码 {:?}）",
                                status.code()
                            );
                            l_wait.push_log(
                                &id_wait,
                                LogStream::Stderr,
                                format!("[构建失败] 退出码 {:?}", status.code()),
                            );
                        }
                    }
                    Err(err) => {
                        entry.state = BuildJobState::Failed;
                        entry.finished_at = Some(now);
                        entry.pid = None;
                        entry.message = format!("等待构建进程异常：{err}");
                        l_wait.push_log(&id_wait, LogStream::Stderr, format!("[构建异常] {err}"));
                    }
                }
            }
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

/// 在 Windows 上自动兼容 `npm`/`pnpm`/`yarn` 等 `.cmd` 脚本命令，其他命令直接执行。
fn build_os_command(program: &str, args: &[String]) -> Command {
    #[cfg(target_os = "windows")]
    {
        let lower = program.to_ascii_lowercase();
        if matches!(lower.as_str(), "npm" | "npx" | "pnpm" | "yarn")
            || lower.ends_with(".cmd")
            || lower.ends_with(".bat")
        {
            let mut cmd = Command::new("cmd.exe");
            cmd.arg("/C").arg(program).args(args);
            return cmd;
        }
    }
    let mut cmd = Command::new(program);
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
}
