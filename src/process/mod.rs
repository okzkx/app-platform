//! 跨启动源实时进程监控与全生命周期窗口/进程树管控模块。

pub mod monitor;
pub mod snapshot;

pub use monitor::{ProcessMonitor, RuntimeEventCallback, WindowTitleProvider};
