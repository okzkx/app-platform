---
schema: agy-steps/v1
kind: segment
id: "4.2"
step: 4
title: 右侧Global风格内嵌画布主题同步与保活秒切
status: planned
status_label: 待开工
summary: 在右侧工作区构建隔离 iframe 画布与 SEP-1865 postMessage 协议桥，实现暖纸/深色/羊皮纸主题变量实时透传、多内嵌应用隐藏保活秒切、顶部极简控制条，以及面向未接入源码 Tauri 应用的最小 MCP 接入指南与重检
---

# 4.2 右侧 Global 风格内嵌画布、主题同步与保活秒切

> 状态：**⬜ 待开工（2026-12-24 已立案）** ｜ 上级：[步骤 4：Tauri 应用右侧统一 MCP 内嵌引擎与接入规范](../README.md)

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

尚未开工（2026-12-24 已立案）。

## 任务与记录

| 编号 | 打算做什么 | 结果 | 记录 |
|---|---|---|---|
| 4.2.1 | 实现右侧隔离 `<iframe>` 宿主容器与 SEP-1865 `postMessage` 协议桥（`ui/initialize`、`tools/call` 与错误兜底） | 尚未开工 | 待开工 |
| 4.2.2 | 实现平台暖纸/深色/羊皮纸 CSS 变量与字体上下文实时同步，消除内嵌界面暗/亮错配 | 尚未开工 | 待开工 |
| 4.2.3 | 落地多内嵌应用按需挂载隐藏保活、顶沿极简控制条，以及面向未接入源码 Tauri 应用的最小 MCP 接入指南与一键重检 | 尚未开工 | 待开工 |
| 4.2.4 | 实机聚合 `projects-mgr`、`agent-mgr` 等真实应用完成右侧直显、换肤联动、保活秒切截屏审图与 `WM_CLOSE` 子进程零残留验收 | 尚未开工 | 待开工 |

## 详细材料

- [步骤 4 README](../README.md)
- [4.1 纯 Rust 本地 MCP 应用宿主与生命周期托管](../4.1-纯Rust本地MCP应用宿主与生命周期托管/README.md)
