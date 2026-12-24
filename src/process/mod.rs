//! 跨启动源实时进程监控与全生命周期窗口/进程树管控模块。

pub mod monitor;
pub mod snapshot;
pub mod window_ctrl;

pub use monitor::{ProcessMonitor, RuntimeEventCallback, WindowTitleProvider};
pub use window_ctrl::{
    FoundWindow, collect_window_titles_for_pids, enumerate_main_windows_for_pids,
    focus_and_restore_window, post_wm_close,
};
