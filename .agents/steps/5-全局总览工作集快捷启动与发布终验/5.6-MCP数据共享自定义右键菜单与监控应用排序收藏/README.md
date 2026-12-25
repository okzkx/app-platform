---
schema: agy-steps/v1
kind: segment
id: "5.6"
step: 5
title: MCP数据共享自定义右键菜单与监控应用排序收藏
status: completed
status_label: 收官
summary: 将右侧 MCP 直显默认对齐 AGY 共享各应用原生数据目录（保留可选沙箱隔离），按个人 Tauri 偏好落地暖纸浮卡自定义右键菜单与全局原生菜单拦截，并补齐监控应用实时最近使用排序与收藏置顶体验
---

# 5.6 MCP 数据共享、自定义右键菜单与监控应用排序收藏

> 状态：**✅ 收官（2026-12-25 已验收）** ｜ 上级：[步骤 5：全局总览、工作集快捷启动与发布终验](../README.md)

## 计划

把日常使用中最影响顺手度的三件事一次打通：右侧直显的 MCP 应用默认读取各自原生数据目录与独立窗口保持同一份数据（同时在设置中保留可选隔离模式），全应用替换浏览器默认右键菜单为个人 Tauri 偏好的暖纸浮卡菜单，并让左侧监控应用的「最近使用」排序真实即时生效、收藏置顶醒目好点好筛。

### 打算怎么做

1. **纯 Rust 底座升级（`5.6.1`）**：在偏好模型中新增 `mcp_data_dir_mode`（默认 `share_native` 对齐 AGY 将 `${PLUGIN_DATA}` 展开为空串，可选 `isolated_sandbox` 落 `mcp-data/<app_id>`）、`SidebarFilter::Pinned` 与 `SidebarSort::Group`；完善目录直开 / 文件高亮定位（`explorer.exe /select,"..."`）/ 系统终端打开（优先 `wt.exe -d` 安全回退 `pwsh`/`powershell`/`cmd`，全量 `Stdio::null()` 防管道挂起）；补齐 `touch_app_opened` 并联动启动、唤出、右侧直显刷新 `last_opened_at`。
2. **自定义右键菜单与全局拦截（`5.6.2`）**：按个人 Tauri 偏好在 `.ap-root` 内挂载单实例 `ContextMenuProvider`（彻底拦截 WebView 默认菜单，100% 放行 `<input>`/`<textarea>`/`[contenteditable]` 原生编辑控件，带视口防裁切自动翻转、分隔线折叠与键盘导航），覆盖左侧监控应用项、应用管理列表、应用总览卡片、运行与进程行、状态栏路径及空白区兜底菜单。
3. **监控应用实时排序、收藏置顶与设置入口（`5.6.3`）**：抽取共享纯函数排序器确保收藏置顶始终置顶且组内按所选排序（最近使用 / 运行优先 / 默认 / 名称 / 分组）实时重排；左侧栏头部升级带当前排序短标签的显式下拉按钮，筛选条新增「收藏」芯片，卡片常驻醒目星标并提供「收藏置顶 / 其他应用」轻量区隔；选中/启动/右侧直显/唤出均即时刷新前端与落盘的最近使用时间；在设置面板新增「右侧 MCP 数据目录策略」切换。
4. **自动化测试与多视角真机终验（`5.6.4`）**：补齐纯 Rust 与前端单元/集成测试（验证真实 `projects-mgr-mcp.exe` 共享本机清册、右键菜单拦截与输入框放行、收藏置顶与最近使用排序），跑通全仓门禁、增量 Release 构建与多视角真机截屏审图及 `WM_CLOSE` 零残留终验。

### 明确不碰什么

- 不修改任何被聚合外部应用的源码或 `mcp_config.json`，坚持零侵入原则。
- 不静默删除磁盘上既有 `%LOCALAPPDATA%\app-platform\mcp-data\` 目录里的历史文件，避免误删用户曾经在隔离模式下产生的数据。
- 不引入系统全局热键、注册表扫描或 Win32 窗口停靠等外置拓展需求。

## 结果

已于 2026-12-25 完成全部 4 个小步骤并通过全量门禁与真机验收：

- **MCP 右侧直显默认共享原生数据目录**：在 `AppPreferences` 新增 `mcp_data_dir_mode`（默认 `share_native` 对齐 Antigravity 宿主将 `${PLUGIN_DATA}` 展开为空，不创建隔离 `mcp-data`），使 `projects-mgr`、`dsh-dashboard` 等双宿应用在右侧直显中与独立桌面窗共享同一份清册与状态；同时在设置面板「性能与内嵌」保留 `isolated_sandbox` 可选沙箱隔离并在切换策略后自动按新策略重建会话。
- **暖纸浮卡自定义右键菜单与全局拦截**：按个人 Tauri 偏好在 `.ap-root` 内落地单实例 `ContextMenuProvider`（全局拦截 WebView2 原生菜单并放行 `<input>`/`<textarea>`/`[contenteditable]`、80%–150% 缩放防裁切翻转、分隔线自动折叠与键盘导航），补齐纯 Rust 目录直开/文件定位/系统终端打开，覆盖左侧监控栏、应用管理中心、总览网格、运行进程台、状态栏路径与空白画布兜底菜单。
- **监控应用显式排序与醒目收藏置顶**：抽取纯函数排序器 `ui/src/appSort.ts`，保证收藏置顶始终排在最前且组内支持「最近使用 / 运行优先 / 默认顺序 / 名称 A-Z / 按分组归类」；点选介绍、启动、唤出与右侧直显全链路实时更新最近使用时间；左侧栏新增显式暖纸排序胶囊、「收藏」筛选芯片、温润琥珀星标与「★ 收藏置顶 / 其他应用」轻量区隔。
- **全仓验证结果**：`npm run check:arch` 通过、`npm run typecheck` 零报错、Vitest 7 套件 **26/26** 全绿、`cargo clippy --workspace --all-targets -- -D warnings` 零警告、`cargo test --workspace` **53/53** 全绿（含真实 `projects-mgr-mcp.exe` 共享本机清册与策略切换集成测试）、`npm run build:release` 生成最新 `target\release\app-platform.exe`（`11.5 MB`），多视角与实时右键菜单审图及 `WM_CLOSE`（`ExitCode=0`、零残留 MCP 子进程）全通。

## 任务与记录

| 编号 | 打算做什么 | 结果 | 记录 |
|---|---|---|---|
| 5.6.1 | 纯 Rust 底座：MCP 数据目录默认对齐 AGY 共享原生数据（可选沙箱隔离）、文件定位与终端打开、访问时间实时刷新 | 已完成：新增 `McpDataDirMode`（默认 `share_native`）、`reveal_in_explorer`/`open_in_terminal`/`touch_app_opened` 与真实 `projects-mgr-mcp.exe` 共享集成测试（53/53 Rust 全绿） | `cdf7c9e` |
| 5.6.2 | 前端暖纸浮卡单实例自定义右键菜单与全局 WebView 原生菜单拦截（放行输入框），覆盖全部应用视图与空白区兜底 | 已完成：落地 `ContextMenuProvider` 与 `appContextMenu.tsx`，全局拦截默认菜单并放行输入框，覆盖全视图实体、状态栏路径与空白画布 | `7cb0076` |
| 5.6.3 | 左侧监控应用显式排序胶囊、实时「最近使用」排序、醒目收藏置顶星标与收藏筛选区隔，以及设置面板 MCP 数据策略开关 | 已完成：抽取 `appSort.ts`，落地显式排序胶囊、收藏筛选与区隔、全链路实时最近使用刷新及设置面板 MCP 数据目录策略开关 | `e2810ec` |
| 5.6.4 | 补齐排序/右键菜单/MCP 数据共享单测与集成测试、增量 Release 打包及多视角真机截屏审图与 `WM_CLOSE` 终验 | 已完成：补齐 `appSort.test.ts`、`ContextMenu.test.tsx` 与 `App.test.tsx`（26/26 前端 + 53/53 Rust），完成 11.5 MB Release 打包与多视角/右键菜单审图及 `WM_CLOSE` 零残留终验 | `7c1e1a6` |

## 详细材料

- [施工计划：MCP 数据共享、自定义右键菜单与监控应用排序收藏](施工计划：MCP数据共享自定义右键菜单与监控应用排序收藏.md)
- [步骤 5：全局总览、工作集快捷启动与发布终验](../README.md)
- [执行路线图](../../学习目标实现步骤.md)
