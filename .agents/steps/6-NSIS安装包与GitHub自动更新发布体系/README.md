---
schema: agy-steps/v1
kind: step
id: 6
title: NSIS安装包与GitHub自动更新发布体系
milestone: M6
status: completed
status_label: 全段收官
summary: 按照 Tauri 桌面规范落地简体中文与双模式 NSIS 安装包、配套纯 Rust 无头 CLI、参考 Argus 的多线路断点续传与 SHA-256 校验自动更新引擎、状态栏/设置中心/更新详情对话框/右下角提示与托盘联动界面，以及自动化发版流水线并完成首个 GitHub Release 发布与真机闭环验收
updated_at: "2026-12-30"
docs:
  plans:
    - title: 施工计划：NSIS安装包与GitHub自动更新发布体系
      path: 施工计划：NSIS安装包与GitHub自动更新发布体系.md
---

# 步骤 6：NSIS 安装包与 GitHub 自动更新发布体系

> 状态：**✅ 全段收官**（2026-12-30 全段收官）｜ 对应[执行路线图](../学习目标实现步骤.md)

完成步骤 1～5 后，`app-platform` 已经具备稳定的本地应用聚合、进程管控、MCP 右侧内嵌与三主题暖纸桌面体验。本步骤聚焦**正式分发与持续更新闭环**：按个人 Tauri 桌面规范打磨 Windows NSIS 中文双模式安装包与配套无头 CLI，参考 `Ray-lea/Argus` 的成熟更新架构落地应用内自动发现、后台断点续传下载、SHA-256 校验与一键安全升级体验，并打通 GitHub Release 自动化流水线与首个正式版本（`v0.2.0`）发布。

## 计划

### 为什么要做这一步

1. **让软件具备开箱即用的正规安装包交付形态**：当前工程仅停留在本地 `target/release/app-platform.exe` 裸执行文件，缺少按 `/tauri` 规范配置的简体中文双模式（`both`：支持当前用户与所有用户系统目录）Windows NSIS 安装包，也没有同步发布到 GitHub Releases 的标准化发版流程。
2. **省掉手动去网页找包下载替换的麻烦（参考 Argus 标杆体验）**：参考 `Ray-lea/Argus` 的更新交互设计，让用户打开 `app-platform` 就能在后台自动发现新版本、查看结构化中文更新日志、按直连或加速代理断点续传下载并通过 SHA-256 完整性校验，随后一键触发安装更新并安全处理 UAC 取消。
3. **补齐 `/tauri` 规范中的纯 Rust 无头 CLI 工具**：让终端自动化、无头测试与外部 AI Agent 可以直接调用无头 CLI 做自检与更新检查，而无需弹出 GUI 窗口。

### 总体打算怎么干

1. **NSIS 安装包规范化、无头 CLI 与纯 Rust 自动更新引擎（`6.1`）**：完善 `tauri.conf.json` 的 NSIS 中文 `both` 安装模式与架构守卫检查；新增零 `tauri::*` 耦合的 `app-platform-cli` 无头工具；在纯 Rust 核心层实现 `src/updater/` 模块，覆盖稳定/测试通道、GitHub 直连与加速代理多线路切换、私有仓库鉴权兼容（本地令牌/环境变量/本机 `gh` 静默回退，绝不泄露明文）、Range 断点续传、SHA-256 完整性复验、跨重启缓存持久化、安装版/便携版识别与 UAC 取消零重复弹窗的 `ShellExecuteExW` 安装拉起。
2. **Argus 风格自动更新界面与全链路微动效（`6.2`）**：落地双态弹入弹出 `usePresence` / `useRetainedValue` 动效底座；在设置面板新增独立「应用更新」分类（当前版本、状态与进度、自动检查/后台下载/提醒/更新后显示内容开关、稳定/测试通道、直连/代理线路与自定义代理校验、可选私有仓库令牌管理），绝不把低频配置塞进顶栏；在底部状态栏加入版本与更新进度/安装徽章及右键「此版本不再提醒」自定义菜单；新增 Argus 风格「更新详情与更新日志」对话框、右下角轻量提醒卡、托盘更新提示与 `Ctrl+K` 命令入口。
3. **发版流水线、NSIS 真机终验与 GitHub 首次 Release 发布（`6.3`）**：编写版本同步与清单生成脚本（生成 `latest.json`/`beta.json` 与 `SHA256SUMS.txt`）、补齐 `CHANGELOG.md` 与 `.github/workflows/release.yml` 自动发版工作流；将版本号升至 `0.2.0`，构建正式 NSIS 安装包与便携版执行文件并完成静默安装/卸载冒烟测试及多视角高 DPI 真机截屏与 `WM_CLOSE` 终验；推送主干与标签并正式发布首个 GitHub Release `v0.2.0` 到 `okzkx/app-platform`，实测 CLI 与应用对真实远端 Release 的连通发现与下载校验闭环。

### 明确不碰什么（红线）

- 绝不擅自修改 GitHub 仓库 `okzkx/app-platform` 的私有/公开可见性（更新引擎同时兼容公开仓库直连/代理与私有仓库安全鉴权）。
- 绝不在任何日志、控制台输出、偏好文件或前端明文回显中暴露 GitHub Token 或凭据。
- 绝不向被聚合源码目录或软件安装目录写入私有状态；安装包测试与下载缓存严格隔离在 `%LOCALAPPDATA%\app-platform\` 或 `%TEMP%` 临时目录，验完即删，绝不把安装包或临时截图提交进 Git。
- 严禁在用户取消 UAC 管理员提权时二次回退弹出交互式安装器造成重复弹窗。

## 结果

步骤 6 三个分段（`6.1`、`6.2`、`6.3`）全部收官并通过全仓质量门禁与多视角真机实测，正式打通了「`/tauri` 规范简体中文双模式 NSIS 安装包 → 应用内 Argus 风格自动更新与断点续传下载 → 项目级 `/release` Skill 一键打包与项目令牌发布 GitHub Release」完整闭环：

1. **NSIS 简体中文双模式安装包与纯 Rust 无头 CLI（`6.1` / `cb70d48`）**：在 `src-tauri/tauri.conf.json` 落地 `installMode: "both"`（支持安装时选择当前用户或所有用户系统目录）与 `languages: ["SimpChinese", "English"]`，接入 `scripts/check-arch.mjs` 架构守护；新增纯 Rust 零 `tauri::*` 耦合无头工具 `app-platform-cli.exe` 与 `src/updater/` 自动更新引擎（稳定/测试双通道、GitHub 直连与加速代理多线路、私有仓库安全鉴权、HTTP `Range`/`If-Range` 断点续传、SHA-256 校验、跨重启缓存、安装/便携识别及 UAC 取消零重复弹窗的 `ShellExecuteExW` 拉起），完成 12 项薄命令转发、实时事件与托盘更新入口。
2. **Argus 风格自动更新界面与双态微动效（`6.2` / `119b90f`）**：落地 `usePresence` / `useRetainedValue` 双态进出场过渡与 `prefers-reduced-motion` 降级；在设置面板新增「应用更新」分组（保持无边框顶栏清爽），底部状态栏集成版本号/下载进度/安装强调徽章与自定义右键「此版本不再提醒」，新增 Argus 风格多版本折叠 Markdown 更新详情对话框、右下角轻量提示卡与 `Ctrl+K` 快捷命令，完成内置浏览器暖纸/深色/浅白三主题验修。
3. **项目级发版 Skill、自动化打包流水线与 `v0.2.0` 终验（`6.3` / `1572528`）**：新增项目级 `/release` 发版 Skill（`.agents/skills/release/SKILL.md`）、项目令牌模板（`.env.release.example`）、`CHANGELOG.md`、`scripts/release.mjs`、`scripts/build-installer.ps1`、`scripts/publish-release.ps1` 与 `.github/workflows/release.yml`；升级至 `0.2.0` 并构建验证 `app-platform_0.2.0_x64-setup.exe`（`3.71 MiB`）、便携版（`14.47 MiB`）、无头 CLI（`3.17 MiB`）、`latest.json` 与 `SHA256SUMS.txt`；完成隔离目录静默安装/版本自检/卸载注册表与干净卸载冒烟、全仓 39 项前端单测 + 84 项 Rust 测试 + `clippy` 零警告，以及 8 视角真机高 DPI 审图与 `WM_CLOSE` 零残留终验。

## 施工顺序

| 段 | 文件夹 | 计划做什么 | 实际结果 | 状态 |
|---|---|---|---|---|
| 6.1 | [6.1-NSIS规范安装包与纯Rust自动更新引擎](6.1-NSIS规范安装包与纯Rust自动更新引擎/README.md) | 落地 `/tauri` 规范 NSIS 中文双模式配置、无头 CLI 与参考 Argus 的纯 Rust 多线路断点续传自动更新引擎及 Tauri 命令桥接 | 已收官：NSIS 中文双模式配置、纯 Rust 无头 CLI、多源断点续传/SHA-256/UAC 容错更新引擎与 81 项 Rust 测试全绿 | ✅ 收官 |
| 6.2 | [6.2-Argus风格自动更新界面与全链路微动效](6.2-Argus风格自动更新界面与全链路微动效/README.md) | 落地设置中心「应用更新」分组、状态栏版本/进度/安装徽章与右键不再提醒、更新详情对话框、右下角提醒卡与双态过渡动效 | 已收官：设置面板「应用更新」分组、状态栏徽章与右键不再提醒、Argus 更新详情对话框、右下角提示卡及三主题内置浏览器视觉验修与 39 项前端单测全绿 | ✅ 收官 |
| 6.3 | [6.3-发版流水线NSIS真机终验与GitHub首次Release发布](6.3-发版流水线NSIS真机终验与GitHub首次Release发布/README.md) | 补齐项目级 `/release` 发版 Skill、打包/发布脚本与 CI 工作流，构建并冒烟验收 `v0.2.0` NSIS 安装包，完成真机审图并发布首个 GitHub Release | 已收官：项目级 `/release` Skill 与全套脚本落地，`0.2.0` NSIS 中文双模式包构建与静默安装卸载冒烟、全仓门禁及 8 视角真机高 DPI 审图与 `WM_CLOSE` 全通 | ✅ 收官 |

## 详细材料

- [施工计划：NSIS安装包与GitHub自动更新发布体系](施工计划：NSIS安装包与GitHub自动更新发布体系.md)
- [6.1 NSIS 规范安装包与纯 Rust 自动更新引擎](6.1-NSIS规范安装包与纯Rust自动更新引擎/README.md)
- [6.2 Argus 风格自动更新界面与全链路微动效](6.2-Argus风格自动更新界面与全链路微动效/README.md)
- [6.3 发版流水线、NSIS 真机终验与 GitHub 首次 Release 发布](6.3-发版流水线NSIS真机终验与GitHub首次Release发布/README.md)
- [执行路线图](../学习目标实现步骤.md)
