---
schema: agy-steps/v1
kind: segment
id: "5.8"
step: 5
title: 浅白色主题替换米黄羊皮纸
status: completed
status_label: 收官
summary: 把设置面板第三个主题从与暖纸过于相近的「米黄羊皮纸」替换为类似 Windows 11 清爽浅白风格的「浅白模式」，同步更新设置色卡、命令面板、状态栏与右侧 MCP 内嵌色板透传，同时兼容旧配置文件不报错、不越界改动外部兄弟仓库
---

# 5.8 浅白色主题替换米黄羊皮纸

> 状态：**✅ 收官（2026-12-27 已完成验收）** ｜ 上级：[步骤 5：全局总览、工作集快捷启动与发布终验](../README.md)

## 计划

把设置面板的第三个主题从容易和默认「暖纸浅色」混为一谈的「米黄羊皮纸」替换为清爽通透的「浅白模式」（顶栏与左侧监控栏采用极浅雾灰白 `#f0f3f7`，主画布采用素净浅白 `#f8f9fb`，浮卡与输入框采用纯白 `#ffffff`，配细腻冷灰边框与清爽冷钢蓝强调色），同步让右侧 MCP 内嵌应用与命令面板、底栏、设置预览卡实时联动成套，为日常提供「暖纸 / 深色 / 浅白」三套区分度鲜明的外观选择；本段只改造当前 `app-platform` 仓库，不触碰外部兄弟仓库源码，也不破坏旧 `preferences.json` 配置文件的向前兼容。

### 打算怎么做

1. **统一第三主题标识与向后兼容底座（`5.8.1`）**：把后端 `ThemeId` 与前端 `ThemeId` 的第三项替换为 `clean_white`（显示名「浅白模式」），在 Rust 反序列化层通过 `#[serde(alias = "warm_beige")]` 无损承接历史配置文件中的 `"warm_beige"`（并在前端兜底规范化）；同步更新状态栏标签、`Ctrl+K` 命令面板切换命令与检索关键词、工程 `AGENTS.md` / `README.md` / `docs/tauri-mcp-embed-guide.md` 口径及对应单元单测。
2. **落地清爽浅白六级色板、设置面板预览卡与 MCP 内嵌同步（`5.8.2`）**：按参考图精准采样色值重写 `ui/src/styles/theme.css` 的 `[data-theme='clean_white']` 完整变量体系（顶栏与侧栏 `#f0f3f7`、主画布 `#f8f9fb`、浮卡与输入表面 `#ffffff`、抬升槽与底栏 `#eceff4`、细边 `#dde1e8` / `#e9ecf1`、主字 `#1a1d22` / 次字 `#525866`、冷中性阴影、冷钢蓝强调色 `#1f5fa6` 及无暖黄底闪的根背景），升级设置面板第三张迷你窗口预览色卡与提示文案，并把这套浅白色板透传进 `ui/src/mcp/hostContext.ts`（不清空 `--color-background-secondary`，确保内嵌的 `projects-mgr` / `agy-art-studio` 等子应用也彻底转为清爽浅白、零黄底漂移）；核对弹窗与下拉浮层在浅白模式下的层次并补全前后端单测。
3. **全仓门禁、增量 Release 打包与多视角真机截屏审图（`5.8.3`）**：跑通 `check:arch`、`typecheck`、Vitest 全量、`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace`；执行增量 Release 打包；运行真机验收脚本截取「浅白常规工作台」「浅白设置面板三卡同框对比」「浅白 130% 缩放」「浅白右侧内嵌 MCP 应用」及「暖纸/深色回归」多视角真机截图，逐张目视审图确认浅白与暖纸辨识度清晰、层次通透无裁切，且每次 `WM_CLOSE` 在 3 秒内 `ExitCode=0` 零残留退出。

### 明确不碰什么

- 不改动默认「暖纸浅色（`light`）」与「深色模式（`dark`）」的既有配色、表面层次与默认选中项。
- 不破坏用户既有 `%LOCALAPPDATA%\app-platform\preferences.json` 的读取：老配置里存着 `"warm_beige"` 时自动平滑升级为浅白模式，不报错也不丢设置。
- 不越界修改 `projects-mgr`、`agy-art-studio`、`agy-scenes` 等外部兄弟仓库源码，也不擅自改动用户级 `~/.agents` 全局偏好文档。
- 不把工作区此前未提交的无关业务改动混入 `5.8` 功能提交。

## 结果

已完成设置面板第三套外观主题的彻底替换：将与默认暖纸过于接近的「米黄羊皮纸」替换为清爽通透的「浅白模式」（`clean_white`），实现暖纸 / 深色 / 浅白三套色板高区分度并存，并打通旧配置兼容、命令面板、状态栏与右侧 SEP-1865 MCP 内嵌实时同步，全仓门禁、桌面增量 Release 构建与多视角高 DPI 真机审图全部通过：

1. **前后端主题标识升级与旧配置兼容（`5.8.1`）**：Rust 端 `src/model/prefs.rs` 将 `ThemeId::WarmBeige` 升级为 `ThemeId::CleanWhite` 并通过 `#[serde(alias = "warm_beige")]` 兼容历史配置；前端 `ui/src/types.ts`、`ui/src/App.tsx`、`ui/src/paletteSearch.ts` 补齐 `normalizeThemeId()` 兜底、「浅白模式」标签与 `Ctrl+K` 浅白检索命令，同步更新 `AGENTS.md`、`README.md` 与 `docs/tauri-mcp-embed-guide.md`。
2. **清爽浅白六级色板、设置三卡预览与 MCP 内嵌同步（`5.8.2`）**：按参考图取色重写 `ui/src/styles/theme.css`（顶栏/侧栏 `#f0f3f7`、主画布 `#f8f9fb`、浮卡/输入 `#ffffff`、抬升槽 `#eaeef4`、底栏 `#edf0f5`、细边 `#dce1e9`/`#e8ecf2`、主字 `#1a1d22`、冷中性阴影与冷钢蓝强调色 `#1f5fa6`），在 `ui/src/styles/shell.css` 精调浅白激活页签、侧栏选中行与排序浮层；升级 `SettingsPanel.tsx` 第三张迷你窗口预览卡，并在 `ui/src/mcp/hostContext.ts` 显式下发清爽浅白 SEP-1865 宿主变量使内嵌子应用同步变白不泛黄。
3. **全仓门禁、审图微调与多视角真机终验（`5.8.3`）**：真机高 DPI 审图捕捉到第三卡描述末尾单字折行，精简为「清爽浅白配纯白浮卡」实现三卡单行等高对齐，并扩展 `scripts/verify-desktop.ps1` 默认视角纳入 `clean_white`。全仓验证全绿（`check:arch`、`typecheck`、Vitest 8 套件 34/34、`clippy` 0 警告、Rust 68/68），产出最新 `11.99 MB` Release `app-platform.exe`；10 次真机启动覆盖浅白 100% 工作台、浅白设置面板三卡同框、浅白 130% 缩放、浅白应用总览、暖纸/深色回归及旧 `"warm_beige"` 配置自动迁移，全部 `2335×1484` 审图达标且每次 `WM_CLOSE` 3 秒内 `ExitCode=0`、`0 leaked MCP procs` 退出。

## 任务与记录

| 编号 | 打算做什么 | 结果 | 记录 |
|---|---|---|---|
| 5.8.1 | 升级前后端 `ThemeId` 为 `clean_white`（兼容旧值 `warm_beige`），同步状态栏、命令面板、工程文档口径与序列化/工具函数单测 | 已完成 | `ba3f2c4`：Rust `ThemeId::CleanWhite`（带 `warm_beige` 别名）与前端 `normalizeThemeId`/命令面板/文档口径升级，前后端单测与 clippy 全绿 |
| 5.8.2 | 按参考图落地清爽浅白完整色板、设置面板第三张预览色卡与 SEP-1865 MCP 内嵌主题透传，核对浮层细节并补齐前端与桥接单测 | 已完成 | `1819b9a`：六级冷雾浅白色板、`shell.css` 纯白浮层精调、设置三卡与 MCP 浅白透传落地，Vitest 34/34 与 `vite build` 全绿 |
| 5.8.3 | 跑通全仓静态检查与测试门禁、增量 Release 构建及多视角高 DPI 真机截屏审图（含浅白/设置面板三卡对比/130%缩放/MCP内嵌与 `WM_CLOSE` 验退） | 已完成 | `407fa06`：修复第三预览卡描述单字折行、扩展 `verify-desktop.ps1` 浅白视角，完成 11.99 MB Release 构建与 10 次高 DPI 真机审图及 `WM_CLOSE` 全通 |

## 详细材料

- [施工计划：浅白色主题替换米黄羊皮纸](施工计划：浅白色主题替换米黄羊皮纸.md)
- [步骤 5：全局总览、工作集快捷启动与发布终验](../README.md)
- [执行路线图](../../学习目标实现步骤.md)
