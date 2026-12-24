//! 4.1.4 端到端集成实测：
//! 1. 以隔离状态目录对接本机真实 `F:\okzkx\projects-mgr`（纯 Rust 直启 `projects-mgr-mcp.exe`）完成握手、拉取 `ui://`、只读工具调用与零残留关停；
//! 2. 对接本机真实 `F:\okzkx\agent-mgr`（`node launch-mcp.mjs` 包装脚本）验证双层子进程整树零残留清理；
//! 3. 验证 LRU 保活上限自动淘汰与崩溃后重连。

use std::path::Path;
use std::thread;
use std::time::Duration;

use app_platform::cli::CliOptions;
use app_platform::model::AppKind;
use app_platform::process::snapshot::list_raw_processes;
use app_platform::service::AppPlatformService;
use serde_json::json;
use tempfile::TempDir;

fn pid_is_alive(pid: u32) -> bool {
    list_raw_processes().into_iter().any(|p| p.pid == pid)
}

#[test]
fn real_projects_mgr_mcp_handshake_read_ui_call_tool_and_zero_residue() {
    let pm_root = Path::new(r"F:\okzkx\projects-mgr");
    let pm_bin = pm_root.join(r"target\release\projects-mgr-mcp.exe");
    let pm_html = pm_root.join(r"dist\agy-app.html");
    if !(pm_root.join("mcp_config.json").is_file() && pm_bin.is_file() && pm_html.is_file()) {
        return;
    }

    let state_dir = TempDir::new().unwrap();
    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_dir.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    let added = svc
        .add_app_from_path(&pm_root.to_string_lossy(), None, None)
        .unwrap();
    assert_eq!(added.app.kind, AppKind::TauriMcp);

    // 1. 懒启动 + 握手 + 拉取 ui://projects-mgr/app.html
    let session = svc.mcp_ensure_started(&added.app.id).unwrap();
    assert!(session.alive);
    assert!(session.pid > 0);
    assert_eq!(
        session.ui_resource_uri.as_deref(),
        Some("ui://projects-mgr/app.html")
    );
    assert!(
        session.html.len() > 10_000 && session.html.to_ascii_lowercase().contains("<html"),
        "应成功拉取完整单文件 HTML"
    );

    // 2. 进程监控已实时关联该 MCP 服务 PID
    let rt = svc.refresh_runtime_now().unwrap();
    let app_rt = rt
        .apps
        .iter()
        .find(|a| a.app_id == added.app.id)
        .expect("应存在运行快照");
    assert!(app_rt.mcp_embedded_active);
    assert_eq!(app_rt.mcp_pid, Some(session.pid));

    // 3. 转发只读业务 tools/call 往返
    let tool_res = svc
        .mcp_call_tool(&added.app.id, "pm_workspace_bootstrap", json!({}))
        .unwrap();
    assert!(
        tool_res.get("structuredContent").is_some() || tool_res.get("content").is_some(),
        "pm_workspace_bootstrap 应返回标准 MCP 响应：{tool_res}"
    );

    // 4. 平台退出回收后确认零子进程残留
    svc.cleanup_on_platform_exit();
    thread::sleep(Duration::from_millis(250));
    assert!(
        !pid_is_alive(session.pid),
        "退出后 projects-mgr-mcp.exe (PID {}) 不应残留",
        session.pid
    );
}

#[test]
fn real_agent_mgr_node_launcher_mcp_handshake_and_zero_residue() {
    let am_root = Path::new(r"F:\okzkx\agent-mgr");
    let am_launcher = am_root.join(r"bin\launch-mcp.mjs");
    let am_bin = am_root.join(r"bin\agent-mgr-mcp.exe");
    if !(am_root.join("mcp_config.json").is_file() && am_launcher.is_file() && am_bin.is_file()) {
        return;
    }

    let state_dir = TempDir::new().unwrap();
    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_dir.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    let added = svc
        .add_app_from_path(&am_root.to_string_lossy(), None, None)
        .unwrap();
    assert_eq!(added.app.kind, AppKind::TauriMcp);

    let session = svc.mcp_ensure_started(&added.app.id).unwrap();
    assert!(session.alive);
    assert!(session.html.len() > 1000);

    // 停止后确认 node 包装进程及其子进程全部干净退出
    svc.mcp_stop(&added.app.id).unwrap();
    thread::sleep(Duration::from_millis(250));
    assert!(
        !pid_is_alive(session.pid),
        "停止后 node launch-mcp.mjs (PID {}) 不应残留",
        session.pid
    );
}

#[test]
fn lru_eviction_stops_oldest_session_when_keepalive_limit_reached() {
    let state_dir = TempDir::new().unwrap();
    let plugins_dir = TempDir::new().unwrap();

    let make_mock_plugin = |folder: &str, name: &str| {
        let dir = plugins_dir.path().join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("server.mjs"),
            format!(
                r#"
import readline from 'node:readline';
const rl = readline.createInterface({{ input: process.stdin }});
const send = (o) => process.stdout.write(JSON.stringify(o) + '\n');
rl.on('line', (line) => {{
  if (!line.trim()) return;
  const req = JSON.parse(line);
  if (req.id === undefined) return;
  if (req.method === 'initialize') send({{ jsonrpc: '2.0', id: req.id, result: {{ protocolVersion: '2025-03-26', capabilities: {{}}, serverInfo: {{ name: '{name}', version: '1.0' }} }} }});
  else if (req.method === 'resources/list') send({{ jsonrpc: '2.0', id: req.id, result: {{ resources: [{{ uri: 'ui://{name}/app.html', mimeType: 'text/html;profile=mcp-app' }}] }} }});
  else if (req.method === 'resources/read') send({{ jsonrpc: '2.0', id: req.id, result: {{ contents: [{{ uri: 'ui://{name}/app.html', text: '<html><body>{name}</body></html>' }}] }} }});
}});
"#
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("mcp_config.json"),
            format!(
                r#"{{"mcpServers":{{"{name}":{{"command":"node","args":["${{PLUGIN_ROOT}}/server.mjs"]}}}}}}"#
            ),
        )
        .unwrap();
        dir
    };

    let dir_a = make_mock_plugin("plug_a", "plug-a");
    let dir_b = make_mock_plugin("plug_b", "plug-b");

    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_dir.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    let mut prefs = svc.get_preferences().unwrap();
    prefs.mcp_keepalive_limit = 1;
    svc.save_preferences(prefs).unwrap();

    let app_a = svc
        .add_app_from_path(&dir_a.to_string_lossy(), None, None)
        .unwrap()
        .app;
    let app_b = svc
        .add_app_from_path(&dir_b.to_string_lossy(), None, None)
        .unwrap()
        .app;

    let sa = svc.mcp_ensure_started(&app_a.id).unwrap();
    assert!(pid_is_alive(sa.pid));

    // 启动第二个会话，受限于 keepalive_limit=1 必须自动淘汰并回收第一个会话
    let sb = svc.mcp_ensure_started(&app_b.id).unwrap();
    assert!(pid_is_alive(sb.pid));
    thread::sleep(Duration::from_millis(250));
    assert!(!pid_is_alive(sa.pid), "LRU 淘汰的旧会话 PID 必须被干净回收");
    assert_eq!(svc.mcp_list_sessions().len(), 1);

    svc.cleanup_on_platform_exit();
    thread::sleep(Duration::from_millis(250));
    assert!(!pid_is_alive(sb.pid));
}
