---
schema: agy-steps/v1
kind: segment
id: "1.2"
step: 1
title: 暖纸无边框集成标题栏与多应用工作台主壳
status: planned
status_label: 待开工
summary: 按个人 Tauri 规范与 projects-mgr 布局落地暖纸浮卡三主题、离线可变字体、无边框集成标题栏、80%–150% 原生缩放与左侧高密度应用监控栏，完成首次真机截屏与 WM_CLOSE 验收
plan_doc: ../施工计划：应用聚合平台总体架构与首期底座.md
---

# 1.2 暖纸无边框集成标题栏与多应用工作台主壳

> 状态：**⬜ 待开工（2026-12-24 已立案）** ｜ 上级：[步骤 1：工程底座、应用清册与暖纸无边框工作台主壳](../README.md)

## 计划

把 `app-platform` 的桌面外观、窗口体验与左侧多应用监控交互一次性做到位：既完整继承 `projects-mgr` 的暖纸浮卡高密度克制美感，又严格落实无边框集成标题栏、离线拉丁可变字体、原生 WebView 缩放和全量权限保护，让 M1 跑起来就是一个能日常打开添加/整理电脑应用的精致桌面主壳。

### 打算怎么做

1. 落地 `ui/src/fonts.css`（仅引入 `@fontsource-variable/inter` 与 `@fontsource-variable/jetbrains-mono` 拉丁可变 `.woff2` 子集，中文回退链放在 `var()` 外侧，CSP 放行 `font-src 'self' data:;`）与 `.ap-root` 暖纸浮卡浅色、深色、羊皮纸三套主题（语义徽章与代码块一律用 `color-mix()` 动态派生，去点击原生粗黑框仅留 `:focus-visible` 光环）。
2. 在 `src-tauri/tauri.conf.json` 关闭原生标题栏并显式保留阴影（`"decorations": false` + `"shadow": true`），补齐 `src-tauri/capabilities/default.json` 全部窗口与缩放权限（`allow-start-dragging`、`allow-minimize`、`allow-maximize`、`allow-unmaximize`、`allow-toggle-maximize`、`allow-close`、`allow-destroy`、`allow-set-webview-zoom`），实现 `ui/src/transport.ts`、`ui/src/host/` 封装、Rust `force_close_window` 兜底与 `80%–150%` 原生 `set_zoom` 无闪烁恢复（`prefsLoaded` 门控 + `Ctrl+=`/`-`/`0`/`Ctrl+滚轮`）。
3. 参照 `projects-mgr` 截图落地一体化无边框顶栏（`data-tauri-drag-region="deep"`、三主视图切换、缩放胶囊、主题切换、`+ 添加应用` 与贴边 `— □/❐ ×` 按钮，兼顾 `130%` 缩放与窄屏防挤压）、可拖拽左侧高密度应用监控栏（搜索、类型筛选、排序、置顶、图标与状态竖条、三模式添加应用弹窗、底部汇总脚栏）及右侧引导占位区。
4. 跑通类型检查、前端单测、`cargo test` 与 `tauri build`，启动真实编译出的 `.exe` 完成暖纸常规、`130%` 缩放最大化与深色三视角截屏目视复核（落 `%TEMP%` 不入库）及 `WM_CLOSE` 点 `X` 3 秒内 `ExitCode=0` 实测。

### 明确不碰什么

- 不在本段实现应用一键拉起、日志面板或真实进程采集（右侧先展示应用基础档案卡片占位，实际运行交互归步骤 2～3）。
- 严禁用 CSS `zoom` 替代原生 `WebviewWindow::set_zoom`；严禁在桥接文件外裸引 `@tauri-apps/`。
- 严禁把真机验收临时截图提交进 Git。

## 结果

尚未开工（2026-12-24 已立案）。

## 任务与记录

| 编号 | 打算做什么 | 结果 | 记录 |
|---|---|---|---|
| 1.2.1 | 配置暖纸/深色/羊皮纸三套 `.ap-root` CSS Token、去点击粗黑框、离线拉丁可变字体与 CSP 放行 | 尚未开工 | 待开工 |
| 1.2.2 | 配置无边框带阴影主窗口、补齐 `capabilities/default.json` 全量窗口/缩放权限、实现 `set_ui_zoom` 无闪烁恢复与前端 `transport`/`hostBridge` 桥接 | 尚未开工 | 待开工 |
| 1.2.3 | 落地无边框集成顶栏（含防误拖与贴边 `— □/❐ ×`）、左侧可拖拽高密度应用监控栏、添加应用弹窗与底栏汇总状态条 | 尚未开工 | 待开工 |
| 1.2.4 | 补齐前端与 Rust 回归测试、编译桌面版 `.exe` 并完成三视角真机截屏审图与 `WM_CLOSE` 退出实测 | 尚未开工 | 待开工 |

## 详细材料

- [施工计划：应用聚合平台总体架构与首期底座](../施工计划：应用聚合平台总体架构与首期底座.md)
- [步骤 1 README](../README.md)
