---
schema: agy-steps/v1
kind: segment
id: "2.1"
step: 2
title: 带源码应用深度聚合与多目标构建联动
status: completed
status_label: 收官
summary: 增强 Cargo/CMake 等源码工程的可执行目标自动发现（标杆验证 F:\okzkx\bevy -> target\release\ash_renderer.exe），支持多套启动方案配置、源码新鲜度提示与按需一键编译
---

# 2.1 带源码应用深度聚合与多目标构建联动

> 状态：**✅ 收官（2026-12-24 已验收）** ｜ 上级：[步骤 2：源码 EXE 与普通桌面应用聚合及日志指挥卡](../README.md)

## 计划

把「聚合一个带源码的文件夹，就能直接点开里面编译好的 `.exe`」这条核心链路打磨得既智能又可控，以用户点名的 `F:\okzkx\bevy` → `F:\okzkx\bevy\target\release\ash_renderer.exe` 作为首号真实回归样例。

### 打算怎么做

1. 在纯 Rust 探测引擎中细化源码构建产物发现器：解析 `Cargo.toml`（含 Workspace 成员与二进制目标名）、`CMakeLists.txt` 等特征，优先扫描 `target\release\*.exe`、`target\debug\*.exe`、`build\Release\*.exe` 等常见输出目录，自动排除 `build-script-*`、测试产物与临时辅助程序，并允许用户一键重扫或手动指定目标路径。
2. 落地每个源码应用的多套「启动方案」（Launch Profiles）：支持命名多个方案（如 `Release 默认`、`调试日志模式`）、自定义命令行参数、默认工作目录（默认项目根或 `.exe` 所在目录可选）与附加环境变量，并支持在启动前校验 `.exe` 是否存在。
3. 落地轻量的「源码新鲜度检查」与「按需构建联动」：通过快速比较关键源码目录最新修改时间与目标 `.exe` 修改时间，在代码较新时于卡片上给出温和提示（绝不擅自自动编译）；用户可自行配置构建命令（如 `cargo build --release -p ash_renderer`），点击后通过后台子进程执行并实时回显编译输出，支持整树取消。
4. 补齐针对 `F:\okzkx\bevy` 真实目录结构与模拟临时工程的自动化单元测试，实机验证在界面导入 `F:\okzkx\bevy` 后一键打开 `ash_renderer.exe`。

### 明确不碰什么

- 不在本段做完整 IDE 代码编辑或调试器断点附加。
- 绝不在后台静默触发任何编译命令，也不修改目标源码仓库的任意文件。

## 结果

已于 2026-12-24 完成全部 4 个小步骤并通过回归：深化了 Cargo Workspace / CMake / .NET / Electron 多目标发现与源码新鲜度对比，落地多套启动方案、纯 Rust 安全启动器、5000 行环形缓冲日志与按需可取消后台构建器；`cargo test --workspace` 21 项全绿（含 `F:\okzkx\bevy` 真实聚合、新鲜度检测与一键拉起 `ash_renderer.exe` 实测），`cargo clippy` 零警告。

## 任务与记录

| 编号 | 打算做什么 | 结果 | 记录 |
|---|---|---|---|
| 2.1.1 | 深化源码工程多目标发现器（Cargo Workspace / CMake 等），过滤测试与构建脚本产物，精准命中 `F:\okzkx\bevy\target\release\ash_renderer.exe` | 已完成：扩展 Release/Debug 多目录发现、过滤 `build-script` 与 16 位测试哈希并落地源码新鲜度检测 | `4583249` |
| 2.1.2 | 实现源码应用多套启动方案模型与编辑表单（目标 EXE、参数、工作目录、环境变量）及纯 Rust 安全启动执行器 | 已完成：落地多方案增删切换、安全启动器、5000 行环形日志缓冲与 `ap://log-line` 事件推送 | `8e03f5f` |
| 2.1.3 | 实现轻量源码新鲜度提示与按需用户触发的后台编译执行器（`CREATE_NO_WINDOW` + 可取消 + 实时输出） | 已完成：落地防重入后台构建器（Windows 防黑窗 + `taskkill /T /F` 整树取消 + 编译日志流） | `ffeaee6` |
| 2.1.4 | 补齐真实与临时工程单测，实机验证聚合 `F:\okzkx\bevy` 后一键启动 `ash_renderer.exe` | 已完成：补齐模拟多方案与真实 `F:\okzkx\bevy` 聚合拉起 `ash_renderer.exe` 集成实测，21/21 全绿 | `e1249f3` |

## 详细材料

- [步骤 2 README](../README.md)
- [步骤 1 总体施工计划](../../1-工程底座应用清册与暖纸无边框工作台主壳/施工计划：应用聚合平台总体架构与首期底座.md)
