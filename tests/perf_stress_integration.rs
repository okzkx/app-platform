//! 步骤 5.2.2 高负载性能压测与内存治理集成测试：
//! 1) 24 个已聚合应用连续全系统进程采集耗时压测（验证轮询延迟收敛可控）；
//! 2) 15,000 条高频日志写入压测（验证环形缓冲区严格封顶 5,000 行不泄露）；
//! 3) 多路真实 MCP 内嵌保活 LRU 淘汰与退出零残留治理验证。

use std::path::Path;
use std::time::Instant;

use app_platform::cli::CliOptions;
use app_platform::launcher::{AppLauncher, LogStream};
use app_platform::model::McpDataDirMode;
use app_platform::service::AppPlatformService;
use tempfile::TempDir;

#[test]
fn stress_24_apps_process_polling_latency_bounded() {
    let state_tmp = TempDir::new().unwrap();
    let fake_root = TempDir::new().unwrap();

    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_tmp.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    for i in 0..24 {
        let dir = fake_root.path().join(format!("app_{i:02}"));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(format!("tool_{i:02}.exe"));
        std::fs::write(&exe, b"MZ").unwrap();
        svc.add_app_from_path(&dir.to_string_lossy(), Some(format!("压测应用 {i:02}")), None)
            .unwrap();
    }

    assert_eq!(svc.list_registry().unwrap().apps.len(), 24);

    // 连续采集 8 轮全系统进程快照，验证单轮均耗稳定受控
    let rounds = 8;
    let started = Instant::now();
    for _ in 0..rounds {
        let snap = svc.refresh_runtime_now().unwrap();
        assert_eq!(snap.apps.len(), 24);
    }
    let avg_ms = started.elapsed().as_millis() / rounds as u128;
    assert!(
        avg_ms < 1500,
        "24 个应用单轮全系统采集均耗偏高：{avg_ms} ms"
    );
}

#[test]
fn stress_high_volume_ring_buffer_strictly_capped_at_5000() {
    let launcher = AppLauncher::new();
    for i in 1..=15_000u64 {
        launcher.push_log(
            "app_flood",
            if i % 5 == 0 {
                LogStream::Stderr
            } else {
                LogStream::Stdout
            },
            format!("stress log line #{i}"),
        );
    }

    let snap = launcher.get_logs("app_flood", None, 10_000);
    assert_eq!(snap.total_buffered, 5000);
    assert_eq!(snap.lines.len(), 5000);
    assert_eq!(snap.latest_seq, 15_000);
    assert_eq!(snap.lines.first().unwrap().seq, 10_001);
    assert_eq!(snap.lines.last().unwrap().seq, 15_000);
}

#[test]
fn stress_multi_mcp_lru_eviction_and_zero_residue_cleanup() {
    let pm_dir = Path::new(r"F:\okzkx\projects-mgr");
    let am_dir = Path::new(r"F:\okzkx\agent-mgr");
    if !pm_dir.join("mcp_config.json").is_file() || !am_dir.join("mcp_config.json").is_file() {
        return;
    }

    let state_tmp = TempDir::new().unwrap();
    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_tmp.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    // 显式收紧 LRU 保活上限为 1，并在沙箱隔离模式下验证连续打开两个真实 MCP 应用自动淘汰旧会话
    let mut prefs = svc.get_preferences().unwrap();
    prefs.mcp_keepalive_limit = 1;
    prefs.mcp_data_dir_mode = McpDataDirMode::IsolatedSandbox;
    svc.save_preferences(prefs).unwrap();

    let pm = svc
        .add_app_from_path(&pm_dir.to_string_lossy(), Some("Projects Mgr".to_string()), None)
        .unwrap()
        .app;
    let am = svc
        .add_app_from_path(&am_dir.to_string_lossy(), Some("Agent Mgr".to_string()), None)
        .unwrap()
        .app;

    let s1 = svc.mcp_ensure_started(&pm.id).unwrap();
    assert!(s1.alive);
    assert_eq!(svc.mcp_list_sessions().len(), 1);

    let s2 = svc.mcp_ensure_started(&am.id).unwrap();
    assert!(s2.alive);
    let active = svc.mcp_list_sessions();
    assert_eq!(active.len(), 1, "LRU 上限为 1 时必须自动淘汰最久未用 MCP 会话");
    assert_eq!(active[0].app_id, am.id);

    // 平台退出统一回收全部托管服务后应清零
    svc.cleanup_on_platform_exit();
    assert!(svc.mcp_list_sessions().is_empty());
}
