//! `app-platform.toml` 文本驱动核心闭环集成测试：
//! 覆盖 LocalService 识别、PATH 命令启动、日志捕获、URL 探活、整树清理与清单热同步。

use std::fs;
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use app_platform::cli::CliOptions;
use app_platform::model::{AppKind, BuildFreshnessStatus, McpDataDirMode, ProfileOpenMode};
use app_platform::mcp_host::resolve_mcp_server_spec;
use app_platform::service::AppPlatformService;
use tempfile::TempDir;

#[test]
fn manifest_local_service_detects_launches_probes_and_cleans_up() {
    let state_dir = TempDir::new().unwrap();
    let app_dir = TempDir::new().unwrap();
    let root = app_dir.path();

    // 分配一个空闲端口供本地极简 HTTP Node 服务监听
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    fs::write(
        root.join("serve.mjs"),
        format!(
            r#"
import http from 'node:http';
const server = http.createServer((_req, res) => {{
  res.writeHead(200, {{ 'Content-Type': 'text/plain' }});
  res.end('MANIFEST_HTTP_OK');
}});
server.listen({port}, '127.0.0.1', () => {{
  console.log('SERVICE_READY_PORT_{port}');
}});
"#
        ),
    )
    .unwrap();

    fs::write(
        root.join("app-platform.toml"),
        format!(
            r#"
schema = "app-platform/v1"
name = "文本驱动测试服"
group = "游戏工程"
tech = "Node / HTTP"

[[profiles]]
id = "dev"
name = "本地测试服"
command = "node"
args = ["serve.mjs"]
hide_console = true
ready_url = "http://127.0.0.1:{port}/"
open_mode = "embed"
links = [
  {{ label = "首页", url = "http://127.0.0.1:{port}/" }}
]

[[builds]]
id = "check"
label = "空检构建"
command = "node"
args = ["-e", "console.log('BUILD_OK')"]
default = true

[[artifacts]]
label = "脚本入口"
path = "serve.mjs"
watch = ["serve.mjs"]
"#
        ),
    )
    .unwrap();

    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_dir.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    let added = svc
        .add_app_from_path(&root.to_string_lossy(), None, None)
        .unwrap();
    assert_eq!(added.app.kind, AppKind::LocalService);
    assert_eq!(added.app.name, "文本驱动测试服");
    assert_eq!(added.app.group, "游戏工程");
    assert!(added.app.manifest_path.is_some());
    assert_eq!(added.app.profiles.len(), 1);
    assert_eq!(added.app.profiles[0].open_mode, ProfileOpenMode::Embed);

    // 确定性新鲜度检查通过
    let freshness = svc.check_app_freshness(&added.app.id).unwrap();
    assert_eq!(freshness.status, BuildFreshnessStatus::UpToDate);
    assert_eq!(freshness.build_presets.len(), 1);

    // 拉起 node serve.mjs，校验日志输出、进程树可见与 HTTP 探活就绪
    let inst = svc.launch_app(&added.app.id, Some("dev")).unwrap();
    assert!(inst.pid > 0);

    let mut ready = false;
    for _ in 0..40 {
        let probe = svc.check_url_ready(&format!("http://127.0.0.1:{port}/"));
        if probe.ready && probe.status_code == Some(200) {
            ready = true;
            break;
        }
        thread::sleep(Duration::from_millis(80));
    }
    assert!(ready, "本地 Node 服务未在预期时间内就绪");

    let logs = svc.get_app_logs(&added.app.id, None, Some(100));
    assert!(
        logs.lines
            .iter()
            .any(|l| l.text.contains(&format!("SERVICE_READY_PORT_{port}"))),
        "应捕获到 Node stdout 就绪日志：{:?}",
        logs.lines
    );

    let snap = svc.refresh_runtime_now().unwrap();
    let app_rt = snap
        .apps
        .iter()
        .find(|a| a.app_id == added.app.id)
        .unwrap();
    assert!(app_rt.total_process_count >= 1);

    // 结束进程树并确认端口释放
    let kill_res = svc.kill_app_process_tree(&added.app.id, None).unwrap();
    assert!(kill_res.ok);
    thread::sleep(Duration::from_millis(200));
    let probe_after = svc.check_url_ready(&format!("http://127.0.0.1:{port}/"));
    assert!(!probe_after.ready, "终止进程树后本地 HTTP 服务应停止响应");
}

#[test]
fn manifest_mcp_section_works_without_mcp_config_json() {
    let data_dir = TempDir::new().unwrap();
    let app_dir = TempDir::new().unwrap();
    let root = app_dir.path();

    fs::write(
        root.join("app-platform.toml"),
        r#"
schema = "app-platform/v1"
name = "纯清单 MCP 插件"
group = "效率插件"
tech = "Node MCP"

[mcp]
server_name = "demo-toml-mcp"
command = "node"
args = ["${PLUGIN_ROOT}/entry.mjs", "--data-dir", "${PLUGIN_DATA}"]
"#,
    )
    .unwrap();

    let spec = resolve_mcp_server_spec(
        "app_toml_mcp",
        root,
        data_dir.path(),
        McpDataDirMode::ShareNative,
    )
    .unwrap();
    assert_eq!(spec.server_name, "demo-toml-mcp");
    assert_eq!(spec.command, "node");
    assert_eq!(spec.args.len(), 1);
    assert!(spec.args[0].ends_with("entry.mjs"));
    assert_eq!(spec.display_name.as_deref(), Some("纯清单 MCP 插件"));
}
