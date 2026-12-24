# 施工计划：应用介绍 README 渲染、按需直显与左侧应用管理入口

把点击左侧任意应用的默认体验重构为轻量的 README 应用介绍页并由专门按钮按需点开 MCP 右侧直显，同时在左侧栏最上方固定「应用管理」入口让用户可不选中任何应用直接管理全部聚合应用；本段挂靠步骤 5 续号 `5.5`，明确不修改任何外部应用目录文件，也不削弱已有的 MCP 保活秒切与进程监控能力。

> 状态：**⬜ 待开工（2026-12-24 已立案）** ｜ 归属：[步骤 5：全局总览、工作集快捷启动与发布终验](../README.md) ｜ 编号：`5.5`（当前步骤 5 已计划到 `5.4` → 自动续号 `5.5`）

## 一、当前现状核实

结合源码逐项核实当前存在的三类真实痛点：

1. **点击 MCP 列表项会直接自动拉起右侧直显，且 MCP 应用没有自己的介绍/指挥页**：
   - 属实（出处：`ui/src/App.tsx` 第 646–680 行、`ui/src/components/EmbeddedMcpHostView.tsx` 第 115–128 行）：当选中的应用为 `kind === 'tauri_mcp'` 时，前端直接把 `EmbeddedMcpHostView` 置为 `visible` 并触发 `useEffect` 自动调用 `transport.mcpEnsureStarted`，同时 `CommandCardView` 限制为 `activeApp.kind !== 'tauri_mcp'` 才渲染。结果只要鼠标点一下左侧 MCP 应用就会立刻拉起后台子进程，既无法先查看应用介绍、也不能编辑配置；且当内嵌会话被「停止释内存」清空后，右侧画面会停在一片暖黄空白。
2. **所有应用的详情页均缺少 README 介绍渲染能力**：
   - 属实（出处：`src/service/mod.rs`、`ui/src/components/CommandCardView.tsx`、`package.json`）：后端尚未提供只读获取应用目录 `README` 及本地相对图片的接口，前端 `CommandCardView` 默认直接展示启动方案与构建目标，没有面向阅读的 README 渲染区。实测本机主要样本（`agy-scenes`、`agy-art-studio`、`bevy`、`agent-mgr`、`projects-mgr`、`dsh_dashboard`）根目录均包含真实 `README.md`（其中 `agy-art-studio` 还含 `./assets/preview.png` 本地图片引用）。
3. **左侧栏无法“不选中任何应用”，也缺少顶部固定的「应用管理」入口**：
   - 属实（出处：`ui/src/App.tsx` 第 330–337 行、`ui/src/components/AppSidebar.tsx`）：`activeApp` 在 `prefs.selectedAppId` 为空时强制回退到 `registry.apps[0]`，导致只要清册非空就必然有一个应用被强行选中；左侧最上方只有静态标题「监控应用 + 计数」，没有可不选应用直接进入全局管理的置顶入口。
4. **CSP 与架构边界现状**：
   - 属实（出处：`src-tauri/tauri.conf.json`、`scripts/check-arch.mjs`）：CSP `img-src` 已放行 `data:`（天然适合 Rust 安全读取本地图片返回 `data:` URL）；纯 Rust 根目录 crate 严禁任何 `tauri::*` 耦合，前端仅 `ui/src/transport.ts` 与 `ui/src/host/tauriHostBridge.ts` 可调用 `@tauri-apps/*`。

## 二、分段拆解与验收标准

本段 `5.5` 在独立分支 `step/5.5` 上按以下 4 个可独立编译验收的小步推进：

### 小步 `5.5.1`：纯 Rust README 与本地图片安全读取 + `MainView::Manage` 扩展
- **一句话目标**：让后端能安全、只读地把任意应用的 README 正文与同目录本地图片读出来，并把「应用管理」视图模式纳入前后端强类型契约。
- **交付内容**：
  - 纯 Rust 模块 `src/storage/readme.rs`：按优先级发现 README（`README.md` → 中文变体 → `.markdown`/`.txt`），兼容 `mcp.plugin_root` 兜底，512 KiB 安全截断并去 BOM；提供同目录图片只读接口（强制 `canonicalize` 落盘根目录内防 `..` 穿越、白名单图片后缀、4 MiB 上限转 `data:` URL）。
  - `src/model/prefs.rs` 扩展 `MainView::Manage`（向后兼容旧 `preferences.json`）；`src/model/app.rs`、`src/service/mod.rs`、`src-tauri/src/commands/mod.rs`、`src-tauri/src/lib.rs` 串通 `app_get_readme` 与 `app_read_readme_asset`。
  - `ui/src/types.ts` 与 `ui/src/transport.ts` 同步类型与调用（含 `MemoryPreviewTransport`）。
- **过关判定线**：`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（含 README 发现、截断、图片读取与越界拦截单测）、`npm run check:arch`、`npm run typecheck` 全绿。
- **明确不碰**：不修改任何被聚合应用磁盘文件，不改动既有清册持久化格式。

### 小步 `5.5.2`：安全暖纸 GFM Markdown 渲染 + 全类型应用介绍页 + 按需「右侧直显」按钮
- **一句话目标**：点任意应用 Item 默认看清晰美观的 README 介绍页，MCP 应用只有在点击专门的「右侧直显」按钮时才拉起右侧内嵌画布。
- **交付内容**：
  - 安装轻量 `marked`，落地 `ui/src/markdown.ts` 与 `ui/src/components/MarkdownViewer.tsx`：支持 GFM 标题、列表、表格、引用、代码块一键复制、HTML 注释过滤、防 XSS、本地相对图片异步加载、外链图片徽章降级；配套暖纸/深色/羊皮纸三主题阅读排版与 `user-select: text`。
  - 改造 `CommandCardView.tsx` 支持全部 4 类应用（含 `tauri_mcp`）：默认第一页签为「应用介绍」（渲染 README 或 PE/备注降级简介），原有启动方案/构建/MCP 详情收进「启动与配置」，日志收进「运行日志」；MCP 应用头部显著提供专门按钮「右侧直显」（已保活时标明状态提示）及「另开独立窗」。
  - 改造 `App.tsx` 与 `EmbeddedMcpHostView.tsx`：引入显式 `activeEmbeddedAppId` 状态，点击应用 Item 统一落到介绍页且 `activeEmbeddedAppId = null`（已保活画布隐藏不卸载）；仅点「右侧直显」专门按钮时触发启动并显示画布；直显控制条左侧新增「← 应用介绍」返回按钮，点「停止释内存」自动回到介绍页杜绝留白。
  - 同步优化 `OverviewView.tsx`、`AppSidebar.tsx` 悬停按钮与 `PaletteModal` 文案及动作分工。
- **过关判定线**：前端类型检查与构建通过；单测验证点击 MCP Item 不触发 `mcpEnsureStarted`，点专门「右侧直显」按钮才触发并挂载 iframe，切回介绍页时 iframe 保持保活。
- **明确不碰**：不改动 MCP stdio 通信与主题同步核心协议（`hostContext.ts` / `protocolBridge.ts` 保持既有防漂白能力）。

### 小步 `5.5.3`：左侧顶部固定「应用管理」入口、无选中自由态与「应用管理中心」
- **一句话目标**：在左侧栏最上方提供固定「应用管理」入口，支持彻底不选中任何应用，直接打开全局应用管理视图。
- **交付内容**：
  - `App.tsx` 移除 `activeApp` 强制回退选中首项的逻辑，支持 `selectedAppId: null` 且默认/移除选中项后自然落入 `manage` 视图；同步更新 `TopBar.tsx` 面包屑（无选中应用时显示 `应用管理`）、`shortcuts.ts` 与访问历史栈（`Alt+←`/`Alt+→`）及 `PaletteModal`。
  - `AppSidebar.tsx` 在最顶部固定增加高辨识度暖纸扁平贴纸入口「应用管理」（不随下方列表滚动消失）；点它时清除选中应用并高亮自身，下方所有应用卡片取消高亮。
  - 新建 `ui/src/components/AppManagerView.tsx`：提供全局应用管理清册（搜索、类型与分组筛选、新建分组、行内下拉改分组、批量移动分组与安全移除确认、全部重检、一键直达单应用介绍或右侧直显/启动、编辑、打开目录）。
- **过关判定线**：前端类型检查、生产构建与交互测试全绿；确认可以零选中应用直接停在「应用管理」，无旧应用名残留。
- **明确不碰**：不增加顶栏第 4 个主 Tab 以保持 40px 顶栏在 130% 缩放下的充裕空间。

### 小步 `5.5.4`：全仓测试、增量 Release 构建与多视角真机截屏终验
- **一句话目标**：自动化测试、打包与真机多视角截屏审图全面过关，确保交付给用户即可直接打开使用。
- **交付内容**：
  - 补齐 `ui/src/markdown.test.ts` 与扩展 `ui/src/App.test.tsx`。
  - 跑通 `npm run check:arch`、`npm run typecheck`、`npm run test`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 与 `npm run build:release`。
  - 扩展 `scripts/verify-desktop.ps1` 支持 `manage` 无选中态与 `workbench` 介绍页视角，实跑 `target/release/app-platform.exe` 截取「应用管理（无选中）」「MCP 应用 README 介绍页（含图片与右侧直显按钮）」「源码应用 README 介绍页」「深色模式」「130% 缩放」多视角画面落 `%TEMP%` 逐张审图，并验证每次 `WM_CLOSE` 3 秒内 `ExitCode=0` 且零残留 MCP 进程。
- **过关判定线**：全部自动化门禁 0 警告全绿、Release 打包成功、所有真机截图目视核验版式无裁切/无暖纸漂白/功能可见且每次退出干净无残留。
- **明确不碰**：严禁将任何临时截屏、临时状态目录或构建缓存暂存进 Git。
