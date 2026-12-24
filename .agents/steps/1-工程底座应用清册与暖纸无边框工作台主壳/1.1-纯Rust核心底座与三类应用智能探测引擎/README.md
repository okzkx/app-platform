---
schema: agy-steps/v1
kind: segment
id: "1.1"
step: 1
title: 纯Rust核心底座与三类应用智能探测引擎
status: completed
status_label: 收官
summary: 搭建 Tauri v2 + 纯 Rust 核心分层工程骨架、私有数据目录原子持久化清册、三类应用自动探测引擎与 Windows 图标缓存，为工作台主壳和后续运行/内嵌模块打好零耦合底座
plan_doc: ../施工计划：应用聚合平台总体架构与首期底座.md
---

# 1.1 纯 Rust 核心底座与三类应用智能探测引擎

> 状态：**✅ 收官（2026-12-24 已验收）** ｜ 上级：[步骤 1：工程底座、应用清册与暖纸无边框工作台主壳](../README.md)

## 计划

把工程目录、构建脚本、纯 Rust 业务层与 Tauri v2 薄壳的边界一次性立稳，并实现应用清册的原子持久化、三类应用的自动识别探测以及 Windows 应用图标缓存，确保后续每一步都在干净、可测的纯 Rust 核心上迭代。

### 打算怎么做

1. 初始化 Rust Workspace（纯 Rust 业务核心库 + `src-tauri` Tauri v2 薄壳）与 `ui/` React + TypeScript + Vite 前端骨架，固定独立 `devUrl` 端口与 `--strictPort`，落地基础架构边界检查（确保纯 Rust 核心零 `tauri::*` 依赖）。
2. 设计统一应用清册模型（支持 `source_exe` 源码 EXE、`tauri_mcp` 已接入 MCP 的 Tauri/插件、`tauri_source` 未接入 MCP 的 Tauri 源码、`desktop_exe` 普通软件四类标识、分组、置顶、启动方案与偏好设置），在 `%LOCALAPPDATA%\app-platform\` 下实现临时文件原子落盘与 `.bak` 损坏自愈。
3. 实现三类应用智能探测引擎：输入一个文件夹或 `.exe` 路径即可自动判断所属类型，优先识别带源码工程产物（如 `F:\okzkx\bevy` 命中 `target\release\ash_renderer.exe`）、识别含 `mcp_config.json` 或 `src-tauri/tauri.conf.json` 的 Tauri 应用、扫描普通目录并过滤卸载器/更新器等噪声可执行文件，并支持父目录批量扫描。
4. 实现 Windows PE 图标与版本信息提取（缓存为 PNG 存在应用私有缓存目录，按文件大小与修改时间复用），补齐全套纯 Rust 单元测试与边界测试。

### 明确不碰什么

- 本段不实现前端美化样式与无边框集成标题栏（归 `1.2`）。
- 不实现实际拉起进程、日志捕获或进程监控（分别归步骤 2 与步骤 3）。
- 绝不向用户被扫描的项目目录或软件安装目录写入任何私有文件。

## 结果

已于 2026-12-24 完成全部 4 个小步骤并通过整段回归：`app-platform` 纯 Rust 核心库零 Tauri 耦合，`check:arch`、`tsc --noEmit`、`vite build`、`cargo clippy --workspace --all-targets -- -D warnings`（零警告）与 `cargo test --workspace`（13 项单测全绿，实测准确识别 `F:\okzkx\bevy`、`C:\Program Files\Everything`、`projects-mgr`、`feishu-claude-app` 并提取缓存真实 Windows PE 图标与版本信息）全部通过。

## 任务与记录

| 编号 | 打算做什么 | 结果 | 记录 |
|---|---|---|---|
| 1.1.1 | 搭建 Rust Workspace（纯 Rust 核心库 + `src-tauri` 薄壳）与 `ui/` React/TypeScript/Vite 工程骨架，配齐端口锁定与架构零耦合检查 | 已完成：建立双成员 Cargo Workspace、Vite `1426` 锁定端口、暖纸墨蓝应用图标及 `check-arch.mjs` 自动架构红线校验 | `bb5680d` |
| 1.1.2 | 实现应用清册与偏好设置模型及 `%LOCALAPPDATA%\app-platform\` 原子落盘（含 `.bak` 恢复、路径去重与规范化越界拦截） | 已完成：落盘四态应用清册、启动方案、工作集、偏好模型与临时文件原子替换 + `.bak` 自愈和越界拦截 | `172d0cb` |
| 1.1.3 | 实现三类四态应用智能探测引擎与父目录批量扫描，实测准确区分 `F:\okzkx\bevy`、`C:\Program Files\Everything`、已接 MCP 的 Tauri/插件与未接 MCP 的 Tauri 源码 | 已完成：支持目录/`.exe`/`.lnk` 识别与父目录批量扫描，实测四类本机真实样本全部准确归类且只读无写入 | `4c2a292` |
| 1.1.4 | 实现 Windows `.exe` 图标与版本元数据提取缓存，暴露第一批 Tauri 薄命令并补齐纯 Rust 单测 | 已完成：提取并缓存 PNG 图标与 PE 版本元数据，落地 `AppPlatformService` 与首批 Tauri 薄转发命令，13 项单测全绿 | `9fa9011` |

## 详细材料

- [施工计划：应用聚合平台总体架构与首期底座](../施工计划：应用聚合平台总体架构与首期底座.md)
- [步骤 1 README](../README.md)
