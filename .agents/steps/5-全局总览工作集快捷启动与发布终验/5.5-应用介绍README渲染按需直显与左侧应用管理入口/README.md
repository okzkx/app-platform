---
schema: agy-steps/v1
kind: segment
id: "5.5"
step: 5
title: 应用介绍README渲染按需直显与左侧应用管理入口
status: completed
status_label: 收官
summary: 把点击任意应用的默认行为统一改为展示由 README 渲染的应用介绍页，并为 MCP 右侧直显提供独立显式按钮（点击列表项不再自动拉起）；同时在左侧栏最顶部固定「应用管理」总入口，支持不选择任何应用直接进入全局应用管理视图
---

# 5.5 应用介绍 README 渲染、按需直显与左侧应用管理入口

> 状态：**✅ 收官（2026-12-24 已完成验收）** ｜ 上级：[步骤 5：全局总览、工作集快捷启动与发布终验](../README.md)

## 计划

把左侧点击任意应用 Item 的体验改为轻量、克制的「应用介绍（优先从该应用目录 `README` 渲染）」工作台，将 MCP「右侧直显」拆成显式按需点击的专门按钮而不再自动拉起；并在左侧栏最顶部增加固定置顶的「应用管理」入口，让用户可以不选择任何具体应用、随时点击直达全局应用管理中心。本段延续步骤 5 暖纸浮卡视觉体系与纯 Rust 零耦合边界，不改动既有清册与应用目录原文件，也不破坏已有 MCP 保活秒切与进程监控能力。

### 打算怎么做

1. **纯 Rust 应用 README 与本地图片安全读取接口 + 视图模式扩展（`5.5.1`）**：在纯 Rust 业务层新增 `storage::readme` 模块与 `AppPlatformService` 门面方法，按优先级只读发现应用目录下的 `README.md`（兼容中文 README / `.txt` 与 `mcp.plugin_root` 兜底、UTF-8 边界截断上限保护）并安全读取 README 引用的同目录相对图片为 `data:` URL（强校验防 `..` 路径穿越）；在偏好 `MainView` 中扩展向后兼容的 `manage` 视图，同步补齐 Tauri 薄壳命令与前端 `transport.ts` 契约及 Rust 单元测试。
2. **安全 GFM Markdown 渲染与全类型应用介绍页 + 按需「右侧直显」按钮（`5.5.2`）**：接入安全 GFM Markdown 渲染引擎（支持标题、列表、表格、引用、代码块一键复制、HTML 注释过滤、防 XSS 拦截、本地图片懒加载与暖纸三主题正文排版）；将应用详情页统一覆盖全部 4 类应用（含 `tauri_mcp`），默认选中「应用介绍」页签呈现 README（无 README 时以 PE 元数据与备注优雅降级），将原有启动方案/构建/MCP 配置与实时日志收拢到次级页签；彻底取消点击 MCP 列表项自动拉起内嵌，改为介绍页头部显眼专门按钮「右侧直显」触发，并在右侧直显顶沿控制条新增「← 应用介绍」返回按钮及停止服务后自动回介绍页（根治留白）。
3. **左侧顶部固定「应用管理」入口、无选中自由态与「应用管理中心」（`5.5.3`）**：移除强制默认选中首个应用的硬兜底，允许 `selectedAppId = null`；在左侧栏最上方固定放置「应用管理」专属导航项，点击后取消选中任何具体应用并切入右侧「应用管理中心」（支持搜索、类型/分组筛选、行内快捷改分组、新建分组、批量改分组/安全移除、一键重检以及直达单应用介绍或右侧直显），同步联动顶栏面包屑、访问历史栈与 `Ctrl+K` 命令面板。
4. **自动化测试补齐、增量 Release 构建与多视角真机截屏终验（`5.5.4`）**：补齐 Markdown 渲染单测、按需直显与无选中应用管理前端交互单测及 Rust 集成/单测；跑通全仓静态检查、单测与增量 Release 构建，扩展真机验收脚本对 `target/release/app-platform.exe` 实跑截取「应用管理（无选中）」「MCP 应用 README 介绍页（含本地图与右侧直显按钮）」「源码应用 README 介绍页」「深色与 130% 缩放」多视角画面逐张审图并验证 `WM_CLOSE` 3 秒内零残留退出。

### 明确不碰什么

- 不向任何被聚合应用的源码目录或安装目录写入/修改 `README.md` 或任何私有文件（严格只读）。
- 不取消已有的 SEP-1865 MCP 右侧直显保活秒切能力，只是从「点击 Item 自动拉起」改为「点专门按钮显式拉起」，且切回介绍页时继续隐藏保活。
- 不破坏老版本 `preferences.json` / `registry.json` 的读取兼容性，不删减既有的「运行与进程」「应用总览」「工作集」与「设置面板」能力。

## 结果

已完成应用介绍 README 渲染、MCP 按需右侧直显专门按钮以及左侧顶部固定「应用管理」入口与管理中心的全部改造与真机验收：

1. **纯 Rust README 与本地相对图片安全读取 + `MainView::Manage` 契约（`5.5.1`）**：新增 `src/storage/readme.rs` 与门面接口 `app_get_readme` / `app_read_readme_asset` / `app_add_group`，按优先级只读发现应用目录（含 MCP 插件根兜底）的 README 并做 512 KiB UTF-8 字符边界安全截断，同目录图片经 `validate_path_within_dir` 强防穿越后转 `data:` URL 输出；扩展向后兼容的 `MainView::Manage`。
2. **安全暖纸 GFM Markdown 渲染与按需「右侧直显」闭环（`5.5.2`）**：落地 `ui/src/markdown.ts` 与 `MarkdownViewer.tsx`（剥离 HTML 注释、转义原始 HTML 防 XSS、代码块一键复制、加载本地预览图、远程徽章降级不裂图）；改造 `CommandCardView.tsx` 覆盖全部 4 类应用并默认显示「应用介绍」页签（无 README 时优雅降级为 PE 与备注简介）；点击 MCP 列表项不再自动拉起后台服务，改为头部专门主按钮「右侧直显」按需点开，并在 `EmbeddedMcpHostView.tsx` 控制条左侧新增「← 应用介绍」返回键（后台继续保活），停止服务后自动返回介绍页根治留白。
3. **左侧最顶部固定「应用管理」入口、无选中自由态与应用管理中心（`5.5.3`）**：移除强制默认选中首个应用的逻辑，允许 `selectedAppId = null`；在 `AppSidebar.tsx` 最顶部固定「应用管理」扁平贴纸入口，点它即取消下方全部应用高亮并切入新建的 `AppManagerView.tsx`（支持筛选、新建分组、行内下拉改分组、多选批量改分组与二次确认安全移除、全部重检与直达单应用介绍/右侧直显），同步联动顶栏面包屑与 `Ctrl+K`。
4. **全仓门禁、Release 构建与 6 组真机审图终验（`5.5.4`）**：`npm run check:arch`、`npm run typecheck`、Vitest 5 套件 18/18、`cargo clippy --workspace --all-targets -- -D warnings` 0 警告、`cargo test --workspace` 50/50（38 单元 + 12 集成）全绿；`npm run build:release` 产出 `target/release/app-platform.exe`（11.42 MB）；实跑 6 组多视角真机截屏（暖纸 100%/130% 应用管理无选中态、`agy-art-studio` 暖纸/深色 README 含本地预览图与专门「右侧直显」按钮且确认 0/4 内嵌零自动拉起、`bevy` README、`Everything` 无 README 降级）全部目视通过，6/6 次 `WM_CLOSE` 3 秒内 `ExitCode=0` 零泄漏子进程。

## 任务与记录

| 编号 | 打算做什么 | 结果 | 记录 |
|---|---|---|---|
| 5.5.1 | 新增纯 Rust `README` 与本地相对图片安全读取模块、扩展 `MainView::Manage` 及 Tauri/前端传输契约与 Rust 单测 | 已完成 | `1edebe8`：新增 `src/storage/readme.rs`、`MainView::Manage`、`app_add_group` 与前后端传输契约，Rust 50/50 与 `clippy` 0 警告全绿 |
| 5.5.2 | 实现安全暖纸 GFM Markdown 渲染、全类型应用默认 README 介绍页及按需触发的「右侧直显」专门按钮与返回闭环 | 已完成 | `12cd178`：接入 `marked` 落地安全 Markdown 渲染、全类型默认 README 介绍页、按需「右侧直显」主按钮与「← 应用介绍」保活返回，Vitest 17/17 全绿 |
| 5.5.3 | 在左侧栏最上方固定「应用管理」入口、支持无选中应用自由态并落地右侧「应用管理中心」视图 | 已完成 | `92521ae`：左侧顶部固定「应用管理」入口、移除强选首项、新建 `AppManagerView` 管理中心并联动面包屑与 `Ctrl+K`，Vitest 18/18 全绿 |
| 5.5.4 | 补齐前后端自动化测试、跑通全仓门禁与增量 Release 构建，完成多视角真机截屏审图与 `WM_CLOSE` 零残留终验 | 已完成 | `ab09afc`：加固单测与扩展 `verify-desktop.ps1`，全仓 50 Rust + 18 前端全绿、11.42 MB Release 打包与 6 组真机审图及 `WM_CLOSE` 全通 |

## 详细材料

- [施工计划：应用介绍README渲染按需直显与左侧应用管理入口](施工计划：应用介绍README渲染按需直显与左侧应用管理入口.md)
- [步骤 5：全局总览、工作集快捷启动与发布终验](../README.md)
- [执行路线图](../../学习目标实现步骤.md)
