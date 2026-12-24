---
schema: agy-steps/v1
kind: segment
id: "4.1"
step: 4
title: 纯Rust本地MCP应用宿主与生命周期托管
status: completed
status_label: 收官
summary: 在纯 Rust 核心实现原生 SEP-1865 stdio MCP 宿主，支持解析 mcp_config.json（直启纯 Rust 二进制与 Node 入口）、懒启动托管子进程、拉取 ui:// 单文件界面与并发转发 tools/call
---

# 4.1 纯 Rust 本地 MCP 应用宿主与生命周期托管

> 状态：**✅ 收官（2026-12-24 已验收）** ｜ 上级：[步骤 4：Tauri 应用右侧统一 MCP 内嵌引擎与接入规范](../README.md)

## 计划

把 Antigravity 宿主背后负责「拉起本地 MCP 插件后端、拿到单文件界面 HTML、转发所有业务调用」的这套核心引擎，干净、零依赖地写进 `app-platform` 的纯 Rust 内核里，让所有带 `mcp_config.json` 的 Tauri 应用和本地 MCP 插件都能开箱即用。

### 打算怎么做

1. 实现 `mcp_config.json` 与 `plugin.json` 解析器：自动识别相对路径可执行文件（如 `./target/release/projects-mgr-mcp.exe`、`./target/release/dsh-dashboard-cli.exe`）与 `node` 包装脚本（如 `agent-mgr`、`agy-scenes`），自动展开 `${PLUGIN_ROOT}` 与 `${PLUGIN_DATA}` 占位符，并把启动工作目录设为插件根，Windows 启动一律附加 `CREATE_NO_WINDOW` 防闪黑窗。
2. 实现基于 stdio JSON-RPC 2.0（兼容换行分隔 JSON 与 `Content-Length` 帧头）的纯 Rust `McpSession` 异步客户端：支持按请求 ID 多路复用并发 `tools/call`、可配置调用超时、启动阶段自动完成 `initialize` + `notifications/initialized` + `resources/list`/`resources/read` 定位并缓存 `ui://.../app.html`。
3. 实现多应用 `McpHostManager` 生命周期管理：首次点击应用时按需懒启动，并把拉起的 MCP 子进程 PID 和 `stderr` 日志无缝接入步骤 3 的统一进程监控与日志缓冲；支持按应用单独重启、停止（先关 stdin 温和退出，超时后整树清理），并监听意外崩溃推送「后端已退出，点击重连」状态。
4. 编写端到端 Rust 集成测试：不仅用轻量模拟 stdio 服务测通并发、超时与崩溃自愈，还以只读方式实测对接本机真实 `F:\okzkx\projects-mgr\target\release\projects-mgr-mcp.exe` 跑通握手、拉取 `ui://projects-mgr/app.html` 与只读工具调用。

### 明确不碰什么

- 本段只完成纯 Rust MCP 宿主协议与子进程管理，不写前端 `<iframe>` 渲染与主题桥接（归 `4.2`）。
- 绝不向内嵌 MCP 插件暴露宿主特权系统接口；调用任何敏感工具前保持原应用的确认逻辑。

## 结果

已于 2026-12-24 完成全部 4 个小步骤并通过端到端实测：在纯 Rust 内核落地 `mcp_config.json`/`plugin.json` 解析（隔离 `${PLUGIN_DATA}`）、兼容换行与 `Content-Length` 的多路并发 stdio `McpSession`、支持 LRU 淘汰与崩溃重建的多应用 `McpHostManager`（无缝接入步骤 3 进程监控与 `stderr` 日志）；`cargo test --workspace` 37/37 全绿（0.86s 跑通本机真实 `projects-mgr-mcp.exe` 与 `agent-mgr` Node 包装脚本握手、拉取 `ui://`、只读 `tools/call` 与零残留关停），`cargo clippy` 零警告。

## 任务与记录

| 编号 | 打算做什么 | 结果 | 记录 |
|---|---|---|---|
| 4.1.1 | 实现 `mcp_config.json`/`plugin.json` 解析器（支持 `${PLUGIN_ROOT}`/`${PLUGIN_DATA}` 与直启二进制/Node 双入口） | 已完成：解析直启相对路径二进制与 Node 包装脚本并按应用隔离 MCP 数据目录 | `b9af612` |
| 4.1.2 | 实现纯 Rust 异步 stdio JSON-RPC 2.0 `McpSession`（握手、多路并发 `tools/call`、读取 `ui://` 单文件资源与超时控制） | 已完成：兼容双帧格式、按 ID 多路并发分发、超时保护、stderr 汇入环形日志与优雅关停 | `66c6443` |
| 4.1.3 | 实现多应用 `McpHostManager` 懒启动、崩溃检测、一键重启/安全停止，并与步骤 3 进程监控和 `stderr` 日志打通 | 已完成：落地多会话懒启动、LRU 淘汰、崩溃重建、PID 接入监控与平台退出全清 | `4fb0f1f` |
| 4.1.4 | 补齐模拟与本机真实 `projects-mgr-mcp.exe` 只读端到端集成测试，确认退出后零子进程残留 | 已完成：实测通过真实 `projects-mgr-mcp.exe`、`agent-mgr` 与 LRU 淘汰测试，零残留（37/37 全绿） | `eabbb02` |

## 详细材料

- [步骤 4 README](../README.md)
- [4.2 右侧 Global 风格内嵌画布、主题同步与保活秒切](../4.2-右侧Global风格内嵌画布主题同步与保活秒切/README.md)
