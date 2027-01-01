//! 跨启动源进程监控服务：
//! - 双向合并「平台启动根 PID」「MCP 托管服务 PID」「外部同路径运行实例」并展开完整父子进程树；
//! - 后台低开销独立线程轮询，仅在运行态或资源有显著变化时差分推送，窗口隐藏/最小化自动降频；
//! - 维护最近 200 条生命周期事件流水，并向控制层提供受管 PID 白名单安全校验。

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use chrono::Utc;

use crate::launcher::{AppLauncher, LaunchedInstance};
use crate::model::{
    AppEntry, AppRuntimeSnapshot, LaunchSource, ProcessEventRecord, ProcessNodeDto,
    RuntimeOverviewSnapshot, RuntimeStatus,
};
use crate::process::snapshot::{
    CpuSampleCache, DetailedProcessSample, RawProcessEntry, collect_relevant_details,
    list_raw_processes,
};
use crate::storage::{RegistryStore, path_compare_key};

pub const MAX_PROCESS_EVENTS: usize = 200;

pub type RuntimeEventCallback = Arc<dyn Fn(RuntimeOverviewSnapshot) + Send + Sync>;

/// 窗口信息回调签名（3.2.1 接入真实 Win32 `EnumWindows` 主窗标题，默认空表保持模块解耦）。
pub type WindowTitleProvider = Arc<dyn Fn(&HashSet<u32>) -> HashMap<u32, String> + Send + Sync>;

struct MonitorInner {
    snapshot: RuntimeOverviewSnapshot,
    cpu_cache: CpuSampleCache,
    mcp_pids: HashMap<String, u32>,
    events: VecDeque<ProcessEventRecord>,
    prev_running_by_app: HashMap<String, HashSet<u32>>,
    last_push_fingerprint: String,
    window_provider: Option<WindowTitleProvider>,
}

#[derive(Clone)]
pub struct ProcessMonitor {
    inner: Arc<Mutex<MonitorInner>>,
    event_seq: Arc<AtomicU64>,
    event_cb: Arc<Mutex<Option<RuntimeEventCallback>>>,
    window_visible: Arc<AtomicBool>,
    poll_interval_ms: Arc<AtomicU64>,
    stop_flag: Arc<AtomicBool>,
    started: Arc<AtomicBool>,
}

impl Default for ProcessMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessMonitor {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(MonitorInner {
                snapshot: RuntimeOverviewSnapshot::default(),
                cpu_cache: CpuSampleCache::new(),
                mcp_pids: HashMap::new(),
                events: VecDeque::with_capacity(64),
                prev_running_by_app: HashMap::new(),
                last_push_fingerprint: String::new(),
                window_provider: None,
            })),
            event_seq: Arc::new(AtomicU64::new(1)),
            event_cb: Arc::new(Mutex::new(None)),
            window_visible: Arc::new(AtomicBool::new(true)),
            poll_interval_ms: Arc::new(AtomicU64::new(1500)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            started: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_event_callback(&self, cb: RuntimeEventCallback) {
        if let Ok(mut guard) = self.event_cb.lock() {
            *guard = Some(cb);
        }
    }

    pub fn set_window_title_provider(&self, provider: WindowTitleProvider) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.window_provider = Some(provider);
        }
    }

    pub fn set_window_visible(&self, visible: bool) {
        self.window_visible.store(visible, Ordering::Relaxed);
    }

    /// 运行期热更新后台进程轮询间隔（自动钳位到 800–5000ms，下一轮采样立即生效）。
    pub fn set_poll_interval_ms(&self, interval_ms: u64) {
        self.poll_interval_ms
            .store(interval_ms.clamp(800, 5000), Ordering::Relaxed);
    }

    pub fn poll_interval_ms(&self) -> u64 {
        self.poll_interval_ms.load(Ordering::Relaxed)
    }

    pub fn register_mcp_pid(&self, app_id: &str, pid: u32) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.mcp_pids.insert(app_id.to_string(), pid);
        }
    }

    pub fn unregister_mcp_pid(&self, app_id: &str) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.mcp_pids.remove(app_id);
        }
    }

    pub fn get_mcp_pids(&self) -> HashMap<String, u32> {
        self.inner
            .lock()
            .map(|g| g.mcp_pids.clone())
            .unwrap_or_default()
    }

    pub fn record_event(
        &self,
        app_id: impl Into<String>,
        app_name: impl Into<String>,
        kind: impl Into<String>,
        detail: impl Into<String>,
    ) {
        let id = self.event_seq.fetch_add(1, Ordering::Relaxed);
        let rec = ProcessEventRecord {
            id,
            timestamp: Utc::now().timestamp_millis(),
            app_id: app_id.into(),
            app_name: app_name.into(),
            kind: kind.into(),
            detail: detail.into(),
        };
        if let Ok(mut guard) = self.inner.lock() {
            if guard.events.len() >= MAX_PROCESS_EVENTS {
                guard.events.pop_front();
            }
            guard.events.push_back(rec);
            guard.snapshot.recent_events = guard.events.iter().rev().cloned().collect();
        }
    }

    pub fn latest_snapshot(&self) -> RuntimeOverviewSnapshot {
        self.inner
            .lock()
            .map(|g| g.snapshot.clone())
            .unwrap_or_default()
    }

    /// 校验某个 PID 是否归属于受管应用的合法进程树（严禁越权操控系统或其他未聚合进程）。
    pub fn is_pid_managed_by_app(&self, app_id: &str, pid: u32) -> bool {
        let snap = self.latest_snapshot();
        let Some(app_snap) = snap.apps.iter().find(|a| a.app_id == app_id) else {
            return false;
        };
        app_snap.roots.iter().any(|r| node_contains_pid(r, pid))
    }

    /// 收集受管应用当前全部运行中 PID（根 PID + 全部后代）。
    pub fn managed_pids_for_app(&self, app_id: &str) -> Vec<u32> {
        let snap = self.latest_snapshot();
        let Some(app_snap) = snap.apps.iter().find(|a| a.app_id == app_id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for root in &app_snap.roots {
            collect_node_pids(root, &mut out);
        }
        out
    }

    /// 执行一次同步采集并更新快照；如检测到状态/资源变化，通过回调推送给前端。
    pub fn poll_once(
        &self,
        apps: &[AppEntry],
        launcher: &AppLauncher,
        force_emit: bool,
    ) -> RuntimeOverviewSnapshot {
        let raw = list_raw_processes();
        let alive_pids: HashSet<u32> = raw.iter().map(|p| p.pid).collect();
        launcher.prune_dead_pids(&alive_pids);
        let launched = launcher.all_launched_instances();

        let (mcp_pids, window_provider) = {
            let mut guard = match self.inner.lock() {
                Ok(g) => g,
                Err(_) => return RuntimeOverviewSnapshot::default(),
            };
            // 自动清理已退出的 MCP 进程记录
            guard.mcp_pids.retain(|_, pid| alive_pids.contains(pid));
            (guard.mcp_pids.clone(), guard.window_provider.clone())
        };

        let mut tracked_roots: HashSet<u32> = launched.iter().map(|i| i.pid).collect();
        for &pid in mcp_pids.values() {
            tracked_roots.insert(pid);
        }

        let target_names = collect_target_exe_names(apps);
        let detailed = {
            let mut guard = match self.inner.lock() {
                Ok(g) => g,
                Err(_) => return RuntimeOverviewSnapshot::default(),
            };
            collect_relevant_details(&raw, &tracked_roots, &target_names, &mut guard.cpu_cache)
        };

        let detailed_pids: HashSet<u32> = detailed.keys().copied().collect();
        let window_titles = window_provider
            .map(|f| f(&detailed_pids))
            .unwrap_or_default();

        let (mut overview, new_events) = compute_runtime_snapshot(
            apps,
            &launched,
            &mcp_pids,
            &raw,
            &detailed,
            &window_titles,
            &self
                .inner
                .lock()
                .map(|g| g.prev_running_by_app.clone())
                .unwrap_or_default(),
            &self.event_seq,
        );

        let should_emit = {
            let mut guard = match self.inner.lock() {
                Ok(g) => g,
                Err(_) => return overview,
            };
            for ev in new_events {
                if guard.events.len() >= MAX_PROCESS_EVENTS {
                    guard.events.pop_front();
                }
                guard.events.push_back(ev);
            }
            overview.recent_events = guard.events.iter().rev().cloned().collect();

            // 更新每应用上一次活跃根 PID 集合以检测下次新启/退出
            let mut next_prev: HashMap<String, HashSet<u32>> = HashMap::new();
            for app_snap in &overview.apps {
                let mut set = HashSet::new();
                for root in &app_snap.roots {
                    set.insert(root.pid);
                }
                next_prev.insert(app_snap.app_id.clone(), set);
            }
            guard.prev_running_by_app = next_prev;

            let fp = snapshot_diff_fingerprint(&overview);
            let changed = force_emit || fp != guard.last_push_fingerprint;
            guard.last_push_fingerprint = fp;
            guard.snapshot = overview.clone();
            changed
        };

        if should_emit {
            let cb_opt = self.event_cb.lock().ok().and_then(|g| g.clone());
            if let Some(cb) = cb_opt {
                cb(overview.clone());
            }
        }

        overview
    }

    /// 启动低开销后台监控线程（幂等，只启动一次）。
    pub fn start_background_loop(
        &self,
        store: Arc<RegistryStore>,
        launcher: AppLauncher,
        base_interval_ms: u64,
    ) {
        self.set_poll_interval_ms(base_interval_ms);
        if self
            .started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        self.stop_flag.store(false, Ordering::SeqCst);

        let monitor = self.clone();

        thread::spawn(move || {
            while !monitor.stop_flag.load(Ordering::Relaxed) {
                if let Ok(reg) = store.load_registry() {
                    let _ = monitor.poll_once(&reg.apps, &launcher, false);
                }
                let active_ms = monitor.poll_interval_ms().clamp(800, 5000);
                let idle_ms = (active_ms * 3).clamp(3500, 8000);
                let sleep_ms = if monitor.window_visible.load(Ordering::Relaxed) {
                    active_ms
                } else {
                    idle_ms
                };
                // 分段睡眠以便停止信号与新轮询间隔在 150ms 内快速响应
                let mut waited = 0u64;
                while waited < sleep_ms && !monitor.stop_flag.load(Ordering::Relaxed) {
                    let live_active = monitor.poll_interval_ms().clamp(800, 5000);
                    let live_target = if monitor.window_visible.load(Ordering::Relaxed) {
                        live_active
                    } else {
                        (live_active * 3).clamp(3500, 8000)
                    };
                    if waited >= live_target {
                        break;
                    }
                    let step = (live_target - waited).min(150);
                    thread::sleep(Duration::from_millis(step));
                    waited += step;
                }
            }
            monitor.started.store(false, Ordering::SeqCst);
        });
    }

    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

/// 纯函数：根据应用清册、平台启动记录、MCP PID 表与当前系统进程表组装完整进程树与差分生命周期事件。
#[allow(clippy::too_many_arguments)]
pub fn compute_runtime_snapshot(
    apps: &[AppEntry],
    launched: &[LaunchedInstance],
    mcp_pids: &HashMap<String, u32>,
    raw: &[RawProcessEntry],
    detailed: &HashMap<u32, DetailedProcessSample>,
    window_titles: &HashMap<u32, String>,
    prev_running_by_app: &HashMap<String, HashSet<u32>>,
    event_seq: &AtomicU64,
) -> (RuntimeOverviewSnapshot, Vec<ProcessEventRecord>) {
    let mut children_by_ppid: HashMap<u32, Vec<u32>> = HashMap::new();
    for entry in raw {
        children_by_ppid
            .entry(entry.parent_pid)
            .or_default()
            .push(entry.pid);
    }

    let mut app_snapshots = Vec::with_capacity(apps.len());
    let mut new_events = Vec::new();
    let mut running_app_count = 0usize;
    let mut embedded_app_count = 0usize;
    let mut total_process_count = 0usize;
    let mut total_cpu_percent = 0.0f32;
    let mut total_memory_bytes = 0u64;

    let now_ts = Utc::now().timestamp();

    for app in apps {
        let exe_keys = collect_app_exe_keys(app);
        let exe_names = collect_app_exe_names(app);

        let mut root_sources: Vec<(u32, LaunchSource)> = Vec::new();
        let mut seen_root_pids: HashSet<u32> = HashSet::new();

        // 1. 平台直接启动的存活根 PID
        for inst in launched.iter().filter(|i| i.app_id == app.id) {
            if detailed.contains_key(&inst.pid) && seen_root_pids.insert(inst.pid) {
                root_sources.push((inst.pid, LaunchSource::Platform));
            }
        }

        // 2. 平台托管的 MCP 服务进程 PID
        let mcp_pid = mcp_pids
            .get(&app.id)
            .copied()
            .filter(|pid| detailed.contains_key(pid));
        if let Some(mpid) = mcp_pid
            && seen_root_pids.insert(mpid)
        {
            root_sources.push((mpid, LaunchSource::McpService));
        }

        // 3. 跨启动源匹配：外部直接启动或开机自启的同路径进程
        let mut external_matches: Vec<u32> = Vec::new();
        for sample in detailed.values() {
            if seen_root_pids.contains(&sample.pid) {
                continue;
            }
            let exact_path_hit = !sample.exe_key.is_empty() && exe_keys.contains(&sample.exe_key);
            // 针对受 UAC 保护无法读全路径的服务进程（如 Everything -svc），按精确文件名温和归属并标受限
            let restricted_name_hit = sample.exe_key.is_empty()
                && sample.access_restricted
                && exe_names.contains(&sample.name.to_ascii_lowercase());
            if exact_path_hit || restricted_name_hit {
                external_matches.push(sample.pid);
            }
        }
        external_matches.sort_unstable();

        // 过滤掉父进程已经在本应用候选集合内的子节点，避免把同应用子进程误算为重复根实例
        let candidate_set: HashSet<u32> = seen_root_pids
            .iter()
            .copied()
            .chain(external_matches.iter().copied())
            .collect();
        for pid in external_matches {
            let parent_in_same_app = detailed
                .get(&pid)
                .is_some_and(|s| candidate_set.contains(&s.parent_pid));
            if !parent_in_same_app && seen_root_pids.insert(pid) {
                root_sources.push((pid, LaunchSource::External));
            }
        }

        // 递归构建父子进程树
        let mut visited_global = HashSet::new();
        let mut roots = Vec::new();
        for (rpid, source) in &root_sources {
            if let Some(node) = build_tree_node(
                *rpid,
                *source,
                detailed,
                &children_by_ppid,
                window_titles,
                &mut visited_global,
            ) {
                roots.push(node);
            }
        }

        let mut app_proc_count = 0usize;
        let mut app_cpu = 0.0f32;
        let mut app_mem = 0u64;
        let mut earliest_start: Option<i64> = None;
        let mut primary_window_title: Option<String> = None;
        let mut has_platform = false;
        let mut has_external = false;
        let mut regular_instances = 0usize;

        for root in &roots {
            match root.source {
                LaunchSource::Platform => {
                    has_platform = true;
                    regular_instances += 1;
                }
                LaunchSource::External => {
                    has_external = true;
                    regular_instances += 1;
                }
                LaunchSource::McpService => {}
            }
            accumulate_node_stats(
                root,
                &mut app_proc_count,
                &mut app_cpu,
                &mut app_mem,
                &mut earliest_start,
                &mut primary_window_title,
            );
        }

        let mcp_active = mcp_pid.is_some();
        let status = if regular_instances > 1 {
            RuntimeStatus::MultiInstance
        } else if regular_instances == 1 {
            RuntimeStatus::Running
        } else if mcp_active {
            RuntimeStatus::EmbeddedActive
        } else {
            RuntimeStatus::Stopped
        };

        if regular_instances > 0 {
            running_app_count += 1;
        }
        if mcp_active {
            embedded_app_count += 1;
        }
        total_process_count += app_proc_count;
        total_cpu_percent += app_cpu;
        total_memory_bytes = total_memory_bytes.saturating_add(app_mem);

        // 生成新启 / 外部发现 / 退出生命周期事件（仅对已初始化过基线的应用发差异事件，避免冷启动刷屏）
        if let Some(prev_pids) = prev_running_by_app.get(&app.id) {
            let cur_pids: HashSet<u32> = roots.iter().map(|r| r.pid).collect();
            for root in &roots {
                if !prev_pids.contains(&root.pid) {
                    let (kind, detail) = match root.source {
                        LaunchSource::Platform => {
                            ("started", format!("平台启动进程 PID {} ({})", root.pid, root.name))
                        }
                        LaunchSource::External => (
                            "external_detected",
                            format!("检测到外部启动实例 PID {} ({})", root.pid, root.name),
                        ),
                        LaunchSource::McpService => (
                            "started",
                            format!("右侧 MCP 内嵌服务启动 PID {}", root.pid),
                        ),
                    };
                    new_events.push(ProcessEventRecord {
                        id: event_seq.fetch_add(1, Ordering::Relaxed),
                        timestamp: Utc::now().timestamp_millis(),
                        app_id: app.id.clone(),
                        app_name: app.name.clone(),
                        kind: kind.to_string(),
                        detail,
                    });
                }
            }
            for &old_pid in prev_pids {
                if !cur_pids.contains(&old_pid) {
                    new_events.push(ProcessEventRecord {
                        id: event_seq.fetch_add(1, Ordering::Relaxed),
                        timestamp: Utc::now().timestamp_millis(),
                        app_id: app.id.clone(),
                        app_name: app.name.clone(),
                        kind: "exited".to_string(),
                        detail: format!("实例 PID {old_pid} 已退出"),
                    });
                }
            }
        }

        app_snapshots.push(AppRuntimeSnapshot {
            app_id: app.id.clone(),
            status,
            instance_count: regular_instances,
            total_process_count: app_proc_count,
            total_cpu_percent: (app_cpu * 10.0).round() / 10.0,
            total_memory_bytes: app_mem,
            earliest_started_at: earliest_start,
            has_platform_instance: has_platform,
            has_external_instance: has_external,
            mcp_embedded_active: mcp_active,
            mcp_pid,
            primary_window_title,
            roots,
        });
    }

    let overview = RuntimeOverviewSnapshot {
        collected_at: now_ts,
        running_app_count,
        embedded_app_count,
        total_process_count,
        total_cpu_percent: (total_cpu_percent * 10.0).round() / 10.0,
        total_memory_bytes,
        apps: app_snapshots,
        recent_events: Vec::new(),
    };

    (overview, new_events)
}

fn build_tree_node(
    pid: u32,
    source: LaunchSource,
    detailed: &HashMap<u32, DetailedProcessSample>,
    children_by_ppid: &HashMap<u32, Vec<u32>>,
    window_titles: &HashMap<u32, String>,
    visited: &mut HashSet<u32>,
) -> Option<ProcessNodeDto> {
    if !visited.insert(pid) {
        return None;
    }
    let sample = detailed.get(&pid)?;
    let mut children = Vec::new();
    if let Some(kid_pids) = children_by_ppid.get(&pid) {
        let mut sorted_kids = kid_pids.clone();
        sorted_kids.sort_unstable();
        for kid in sorted_kids {
            if let Some(child_node) =
                build_tree_node(kid, source, detailed, children_by_ppid, window_titles, visited)
            {
                children.push(child_node);
            }
        }
    }

    let title = window_titles.get(&pid).cloned();
    Some(ProcessNodeDto {
        pid: sample.pid,
        parent_pid: sample.parent_pid,
        name: sample.name.clone(),
        exe_path: sample.exe_path.clone(),
        source,
        cpu_percent: sample.cpu_percent,
        memory_bytes: sample.memory_bytes,
        started_at: sample.started_at,
        has_visible_window: title.is_some(),
        window_title: title,
        is_service_or_restricted: sample.access_restricted,
        children,
    })
}

fn accumulate_node_stats(
    node: &ProcessNodeDto,
    count: &mut usize,
    cpu: &mut f32,
    mem: &mut u64,
    earliest: &mut Option<i64>,
    primary_title: &mut Option<String>,
) {
    *count += 1;
    *cpu += node.cpu_percent;
    *mem = mem.saturating_add(node.memory_bytes);
    if let Some(st) = node.started_at {
        *earliest = Some(earliest.map_or(st, |cur| cur.min(st)));
    }
    if primary_title.is_none() && node.window_title.is_some() {
        *primary_title = node.window_title.clone();
    }
    for child in &node.children {
        accumulate_node_stats(child, count, cpu, mem, earliest, primary_title);
    }
}

fn node_contains_pid(node: &ProcessNodeDto, target: u32) -> bool {
    if node.pid == target {
        return true;
    }
    node.children.iter().any(|c| node_contains_pid(c, target))
}

fn collect_node_pids(node: &ProcessNodeDto, out: &mut Vec<u32>) {
    out.push(node.pid);
    for child in &node.children {
        collect_node_pids(child, out);
    }
}

fn is_generic_runtime_exe(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "node.exe"
            | "python.exe"
            | "python3.exe"
            | "bun.exe"
            | "deno.exe"
            | "uv.exe"
            | "wt.exe"
            | "conhost.exe"
    )
}

fn collect_app_exe_keys(app: &AppEntry) -> HashSet<String> {
    let mut keys = HashSet::new();
    let mut push = |p: &str| {
        let lower = p.to_ascii_lowercase();
        if lower.ends_with(".exe")
            && Path::new(p)
                .file_name()
                .and_then(|n| n.to_str())
                .is_none_or(|n| !is_generic_runtime_exe(&n.to_ascii_lowercase()))
        {
            keys.insert(path_compare_key(p));
        }
    };
    push(&app.entry_path);
    for prof in &app.profiles {
        push(&prof.exe_path);
    }
    for cand in &app.candidate_exes {
        push(cand);
    }
    if let Some(ref mcp) = app.mcp
        && let Some(ref exe) = mcp.standalone_exe
    {
        push(exe);
    }
    keys
}

fn collect_app_exe_names(app: &AppEntry) -> HashSet<String> {
    let mut names = HashSet::new();
    for key in collect_app_exe_keys(app) {
        if let Some(name) = Path::new(&key).file_name().and_then(|n| n.to_str()) {
            names.insert(name.to_ascii_lowercase());
        }
    }
    names
}

fn collect_target_exe_names(apps: &[AppEntry]) -> HashSet<String> {
    let mut out = HashSet::new();
    for app in apps {
        out.extend(collect_app_exe_names(app));
    }
    out
}

fn snapshot_diff_fingerprint(ov: &RuntimeOverviewSnapshot) -> String {
    let mut parts = Vec::with_capacity(ov.apps.len() + 2);
    parts.push(format!(
        "t:{}:{}:{}:{}",
        ov.running_app_count,
        ov.embedded_app_count,
        ov.total_process_count,
        ov.recent_events.first().map(|e| e.id).unwrap_or(0)
    ));
    for a in &ov.apps {
        // 内存按 MB 粒度比较防微小抖动导致高频无效推送
        let mem_mb = a.total_memory_bytes / (1024 * 1024);
        let cpu_bucket = (a.total_cpu_percent * 2.0).round() as i32;
        let root_pids: Vec<String> = a.roots.iter().map(|r| r.pid.to_string()).collect();
        parts.push(format!(
            "{}:{:?}:{}:{}:{}:{}",
            a.app_id,
            a.status,
            a.total_process_count,
            mem_mb,
            cpu_bucket,
            root_pids.join(",")
        ));
    }
    parts.join("|")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AppKind;

    #[test]
    fn matches_both_platform_and_external_instances_and_aggregates_trees() {
        let app = AppEntry {
            id: "app_tool".into(),
            name: "MyTool".into(),
            kind: AppKind::DesktopExe,
            root_path: r"C:\Tools\MyTool".into(),
            entry_path: r"C:\Tools\MyTool\MyTool.exe".into(),
            ..Default::default()
        };

        let raw = vec![
            RawProcessEntry { pid: 100, parent_pid: 1, name: "MyTool.exe".into() },
            RawProcessEntry { pid: 101, parent_pid: 100, name: "WebView2.exe".into() },
            RawProcessEntry { pid: 200, parent_pid: 5, name: "MyTool.exe".into() },
        ];
        let mut detailed = HashMap::new();
        detailed.insert(
            100,
            DetailedProcessSample {
                pid: 100,
                parent_pid: 1,
                name: "MyTool.exe".into(),
                exe_path: r"C:\Tools\MyTool\MyTool.exe".into(),
                exe_key: path_compare_key(r"C:\Tools\MyTool\MyTool.exe"),
                memory_bytes: 50 * 1024 * 1024,
                cpu_percent: 1.5,
                started_at: Some(1000),
                access_restricted: false,
            },
        );
        detailed.insert(
            101,
            DetailedProcessSample {
                pid: 101,
                parent_pid: 100,
                name: "WebView2.exe".into(),
                exe_path: r"C:\Program Files\WebView2.exe".into(),
                exe_key: path_compare_key(r"C:\Program Files\WebView2.exe"),
                memory_bytes: 80 * 1024 * 1024,
                cpu_percent: 2.0,
                started_at: Some(1002),
                access_restricted: false,
            },
        );
        detailed.insert(
            200,
            DetailedProcessSample {
                pid: 200,
                parent_pid: 5,
                name: "MyTool.exe".into(),
                exe_path: r"c:\tools\mytool\mytool.exe".into(),
                exe_key: path_compare_key(r"c:\tools\mytool\mytool.exe"),
                memory_bytes: 40 * 1024 * 1024,
                cpu_percent: 0.5,
                started_at: Some(900),
                access_restricted: false,
            },
        );

        let launched = vec![LaunchedInstance {
            pid: 100,
            app_id: "app_tool".into(),
            profile_id: "default".into(),
            profile_name: "默认".into(),
            exe_path: r"C:\Tools\MyTool\MyTool.exe".into(),
            started_at: 1000,
        }];

        let seq = AtomicU64::new(1);
        let mut prev = HashMap::new();
        prev.insert("app_tool".to_string(), HashSet::new());

        let (ov, events) = compute_runtime_snapshot(
            &[app],
            &launched,
            &HashMap::new(),
            &raw,
            &detailed,
            &HashMap::new(),
            &prev,
            &seq,
        );

        assert_eq!(ov.running_app_count, 1);
        assert_eq!(ov.total_process_count, 3);
        let snap = &ov.apps[0];
        assert_eq!(snap.status, RuntimeStatus::MultiInstance);
        assert_eq!(snap.instance_count, 2);
        assert!(snap.has_platform_instance);
        assert!(snap.has_external_instance);
        assert_eq!(snap.total_memory_bytes, 170 * 1024 * 1024);
        assert_eq!(snap.earliest_started_at, Some(900));
        assert_eq!(snap.roots.len(), 2);
        assert_eq!(snap.roots[0].children.len(), 1);
        assert_eq!(events.len(), 2);
        assert!(events.iter().any(|e| e.kind == "started"));
        assert!(events.iter().any(|e| e.kind == "external_detected"));
    }

    #[test]
    fn updates_poll_interval_dynamically_with_clamp() {
        let monitor = ProcessMonitor::new();
        assert_eq!(monitor.poll_interval_ms(), 1500);
        monitor.set_poll_interval_ms(200);
        assert_eq!(monitor.poll_interval_ms(), 800);
        monitor.set_poll_interval_ms(2500);
        assert_eq!(monitor.poll_interval_ms(), 2500);
        monitor.set_poll_interval_ms(99_999);
        assert_eq!(monitor.poll_interval_ms(), 5000);
    }
}
