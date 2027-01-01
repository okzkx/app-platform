//! 纯 Rust 安全应用启动执行器与受管进程 `stdout`/`stderr` 环形日志缓冲（每应用上限 5000 行防内存膨胀）。

pub mod builder;

pub use builder::{BuildJobSnapshot, BuildJobState, BuildRunner, kill_pid_tree};

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::detector::freshness::find_executable_in_path;
use crate::launcher::builder::build_os_command;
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

    /// 按选定启动方案安全启动目标程序或文本驱动命令（兼容本地 `.exe` 路径与系统 `PATH` 命令如 `pnpm`/`node`/`python`），
    /// 并挂载异步 `stdout`/`stderr` 读取线程进入环形缓冲。
    pub fn launch_app(
        &self,
        app: &AppEntry,
        profile_id: Option<&str>,
    ) -> Result<LaunchedInstance> {
        let profile = resolve_profile(app, profile_id);
        let raw_cmd = profile.exe_path.trim();
        if raw_cmd.is_empty() {
            bail!("应用「{}」尚未配置可执行的启动命令或 .exe 路径", app.name);
        }

        let root_dir = Path::new(&app.root_path);
        let looks_like_path = raw_cmd.starts_with("./")
            || raw_cmd.starts_with(".\\")
            || raw_cmd.starts_with("../")
            || raw_cmd.starts_with("..\\")
            || raw_cmd.contains('/')
            || raw_cmd.contains('\\');

        let resolved_program = if looks_like_path {
            let p = Path::new(raw_cmd);
            let abs = if p.is_absolute() {
                p.to_path_buf()
            } else {
                root_dir.join(raw_cmd.trim_start_matches("./").trim_start_matches(".\\"))
            };
            let norm = normalize_path_str(&abs);
            if !Path::new(&norm).is_file() {
                bail!("目标可执行文件不存在：{norm}（请先检查 app-platform.toml 或重新构建）");
            }
            norm
        } else {
            let prog = raw_cmd.to_string();
            let is_pwsh_fallback = cfg!(target_os = "windows")
                && (prog.eq_ignore_ascii_case("pwsh") || prog.eq_ignore_ascii_case("pwsh.exe"))
                && find_executable_in_path("powershell");
            if !is_pwsh_fallback && !find_executable_in_path(&prog) {
                bail!("在系统 PATH 中未找到启动命令「{prog}」，请检查环境或 app-platform.toml 配置");
            }
            prog
        };

        let work_dir: Option<PathBuf> = profile
            .working_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|wd| {
                let p = Path::new(wd);
                if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    root_dir.join(wd.trim_start_matches("./").trim_start_matches(".\\"))
                }
            })
            .filter(|p| p.is_dir())
            .or_else(|| {
                if root_dir.is_dir() {
                    Some(root_dir.to_path_buf())
                } else {
                    Path::new(&resolved_program)
                        .parent()
                        .filter(|p| p.is_dir())
                        .map(Path::to_path_buf)
                }
            });

        let mut cmd = build_os_command(&resolved_program, &profile.args);
        if let Some(ref wd) = work_dir {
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

        let cmd_display = if profile.args.is_empty() {
            resolved_program.clone()
        } else {
            format!("{} {}", resolved_program, profile.args.join(" "))
        };

        let mut child = cmd
            .spawn()
            .with_context(|| format!("启动程序失败：{cmd_display}"))?;
        let pid = child.id();

        let inst = LaunchedInstance {
            pid,
            app_id: app.id.clone(),
            profile_id: profile.id.clone(),
            profile_name: profile.name.clone(),
            exe_path: resolved_program.clone(),
            started_at: Utc::now().timestamp(),
        };
        self.register_external_launched(inst.clone());

        self.push_log(
            &app.id,
            LogStream::System,
            format!(
                "已启动「{}」[方案：{}，PID：{}] -> {}",
                app.name, profile.name, pid, cmd_display
            ),
        );

        if let Some(stdout) = child.stdout.take() {
            spawn_log_pump(stdout, self.clone(), app.id.clone(), LogStream::Stdout, None);
        }

        if let Some(stderr) = child.stderr.take() {
            spawn_log_pump(stderr, self.clone(), app.id.clone(), LogStream::Stderr, None);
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

/// 按原始字节逐行读取子进程输出流并推送到环形日志：
/// - 绝不因 Windows GBK/CP936 等非 UTF-8 字节而中断读取或提前关闭管道（防止触发子进程 BrokenPipe/EPIPE）；
/// - 优先按 UTF-8 解码，失败时在 Windows 上按系统 ANSI 代码页（`CP_ACP`）无损解码；
/// - 自动清理 ANSI 颜色转义序列与进度回车符，保证日志面板中文清晰可读。
pub(crate) fn spawn_log_pump<R: Read + Send + 'static>(
    reader: R,
    launcher: AppLauncher,
    app_id: String,
    stream: LogStream,
    last_non_empty: Option<Arc<Mutex<Option<String>>>>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut buf_reader = BufReader::new(reader);
        let mut raw = Vec::with_capacity(512);
        loop {
            raw.clear();
            match buf_reader.read_until(b'\n', &mut raw) {
                Ok(0) => break,
                Ok(_) => {
                    let line = decode_console_line(&raw);
                    if let Some(ref slot) = last_non_empty {
                        let trimmed = line.trim();
                        if !trimmed.is_empty()
                            && let Ok(mut guard) = slot.lock()
                        {
                            *guard = Some(trimmed.chars().take(220).collect());
                        }
                    }
                    launcher.push_log(&app_id, stream, line);
                }
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    })
}

/// 将子进程单行原始字节解码为干净字符串（优先 UTF-8，回退 Windows `CP_ACP`/GBK，并剥离 ANSI 转义序列）。
pub(crate) fn decode_console_line(raw: &[u8]) -> String {
    let trimmed = raw
        .strip_suffix(b"\n")
        .unwrap_or(raw);
    let trimmed = trimmed.strip_suffix(b"\r").unwrap_or(trimmed);

    // 若一行内含进度条回车覆写（如 `10%\r50%\r100%`），取最后一段非空片段
    let slice = if trimmed.contains(&b'\r') {
        trimmed
            .split(|&b| b == b'\r')
            .rev()
            .find(|seg| !seg.is_empty())
            .unwrap_or(trimmed)
    } else {
        trimmed
    };

    let decoded = match std::str::from_utf8(slice) {
        Ok(s) => s.to_string(),
        Err(_) => decode_system_ansi_bytes(slice),
    };
    strip_ansi_escapes(&decoded)
}

#[cfg(target_os = "windows")]
fn decode_system_ansi_bytes(bytes: &[u8]) -> String {
    use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};

    if bytes.is_empty() {
        return String::new();
    }
    unsafe {
        let needed = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
        if needed <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let mut wide = vec![0u16; needed as usize];
        let written = MultiByteToWideChar(
            CP_ACP,
            MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0),
            bytes,
            Some(&mut wide),
        );
        if written <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        String::from_utf16_lossy(&wide[..written as usize])
    }
}

#[cfg(not(target_os = "windows"))]
fn decode_system_ansi_bytes(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// 剥离终端常见 ANSI CSI / OSC 控制序列，保留纯文本便于暖纸日志面板阅读。
pub(crate) fn strip_ansi_escapes(input: &str) -> String {
    if !input.as_bytes().contains(&0x1B) {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1B {
            if i + 1 < bytes.len() && bytes[i + 1] == b'[' {
                // CSI sequence: ESC [ ... <final byte 0x40..=0x7E>
                i += 2;
                while i < bytes.len() && !(0x40..=0x7E).contains(&bytes[i]) {
                    i += 1;
                }
                if i < bytes.len() {
                    i += 1;
                }
                continue;
            }
            if i + 1 < bytes.len() && bytes[i + 1] == b']' {
                // OSC sequence: ESC ] ... (BEL or ESC \)
                i += 2;
                while i < bytes.len() {
                    if bytes[i] == 0x07 {
                        i += 1;
                        break;
                    }
                    if bytes[i] == 0x1B && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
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
                ..Default::default()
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

    #[test]
    fn decodes_utf8_gbk_and_ansi_lines_without_dropping_stream() {
        let ansi = b"\x1b[32m\xe6\x9e\x84\xe5\xbb\xba\xe6\x88\x90\xe5\x8a\x9f\x1b[0m\r\n";
        assert_eq!(decode_console_line(ansi), "构建成功");

        let progress = b"10%\r50%\r100% done\r\n";
        assert_eq!(decode_console_line(progress), "100% done");

        // 非 UTF-8 字节（GBK "增量构建"）后紧跟普通 UTF-8 行，读取线程不得提前断流
        let mut mixed = Vec::new();
        mixed.extend_from_slice(&[0xD4, 0xF6, 0xC1, 0xBF, 0xB9, 0xB9, 0xBD, 0xA8, b'\r', b'\n']);
        mixed.extend_from_slice(b"SECOND_LINE_AFTER_GBK\n");
        let launcher = AppLauncher::new();
        let handle = spawn_log_pump(
            std::io::Cursor::new(mixed),
            launcher.clone(),
            "app_enc".to_string(),
            LogStream::Stdout,
            None,
        );
        handle.join().unwrap();
        let snap = launcher.get_logs("app_enc", None, 20);
        assert_eq!(snap.lines.len(), 2);
        assert_eq!(snap.lines[1].text, "SECOND_LINE_AFTER_GBK");
        #[cfg(target_os = "windows")]
        {
            // 中文 Windows (CP936) 下可直接无损还原 "增量构建"
            assert!(!snap.lines[0].text.is_empty());
        }
    }
}
