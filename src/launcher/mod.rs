//! 纯 Rust 安全应用启动执行器与受管进程 `stdout`/`stderr` 环形日志缓冲（每应用上限 5000 行防内存膨胀）。

pub mod builder;

pub use builder::{BuildJobSnapshot, BuildJobState, BuildRunner, kill_pid_tree};

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::model::{AppEntry, LaunchProfile};
use crate::storage::normalize_path_str;

pub const MAX_LOG_LINES_PER_APP: usize = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogStream {
    Stdout,
    Stderr,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub seq: u64,
    pub timestamp: i64,
    pub stream: LogStream,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLineEvent {
    pub app_id: String,
    pub line: LogLine,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogSnapshot {
    pub app_id: String,
    pub lines: Vec<LogLine>,
    pub total_buffered: usize,
    pub latest_seq: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchedInstance {
    pub pid: u32,
    pub app_id: String,
    pub profile_id: String,
    pub profile_name: String,
    pub exe_path: String,
    pub started_at: i64,
}

pub type LogEventCallback = Arc<dyn Fn(LogLineEvent) + Send + Sync>;

#[derive(Clone)]
pub struct AppLauncher {
    logs: Arc<Mutex<HashMap<String, VecDeque<LogLine>>>>,
    launched: Arc<Mutex<Vec<LaunchedInstance>>>,
    seq_counter: Arc<AtomicU64>,
    event_cb: Arc<Mutex<Option<LogEventCallback>>>,
}

impl Default for AppLauncher {
    fn default() -> Self {
        Self::new()
    }
}

impl AppLauncher {
    pub fn new() -> Self {
        Self {
            logs: Arc::new(Mutex::new(HashMap::new())),
            launched: Arc::new(Mutex::new(Vec::new())),
            seq_counter: Arc::new(AtomicU64::new(1)),
            event_cb: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_event_callback(&self, cb: LogEventCallback) {
        if let Ok(mut guard) = self.event_cb.lock() {
            *guard = Some(cb);
        }
    }

    pub fn push_log(&self, app_id: &str, stream: LogStream, text: impl Into<String>) -> LogLine {
        let seq = self.seq_counter.fetch_add(1, Ordering::Relaxed);
        let line = LogLine {
            seq,
            timestamp: Utc::now().timestamp_millis(),
            stream,
            text: text.into(),
        };
        if let Ok(mut guard) = self.logs.lock() {
            let buf = guard
                .entry(app_id.to_string())
                .or_insert_with(|| VecDeque::with_capacity(256));
            if buf.len() >= MAX_LOG_LINES_PER_APP {
                buf.pop_front();
            }
            buf.push_back(line.clone());
        }
        let cb_opt = self.event_cb.lock().ok().and_then(|g| g.clone());
        if let Some(cb) = cb_opt {
            cb(LogLineEvent {
                app_id: app_id.to_string(),
                line: line.clone(),
            });
        }
        line
    }

    pub fn get_logs(&self, app_id: &str, since_seq: Option<u64>, limit: usize) -> LogSnapshot {
        let limit = limit.clamp(1, MAX_LOG_LINES_PER_APP);
        let guard = match self.logs.lock() {
            Ok(g) => g,
            Err(_) => {
                return LogSnapshot {
                    app_id: app_id.to_string(),
                    lines: Vec::new(),
                    total_buffered: 0,
                    latest_seq: 0,
                };
            }
        };
        let Some(buf) = guard.get(app_id) else {
            return LogSnapshot {
                app_id: app_id.to_string(),
                lines: Vec::new(),
                total_buffered: 0,
                latest_seq: 0,
            };
        };

        let latest_seq = buf.back().map(|l| l.seq).unwrap_or(0);
        let filtered: Vec<LogLine> = match since_seq {
            Some(since) => buf.iter().filter(|l| l.seq > since).cloned().collect(),
            None => {
                let skip = buf.len().saturating_sub(limit);
                buf.iter().skip(skip).cloned().collect()
            }
        };
        LogSnapshot {
            app_id: app_id.to_string(),
            lines: filtered,
            total_buffered: buf.len(),
            latest_seq,
        }
    }

    pub fn clear_logs(&self, app_id: &str) {
        if let Ok(mut guard) = self.logs.lock()
            && let Some(buf) = guard.get_mut(app_id)
        {
            buf.clear();
        }
    }

    pub fn all_launched_instances(&self) -> Vec<LaunchedInstance> {
        self.launched
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn register_external_launched(&self, inst: LaunchedInstance) {
        if let Ok(mut guard) = self.launched.lock() {
            guard.retain(|item| item.pid != inst.pid);
            guard.push(inst);
            if guard.len() > 256 {
                let excess = guard.len() - 256;
                guard.drain(0..excess);
            }
        }
    }

    pub fn prune_dead_pids(&self, alive_pids: &std::collections::HashSet<u32>) {
        if let Ok(mut guard) = self.launched.lock() {
            guard.retain(|item| alive_pids.contains(&item.pid));
        }
    }

    /// 按选定启动方案安全启动目标可执行文件，并挂载异步 `stdout`/`stderr` 读取线程进入环形缓冲。
    pub fn launch_app(
        &self,
        app: &AppEntry,
        profile_id: Option<&str>,
    ) -> Result<LaunchedInstance> {
        let profile = resolve_profile(app, profile_id);
        let exe_path = normalize_path_str(&profile.exe_path);
        if exe_path.is_empty() {
            bail!("应用「{}」尚未配置可执行的 .exe 路径", app.name);
        }
        let exe = Path::new(&exe_path);
        if !exe.is_file() {
            bail!("目标可执行文件不存在：{exe_path}（请先检查路径或重新构建）");
        }

        let work_dir = profile
            .working_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(Path::new)
            .filter(|p| p.is_dir())
            .or_else(|| exe.parent().filter(|p| p.is_dir()));

        let mut cmd = Command::new(exe);
        cmd.args(&profile.args);
        if let Some(wd) = work_dir {
            cmd.current_dir(wd);
        }
        for (k, v) in &profile.env {
            if !k.trim().is_empty() {
                cmd.env(k.trim(), v);
            }
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            if profile.hide_console {
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
        }

        let mut child = cmd
            .spawn()
            .with_context(|| format!("启动程序失败：{exe_path}"))?;
        let pid = child.id();

        let inst = LaunchedInstance {
            pid,
            app_id: app.id.clone(),
            profile_id: profile.id.clone(),
            profile_name: profile.name.clone(),
            exe_path: exe_path.clone(),
            started_at: Utc::now().timestamp(),
        };
        self.register_external_launched(inst.clone());

        self.push_log(
            &app.id,
            LogStream::System,
            format!(
                "已启动「{}」[方案：{}，PID：{}] -> {}",
                app.name, profile.name, pid, exe_path
            ),
        );

        if let Some(stdout) = child.stdout.take() {
            let launcher = self.clone();
            let app_id = app.id.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    launcher.push_log(&app_id, LogStream::Stdout, line);
                }
            });
        }

        if let Some(stderr) = child.stderr.take() {
            let launcher = self.clone();
            let app_id = app.id.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    launcher.push_log(&app_id, LogStream::Stderr, line);
                }
            });
        }

        // 后台轻量等待子进程退出，写入退出码日志并清理僵尸句柄
        let launcher_wait = self.clone();
        let app_id_wait = app.id.clone();
        let app_name_wait = app.name.clone();
        thread::spawn(move || {
            if let Ok(status) = child.wait() {
                let code_str = status
                    .code()
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "信号终止".to_string());
                launcher_wait.push_log(
                    &app_id_wait,
                    LogStream::System,
                    format!("「{app_name_wait}」(PID {pid}) 已退出，退出码：{code_str}"),
                );
            }
        });

        Ok(inst)
    }
}

fn resolve_profile(app: &AppEntry, profile_id: Option<&str>) -> LaunchProfile {
    if let Some(wanted) = profile_id
        && let Some(found) = app.profiles.iter().find(|p| p.id == wanted)
    {
        return found.clone();
    }
    app.effective_profile()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AppKind;

    #[test]
    fn enforces_ring_buffer_capacity_ceiling() {
        let launcher = AppLauncher::new();
        for i in 0..(MAX_LOG_LINES_PER_APP + 250) {
            launcher.push_log("app_1", LogStream::Stdout, format!("line {i}"));
        }
        let snap = launcher.get_logs("app_1", None, MAX_LOG_LINES_PER_APP);
        assert_eq!(snap.total_buffered, MAX_LOG_LINES_PER_APP);
        assert_eq!(snap.lines.first().unwrap().text, "line 250");
        assert_eq!(
            snap.lines.last().unwrap().text,
            format!("line {}", MAX_LOG_LINES_PER_APP + 249)
        );
    }

    #[test]
    fn launches_real_windows_command_and_captures_stdout_stderr() {
        let launcher = AppLauncher::new();
        let app = AppEntry {
            id: "app_cmd".to_string(),
            name: "EchoTest".to_string(),
            original_name: "EchoTest".to_string(),
            kind: AppKind::DesktopExe,
            root_path: r"C:\Windows\System32".to_string(),
            entry_path: r"C:\Windows\System32\cmd.exe".to_string(),
            profiles: vec![LaunchProfile {
                id: "echo".to_string(),
                name: "回显测试".to_string(),
                exe_path: r"C:\Windows\System32\cmd.exe".to_string(),
                args: vec![
                    "/C".to_string(),
                    "echo HELLO_STDOUT && echo HELLO_STDERR 1>&2".to_string(),
                ],
                working_dir: Some(r"C:\Windows\System32".to_string()),
                env: Default::default(),
                hide_console: true,
            }],
            active_profile_id: Some("echo".to_string()),
            ..Default::default()
        };

        let inst = launcher.launch_app(&app, Some("echo")).unwrap();
        assert!(inst.pid > 0);

        // 等待短命令跑完并校验环形日志同时捕获 stdout 与 stderr
        for _ in 0..40 {
            let snap = launcher.get_logs("app_cmd", None, 100);
            let has_out = snap.lines.iter().any(|l| l.text.contains("HELLO_STDOUT"));
            let has_err = snap.lines.iter().any(|l| l.text.contains("HELLO_STDERR"));
            if has_out && has_err {
                return;
            }
            thread::sleep(std::time::Duration::from_millis(50));
        }
        let snap = launcher.get_logs("app_cmd", None, 100);
        panic!("未在预期时间内捕获 stdout/stderr 日志：{:?}", snap.lines);
    }
}
