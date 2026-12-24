//! 纯 Rust 原生 SEP-1865 MCP App 宿主引擎：
//! 解析 `mcp_config.json`、按需托管本地 stdio 服务、读取 `ui://` 单文件界面并并发转发 `tools/call`。

pub mod config;
pub mod manager;
pub mod session;

pub use config::{ResolvedMcpServerSpec, resolve_mcp_server_spec};
pub use manager::{McpEmbeddedSessionDto, McpHostManager, McpSessionSummaryDto};
pub use session::{DEFAULT_CALL_TIMEOUT, DEFAULT_HANDSHAKE_TIMEOUT, McpSession};
