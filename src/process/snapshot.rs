//! 低开销 Windows 原生进程快照与父子进程树采集器：
//! 仅对已聚合应用的候选文件名与受管根 PID 子树查询完整路径、内存与 CPU 时间，避免扫描无关系统进程造成开销。

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::storage::{normalize_path_str, path_compare_key};

/// 原始系统进程条目（来自单次 Toolhelp32 快照）。
#[derive(Debug, Clone)]
pub struct RawProcessEntry {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
}

/// 已补充详细路径、内存、CPU 与启动时间的受管进程样本。
#[derive(Debug, Clone)]
pub struct DetailedProcessSample {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub exe_path: String,
    pub exe_key: String,
    pub memory_bytes: u64,
    pub cpu_percent: f32,
    pub started_at: Option<i64>,
    pub access_restricted: bool,
}

/// 跨帧 CPU 时间采样缓存（用于增量计算各受管 PID 的真实 CPU 占比）。
#[derive(Default)]
pub struct CpuSampleCache {
    prev_cpu_100ns: HashMap<u32, (u64, Instant)>,
    logical_cpus: f64,
}

impl CpuSampleCache {
    pub fn new() -> Self {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get() as f64)
            .unwrap_or(1.0)
            .max(1.0);
        Self {
            prev_cpu_100ns: HashMap::new(),
            logical_cpus: cpus,
        }
    }

    pub fn compute_cpu_percent(&mut self, pid: u32, total_100ns: u64, now: Instant) -> f32 {
        let pct = if let Some((prev_100ns, prev_time)) = self.prev_cpu_100ns.get(&pid) {
            let elapsed_secs = now.duration_since(*prev_time).as_secs_f64();
            if elapsed_secs > 0.05 && total_100ns >= *prev_100ns {
                let cpu_secs = (total_100ns - *prev_100ns) as f64 / 10_000_000.0;
                ((cpu_secs / (elapsed_secs * self.logical_cpus)) * 100.0).clamp(0.0, 100.0) as f32
            } else {
                0.0
            }
        } else {
            0.0
        };
        self.prev_cpu_100ns.insert(pid, (total_100ns, now));
        (pct * 10.0).round() / 10.0
    }

    pub fn retain_alive(&mut self, alive: &HashSet<u32>) {
        self.prev_cpu_100ns.retain(|pid, _| alive.contains(pid));
    }
}

/// 单次 Toolhelp32 扫描系统中全部进程的基本 `(pid, parent_pid, name)` 表。
pub fn list_raw_processes() -> Vec<RawProcessEntry> {
    #[cfg(target_os = "windows")]
    {
        list_raw_processes_win()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

/// 根据「受管根 PID 集合」与「已聚合应用的 `.exe` 文件名集合（小写）」筛选需进一步查询的 PID，
/// 并自动包含其全部后代子进程树，确保低开销。
pub fn collect_relevant_details(
    raw: &[RawProcessEntry],
    tracked_root_pids: &HashSet<u32>,
    target_exe_names_lower: &HashSet<String>,
    cpu_cache: &mut CpuSampleCache,
) -> HashMap<u32, DetailedProcessSample> {
    let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut by_pid: HashMap<u32, &RawProcessEntry> = HashMap::with_capacity(raw.len());
    let mut alive_set: HashSet<u32> = HashSet::with_capacity(raw.len());

    for entry in raw {
        alive_set.insert(entry.pid);
        by_pid.insert(entry.pid, entry);
        children_map
            .entry(entry.parent_pid)
            .or_default()
            .push(entry.pid);
    }

    // 1. 种子 PID：已记录的平台/MCP 根 PID + 文件名命中已聚合应用的进程
    let mut relevant: HashSet<u32> = HashSet::new();
    for entry in raw {
        if tracked_root_pids.contains(&entry.pid)
            || target_exe_names_lower.contains(&entry.name.to_ascii_lowercase())
        {
            relevant.insert(entry.pid);
        }
    }

    // 2. BFS 展开所有种子 PID 的完整后代子进程树
    let mut queue: Vec<u32> = relevant.iter().copied().collect();
    while let Some(pid) = queue.pop() {
        if let Some(kids) = children_map.get(&pid) {
            for &kid in kids {
                if relevant.insert(kid) {
                    queue.push(kid);
                }
            }
        }
    }

    let now = Instant::now();
    let mut detailed = HashMap::with_capacity(relevant.len());
    for pid in relevant {
        if let Some(entry) = by_pid.get(&pid) {
            let sample = query_process_detail(entry, cpu_cache, now);
            detailed.insert(pid, sample);
        }
    }

    cpu_cache.retain_alive(&alive_set);
    detailed
}

/// 根据父子映射从给定根 PID 递归收集完整子树 PID（含自身，防环）。
pub fn collect_descendant_pids(root_pid: u32, raw: &[RawProcessEntry]) -> Vec<u32> {
    let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut exists = false;
    for entry in raw {
        if entry.pid == root_pid {
            exists = true;
        }
        children_map
            .entry(entry.parent_pid)
            .or_default()
            .push(entry.pid);
    }
    if !exists {
        return Vec::new();
    }

    let mut visited = HashSet::new();
    let mut out = Vec::new();
    let mut stack = vec![root_pid];
    while let Some(pid) = stack.pop() {
        if !visited.insert(pid) {
            continue;
        }
        out.push(pid);
        if let Some(kids) = children_map.get(&pid) {
            for &kid in kids {
                if !visited.contains(&kid) {
                    stack.push(kid);
                }
            }
        }
    }
    out
}

#[cfg(target_os = "windows")]
fn list_raw_processes_win() -> Vec<RawProcessEntry> {
    use std::mem::{size_of, zeroed};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    let mut out = Vec::with_capacity(256);
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;

        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                out.push(RawProcessEntry {
                    pid: entry.th32ProcessID,
                    parent_pid: entry.th32ParentProcessID,
                    name,
                });
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

fn query_process_detail(
    entry: &RawProcessEntry,
    cpu_cache: &mut CpuSampleCache,
    now: Instant,
) -> DetailedProcessSample {
    #[cfg(target_os = "windows")]
    {
        query_process_detail_win(entry, cpu_cache, now)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (cpu_cache, now);
        DetailedProcessSample {
            pid: entry.pid,
            parent_pid: entry.parent_pid,
            name: entry.name.clone(),
            exe_path: String::new(),
            exe_key: String::new(),
            memory_bytes: 0,
            cpu_percent: 0.0,
            started_at: None,
            access_restricted: true,
        }
    }
}

#[cfg(target_os = "windows")]
fn query_process_detail_win(
    entry: &RawProcessEntry,
    cpu_cache: &mut CpuSampleCache,
    now: Instant,
) -> DetailedProcessSample {
    use std::mem::{size_of, zeroed};
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_VM_READ, QueryFullProcessImageNameW,
    };
    use windows::core::PWSTR;

    unsafe {
        // 先尝试带 VM_READ 打开以读取精确工作集；若遇系统/提权服务（如 Everything -svc），优雅降级为受限查询不报错
        let (handle_opt, restricted) =
            match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, entry.pid)
            {
                Ok(h) => (Some(h), false),
                Err(_) => match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.pid) {
                    Ok(h) => (Some(h), true),
                    Err(_) => (None, true),
                },
            };

        let Some(handle) = handle_opt else {
            return DetailedProcessSample {
                pid: entry.pid,
                parent_pid: entry.parent_pid,
                name: entry.name.clone(),
                exe_path: String::new(),
                exe_key: String::new(),
                memory_bytes: 0,
                cpu_percent: 0.0,
                started_at: None,
                access_restricted: true,
            };
        };

        let mut path_buf = [0u16; 1024];
        let mut path_len = path_buf.len() as u32;
        let exe_path = if QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path_buf.as_mut_ptr()),
            &mut path_len,
        )
        .is_ok()
        {
            normalize_path_str(String::from_utf16_lossy(&path_buf[..path_len as usize]))
        } else {
            String::new()
        };

        let mut mem: PROCESS_MEMORY_COUNTERS = zeroed();
        mem.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let memory_bytes = if GetProcessMemoryInfo(
            handle,
            &mut mem,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .is_ok()
        {
            mem.WorkingSetSize as u64
        } else {
            0
        };

        let mut creation: FILETIME = zeroed();
        let mut exit: FILETIME = zeroed();
        let mut kernel: FILETIME = zeroed();
        let mut user: FILETIME = zeroed();
        let (started_at, cpu_percent) =
            if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user).is_ok() {
                let start_unix = filetime_to_unix_secs(creation);
                let total_100ns = filetime_to_u64(kernel).saturating_add(filetime_to_u64(user));
                let cpu = cpu_cache.compute_cpu_percent(entry.pid, total_100ns, now);
                (start_unix, cpu)
            } else {
                (None, 0.0)
            };

        let _ = CloseHandle(handle);
        let exe_key = if exe_path.is_empty() {
            String::new()
        } else {
            path_compare_key(&exe_path)
        };

        DetailedProcessSample {
            pid: entry.pid,
            parent_pid: entry.parent_pid,
            name: entry.name.clone(),
            exe_path,
            exe_key,
            memory_bytes,
            cpu_percent,
            started_at,
            access_restricted: restricted,
        }
    }
}

#[cfg(target_os = "windows")]
fn filetime_to_u64(ft: windows::Win32::Foundation::FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

#[cfg(target_os = "windows")]
fn filetime_to_unix_secs(ft: windows::Win32::Foundation::FILETIME) -> Option<i64> {
    const WINDOWS_EPOCH_DIFF_SECS: u64 = 11_644_473_600;
    let ticks = filetime_to_u64(ft);
    let secs = ticks / 10_000_000;
    secs.checked_sub(WINDOWS_EPOCH_DIFF_SECS)
        .map(|s| s as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_current_process_and_parent_child_descendants() {
        let my_pid = std::process::id();
        let raw = list_raw_processes();
        assert!(raw.iter().any(|p| p.pid == my_pid));

        let mut tracked = HashSet::new();
        tracked.insert(my_pid);
        let mut cache = CpuSampleCache::new();
        let details = collect_relevant_details(&raw, &tracked, &HashSet::new(), &mut cache);
        let mine = details.get(&my_pid).expect("应能采集当前进程明细");
        assert!(!mine.exe_path.is_empty());
        assert!(mine.memory_bytes > 0);
        assert!(mine.started_at.is_some());
    }

    #[test]
    fn expands_descendants_without_cycles() {
        let raw = vec![
            RawProcessEntry { pid: 10, parent_pid: 1, name: "root.exe".into() },
            RawProcessEntry { pid: 20, parent_pid: 10, name: "child.exe".into() },
            RawProcessEntry { pid: 30, parent_pid: 20, name: "grandchild.exe".into() },
            RawProcessEntry { pid: 99, parent_pid: 1, name: "unrelated.exe".into() },
        ];
        let tree = collect_descendant_pids(10, &raw);
        assert_eq!(tree.len(), 3);
        assert!(tree.contains(&10));
        assert!(tree.contains(&20));
        assert!(tree.contains(&30));
        assert!(!tree.contains(&99));
    }
}
