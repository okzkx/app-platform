---
schema: agy-steps/v1
kind: segment
id: "5.2"
step: 5
title: 托盘常驻性能压测增量构建与全流程真机终验
status: completed
status_label: 收官
summary: 补齐可选系统托盘常驻、多应用与多内嵌场景性能压测治理、内容指纹增量 Release 构建脚本、中文使用手册，并完成覆盖全部三类应用与统一 MCP 内嵌的真机截屏与 WM_CLOSE 闭环终验
---

# 5.2 托盘常驻、性能压测、增量构建与全流程真机终验

> 状态：**✅ 收官（2026-12-24 已完成终验）** ｜ 上级：[步骤 5：全局总览、工作集快捷启动与发布终验](../README.md)

## 计划

把平台打磨到可以长期日常托盘常驻、构建发布省心、各项边界都有真机实证的 v1.0 交付标准。

### 打算怎么做

1. 接入可选「关闭按钮最小化到系统托盘」设置（默认清晰可切，并在托盘右键菜单提供：显示主窗口、当前运行应用数、置顶常用应用一键启动与「彻底退出」），确保托盘退出与主窗 `WM_CLOSE` 共用同一套安全的 MCP 后台服务与进程回收链路。
2. 开展高负载性能治理与压测：模拟 20+ 已聚合应用、高频日志输出与多路保活 MCP 内嵌场景，校验后台进程轮询在空闲与后台降频态的 CPU 占用、环形日志内存上限、内嵌保活 LRU 淘汰机制以及窗口快速缩放下的响应流畅度。
3. 落地按内容指纹判断改动的一键增量 Release 构建脚本（参考 `projects-mgr` 的 `scripts/build-release.ps1` 思路，无源码改动秒级跳过重复编、Windows 占用文件优雅提示或安全避让），配套完整大白话中文 `README.md` 与应用图标打包配置。
4. 执行全流程 Release 真机终验：跑通 `npm run typecheck`、前端单测、`cargo clippy` 零警告、`cargo test --workspace` 与 Release 构建；实跑编译出的 `app-platform.exe` 逐一验证：① 聚合 `F:\okzkx\bevy` 直接拉起 `ash_renderer.exe` 并实时监控进程与日志；② 左侧点击 `projects-mgr` / `agent-mgr` 在右侧以统一 MCP 协议零损直显、随暖纸/深色实时换肤并保活秒切；③ 聚合 `C:\Program Files\Everything` 等普通无源码软件直启并执行托盘/窗口唤出、温和关闭与进程管控；④ 暖纸常规、`130%` 缩放最大化与深色三视角截屏目视复核无白边无裁切，发送 `WM_CLOSE` 3 秒内 `ExitCode=0` 干净退出且零子进程残留。

### 明确不碰什么

- 绝不向用户系统自动写入开机自启注册表（如需开机自启须由用户在设置页显式勾选确认）。
- 严禁将真机验收临时截图、编译产物或用户本机敏感清册提交进 Git 仓库。

## 结果

已按 v1.0 桌面交付标准完成系统托盘常驻、高负载性能与内存压测治理、SHA-256 内容指纹增量 Release 构建与全场景多视角 Release 真机闭环终验：

1. **可选系统托盘常驻（`5.2.1`）**：在 `src-tauri/src/lib.rs` 接入原生系统托盘与右键菜单（显示主窗口、实时运行计数、最多 5 个置顶应用快捷启动/切入内嵌、彻底退出），动态刷新运行态 Tooltip；关闭按钮严格遵循偏好 `minimizeToTray`（默认关闭退出、勾选隐入托盘降频），彻底退出与 `WM_CLOSE` 共用同一套 `cleanup_on_platform_exit` 安全回收链路。
2. **高负载压测与内存治理（`5.2.2`）**：新增 `tests/perf_stress_integration.rs` 3 项集成压测全部 `0.55s` 内通过（24 应用连续 8 轮全系统进程采集耗时稳定可控、15,000 条日志严格封顶 5,000 行不泄露、双真实 MCP 应用在 `keepalive_limit=1` 下自动 LRU 淘汰且退出后会话清零）。
3. **增量 Release 构建与中文手册（`5.2.3`）**：落地 `scripts/build-release.ps1`（SHA-256 内容指纹判改、未改源码秒级命中缓存跳过、锁定 `.exe` 安全同盘 `*.old.*` 更名避让）及 `package.json` `build:release` 快捷脚本，并编写完整中文 [README.md](../../../README.md)。
4. **Release 全场景真机终验（`5.2.4`）**：`npm run check:arch`、`npm run typecheck`、Vitest（4 套件 14 项）、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（41/41）全绿；`npm run build:release` 产出 `11.29 MB` Release 产物且二次运行秒级命中缓存；实跑 `target\release\app-platform.exe` 完成暖纸 100%、暖纸 130% 最大化、深色 100%、深色 `Projects Mgr` 右侧直显、暖纸 `Agent Mgr`（`Skills 59 / Rules 40 / Docs 958` 实时在线）右侧直显、应用总览与「日常研发联调」工作集全部视角目视审图（并就地修复 1320px 顶栏重叠并复核通过），每次 `WM_CLOSE` 均 3 秒内 `ExitCode=0` 且 `0 leaked MCP procs`。

## 任务与记录

| 编号 | 打算做什么 | 结果 | 记录 |
|---|---|---|---|
| 5.2.1 | 实现可选系统托盘常驻与右键快捷菜单（复用意图一致的安全退出与 MCP/进程回收链路） | 已完成 | `5ddeca8`：在 `src-tauri/src/lib.rs` 实现托盘图标、右键菜单、动态 Tooltip 与 `minimizeToTray` 分支 |
| 5.2.2 | 完成 20+ 应用并发监控、大日志缓冲与多路 MCP 内嵌 LRU 性能压测与内存治理 | 已完成 | `313c653`：新增 `tests/perf_stress_integration.rs` 3 项压测全部 `0.55s` 通过 |
| 5.2.3 | 落地内容指纹增量 Release 构建脚本、应用图标配置与完整大白话中文使用手册 | 已完成 | `2582a06`：落地 `scripts/build-release.ps1`、`package.json` 脚本与仓库根目录中文 `README.md` |
| 5.2.4 | 执行全仓自动化回归与覆盖三类应用、统一 MCP 内嵌、三视角审图及 `WM_CLOSE` 退出的 Release 真机终验 | 已完成 | `3760fac`：修复 1320px 顶栏防溢出，完成 11.29 MB Release 增量打包及多视角真机审图与零残留闭环终验 |

## 详细材料

- [步骤 5 README](../README.md)
- [5.1 应用总览、工作集批量启停与全局秒搜启动器](../5.1-应用总览工作集批量启停与全局秒搜启动器/README.md)
