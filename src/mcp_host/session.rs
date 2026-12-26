//! 纯 Rust 多路复用 stdio JSON-RPC 2.0 MCP 会话客户端：
//! - 兼容换行分隔 JSON 与 `Content-Length` 两种 stdio 帧格式；
//! - 支持按请求 ID 并发 `tools/call`、可配置调用超时、启动阶段自动完成 `initialize` + `resources/read` 拉取 `ui://` 单文件界面；
//! - `stderr` 实时汇入应用统一环形日志；关闭时先关 `stdin` 温和退出，超时后 `taskkill /T /F` 整树回收零残留。

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::launcher::{AppLauncher, LogStream, kill_pid_tree};
use crate::mcp_host::config::ResolvedMcpServerSpec;

pub const MAX_EMBEDDED_HTML_BYTES: usize = 10 * 1024 * 1024;
pub const DEFAULT_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
pub const DEFAULT_CALL_TIMEOUT: Duration = Duration::from_secs(30);

type PendingMap = Arc<Mutex<HashMap<u64, SyncSender<Result<Value>>>>>;

pub struct McpSession {
    app_id: String,
    pid: u32,
    server_name: String,
    ui_resource_uri: Option<String>,
    app_html: String,
    stdin: Mutex<Option<ChildStdin>>,
    child: Mutex<Child>,
    pending: PendingMap,
    next_id: AtomicU64,
    alive: Arc<AtomicBool>,
    last_error: Arc<Mutex<Option<String>>>,
}

impl McpSession {
    /// 启动本地 MCP 服务子进程并执行完整 SEP-1865 握手与 `ui://` 单文件资源拉取。
    pub fn start(
        spec: &ResolvedMcpServerSpec,
        launcher: &AppLauncher,
        handshake_timeout: Duration,
    ) -> Result<Arc<Self>> {
        let mut cmd = build_mcp_command(&spec.command, &spec.args);
        cmd.current_dir(&spec.plugin_root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        // 剥离外部 Antigravity 会话变量避免嵌套环境干扰
        for (k, _) in std::env::vars() {
            if k.starts_with("ANTIGRAVITY_") {
                cmd.env_remove(k);
            }
        }
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .with_context(|| format!("启动 MCP 服务失败：{} {:?}", spec.command, spec.args))?;
        let pid = child.id();

        let stdin = child
            .stdin
            .take()
            .context("无法打开 MCP 服务 stdin 管道")?;
        let stdout = child
            .stdout
            .take()
            .context("无法打开 MCP 服务 stdout 管道")?;
        let stderr = child.stderr.take();

        if spec.used_debug_fallback {
            launcher.push_log(
                &spec.app_id,
                LogStream::System,
                format!(
                    "[MCP 调试回退] 未找到 Release 版 MCP 服务，已自动回退使用 Debug 二进制：{}",
                    spec.command
                ),
            );
        }

        launcher.push_log(
            &spec.app_id,
            LogStream::System,
            format!(
                "[MCP 宿主] 已拉起服务「{}」(PID {}) -> {}",
                spec.server_name, pid, spec.command
            ),
        );

        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let alive = Arc::new(AtomicBool::new(true));
        let last_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

        // 后台 stdout JSON-RPC 解帧与多路分发线程
        {
            let pending_r = Arc::clone(&pending);
            let alive_r = Arc::clone(&alive);
            let err_r = Arc::clone(&last_error);
            let launcher_r = launcher.clone();
            let app_id_r = spec.app_id.clone();
            thread::spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    match read_next_jsonrpc_message(&mut reader) {
                        Ok(Some(msg)) => {
                            if let Some(id_val) = msg.get("id")
                                && let Some(id_u64) = parse_jsonrpc_id(id_val)
                            {
                                let tx_opt =
                                    pending_r.lock().ok().and_then(|mut g| g.remove(&id_u64));
                                if let Some(tx) = tx_opt {
                                    if let Some(err_obj) = msg.get("error") {
                                        let err_msg = err_obj
                                            .get("message")
                                            .and_then(Value::as_str)
                                            .unwrap_or("MCP 返回错误")
                                            .to_string();
                                        let _ = tx.send(Err(anyhow::anyhow!("{err_msg}")));
                                    } else {
                                        let result = msg.get("result").cloned().unwrap_or(Value::Null);
                                        let _ = tx.send(Ok(result));
                                    }
                                }
                            }
                        }
                        Ok(None) => {
                            break;
                        }
                        Err(err) => {
                            if let Ok(mut g) = err_r.lock() {
                                *g = Some(format!("读取 MCP 协议流异常：{err}"));
                            }
                            launcher_r.push_log(
                                &app_id_r,
                                LogStream::Stderr,
                                format!("[MCP 宿主] stdout 读取异常：{err}"),
                            );
                            break;
                        }
                    }
                }
                alive_r.store(false, Ordering::SeqCst);
                if let Ok(mut g) = pending_r.lock() {
                    for (_, tx) in g.drain() {
                        let _ = tx.send(Err(anyhow::anyhow!("MCP 服务连接已断开（进程已退出）")));
                    }
                }
            });
        }

        // 后台 stderr 汇入统一环形日志
        if let Some(stderr_pipe) = stderr {
            let launcher_e = launcher.clone();
            let app_id_e = spec.app_id.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stderr_pipe);
                for line in reader.lines().map_while(Result::ok) {
                    launcher_e.push_log(&app_id_e, LogStream::Stderr, format!("[MCP] {line}"));
                }
            });
        }

        let mut session = Self {
            app_id: spec.app_id.clone(),
            pid,
            server_name: spec.server_name.clone(),
            ui_resource_uri: None,
            app_html: String::new(),
            stdin: Mutex::new(Some(stdin)),
            child: Mutex::new(child),
            pending,
            next_id: AtomicU64::new(1),
            alive,
            last_error,
        };

        // 1. initialize 握手
        if let Err(err) = session.perform_handshake(handshake_timeout) {
            session.shutdown();
            return Err(err);
        }

        Ok(Arc::new(session))
    }

    fn perform_handshake(&mut self, timeout: Duration) -> Result<()> {
        let _init_res = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-03-26",
                    "capabilities": {},
                    "clientInfo": {
                        "name": "app-platform",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
                timeout,
            )
            .context("MCP initialize 握手失败")?;

        // 发送 notifications/initialized 通知
        self.notify("notifications/initialized", json!({}))?;

        // 2. 发现 ui:// 单文件界面资源
        let ui_uri = self.discover_ui_resource_uri(timeout)?;
        let read_res = self
            .request("resources/read", json!({ "uri": ui_uri }), timeout)
            .with_context(|| format!("读取 MCP UI 资源失败：{ui_uri}"))?;

        let html = read_res
            .get("contents")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .and_then(|c| c.get("text"))
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .with_context(|| format!("resources/read 未返回合法 HTML 文本：{ui_uri}"))?;

        if html.trim().is_empty() {
            bail!("MCP UI 资源内容为空：{ui_uri}");
        }
        if html.len() > MAX_EMBEDDED_HTML_BYTES {
            bail!(
                "MCP UI 单文件体积超过 10 MiB 上限（{} bytes）：{ui_uri}",
                html.len()
            );
        }

        self.ui_resource_uri = Some(ui_uri);
        self.app_html = html;
        Ok(())
    }

    fn discover_ui_resource_uri(&self, timeout: Duration) -> Result<String> {
        if let Ok(res_list) = self.request("resources/list", json!({}), timeout)
            && let Some(arr) = res_list.get("resources").and_then(Value::as_array)
        {
            for item in arr {
                let uri = item.get("uri").and_then(Value::as_str).unwrap_or("");
                let mime = item.get("mimeType").and_then(Value::as_str).unwrap_or("");
                if uri.starts_with("ui://") || mime.contains("mcp-app") || mime.contains("text/html")
                {
                    return Ok(uri.to_string());
                }
            }
        }

        // 兜底：从 tools/list 的 `_meta.ui.resourceUri` 发现 UI URI
        if let Ok(tools_list) = self.request("tools/list", json!({}), timeout)
            && let Some(arr) = tools_list.get("tools").and_then(Value::as_array)
        {
            for tool in arr {
                if let Some(uri) = tool
                    .get("_meta")
                    .and_then(|m| m.get("ui"))
                    .and_then(|u| u.get("resourceUri"))
                    .and_then(Value::as_str)
                    && !uri.trim().is_empty()
                {
                    return Ok(uri.trim().to_string());
                }
            }
        }

        bail!("MCP 服务「{}」未声明任何 ui:// 单文件界面资源", self.server_name)
    }

    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn server_name(&self) -> &str {
        &self.server_name
    }

    pub fn ui_resource_uri(&self) -> Option<&str> {
        self.ui_resource_uri.as_deref()
    }

    pub fn app_html(&self) -> &str {
        &self.app_html
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|g| g.clone())
    }

    /// 线程安全的并发 JSON-RPC 请求发送与超时等待（严禁持锁等待回复）。
    pub fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        if !self.is_alive() {
            bail!("MCP 服务「{}」已退出，请点击重启服务", self.server_name);
        }

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::sync_channel::<Result<Value>>(1);

        {
            let mut guard = self.pending.lock().map_err(|_| anyhow::anyhow!("MCP 锁异常"))?;
            guard.insert(id, tx);
        }

        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });

        if let Err(err) = self.write_json_line(&payload) {
            if let Ok(mut guard) = self.pending.lock() {
                guard.remove(&id);
            }
            return Err(err);
        }

        match rx.recv_timeout(timeout) {
            Ok(res) => res,
            Err(RecvTimeoutError::Timeout) => {
                if let Ok(mut guard) = self.pending.lock() {
                    guard.remove(&id);
                }
                bail!(
                    "调用 MCP 方法 {method} 超时（超过 {}s）",
                    timeout.as_secs()
                )
            }
            Err(RecvTimeoutError::Disconnected) => {
                if let Ok(mut guard) = self.pending.lock() {
                    guard.remove(&id);
                }
                bail!("MCP 服务「{}」在响应 {method} 前意外断开", self.server_name)
            }
        }
    }

    pub fn notify(&self, method: &str, params: Value) -> Result<()> {
        let payload = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        });
        self.write_json_line(&payload)
    }

    pub fn call_tool(&self, name: &str, arguments: Value, timeout: Duration) -> Result<Value> {
        self.request(
            "tools/call",
            json!({
                "name": name,
                "arguments": arguments
            }),
            timeout,
        )
    }

    pub fn read_resource(&self, uri: &str, timeout: Duration) -> Result<Value> {
        self.request("resources/read", json!({ "uri": uri }), timeout)
    }

    fn write_json_line(&self, value: &Value) -> Result<()> {
        let serialized = serde_json::to_string(value)?;
        let mut guard = self
            .stdin
            .lock()
            .map_err(|_| anyhow::anyhow!("stdin 锁异常"))?;
        let Some(ref mut stdin) = *guard else {
            bail!("MCP stdin 管道已关闭");
        };
        stdin
            .write_all(serialized.as_bytes())
            .context("写入 MCP stdin 失败")?;
        stdin.write_all(b"\n").context("写入换行失败")?;
        stdin.flush().context("刷新 MCP stdin 失败")?;
        Ok(())
    }

    /// 优雅停止 MCP 服务：先关闭 stdin 触发服务自然 EOF 退出，超时后按整棵进程树清理。
    pub fn shutdown(&self) {
        self.alive.store(false, Ordering::SeqCst);
        if let Ok(mut stdin_guard) = self.stdin.lock() {
            drop(stdin_guard.take());
        }

        let deadline = Instant::now() + Duration::from_millis(800);
        let mut exited_gracefully = false;
        if let Ok(mut child_guard) = self.child.lock() {
            while Instant::now() < deadline {
                if let Ok(Some(_)) = child_guard.try_wait() {
                    exited_gracefully = true;
                    break;
                }
                thread::sleep(Duration::from_millis(40));
            }
        }

        if !exited_gracefully {
            kill_pid_tree(self.pid);
            if let Ok(mut child_guard) = self.child.lock() {
                let _ = child_guard.kill();
                let _ = child_guard.wait();
            }
        }
    }
}

impl Drop for McpSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn parse_jsonrpc_id(v: &Value) -> Option<u64> {
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    if let Some(s) = v.as_str() {
        return s.parse::<u64>().ok();
    }
    None
}

/// 读取下一条 JSON-RPC 消息（同时兼容换行分隔 JSON 与 LSP `Content-Length` 帧头）。
fn read_next_jsonrpc_message<R: BufRead>(reader: &mut R) -> Result<Option<Value>> {
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(len_str) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            let content_len: usize = len_str
                .trim()
                .parse()
                .context("非法 Content-Length 数值")?;
            // 跳过剩余头直到空行
            loop {
                line.clear();
                let hn = reader.read_line(&mut line)?;
                if hn == 0 || line.trim().is_empty() {
                    break;
                }
            }
            let mut body = vec![0u8; content_len];
            reader.read_exact(&mut body)?;
            let val: Value = serde_json::from_slice(&body)?;
            return Ok(Some(val));
        }

        if trimmed.starts_with('{')
            && let Ok(val) = serde_json::from_str::<Value>(trimmed)
        {
            return Ok(Some(val));
        }
        // 忽略个别非 JSON 杂音行继续读下一行
    }
}

fn build_mcp_command(program: &str, args: &[String]) -> Command {
    #[cfg(target_os = "windows")]
    {
        let lower = program.to_ascii_lowercase();
        if lower.ends_with(".cmd") || lower.ends_with(".bat") {
            let mut cmd = Command::new("cmd.exe");
            cmd.arg("/C").arg(program).args(args);
            return cmd;
        }
    }
    let mut cmd = Command::new(program);
    cmd.args(args);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    #[test]
    fn handles_concurrent_multiplexed_calls_timeout_and_clean_shutdown() {
        let tmp = TempDir::new().unwrap();
        let mock_script = tmp.path().join("mock-mcp.mjs");
        // 轻量 Node 模拟 stdio MCP Server：支持延迟乱序响应以验证多路复用按 ID 精准归位
        std::fs::write(
            &mock_script,
            r#"
import readline from 'node:readline';
const rl = readline.createInterface({ input: process.stdin });
function send(obj) { process.stdout.write(JSON.stringify(obj) + '\n'); }
rl.on('line', (line) => {
  if (!line.trim()) return;
  const req = JSON.parse(line);
  if (req.id === undefined) return;
  if (req.method === 'initialize') {
    send({ jsonrpc: '2.0', id: req.id, result: { protocolVersion: '2025-03-26', capabilities: {}, serverInfo: { name: 'mock', version: '1.0' } } });
  } else if (req.method === 'resources/list') {
    send({ jsonrpc: '2.0', id: req.id, result: { resources: [{ uri: 'ui://mock/app.html', mimeType: 'text/html;profile=mcp-app' }] } });
  } else if (req.method === 'resources/read') {
    send({ jsonrpc: '2.0', id: req.id, result: { contents: [{ uri: 'ui://mock/app.html', text: '<!doctype html><html><body>MOCK_OK</body></html>' }] } });
  } else if (req.method === 'tools/call') {
    const delay = req.params?.arguments?.delayMs ?? 0;
    const tag = req.params?.arguments?.tag ?? '';
    setTimeout(() => {
      send({ jsonrpc: '2.0', id: req.id, result: { structuredContent: { data: { tag } } } });
    }, delay);
  }
});
"#,
        )
        .unwrap();

        let spec = ResolvedMcpServerSpec {
            app_id: "app_mock".into(),
            server_name: "mock".into(),
            plugin_root: tmp.path().to_path_buf(),
            plugin_data_dir: None,
            command: "node".into(),
            args: vec![mock_script.to_string_lossy().to_string()],
            env: BTreeMap::new(),
            display_name: Some("Mock".into()),
            plugin_id: Some("mock".into()),
            used_debug_fallback: false,
        };

        let launcher = AppLauncher::new();
        let session = McpSession::start(&spec, &launcher, Duration::from_secs(10)).unwrap();
        assert!(session.is_alive());
        assert_eq!(session.ui_resource_uri(), Some("ui://mock/app.html"));
        assert!(session.app_html().contains("MOCK_OK"));

        // 并发乱序往返：请求 A 慢 180ms，请求 B 快 10ms，各自必须收到匹配自己 ID 的结果
        let s1 = Arc::clone(&session);
        let t1 = thread::spawn(move || {
            s1.call_tool("echo", json!({ "delayMs": 180, "tag": "SLOW_A" }), Duration::from_secs(5))
                .unwrap()
        });
        let s2 = Arc::clone(&session);
        let t2 = thread::spawn(move || {
            s2.call_tool("echo", json!({ "delayMs": 10, "tag": "FAST_B" }), Duration::from_secs(5))
                .unwrap()
        });

        let r1 = t1.join().unwrap();
        let r2 = t2.join().unwrap();
        assert_eq!(r1["structuredContent"]["data"]["tag"], "SLOW_A");
        assert_eq!(r2["structuredContent"]["data"]["tag"], "FAST_B");

        // 超时控制
        let err = session
            .call_tool("echo", json!({ "delayMs": 2000, "tag": "TOO_SLOW" }), Duration::from_millis(120))
            .unwrap_err();
        assert!(err.to_string().contains("超时"));

        session.shutdown();
        assert!(!session.is_alive());
    }
}
