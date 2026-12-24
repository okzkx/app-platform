//! Windows 窗口精准定位与操控服务：
//! - 使用 `EnumWindows` 筛选归属目标 PID 集合的可见主窗口，自动避开 WebView2 等 `14×14` 隐形/工具辅助窗；
//! - 支持一键恢复最小化并置顶唤出（`SW_RESTORE` + `SetForegroundWindow`）；
//! - 支持采集主窗口标题并向目标窗口投递标准 `WM_CLOSE`（`0x0010`）。

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct FoundWindow {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub width: i32,
    pub height: i32,
}

/// 批量采集给定 PID 集合中各进程面积最大的可见主窗口标题（跳过 `14×14` 等辅助小窗）。
pub fn collect_window_titles_for_pids(target_pids: &HashSet<u32>) -> HashMap<u32, String> {
    if target_pids.is_empty() {
        return HashMap::new();
    }
    let windows = enumerate_main_windows_for_pids(target_pids);
    let mut best_by_pid: HashMap<u32, (i64, String)> = HashMap::new();
    for w in windows {
        let area = i64::from(w.width) * i64::from(w.height);
        let replace = match best_by_pid.get(&w.pid) {
            Some((prev_area, prev_title)) => {
                (!w.title.is_empty() && prev_title.is_empty()) || area > *prev_area
            }
            None => true,
        };
        if replace {
            best_by_pid.insert(w.pid, (area, w.title));
        }
    }
    best_by_pid
        .into_iter()
        .map(|(pid, (_, title))| (pid, title))
        .collect()
}

/// 枚举归属于目标 PID 集合的可见主窗口（按面积降序排列）。
pub fn enumerate_main_windows_for_pids(target_pids: &HashSet<u32>) -> Vec<FoundWindow> {
    #[cfg(target_os = "windows")]
    {
        enumerate_main_windows_win(target_pids)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = target_pids;
        Vec::new()
    }
}

/// 恢复最小化并将指定窗口置顶到前台。
pub fn focus_and_restore_window(hwnd_raw: isize) -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            BringWindowToTop, IsIconic, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
        };
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let _ = BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd).as_bool()
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_raw;
        false
    }
}

/// 向指定窗口投递标准 `WM_CLOSE`（`0x0010`）消息触发温和保存与退出。
pub fn post_wm_close(hwnd_raw: isize) -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_raw;
        false
    }
}

#[cfg(target_os = "windows")]
fn enumerate_main_windows_win(target_pids: &HashSet<u32>) -> Vec<FoundWindow> {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, WS_EX_TOOLWINDOW,
    };
    use windows::core::BOOL;

    struct CallbackState<'a> {
        pids: &'a HashSet<u32>,
        found: Vec<FoundWindow>,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = unsafe { &mut *(lparam.0 as *mut CallbackState<'_>) };
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if !state.pids.contains(&pid) {
            return BOOL(1);
        }
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return BOOL(1);
        }
        let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return BOOL(1);
        }

        let iconic = unsafe { IsIconic(hwnd) }.as_bool();
        let mut rect = RECT::default();
        let (w, h) = if unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok() {
            (rect.right - rect.left, rect.bottom - rect.top)
        } else {
            (0, 0)
        };

        // 避开 WebView2 / 消息泵的 14x14 或 0x0 隐形辅助窗（最小化窗口保留）
        if !iconic && (w < 80 || h < 40) {
            return BOOL(1);
        }

        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
        let title = if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize]).trim().to_string()
        } else {
            String::new()
        };

        state.found.push(FoundWindow {
            hwnd: hwnd.0 as isize,
            pid,
            title,
            width: w.max(0),
            height: h.max(0),
        });
        BOOL(1)
    }

    let mut state = CallbackState {
        pids: target_pids,
        found: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut state as *mut _ as isize));
    }

    state.found.sort_by(|a, b| {
        let area_a = i64::from(a.width) * i64::from(a.height);
        let area_b = i64::from(b.width) * i64::from(b.height);
        area_b.cmp(&area_a)
    });
    state.found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_empty_and_nonexistent_pid_sets_gracefully() {
        let empty = HashSet::new();
        assert!(enumerate_main_windows_for_pids(&empty).is_empty());

        let mut fake = HashSet::new();
        fake.insert(u32::MAX - 1);
        assert!(collect_window_titles_for_pids(&fake).is_empty());
    }
}
