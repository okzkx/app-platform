---
schema: agy-steps/v1
kind: segment
id: "4.2"
step: 4
title: 右侧Global风格内嵌画布主题同步与保活秒切
status: completed
status_label: 收官
summary: 在右侧工作区构建隔离 iframe 画布与 SEP-1865 postMessage 协议桥，实现暖纸/深色/羊皮纸主题变量实时透传、多内嵌应用隐藏保活秒切、顶部极简控制条，以及面向未接入源码 Tauri 应用的最小 MCP 接入指南与重检
---

# 4.2 右侧 Global 风格内嵌画布、主题同步与保活秒切

> 状态：**✅ 收官（2026-12-24 已完成验收）** ｜ 上级：[步骤 4：Tauri 应用右侧统一 MCP 内嵌引擎与接入规范](../README.md)

## 计划

把 `4.1` 跑通的纯 Rust MCP 宿主接到前端右侧工作区，真正呈现出「点左侧 `projects-mgr` / `agent-mgr` / `agy-scenes`，右侧瞬间就像 AGY Global 插件一样铺开完整可用界面，无缝跟随暖纸/深色主题且切来切去不重载」的顺滑体验，同时给尚未接入 MCP 的自有源码 Tauri 应用留好清晰的改造引导与一键重检入口。

### 打算怎么做

1. 实现右侧 `EmbeddedMcpHostView` 容器：将后端取回的 `ui://.../app.html` 注入隔离 `<iframe>`（支持安全 `srcdoc` 或本地专用回环/协议源，确保 CSP 与离线字体、相对脚本正常加载且绝不污染宿主样式）。
2. 实现 SEP-1865 `postMessage` 宿主协议桥：
   - 响应内嵌应用发来的 `ui/initialize`，返回 Global 模式上下文（`theme`、`styles.variables` 完整透传平台当前的 `--color-background-*` / `--color-text-*` / `--color-border-*` / `--color-text-info` 等暖纸/深色/羊皮纸色板变量以及字体变量）；
   - 将 `tools/call`、`resources/read` 透传给 Tauri 后端 `McpHostManager` 并按原 JSON-RPC ID 回传结果；
   - 平台切换主题（暖纸 ↔ 深色 ↔ 羊皮纸）时，立刻向全部存活的 `<iframe>` 广播 `ui/notifications/host-context-changed`，内嵌应用界面实时同步换肤；
   - 对 `ui/open-link` 等宿主通用请求做安全放行（只允许安全外链或本机定位）。
3. 实现多内嵌应用「按需挂载 + 隐藏保活 + 可配置 LRU 上限」机制：首次点击才拉起，切到左侧其他应用时仅隐藏当前画布而不卸载 `<iframe>` 与后端进程，再切回来毫秒级恢复滚动位置与输入状态；左侧卡片同步亮起墨蓝「右侧内嵌活跃」标识；顶沿放一条极薄可收起的控制条（刷新界面、重启 MCP 服务、停止内嵌释内存、查看进程与日志抽屉、另开原生独立窗口）。
4. 补齐自有源码 Tauri 接入闭环：沉淀清晰的《Tauri 源码应用接入 `app-platform` / AGY 统一 MCP 内嵌协议最小规范》（说明 `mcp_config.json`、`ui://.../app.html` 单文件打包与 `McpAppTransport` 最小检查项）；当用户选中尚未接入 MCP 的 Tauri 源码应用（如 `feishu-claude-app`）时，右侧指挥卡正常提供「独立启动 + 进程监控」，同时附带温和提示卡、一键打开接入清单与「已改造？重新检测」按钮，改完即刻升级为右侧零损内嵌。
5. 真机实测在 `app-platform.exe` 中同时聚合 `projects-mgr` 与 `agent-mgr`，验收点击秒显、业务操作、切换暖纸/深色实时联变、多应用保活秒切与 `WM_CLOSE` 关闭后子进程全部清空。

### 明确不碰什么

- 绝不擅自修改被聚合应用的源码，也绝不把平台外框样式泄露进内嵌 `<iframe>`。
- 不在本段引入任何 Windows 跨进程 HWND 原生窗口硬塞停靠逻辑。

## 结果

已在右侧工作区完整交付基于 SEP-1865 MCP App 协议的 AGY Global 风格原生直显画布、暖纸/深色/羊皮纸实时主题同步、多应用按需挂载隐藏保活与自有源码 Tauri 最小接入指南，并在真实 WebView2 桌面壳中彻底解决了两项真机坑（Tauri v2 CSP 脚本哈希拦截 `srcDoc` 与 `wry` WebView2 子帧 `__TAURI_INTERNALS__` 泄漏）：

1. **隔离域协议源与 SEP-1865 协议桥**：在 `src-tauri/src/lib.rs` 注册自定义隔离协议 `mcp-embed`（`http://mcp-embed.localhost/app/<appId>/<nonce>`），仅在内存响应流隔离 WebView2 注入的 `__TAURI_INTERNALS__` 而不触碰任何被聚合源码；前端 `ui/src/mcp/{hostContext.ts,protocolBridge.ts}` 完整承接 `ui/initialize`、`tools/call`、`resources/read`、`ui/open-link`、`com.google.antigravity/toggle-aux-pane` 与主题切换 `ui/notifications/host-context-changed` 广播。
2. **多应用保活秒切与极简顶沿控制条**：`EmbeddedMcpHostView` 按需懒启动并支持隐藏保活（切走不卸载 `<iframe>`，遵循偏好 `mcpKeepaliveLimit` LRU 上限），顶沿提供可收起控制条（刷新画布、重启服务、服务日志抽屉、另开独立窗、停止释内存）并与左侧栏墨蓝「右侧内嵌」态实时联动。
3. **自有源码 Tauri 最小接入闭环**：沉淀 [docs/tauri-mcp-embed-guide.md](../../../docs/tauri-mcp-embed-guide.md) 最小接入三件套，并在 `McpGuideModal.tsx` 中提供一键「已改造？立即重新检测」升级体验。
4. **真机与全量验收**：`npm run check:arch`、`npm run typecheck`、Vitest（3 套件 10 项）、`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace`（37/37）全绿；真机实跑 `app-platform.exe` 对真实 `Projects Mgr`（暖纸/深色，宿主 `agy`）与 `Agent Mgr`（暖纸/深色，`Skills 59 / Rules 40 / Docs 958` 实时在线且自动隐藏冗余主题/缩放按钮）截屏审图全部通过，`WM_CLOSE` 3 秒内 `ExitCode=0` 且 `0 leaked MCP procs`。

## 任务与记录

| 编号 | 打算做什么 | 结果 | 记录 |
|---|---|---|---|
| 4.2.1 | 实现右侧隔离 `<iframe>` 宿主容器与 SEP-1865 `postMessage` 协议桥（`ui/initialize`、`tools/call` 与错误兜底） | 已完成 | `6f02a81`：完成 `ui/src/mcp/{hostContext,protocolBridge}.ts` 与 `transport.ts` MCP 契约及 2 项协议桥单测 |
| 4.2.2 | 实现平台暖纸/深色/羊皮纸 CSS 变量与字体上下文实时同步，消除内嵌界面暗/亮错配 | 已完成 | `7640b4f`：完成 `EmbeddedMcpHostView.tsx` 与 `shell.css` 实时换肤广播、保活画布、顶沿控制条与服务日志抽屉 |
| 4.2.3 | 落地多内嵌应用按需挂载隐藏保活、顶沿极简控制条，以及面向未接入源码 Tauri 应用的最小 MCP 接入指南与一键重检 | 已完成 | `bb64c9f`：接入 `App.tsx` 常驻保活、侧栏内嵌态联动，新增 `docs/tauri-mcp-embed-guide.md` 与 `McpGuideModal.tsx` 及 2 项单测 |
| 4.2.4 | 实机聚合 `projects-mgr`、`agent-mgr` 等真实应用完成右侧直显、换肤联动、保活秒切截屏审图与 `WM_CLOSE` 子进程零残留验收 | 已完成 | `4f1624d`：落地 `mcp-embed` 隔离域协议源并屏蔽子帧 `__TAURI_INTERNALS__` 泄漏，实机审图 `Projects Mgr` 与 `Agent Mgr` 暖纸/深色及零残留全通 |

## 详细材料

- [步骤 4 README](../README.md)
- [4.1 纯 Rust 本地 MCP 应用宿主与生命周期托管](../4.1-纯Rust本地MCP应用宿主与生命周期托管/README.md)
