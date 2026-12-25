# 施工计划：MCP 数据共享、自定义右键菜单与监控应用排序收藏

把右侧直显 MCP 数据与独立桌面窗自动打通，按个人 Tauri 偏好全量替换为暖纸浮卡自定义右键菜单，并让监控应用的实时「最近使用」排序与「收藏置顶」真正顺手直观——补齐日常桌面中枢体验的最后三块短板，不改动任何被聚合插件源码，也不静默删除历史隔离缓存。

> 状态：**✅ 收官（2026-12-25 已验收）** ｜ 归属：[步骤 5：全局总览、工作集快捷启动与发布终验](../README.md) ｜ 编号：`5.6`（当前已计划到 `5.5` → 本次立案 `5.6`）

## 一、当前现状核实

以下现状均已在仓库源码与本机实盘数据中逐项核实：

1. **右侧直显 MCP 与独立窗口数据分家的根因**：
   - `app-platform` 解析插件 `mcp_config.json` 时，无条件将 `${PLUGIN_DATA}` 展开为平台按应用 ID 隔离的目录 `%LOCALAPPDATA%\app-platform\mcp-data\<app_id>\`，属实（出处：`src/mcp_host/config.rs` 第 65–96 行）。
   - 而 Antigravity 宿主拉起 `projects-mgr-mcp.exe`、`dsh-dashboard-cli.exe`、`agent-mgr-mcp.exe`、`agy-scenes-mcp.exe` 时传入的 `--data_dir=` 均为空字符串；这些双宿应用收到空值后会回落到各自的默认数据目录（如 `%LOCALAPPDATA%\projects-mgr\state.json`），从而天然与独立桌面窗共享同一份数据，属实（出处：本机运行进程命令行及 `F:\okzkx\projects-mgr\src\cli.rs` 第 137–145 行、`F:\okzkx\agy-art-studio\server\index.mjs` 第 54–62 行）。
   - 因此只需在 `app-platform` 宿主侧增加可配置策略：默认对齐 AGY 将 `${PLUGIN_DATA}` 展开为空字符串（`share_native`），按需可在设置面板切换回沙箱隔离目录（`isolated_sandbox`）。
2. **尚未接入个人 Tauri 偏好的自定义右键菜单与系统终端打开**：
   - 目前前端 `ui/src/` 尚无 `ContextMenuProvider` 和任何 `onContextMenu` 处理，在窗口空白区或应用卡片点右键会直接弹出 WebView2 默认浏览器菜单（返回/刷新/打印等），属实（出处：`ui/src/App.tsx` 与 `ui/src/components/`）。
   - 纯 Rust 后端目前仅有 `open_in_explorer`（传入文件时未用 Windows `raw_arg` 给 `/select,"..."` 加引号且未屏蔽标准流），缺少独立的 `reveal_in_explorer` 与 `open_in_terminal`（`wt.exe -d` 优先并安全回退 `pwsh`/`powershell`/`cmd`），属实（出处：`src/service/mod.rs` 第 976–1000 行）。
3. **监控应用排序与收藏置顶的实际短板**：
   - 侧栏虽然预留了隐藏式图标排序按钮和 `pinned` 字段，但存在三处明显断层：① 点击左侧应用、唤出窗口不会刷新 `last_opened_at`，而启动 EXE 或打开右侧直显虽写了磁盘却没有把最新 `lastOpenedAt` 同步回 React 状态，导致「最近使用」排序无法实时反映刚用过的应用；② 头部排序按钮仅是一个无文字小图标，用户看不出当前排序模式，且缺少「按分组」排序；③ 收藏置顶没有醒目的星标视觉、没有「收藏」筛选芯片，也没有收藏项与普通项之间的清晰区隔，属实（出处：`ui/src/components/AppSidebar.tsx` 第 140–270 行、`ui/src/App.tsx` 第 400–520 行、`src/service/mod.rs` 第 441–466 与 847–865 行）。

## 二、小步拆解与验收标准

本段落在独立中步骤分支 `step/5.6` 上按以下 4 个可独立编译、独立验证的小步逐笔提交：

### `5.6.1` 纯 Rust 底座：MCP 数据目录共享策略、系统定位/终端打开与使用时间刷新

- **一句话目标**：让纯 Rust 内核默认对齐 AGY 共享各应用原生数据目录（保留可选沙箱隔离），并补齐右键菜单与实时最近使用排序所需的全部后端接口。
- **交付内容**：
  - `src/model/prefs.rs`：新增 `McpDataDirMode`（`ShareNative` 默认 / `IsolatedSandbox`）与 `AppPreferences.mcp_data_dir_mode`；`SidebarFilter` 新增 `Pinned`；`SidebarSort` 新增 `Group`。
  - `src/mcp_host/config.rs` 与 `src/mcp_host/manager.rs`：`resolve_mcp_server_spec` 按 `McpDataDirMode` 决定 `${PLUGIN_DATA}` 展开策略（默认 `ShareNative` 展开为空串且不新建 `mcp-data` 目录；对独立两段式 `["--data-dir", "${PLUGIN_DATA}"]` 同步安全折叠避免空路径误参；`IsolatedSandbox` 保留原隔离目录行为）。
  - `src/storage/registry.rs` 与 `src/service/mod.rs`：新增 `touch_app_opened(app_id)` 刷新 `last_opened_at` 并返回最新清册；在 `focus_app_window` 同步刷新 `last_opened_at`；升级 `open_in_explorer` 并新增 `reveal_in_explorer`（Windows `raw_arg(/select,"<path>")` + `Stdio::null()`）和 `open_in_terminal`（优先 `wt.exe -d <dir>`，按 `CREATE_NEW_CONSOLE` + `Stdio::null()` 安全回退 `pwsh.exe`/`powershell.exe`/`cmd.exe`）。
  - `src-tauri/src/commands/mod.rs` 与 `src-tauri/src/lib.rs`：注册 `app_reveal_in_explorer`、`app_open_in_terminal`、`app_touch_opened` 薄壳转发命令。
- **过关判定线**：`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace` 全绿；`npm run check:arch` 通过；单测覆盖 `ShareNative` 与 `IsolatedSandbox` 两种展开结果、`touch_app_opened` 持久化、以及真实 `projects-mgr-mcp.exe` 在共享模式下可读取本机既有项目清册。
- **明确不碰什么**：不改任何前端页面代码，不删除磁盘上历史 `mcp-data` 目录。

### `5.6.2` 暖纸浮卡自定义右键菜单与全局 WebView 原生菜单拦截

- **一句话目标**：按个人 Tauri 开发规范全面替换 WebView 默认右键菜单，确保所有应用视图和空白区都拥有手感统一、三主题自适应且不破坏输入框体验的自定义右键菜单。
- **交付内容**：
  - `ui/src/types.ts`、`ui/src/transport.ts`、`ui/src/components/Icons.tsx`：对齐新偏好类型、新增 `revealInExplorer` / `openInTerminal` / `touchAppOpened` 传输方法及右键菜单所需细线图标（终端、复制、定位、星标、编辑等）。
  - `ui/src/components/ContextMenu.tsx`：在 `.ap-root` 内实现单实例 `ContextMenuProvider`、React 合成兜底 + `document` 全局 `contextmenu` 双保险拦截（放行 `<input>` / `<textarea>` / `[contenteditable]`）、`useLayoutEffect` 视口测量自动翻转防 `80%–150%` 缩放裁切、连续/首尾分隔线折叠、键盘导航（`↑/↓/Home/End/Enter/Space/Esc`）与带回退的 `copyTextToClipboard`。
  - `ui/src/components/appContextMenu.tsx`：统一构造应用实体右键菜单（头部名称+路径、右侧直显/启动/唤出/温和关闭/查看介绍、在资源管理器中打开目录/定位入口文件/在终端中打开/复制路径、收藏置顶/编辑/重检、底部危险色安全移除）。
  - `ui/src/App.tsx`、`AppSidebar.tsx`、`AppManagerView.tsx`、`OverviewView.tsx`、`ProcessMonitorView.tsx`、`StatusBar.tsx`、`ui/src/styles/shell.css`：全量接入右键菜单、空白区轻量兜底菜单（含选中文本复制、当前应用系统打开、后退/前进、刷新、应用管理与设置中心）及 `.ap-ctx-*` 暖纸三主题样式。
- **过关判定线**：`npm run typecheck`、`npm run test`、`npm run build`、`npm run check:arch` 全绿；右键菜单覆盖全部核心列表/卡片/状态栏路径与空白区，且原生输入框不受拦截。
- **明确不碰什么**：不改侧栏排序与收藏视觉布局细节（归 `5.6.3`）。

### `5.6.3` 监控应用显式排序、实时最近使用、收藏置顶升级与设置面板联动

- **一句话目标**：让左侧监控应用的排序与收藏置顶真正一眼看得见、一点就生效，并在设置面板提供清晰可控的 MCP 数据目录策略。
- **交付内容**：
  - `ui/src/appSort.ts`：抽取纯函数排序与收藏置顶比较器，确保「收藏置顶」始终排在最前，组内严格按所选模式（最近使用 `recent`、运行优先 `running_first`、默认 `default`、名称 `name_asc`、分组 `group`）排序；「最近使用」综合 `max(lastOpenedAt, lastLaunchedAt)` 降序排布。
  - `ui/src/components/AppSidebar.tsx`、`ui/src/App.tsx`、`ui/src/styles/shell.css`：
    - 侧栏头部将纯图标排序按钮升级为带当前排序名短标签的轻量暖纸排序按钮，下拉菜单列出全部 5 种排序并提示「收藏置顶始终排在最前」；
    - 筛选芯片栏新增「★ 收藏」芯片（展示收藏数量，点击一键只看收藏应用）；
    - 应用行升级醒目的收藏星标按钮与常驻收藏高亮星标，当存在收藏项且未单筛收藏时，在列表顶部用极克制的轻量区隔头分隔「收藏置顶」与「其他应用」；
    - 选中应用、启动独立窗、点击右侧直显、唤出窗口均即时更新内存与落盘的 `lastOpenedAt` / `lastLaunchedAt`，切换「最近使用」立刻真实反映顺序；
    - `OverviewView.tsx` 与 `AppManagerView.tsx` 统一收藏星标文案与共享排序逻辑。
  - `ui/src/components/SettingsPanel.tsx` 与 `StatusBar.tsx`：在「性能与内嵌」新增「右侧 MCP 数据目录策略」下拉配置（默认共享应用默认目录、可选按应用独立沙箱隔离，修改时提示重启已开内嵌服务后生效），并同步左侧默认排序选项与状态栏准确文案。
- **过关判定线**：`npm run typecheck`、`npm run test`、`npm run build` 全绿；切换排序、点选/启动更新最近使用、一键收藏置顶与收藏筛选在交互测试中全部精准验证。
- **明确不碰什么**：不改变已确立的暖纸浮卡三主题配色基线与顶栏零重蓝原则。

### `5.6.4` 全量测试补齐、增量 Release 打包与多视角真机终验

- **一句话目标**：补齐前端与后端专项测试，完成增量 Release 构建并在 Windows 真机实跑完成视觉审图、右键菜单与 `Projects Mgr` 右侧直显共享清册验证及 `WM_CLOSE` 零残留终验。
- **交付内容**：
  - 新增 `ui/src/appSort.test.ts` 与 `ui/src/components/ContextMenu.test.tsx`，扩展 `ui/src/App.test.tsx` 覆盖收藏置顶筛选、实时最近使用排序、右键菜单与设置面板 MCP 数据策略切换。
  - 执行全仓门禁（`npm run check:arch`、`npm run typecheck`、`npm run test`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`）与 `npm run build:release`。
  - 真机实跑 `target\release\app-platform.exe`，完成多视角截屏落 `%TEMP%` 并用读图工具逐张审图（暖纸常规+收藏置顶与显式排序、深色、130% 缩放、设置面板 MCP 数据策略、以及验证右侧直显读取共享数据与右键菜单样式），发送 `WM_CLOSE` 验证 3 秒内 `ExitCode=0` 且零残留 MCP 子进程。
- **过关判定线**：全部自动化测试 0 警告全绿、Release 产物构建成功、真机多视角截屏实看无排版裁切/白边/视觉瑕疵、`WM_CLOSE` 干净退出且无临时截图入库。
