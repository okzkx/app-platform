---
schema: agy-steps/v1
kind: segment
id: "6.2"
step: 6
title: Argus风格自动更新界面与全链路微动效
status: completed
status_label: 收官
summary: 在前端落地双态进出场动效底座、设置中心「应用更新」分组、状态栏版本与更新进度/安装徽章及右键不再提醒菜单、Argus 风格更新详情对话框、右下角轻量提示卡与 Ctrl+K 入口，为 6.3 真机审图与正式发布提供完整交互体验；本段不执行发版与打标
---

# 6.2 Argus 风格自动更新界面与全链路微动效

> 状态：**✅ 收官**（2026-12-30 收官）｜ 上级：[步骤 6：NSIS 安装包与 GitHub 自动更新发布体系](../README.md)

## 计划

本段在保持无边框顶栏清爽不堆砌低频控件的前提下，参考 `Ray-lea/Argus` 落地完整的界面自动更新体验：所有更新开关、通道、线路、代理与私有令牌设置集中放进设置面板「应用更新」分类；底部状态栏展示版本号、下载进度胶囊、新版本/安装徽章及自定义右键「此版本不再提醒」；点击可打开带多版本折叠 Markdown 更新日志、SHA-256 校验标识与一键更新的详情对话框；发现新版本或下载就绪时在右下角克制弹出提示卡，并全面落地符合 `/tauri` 规范的双态过渡与 `prefers-reduced-motion` 降级。本段不执行发版与推送。

## 结果

已按 `/tauri` 规范与 `Ray-lea/Argus` 交互标杆完整落地前端自动更新界面与双态过渡微动效，保持无边框顶栏清爽零配置堆砌，并通过全量前端/Rust 自动化校验与内置浏览器三主题实测：

- **传输层与动效底座（`265cc5b`）**：扩展 `ui/src/types.ts`、`ui/src/transport.ts`（含 `previewSettings`/`previewUpdate`/`previewTheme` 预览仿真参数），新增 `ui/src/hooks/usePresence.ts`（`usePresence` 与 `useRetainedValue`，完整支持 `prefers-reduced-motion` 降级）与更新图标集。
- **设置中心「应用更新」分组（`012e2ac`）**：在 `SettingsPanel` 新增带状态红点指示的「应用更新」分组，集中承载当前版本/运行形态标签、状态卡片与进度条、自动检查/后台下载/提醒/更新后展示开关、稳定/测试通道、直连/加速代理预设与 HTTPS 自定义校验、可选私有仓库令牌管理及全套三主题更新样式。
- **状态栏徽章、详情对话框与右下角提示（`7b03b3c`）**：升级 `StatusBar` 版本入口（随状态自动切换为 `v0.x.x` / `下载 vX · N%` / `新版本 vX` / `安装 vX`，右键菜单支持「查看更新内容 / 检查更新 / 此版本不再提醒」）；新增 Argus 风格 `UpdateDialog`（版本对比箭头、来源与 SHA-256 校验徽章、多版本可折叠 Markdown 更新日志、实时进度与 UAC 取消说明、更新后「本版本更新内容」模式）、右下角 `UpdateNoticeToast` 与 3 条 `Ctrl+K` 更新命令。
- **单测与内置浏览器三主题视觉验修（`c59043e`）**：补齐 `UpdateDialog.test.tsx` 与 `App.test.tsx` 端到端单测（Vitest 9 文件 39/39 通过），并通过内置浏览器核验暖纸/深色/浅白三主题，顺手修复了 `UpdateDialog` 滚动体高度塌陷与设置面板开启时右下角提示卡遮挡两处界面细节。`npm run check:arch`、`npm run typecheck`、`npm run test`、`npm run build`、`cargo clippy --workspace --all-targets -- -D warnings` 零警告、`cargo test --lib`（68/68）全部通过。

## 任务与记录

| 编号 | 打算做什么 | 结果 |
|---|---|---|
| 6.2.1 | 扩展前端类型与 `transport.ts` 更新接口/预览模拟，并落地 `usePresence` / `useRetainedValue` 双态弹层过渡 Hook | ✅ 已完成（`265cc5b`）：扩展更新状态/偏好/鉴权类型与 12 项跨端更新接口及 URL 预览态，落地双态进出场 Hook 与图标集 |
| 6.2.2 | 在 `SettingsPanel` 新增「应用更新」分组，实现状态卡片、进度条、自动检查/下载/提醒开关、通道/线路/代理与可选私有令牌管理 | ✅ 已完成（`012e2ac`）：在设置面板新增「应用更新」分类页签与全套更新控件、HTTPS 代理校验、私有令牌安全表单及双态 CSS 过渡 |
| 6.2.3 | 升级 `StatusBar` 版本与更新徽章及右键不再提醒，新增 `UpdateDialog`、`UpdateNoticeToast`、`Ctrl+K` 命令与更新后首次展示日志 | ✅ 已完成（`7b03b3c`）：落地状态栏版本/进度/安装徽章与自定义右键菜单、Argus 风格更新详情对话框、右下角轻量提示卡与 `Ctrl+K` 联动 |
| 6.2.4 | 补齐更新界面与状态机前端单测，并在本地 Vite + 内置浏览器完成暖纸/深色/浅白三主题视觉与动效核验 | ✅ 已完成（`c59043e`）：补齐 4 项更新 UI 自动化单测（39/39 全绿），内置浏览器三主题实测发现并修通详情体塌陷与提示卡叠压 |

## 详细材料

- [施工计划：NSIS安装包与GitHub自动更新发布体系](../施工计划：NSIS安装包与GitHub自动更新发布体系.md)
- [步骤 6：NSIS 安装包与 GitHub 自动更新发布体系](../README.md)
