//! 普通无源码桌面软件目录探测器：
//! 全程严格只读（完好兼容 `C:\Program Files\` 受保护目录），智能过滤卸载程序/更新器/崩溃上报器并支持 `.lnk` 解析。

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{AppKind, DetectedAppCandidate};
use crate::storage::{normalize_path_str, path_compare_key};

const NOISE_PREFIXES: &[&str] = &[
    "uninstall",
    "unins",
    "uninst",
    "setup",
    "install",
    "updater",
    "update",
    "squirrel",
    "crashpad",
    "werfault",
    "bugreport",
    "elevat",
    "vc_redist",
    "vcredist",
    "dxsetup",
    "redist",
];

const NOISE_SUBSTRINGS: &[&str] = &[
    "uninstall",
    "uninst",
    "crashpad",
    "crashreporter",
    "updater",
    "squirrel",
    "helper",
    "service_helper",
    "installer",
    "maintenancetool",
    "qtwebengineprocess",
    "diagnostics",
];

/// 探测普通无源码软件目录（例如 `C:\Program Files\Everything`）。
pub fn detect_desktop_dir(dir: &Path) -> Option<DetectedAppCandidate> {
    let candidates = scan_desktop_exes(dir);
    let primary = candidates.first()?.clone();

    let dir_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("App")
        .to_string();
    let exe_stem = Path::new(&primary)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&dir_name)
        .to_string();
    let suggested_name = if exe_stem.len() >= 2 {
        exe_stem.clone()
    } else {
        dir_name
    };

    let filtered_note = if candidates.len() > 1 {
        format!(
            "已只读扫描安装目录，优先锁定主程序 {exe_stem}.exe（共发现 {} 个候选）",
            candidates.len()
        )
    } else {
        format!("已只读扫描安装目录，自动锁定主程序 {exe_stem}.exe")
    };

    Some(DetectedAppCandidate {
        suggested_name,
        kind: AppKind::DesktopExe,
        root_path: normalize_path_str(dir),
        entry_path: primary,
        candidate_exes: candidates,
        build_config: None,
        mcp: None,
        pe_meta: Default::default(),
        reason: filtered_note,
        already_added: false,
    })
}

/// 只读扫描安装目录及浅层子目录（如 `bin/`、`app/`），按智能打分降序返回候选 `.exe`。
pub fn scan_desktop_exes(dir: &Path) -> Vec<String> {
    let dir_name_lower = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut dirs_to_scan: Vec<(PathBuf, i32)> = vec![(dir.to_path_buf(), 50)];
    if let Ok(entries) = fs::read_dir(dir) {
        for item in entries.flatten() {
            let sub = item.path();
            if !sub.is_dir() {
                continue;
            }
            let Some(name) = sub.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if matches!(lower.as_str(), "bin" | "app" | "program" | "client" | "win64" | "x64")
                || lower.starts_with("app-")
            {
                dirs_to_scan.push((sub, 30));
            }
        }
    }

    let mut seen = HashSet::new();
    let mut primary_candidates: Vec<(i32, u64, String)> = Vec::new();
    let mut fallback_candidates: Vec<(i32, u64, String)> = Vec::new();

    for (scan_dir, depth_score) in dirs_to_scan {
        let Ok(entries) = fs::read_dir(&scan_dir) else {
            continue;
        };
        for item in entries.flatten() {
            let path = item.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("exe") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };

            let norm = normalize_path_str(&path);
            let key = path_compare_key(&norm);
            if !seen.insert(key) {
                continue;
            }

            let size = item.metadata().map(|m| m.len()).unwrap_or(0);
            let stem_lower = stem.to_ascii_lowercase();

            if is_auxiliary_desktop_exe(&stem_lower) {
                fallback_candidates.push((depth_score - 200, size, norm));
                continue;
            }

            let mut score = depth_score;
            if !dir_name_lower.is_empty() {
                if stem_lower == dir_name_lower {
                    score += 120;
                } else if dir_name_lower.contains(&stem_lower)
                    || stem_lower.contains(&dir_name_lower)
                {
                    score += 60;
                }
            }
            // 主 GUI 程序通常体积比小工具大，适当加分
            if size >= 512 * 1024 {
                score += 20;
            }
            primary_candidates.push((score, size, norm));
        }
    }

    primary_candidates.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
    });

    if !primary_candidates.is_empty() {
        return primary_candidates.into_iter().map(|(_, _, p)| p).collect();
    }

    fallback_candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    fallback_candidates.into_iter().map(|(_, _, p)| p).collect()
}

pub fn is_auxiliary_desktop_exe(stem_lower: &str) -> bool {
    NOISE_PREFIXES.iter().any(|p| stem_lower.starts_with(p))
        || NOISE_SUBSTRINGS.iter().any(|sub| stem_lower.contains(sub))
}

/// 在 Windows 上通过 COM `IShellLinkW` 解析 `.lnk` 快捷方式指向的真实目标路径。
pub fn resolve_lnk_target(lnk_path: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        resolve_lnk_target_win(lnk_path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = lnk_path;
        None
    }
}

#[cfg(target_os = "windows")]
fn resolve_lnk_target_win(lnk_path: &Path) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize, IPersistFile, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, SLGP_UNCPRIORITY, ShellLink};
    use windows::core::{Interface, PCWSTR};

    unsafe {
        let init_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let need_uninit = init_hr.is_ok();

        let result = (|| -> Option<PathBuf> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let persist: IPersistFile = link.cast().ok()?;
            let wide_path: Vec<u16> = lnk_path
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            persist
                .Load(PCWSTR(wide_path.as_ptr()), STGM_READ)
                .ok()?;
            let mut buf = [0u16; 1024];
            link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_UNCPRIORITY.0 as u32)
                .ok()?;
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            if len == 0 {
                return None;
            }
            let target = String::from_utf16_lossy(&buf[..len]);
            let pb = PathBuf::from(target.trim());
            if pb.exists() { Some(pb) } else { None }
        })();

        if need_uninit {
            CoUninitialize();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn filters_uninstallers_and_helpers() {
        assert!(is_auxiliary_desktop_exe("uninstall"));
        assert!(is_auxiliary_desktop_exe("unins000"));
        assert!(is_auxiliary_desktop_exe("crashpad_handler"));
        assert!(is_auxiliary_desktop_exe("update"));
        assert!(is_auxiliary_desktop_exe("qtwebengineprocess"));
        assert!(!is_auxiliary_desktop_exe("everything"));
        assert!(!is_auxiliary_desktop_exe("ash_renderer"));
    }

    #[test]
    fn prefers_nested_main_exe_over_root_updater() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join("MyNote");
        std::fs::create_dir_all(dir.join("app-1.2.0")).unwrap();
        std::fs::write(dir.join("Update.exe"), vec![0u8; 900_000]).unwrap();
        std::fs::write(dir.join("Uninstall.exe"), vec![0u8; 500_000]).unwrap();
        std::fs::write(dir.join("app-1.2.0/MyNote.exe"), vec![0u8; 100_000]).unwrap();

        let cand = detect_desktop_dir(&dir).unwrap();
        assert!(cand.entry_path.ends_with("MyNote.exe"));
        assert!(!cand.candidate_exes.iter().any(|p| p.ends_with("Uninstall.exe")));
    }

    #[test]
    fn verifies_real_everything_program_files_readonly() {
        let dir = Path::new(r"C:\Program Files\Everything");
        if !dir.is_dir() {
            return;
        }
        let cand = detect_desktop_dir(dir).unwrap();
        assert!(cand.entry_path.to_ascii_lowercase().ends_with("everything.exe"));
        assert!(
            !cand
                .candidate_exes
                .iter()
                .any(|p| p.to_ascii_lowercase().ends_with("uninstall.exe")),
            "Uninstall.exe 必须被过滤出候选列表"
        );
    }
}
