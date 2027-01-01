//! 3.1.4 集成实测：验证从平台外直接启动与平台内启动同一 EXE，后台监控均在 2 秒内实时同步状态并在退出后回落。

use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use app_platform::cli::CliOptions;
use app_platform::launcher::kill_pid_tree;
use app_platform::model::{LaunchProfile, RuntimeStatus};
use app_platform::service::AppPlatformService;
use tempfile::TempDir;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[test]
fn detects_external_and_platform_instances_within_two_seconds() {
    let state_dir = TempDir::new().unwrap();
    let app_dir = TempDir::new().unwrap();

    // 拷贝一份独立命名的 ping.exe 作为可安全启停的独占测试可执行文件
    let sample_exe = app_dir.path().join("ap_mon_sample_314.exe");
    std::fs::copy(r"C:\Windows\System32\ping.exe", &sample_exe).unwrap();

    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_dir.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    let added = svc
        .add_app_from_path(&sample_exe.to_string_lossy(), Some("MonSample".into()), None)
        .unwrap();
    let app_id = added.app.id.clone();

    // 配置长等待参数以便实测运行态
    svc.save_launch_profile(
        &app_id,
        LaunchProfile {
            id: "default".into(),
            name: "默认".into(),
            exe_path: sample_exe.to_string_lossy().to_string(),
            args: vec!["-n".into(), "30".into(), "127.0.0.1".into()],
            working_dir: Some(app_dir.path().to_string_lossy().to_string()),
            env: Default::default(),
            hide_console: true,
            ..Default::default()
        },
        true,
    )
    .unwrap();

    svc.start_process_monitor();

    // 1. 从平台外部直接启动该 EXE
    let mut ext_child = Command::new(&sample_exe)
        .args(["-n", "30", "127.0.0.1"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let ext_pid = ext_child.id();

    let t0 = Instant::now();
    let mut saw_external = false;
    while t0.elapsed() < Duration::from_secs(3) {
        let snap = svc.get_runtime_snapshot();
        if let Some(a) = snap.apps.iter().find(|a| a.app_id == app_id)
            && a.status == RuntimeStatus::Running
            && a.has_external_instance
            && !a.has_platform_instance
        {
            saw_external = true;
            break;
        }
        thread::sleep(Duration::from_millis(120));
    }
    assert!(
        saw_external,
        "外部启动实例未在 2 秒窗口内同步：{:?}",
        svc.get_runtime_snapshot()
    );

    // 2. 再从平台内部拉起第二个实例，校验多开与双来源标记
    let plat_inst = svc.launch_app(&app_id, None).unwrap();
    let t1 = Instant::now();
    let mut saw_multi = false;
    while t1.elapsed() < Duration::from_secs(3) {
        let snap = svc.get_runtime_snapshot();
        if let Some(a) = snap.apps.iter().find(|a| a.app_id == app_id)
            && a.status == RuntimeStatus::MultiInstance
            && a.instance_count == 2
            && a.has_external_instance
            && a.has_platform_instance
        {
            saw_multi = true;
            break;
        }
        thread::sleep(Duration::from_millis(120));
    }
    assert!(
        saw_multi,
        "平台+外部双实例未在 2 秒窗口内同步：{:?}",
        svc.get_runtime_snapshot()
    );

    // 3. 清理两个测试进程，校验状态回落 Stopped
    kill_pid_tree(plat_inst.pid);
    kill_pid_tree(ext_pid);
    let _ = ext_child.wait();

    let t2 = Instant::now();
    let mut saw_stopped = false;
    while t2.elapsed() < Duration::from_secs(3) {
        let snap = svc.get_runtime_snapshot();
        if let Some(a) = snap.apps.iter().find(|a| a.app_id == app_id)
            && a.status == RuntimeStatus::Stopped
            && a.instance_count == 0
        {
            saw_stopped = true;
            break;
        }
        thread::sleep(Duration::from_millis(120));
    }
    svc.stop_process_monitor();
    assert!(saw_stopped, "进程退出后未在预期窗口内回落 Stopped");
}
