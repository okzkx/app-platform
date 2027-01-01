//! 2.1.4 集成测试：模拟多方案源码工程 + 本机 `F:\okzkx\bevy` 真实聚合与一键拉起 `ash_renderer.exe` 实测。

use std::collections::BTreeMap;
use std::path::Path;
use std::thread;
use std::time::Duration;

use app_platform::cli::CliOptions;
use app_platform::launcher::{BuildJobState, kill_pid_tree};
use app_platform::model::{AppKind, BuildFreshnessStatus, LaunchProfile};
use app_platform::service::AppPlatformService;
use tempfile::TempDir;

#[test]
fn multi_profile_crud_switch_and_launch_end_to_end() {
    let state_dir = TempDir::new().unwrap();
    let proj_dir = TempDir::new().unwrap();

    // 构造模拟 Cargo 源码工程，使用系统 cmd.exe 副本作为可执行产物代理（不修改任何外部目录）
    std::fs::create_dir_all(proj_dir.path().join("src")).unwrap();
    std::fs::create_dir_all(proj_dir.path().join("target/release")).unwrap();
    std::fs::write(
        proj_dir.path().join("Cargo.toml"),
        "[package]\nname = \"mini_demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(proj_dir.path().join("src/main.rs"), "fn main() {}\n").unwrap();
    let fake_exe = proj_dir.path().join("target/release/mini_demo.exe");
    std::fs::copy(r"C:\Windows\System32\cmd.exe", &fake_exe).unwrap();

    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_dir.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    let added = svc
        .add_app_from_path(&proj_dir.path().to_string_lossy(), None, None)
        .unwrap();
    assert_eq!(added.app.kind, AppKind::SourceExe);
    assert!(added.app.entry_path.ends_with("mini_demo.exe"));

    // 新增第二套启动方案（带环境变量与自定义参数）
    let mut env = BTreeMap::new();
    env.insert("AP_PROFILE_TAG".to_string(), "CUSTOM_OK".to_string());
    let reg = svc
        .save_launch_profile(
            &added.app.id,
            LaunchProfile {
                id: "verbose".to_string(),
                name: "调试参数方案".to_string(),
                exe_path: fake_exe.to_string_lossy().to_string(),
                args: vec!["/C".to_string(), "echo %AP_PROFILE_TAG%".to_string()],
                working_dir: Some(proj_dir.path().to_string_lossy().to_string()),
                env,
                hide_console: true,
                ..Default::default()
            },
            true,
        )
        .unwrap();
    assert_eq!(reg.apps[0].profiles.len(), 2);
    assert_eq!(reg.apps[0].active_profile_id.as_deref(), Some("verbose"));

    // 按当前方案启动并校验环境变量生效输出到环形日志
    let inst = svc.launch_app(&added.app.id, None).unwrap();
    assert!(inst.pid > 0);
    assert_eq!(inst.profile_id, "verbose");

    let mut matched = false;
    for _ in 0..40 {
        let logs = svc.get_app_logs(&added.app.id, None, Some(100));
        if logs.lines.iter().any(|l| l.text.contains("CUSTOM_OK")) {
            matched = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(matched, "未捕获到自定义环境变量对应的输出日志");

    // 切换回默认方案并删除 verbose 方案
    let reg2 = svc.set_active_profile(&added.app.id, "default").unwrap();
    assert_eq!(reg2.apps[0].active_profile_id.as_deref(), Some("default"));
    let reg3 = svc.delete_launch_profile(&added.app.id, "verbose").unwrap();
    assert_eq!(reg3.apps[0].profiles.len(), 1);
}

#[test]
fn real_bevy_aggregate_detect_freshness_and_launch_smoke() {
    let bevy_root = Path::new(r"F:\okzkx\bevy");
    let expected_exe = bevy_root.join(r"target\release\ash_renderer.exe");
    if !expected_exe.is_file() {
        return;
    }

    let state_dir = TempDir::new().unwrap();
    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_dir.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    // 聚合 F:\okzkx\bevy 目录
    let added = svc
        .add_app_from_path(&bevy_root.to_string_lossy(), None, None)
        .unwrap();
    assert_eq!(added.app.kind, AppKind::SourceExe);
    assert!(
        added
            .app
            .entry_path
            .to_ascii_lowercase()
            .ends_with("ash_renderer.exe")
    );

    let targets = svc.discover_app_targets(&added.app.id).unwrap();
    assert!(!targets.is_empty());
    assert!(targets[0].is_primary);
    assert_eq!(targets[0].profile_kind, "release");

    let freshness = svc.check_app_freshness(&added.app.id).unwrap();
    assert!(freshness.exe_exists);

    // 实机拉起 ash_renderer.exe 验证可成功启动并记录日志，随即干净关闭测试进程
    let inst = svc.launch_app(&added.app.id, None).unwrap();
    assert!(inst.pid > 0);
    thread::sleep(Duration::from_millis(600));
    let logs = svc.get_app_logs(&added.app.id, None, Some(100));
    assert!(
        logs.lines
            .iter()
            .any(|l| l.text.contains("ash_renderer.exe")),
        "应记录 ash_renderer.exe 启动日志"
    );
    kill_pid_tree(inst.pid);
}

#[test]
#[ignore = "需本机 D:\\Workspace\\GithubSelf 真实多工程，手动跑 --ignored 验证真实 Release 构建闭环"]
fn manual_real_workspace_builds_succeed_with_clean_logs() {
    let targets = [
        r"D:\Workspace\GithubSelf\projects-mgr",
        r"D:\Workspace\GithubSelf\win-software-mgr",
        r"D:\Workspace\GithubSelf\agy-scenes",
    ];

    let state_dir = TempDir::new().unwrap();
    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_dir.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    for repo in targets {
        if !Path::new(repo).is_dir() {
            continue;
        }
        let added = svc.add_app_from_path(repo, None, None).unwrap();
        let app_id = added.app.id.clone();
        println!(
            "=== START REAL BUILD: {} ({repo}) | cmd={:?} ===",
            added.app.name, added.app.build_config
        );
        let started = svc.start_build(&app_id, None).unwrap();
        println!("  started: {:?}", started);

        // 等待构建结束（最长 10 分钟，足以完成首次 Release 编译与 npm install）
        let mut final_status = started;
        for _ in 0..600 {
            thread::sleep(Duration::from_secs(1));
            let st = svc.get_build_status(&app_id);
            if st.state != BuildJobState::Running {
                final_status = st;
                break;
            }
        }
        let logs = svc.get_app_logs(&app_id, None, Some(200));
        println!(
            "  final_status={:?} | total_logs={}",
            final_status.state, logs.total_buffered
        );
        for line in logs.lines.iter().rev().take(12).rev() {
            println!("    [{:?}] {}", line.stream, line.text);
        }
        assert_eq!(
            final_status.state,
            BuildJobState::Succeeded,
            "真实工程 {repo} 构建失败：{final_status:?}"
        );
        let refreshed = svc.refresh_app_after_build(&app_id).unwrap();
        println!(
            "  refreshed freshness: {:?} | release_exists={} | hint={}",
            refreshed.freshness.status,
            refreshed.freshness.release_exists,
            refreshed.freshness.hint
        );
        assert!(
            refreshed.freshness.release_exists,
            "构建后仍缺失 Release 产物：{:?}",
            refreshed.freshness.artifacts
        );
        assert_ne!(
            refreshed.freshness.status,
            BuildFreshnessStatus::MissingRelease
        );
    }
}
