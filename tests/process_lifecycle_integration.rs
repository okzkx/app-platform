//! 3.2.4 全链路真机实测：覆盖真实多进程树强杀无残留、可见 GUI 主窗唤出/WM_CLOSE 温和关闭、以及平台退出不误杀外部应用。

use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use app_platform::cli::CliOptions;
use app_platform::launcher::kill_pid_tree;
use app_platform::model::{ExitProcessPolicy, LaunchProfile, RuntimeStatus};
use app_platform::process::snapshot::list_raw_processes;
use app_platform::service::AppPlatformService;
use tempfile::TempDir;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[test]
fn kills_entire_multi_process_tree_without_orphan_children() {
    let state_dir = TempDir::new().unwrap();
    let app_dir = TempDir::new().unwrap();
    let sample_cmd = app_dir.path().join("ap_tree_root_324.exe");
    std::fs::copy(r"C:\Windows\System32\cmd.exe", &sample_cmd).unwrap();

    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_dir.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();
    let added = svc
        .add_app_from_path(&sample_cmd.to_string_lossy(), Some("TreeTest".into()), None)
        .unwrap();
    let app_id = added.app.id.clone();

    svc.save_launch_profile(
        &app_id,
        LaunchProfile {
            id: "tree".into(),
            name: "双层进程树".into(),
            exe_path: sample_cmd.to_string_lossy().to_string(),
            args: vec!["/C".into(), "ping -n 30 127.0.0.1 >nul".into()],
            working_dir: Some(app_dir.path().to_string_lossy().to_string()),
            env: Default::default(),
            hide_console: true,
            ..Default::default()
        },
        true,
    )
    .unwrap();

    let inst = svc.launch_app(&app_id, Some("tree")).unwrap();

    // 等待子进程 ping.exe 拉起形成 >=2 个节点的真实父子进程树
    let mut child_pids = Vec::new();
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(4) {
        let snap = svc.refresh_runtime_now().unwrap();
        if let Some(a) = snap.apps.iter().find(|a| a.app_id == app_id)
            && a.total_process_count >= 2
        {
            for r in &a.roots {
                for c in &r.children {
                    child_pids.push(c.pid);
                }
            }
            break;
        }
        thread::sleep(Duration::from_millis(120));
    }
    assert!(
        !child_pids.is_empty(),
        "应采集到至少 1 个真实子进程形成多进程树"
    );

    // 强杀整棵进程树，确认父进程与全部子进程均彻底清空无孤儿残留
    let killed = svc.kill_app_process_tree(&app_id, None).unwrap();
    assert!(killed.ok);
    thread::sleep(Duration::from_millis(250));

    let alive: Vec<u32> = list_raw_processes().into_iter().map(|p| p.pid).collect();
    assert!(!alive.contains(&inst.pid), "父进程应已被终止");
    for cpid in child_pids {
        assert!(!alive.contains(&cpid), "子进程 PID {cpid} 不应残留在系统中");
    }
}

#[test]
fn focuses_and_gracefully_closes_real_gui_window_and_respects_exit_policy() {
    let state_dir = TempDir::new().unwrap();
    let app_dir = TempDir::new().unwrap();

    // 使用系统自带 powershell.exe 拷贝为独占名启动极轻 WinForms 窗口，测试真实 EnumWindows + 唤出 + WM_CLOSE 温和关闭
    let sys_ps = PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
    if !sys_ps.is_file() {
        return;
    }
    let ps_exe = app_dir.path().join("ap_ps_gui_probe_324.exe");
    std::fs::copy(&sys_ps, &ps_exe).unwrap();

    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_dir.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    let added = svc
        .add_app_from_path(&ps_exe.to_string_lossy(), Some("WinFormProbe".into()), None)
        .unwrap();
    let app_id = added.app.id.clone();

    svc.save_launch_profile(
        &app_id,
        LaunchProfile {
            id: "gui".into(),
            name: "测试可见窗".into(),
            exe_path: ps_exe.to_string_lossy().to_string(),
            args: vec![
                "-NoProfile".into(),
                "-STA".into(),
                "-Command".into(),
                "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.Form; $f.Text='AP_VERIFY_GUI_324'; $f.Width=360; $f.Height=220; [void]$f.ShowDialog()".into(),
            ],
            working_dir: Some(app_dir.path().to_string_lossy().to_string()),
            env: Default::default(),
            hide_console: true,
            ..Default::default()
        },
        true,
    )
    .unwrap();

    let inst = svc.launch_app(&app_id, Some("gui")).unwrap();

    // 等待真实可见 WinForms 主窗口出现并被采集到标题
    let mut saw_title = false;
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(6) {
        let snap = svc.refresh_runtime_now().unwrap();
        if let Some(a) = snap.apps.iter().find(|a| a.app_id == app_id)
            && a.primary_window_title
                .as_deref()
                .is_some_and(|t| t.contains("AP_VERIFY_GUI_324"))
        {
            saw_title = true;
            break;
        }
        thread::sleep(Duration::from_millis(150));
    }
    if !saw_title {
        kill_pid_tree(inst.pid);
        panic!("未能枚举到测试可见窗口 AP_VERIFY_GUI_324");
    }

    // 1. 置顶唤出
    let focused = svc.focus_app_window(&app_id).unwrap();
    assert!(focused.affected_pids.contains(&inst.pid));

    // 2. WM_CLOSE 温和关闭，窗口应自然退出
    let closed = svc.graceful_close_app(&app_id, Some(3000)).unwrap();
    if !closed.ok {
        kill_pid_tree(inst.pid);
    }
    assert!(closed.ok, "发送 WM_CLOSE 后可见窗口应自然关闭：{}", closed.message);

    // 3. 默认退出策略 KeepExternalStopManaged 绝不误杀外部应用
    let ext_exe = app_dir.path().join("ap_external_keep_324.exe");
    std::fs::copy(r"C:\Windows\System32\ping.exe", &ext_exe).unwrap();
    let ext_app = svc
        .add_app_from_path(&ext_exe.to_string_lossy(), Some("ExternalKeep".into()), None)
        .unwrap();
    let mut ext_child = Command::new(&ext_exe)
        .args(["-n", "20", "127.0.0.1"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let ext_pid = ext_child.id();

    let mut prefs = svc.get_preferences().unwrap();
    prefs.exit_process_policy = ExitProcessPolicy::KeepExternalStopManaged;
    svc.save_preferences(prefs).unwrap();

    svc.cleanup_on_platform_exit();
    let after_exit_snap = svc.refresh_runtime_now().unwrap();
    let ext_still_running = after_exit_snap
        .apps
        .iter()
        .find(|a| a.app_id == ext_app.app.id)
        .is_some_and(|a| a.status != RuntimeStatus::Stopped);

    kill_pid_tree(ext_pid);
    let _ = ext_child.wait();

    assert!(
        ext_still_running,
        "默认退出策略 KeepExternalStopManaged 绝不可终止外部独立运行的软件"
    );
}

use std::path::PathBuf;
