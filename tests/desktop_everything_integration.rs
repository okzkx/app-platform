//! 2.2.4 集成测试：`C:\Program Files\Everything` 只读聚合、过滤 `Uninstall.exe` 与图标版本提纯闭环验证。

use std::path::Path;

use app_platform::cli::CliOptions;
use app_platform::model::AppKind;
use app_platform::service::AppPlatformService;
use tempfile::TempDir;

#[test]
fn real_everything_readonly_aggregate_filters_uninstaller_and_extracts_icon() {
    let dir = Path::new(r"C:\Program Files\Everything");
    if !dir.is_dir() {
        return;
    }

    let state_dir = TempDir::new().unwrap();
    let svc = AppPlatformService::new(&CliOptions {
        state_dir: Some(state_dir.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();

    let added = svc
        .add_app_from_path(&dir.to_string_lossy(), None, None)
        .unwrap();
    assert_eq!(added.app.kind, AppKind::DesktopExe);
    assert!(
        added
            .app
            .entry_path
            .to_ascii_lowercase()
            .ends_with("everything.exe")
    );
    assert!(
        !added
            .app
            .candidate_exes
            .iter()
            .any(|p| p.to_ascii_lowercase().ends_with("uninstall.exe"))
    );
    assert!(
        added
            .app
            .pe_meta
            .icon_data_url
            .as_deref()
            .is_some_and(|u| u.starts_with("data:image/png;base64,")),
        "应成功从 Program Files\\Everything\\Everything.exe 提取图标缓存到私有目录"
    );
    // 图标缓存必须落在私有隔离状态目录，绝不写入 Program Files
    let cache_path = added.app.pe_meta.icon_cache_path.as_deref().unwrap();
    assert!(
        cache_path
            .to_ascii_lowercase()
            .starts_with(&state_dir.path().to_string_lossy().to_ascii_lowercase())
    );
}
