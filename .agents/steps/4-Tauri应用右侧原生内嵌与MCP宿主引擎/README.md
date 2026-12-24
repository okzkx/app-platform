---
schema: agy-steps/v1
kind: step
id: 4
title: Tauri应用右侧统一MCP内嵌引擎与接入规范
milestone: M4
status: completed
status_label: 全段收官
summary: 落地全平台唯一且统一的 Tauri 右侧直显机制：在纯 Rust 核心原生实现 SEP-1865 MCP App 宿主，让本机双宿 Tauri 与本地 MCP 插件左侧一点右侧零损直显、同步主题与保活秒切，并为自有源码 Tauri 提供最小接入规范与一键重检
updated_at: "2026-12-24"
---

# 步骤 4：Tauri 应用右侧统一 MCP 内嵌引擎与接入规范

> 状态：**✅ 全段收官（2026-12-24 已全段收官合入 main）** ｜ 对应[执行路线图](../学习目标实现步骤.md)

实现平台最核心的亮点体验——**「左侧点击一个 Tauri 应用，右侧直接显示应用打开后的完整内容，就像 Antigravity 里的 Global 插件」**。本步骤统一收口为单一标准协议——**原生 SEP-1865 MCP App 宿主**，既能让本机已有的 8 个主力双宿 Tauri / MCP 应用（`projects-mgr`、`agent-mgr`、`agy-scenes`、`dsh_dashboard`、`agy-art-studio`、`agy-steps`、`agy-git`、`agy-files`）开箱零损直显，也为自有源码纯 Tauri 应用（如 `feishu-claude-app`）沉淀清晰的最小 MCP 接入规范与检测引导，改一次同时通吃 `app-platform` 与 Antigravity。

## 计划

### 为什么要做这一步

1. **为什么统一收口成单轨 MCP App 协议**：普通 Tauri 应用前端通过 `invoke()` 直连自己进程的 Rust 命令，无法直接把页面放进宿主 `<iframe>`；相比用 Windows API 硬塞外部 `.exe` 窗口（容易双顶栏套娃、拖影、弹窗穿帮、焦点/中文输入法打架且每个窗口吃掉 150～300 MB 内存），**统一走 SEP-1865 MCP App 协议**可共享单个 WebView2 进程、子应用自动隐藏自身 `— □ ×` 与手动主题开关、无缝跟随平台暖纸/深色/羊皮纸配色与原生缩放，彻底达到 AGY Global 插件级别的顺滑与克制。
2. **自有源码应用按同一标准配合改造，一改两用**：本机现有 8 个主力工具已原生支持该协议；其他有源码的纯 Tauri 工具在未改造前可先作为独立桌面软件启动 + 实时进程管控，后续只要按平台提供的最小 MCP 接入清单补上一层薄壳 `mcp_config.json` + 单文件 UI，就能立即在 `app-platform` 右侧直显并同步兼容 Antigravity。

### 总体打算怎么干

1. **纯 Rust 本地 MCP 应用宿主与生命周期托管（`4.1`）**：实现通用 SEP-1865 stdio MCP 客户端管理器，自动解析应用目录的 `mcp_config.json` 与 `plugin.json`（正确替换 `${PLUGIN_ROOT}` / `${PLUGIN_DATA}` 并按应用隔离持久化数据目录，兼容直启 `*-mcp.exe` 和 `node launch-mcp.mjs` 两种入口），实现懒启动、`initialize`、`resources/list` + `resources/read`（拿取 `ui://.../app.html`）与高并发 `tools/call` JSON-RPC 往返、超时保护、异常崩溃检测与安全关停，并将后端子进程 PID 与 `stderr` 日志无缝接入步骤 3 进程监控。
2. **右侧 Global 风格内嵌画布、主题同步、保活秒切与接入指南（`4.2`）**：在右侧工作区实现隔离 `<iframe>` 宿主画布和 SEP-1865 `postMessage` 桥接器（响应 `ui/initialize`、转发 `tools/call`、监听主题切换实时推送 `ui/notifications/host-context-changed` 下发 `--color-*` 与字体变量）；落地多内嵌应用「按需挂载 + 隐藏保活」秒切与顶沿极简控制条（刷新、重启服务、停止释内存、进程日志抽屉、另开原生独立窗）；同步沉淀《Tauri 源码应用接入 MCP 右侧内嵌最小规范》，并在选中未接入 MCP 的 Tauri 源码应用时于指挥卡提供「查看接入清单 / 一键重新检测」入口。

### 明确不碰什么（红线）

- 坚持单一 SEP-1865 MCP App 协议标准，绝不引入复杂的 Windows 跨进程 HWND 窗口强塞逻辑（无源码外部程序停靠留存[外置拓展需求](../外置拓展需求/外置拓展需求.md) `#3`）。
- 绝不擅自修改任何被聚合应用的源码或配置；每个内嵌 MCP 服务的 `${PLUGIN_DATA}` 使用清晰隔离目录，不破坏用户既有 AGY 插件状态。

## 结果

步骤 4 两段（`4.1` 与 `4.2`）已全部收官验收，全平台统一的单轨 SEP-1865 MCP App 右侧原生直显引擎完整闭环：

- **`4.1` 纯 Rust SEP-1865 MCP 宿主引擎**：完整解析 `mcp_config.json`/`plugin.json`（兼容原生 Rust `*-mcp.exe` 与 `node launch-mcp.mjs` 两类入口），支持按需懒启动、并发 `tools/call` / `resources/read` 多路复用、LRU 保活淘汰与平台退出零残留清理，真机集成测试跑通真实 `Projects Mgr` 与 `Agent Mgr` 全部协议链路。
- **`4.2` 右侧隔离域直显画布与换肤联动**：在 Tauri 壳注册独立 `mcp-embed` 自定义协议源并在内存响应流隔离 WebView2 子帧 `__TAURI_INTERNALS__` 泄漏，右侧画布完整呈现 AGY Global 风格的 `Projects Mgr`（暖纸/深色，宿主 `agy`）与 `Agent Mgr`（暖纸/深色，`Skills 59 / Rules 40 / Docs 958` 实时在线，自动隐藏冗余主题与缩放按钮），同时沉淀《Tauri 源码应用接入 MCP 右侧直显最小规范》与弹窗一键重检入口。
- **整步回归**：`npm run check:arch`、`npm run typecheck`、Vitest（10/10）、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（37/37）与真实双应用双主题截屏及 `WM_CLOSE`（`ExitCode=0`, `0 leaked MCP procs`）全部通过。

## 施工顺序

| 段 | 文件夹 | 计划做什么 | 实际结果 | 状态 |
|---|---|---|---|---|
| 4.1 | [4.1-纯Rust本地MCP应用宿主与生命周期托管](4.1-纯Rust本地MCP应用宿主与生命周期托管/README.md) | 在纯 Rust 核心实现通用 SEP-1865 stdio MCP 客户端、多应用子进程托管、资源读取与并发 `tools/call` 转发 | 已收官：纯 Rust MCP 宿主引擎落地，真实 `projects-mgr`/`agent-mgr` 握手、工具调用、LRU 淘汰与零残留全通（37/37） | ✅ 收官 |
| 4.2 | [4.2-右侧Global风格内嵌画布主题同步与保活秒切](4.2-右侧Global风格内嵌画布主题同步与保活秒切/README.md) | 落地右侧隔离 `<iframe>` 宿主桥、暖纸/深色主题变量实时同步、多应用隐藏保活秒切、顶部控制条及自有源码 Tauri 最小接入指南并实机验收 | 已收官：`mcp-embed` 隔离域直显 `Projects Mgr`/`Agent Mgr` 暖纸与深色实机审图及零残留全通 | ✅ 收官 |

## 详细材料

- [4.1 纯 Rust 本地 MCP 应用宿主与生命周期托管](4.1-纯Rust本地MCP应用宿主与生命周期托管/README.md)
- [4.2 右侧 Global 风格内嵌画布、主题同步与保活秒切](4.2-右侧Global风格内嵌画布主题同步与保活秒切/README.md)
- [执行路线图](../学习目标实现步骤.md)
