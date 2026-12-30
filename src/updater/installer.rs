//! 安装版/便携版自动识别、SHA-256 启动前复验、Win32 UAC 容错安装拉起与安全外链打开。

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::updater::download::sha256_hex;
use crate::updater::state::{ReadyInstaller, UpdateInstallResult};

/// 识别当前运行的 `app-platform.exe` 是通过 NSIS 安装的版本还是绿色便携/开发副本。
pub fn detect_is_portable() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return true;
    };
    let installed_dir = query_installed_location();
    !is_installed_executable(&exe, installed_dir.as_deref())
}

/// 根据当前可执行路径与注册表安装目录判定是否属于正式安装副本。
pub fn is_installed_executable(exe: &Path, installed_dir: Option<&Path>) -> bool {
    let lower = exe.to_string_lossy().to_ascii_lowercase();
    // 排除源码仓库 target\debug / target\release 开发构建副本
    if lower.contains("\\target\\debug\\") || lower.contains("\\target\\release\\") {
        return false;
    }

    let canon = |p: &Path| {
        fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .to_ascii_lowercase()
    };

    if let Some(dir) = installed_dir {
        let expected_exe = dir.join("app-platform.exe");
        if canon(exe) == canon(&expected_exe) {
            return true;
        }
    }

    // 兜底：若同目录存在 NSIS 卸载程序 `uninstall.exe` 且位于典型安装目录
    exe.parent()
        .map(|p| p.join("uninstall.exe").is_file())
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn query_installed_location() -> Option<PathBuf> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegOpenKeyExW,
        RegQueryValueExW,
    };
    use windows::core::PCWSTR;

    fn read_install_loc(root: HKEY, subkey: &str) -> Option<PathBuf> {
        let sub_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        let mut hkey = HKEY::default();
        let opened = unsafe {
            RegOpenKeyExW(
                root,
                PCWSTR(sub_w.as_ptr()),
                Some(0),
                KEY_READ,
                &mut hkey,
            )
        };
        if opened.is_err() {
            return None;
        }

        let val_w: Vec<u16> = "InstallLocation"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut reg_type = REG_SZ;
        let mut buf_bytes = vec![0u8; 1024];
        let mut size = buf_bytes.len() as u32;
        let queried = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(val_w.as_ptr()),
                None,
                Some(&mut reg_type),
                Some(buf_bytes.as_mut_ptr()),
                Some(&mut size),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if queried.is_err() || size < 2 {
            return None;
        }
        let u16_len = (size as usize) / 2;
        let (pairs, _) = buf_bytes[..u16_len * 2].as_chunks::<2>();
        let wide: Vec<u16> = pairs
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&ch| ch != 0)
            .collect();
        let text = String::from_utf16_lossy(&wide).trim().trim_matches('"').to_string();
        if text.is_empty() {
            None
        } else {
            Some(PathBuf::from(text))
        }
    }

    for sub in [
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\app-platform",
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\com.okzkx.app-platform",
    ] {
        if let Some(dir) = read_install_loc(HKEY_CURRENT_USER, sub) {
            return Some(dir);
        }
        if let Some(dir) = read_install_loc(HKEY_LOCAL_MACHINE, sub) {
            return Some(dir);
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn query_installed_location() -> Option<PathBuf> {
    None
}

/// 启动安装程序结果分类，区分 UAC 主动取消与文件损坏。
pub enum LaunchInstallerOutcome {
    Started(UpdateInstallResult),
    Cancelled(UpdateInstallResult),
    Corrupted(String),
    Failed(String),
}

/// 启动前以只读共享锁复验 SHA-256，随后通过 `ShellExecuteExW` 拉起 NSIS 安装包。
/// 严格遵循 `/tauri` 规范：捕获 UAC 取消（`ERROR_CANCELLED`）直接返回，绝不二次弹窗。
#[cfg(target_os = "windows")]
pub fn launch_verified_installer(
    ready: &ReadyInstaller,
    portable: bool,
) -> LaunchInstallerOutcome {
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
    use windows::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};

    // 启动前以只读共享锁打开并复验内容，防止缓存文件在启动窗口期被篡改
    let mut file = match fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(&ready.path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return LaunchInstallerOutcome::Corrupted("本地安装包缓存已不存在，请重新下载".to_string());
        }
        Err(e) => {
            return LaunchInstallerOutcome::Failed(format!("无法读取安装包文件：{e}"));
        }
    };

    if let Some(expected) = ready.sha256.as_deref() {
        let mut bytes = Vec::new();
        if let Err(e) = file.read_to_end(&mut bytes) {
            return LaunchInstallerOutcome::Failed(format!("校验安装包读取失败：{e}"));
        }
        let actual = sha256_hex(&bytes);
        if actual != expected.to_ascii_lowercase() {
            return LaunchInstallerOutcome::Corrupted(
                "本地缓存安装包 SHA-256 校验未通过，已拒绝启动，请重新下载".to_string(),
            );
        }
    }

    // 安装版使用被动进度模式并自动重启（带 --updated 标记）；便携版启动完整中文安装向导
    let params_str = if portable {
        String::new()
    } else {
        "/P /UPDATE /R /ARGS --updated".to_string()
    };

    let path_h = HSTRING::from(ready.path.as_os_str());
    let params_h = HSTRING::from(params_str.as_str());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(path_h.as_ptr()),
        lpParameters: if params_str.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(params_h.as_ptr())
        },
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };

    let exec_result = unsafe { ShellExecuteExW(&mut info) };
    drop(file);

    match exec_result {
        Ok(()) => LaunchInstallerOutcome::Started(UpdateInstallResult {
            started: true,
            cancelled: false,
            should_exit: !portable,
            message: if portable {
                format!("已启动 {} 中文安装向导", ready.filename)
            } else {
                format!("已启动 {} 更新安装程序，应用即将退出并在更新后自动重启", ready.filename)
            },
        }),
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => {
            LaunchInstallerOutcome::Cancelled(UpdateInstallResult {
                started: false,
                cancelled: true,
                should_exit: false,
                message: "已取消管理员授权，本次未安装，可随时再次点击更新".to_string(),
            })
        }
        Err(e) => LaunchInstallerOutcome::Failed(format!(
            "启动安装程序失败（错误码 {:#010x}）：{e}",
            e.code().0 as u32
        )),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn launch_verified_installer(
    ready: &ReadyInstaller,
    _portable: bool,
) -> LaunchInstallerOutcome {
    LaunchInstallerOutcome::Failed(format!(
        "当前平台不支持直接启动 Windows NSIS 安装包：{}",
        ready.path.display()
    ))
}

/// 在系统默认浏览器中安全打开 HTTPS 链接（如 GitHub Release 页面）。
pub fn open_https_url(raw_url: &str) -> Result<()> {
    let trimmed = raw_url.trim();
    let parsed = url::Url::parse(trimmed).map_err(|_| anyhow::anyhow!("链接格式无效"))?;
    if parsed.scheme() != "https" {
        bail!("仅允许打开 https:// 安全链接");
    }

    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::Shell::{
            SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
        };
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{HSTRING, PCWSTR, w};

        let target = HSTRING::from(parsed.as_str());
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: w!("open"),
            lpFile: PCWSTR(target.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        unsafe { ShellExecuteExW(&mut info) }
            .map_err(|e| anyhow::anyhow!("打开默认浏览器失败：{e}"))?;
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = parsed;
        bail!("当前平台暂不支持打开浏览器")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_installed_and_portable_or_dev_binaries() {
        let installed = Path::new(r"C:\Program Files\app-platform");
        assert!(is_installed_executable(
            Path::new(r"C:\Program Files\app-platform\app-platform.exe"),
            Some(installed)
        ));
        assert!(is_installed_executable(
            Path::new(r"c:\program files\app-platform\APP-PLATFORM.EXE"),
            Some(installed)
        ));
        assert!(!is_installed_executable(
            Path::new(r"D:\Workspace\GithubSelf\app-platform\target\release\app-platform.exe"),
            Some(installed)
        ));
        assert!(!is_installed_executable(
            Path::new(r"C:\Downloads\app-platform_0.2.0_x64.exe"),
            Some(installed)
        ));
    }
}
