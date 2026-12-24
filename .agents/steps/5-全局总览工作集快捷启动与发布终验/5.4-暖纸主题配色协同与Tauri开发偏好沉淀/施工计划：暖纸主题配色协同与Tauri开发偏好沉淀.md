# 施工计划：暖纸主题配色协同与 Tauri 开发偏好沉淀

把 `app-platform` 的暖纸浅色（以及深色模式、米黄羊皮纸）在表面层级、顶栏按钮、左侧监控列表、二级控制条和强调色克制度上全面对齐 `projects-mgr` 的真实呈现，并将 `projects-mgr` 这套完整暖纸三主题配色与排版规范正式写入用户级 Tauri 开发偏好，避免后续新项目再出现「色值相同却观感割裂」的问题。

> 状态：**✅ 已收官（2026-12-24 验收完成）** ｜ 归属：[步骤 5](../README.md) · 分段 `5.4` ｜ 编号续号：`当前已计划到 5.3 → 本次立案 5.4` ｜ 路线图：[学习目标实现步骤](../../学习目标实现步骤.md)

## 一、当前现状核实

对照用户实机截图与双仓库源码逐项核实，两款应用虽然基础色值同源（`#f8f4d8` / `#fcfcf3` / `#f4efd2` / `#f2eccd` / `#efe9ca` / `#1b568e`），但视觉观感差距巨大，核心根因有以下 5 处：

1. **左侧栏「亮白厚卡砖墙」vs「扁平透明贴纸行」（属实，`ui/src/styles/shell.css` vs `F:\okzkx\projects-mgr\ui\src\styles\shell.css`）**：
   - `projects-mgr` 左侧栏底色使用 `color-mix(in srgb, var(--bg-rail) 86%, var(--bg-elevated))`，顶部配有紧凑 `36px` 标题栏、暖纸底（`--bg-canvas`）搜索框与无框轻筛选芯片；**未选中项目行全部是透明无框无阴影的贴纸行（`background: transparent; border-color: transparent`）**，配内缩 `3px` 圆角状态竖条与低饱和微胶囊，**仅当前选中项才呈现轻浮浅蓝纸卡**（`color-mix(6% accent, --bg-canvas)`）。
   - `app-platform` 当前侧栏给每一张未选中应用都套了亮白色 `#fcfcf3` 厚边框投影大卡片 + 顶天立地灰蓝竖条 + 每张卡两个醒目蓝色胶囊 + 亮白搜索框与下拉框。大面积亮白砖块铺在 `#f4efd2` 缝隙上，经人眼同时对比效应把底色和顶栏衬得格外发黄割裂，且选中项反而变暗发灰，层级倒置。
2. **顶栏实心深蓝大块与高对比白 Tab 破坏静谧纸感（属实，`ui/src/components/TopBar.tsx`、`ui/src/styles/shell.css` vs `F:\okzkx\projects-mgr\ui\src\components\TopBar.tsx`）**：
   - `projects-mgr` 顶栏高 `40px`，右侧所有按钮（包括 `+ 添加项目`）均为柔和的暖纸/象牙白轻按钮，**顶栏零实心重蓝块**；专题 Tab 激活态使用 `--bg-canvas`（柔和融入暖纸）配极细 `--border-subtle` 槽位边框；折叠按钮激活态为柔和 `--accent-soft`；窗口三键宽 `36px` 配左侧细分割线。
   - `app-platform` 顶栏高 `44px`，右上角放了扎眼的实心深蓝 `+ 添加应用`（`.ap-btn-primary`），Tab 激活态用刺眼亮白 `#fcfcf3` 配重边框，面包屑类型胶囊亦用饱和蓝。
3. **右侧内嵌顶沿控制条偏黄发闷（属实，`ui/src/styles/shell.css` `.ap-embed-strip` vs `F:\okzkx\projects-mgr\ui\src\panes\steps\steps-workbench.css` `.pane-steps-bar`）**：
   - `projects-mgr` 右侧二级子工具条采用清爽的 `--bg-surface`（`#fcfcf3`）底配暖纸 `--bg-canvas` 轻按钮，与上方 `#f2eccd` 主顶栏形成自然呼吸层次。
   - `app-platform` 的 `.ap-embed-strip` 使用发暗偏黄的 `--bg-elevated`（`#efe9ca`），与 `#f2eccd` 主顶栏紧贴叠成两道厚黄条，按钮又全是亮白硬块。
4. **应用总览、指挥卡与设置面板实心蓝按钮过载（属实，`ui/src/components/OverviewView.tsx`、`SettingsPanel.tsx`、`CommandCardView.tsx`）**：
   - 当前工程共存在 19 处 `.ap-btn-primary`；总览页每张应用卡片、工作集卡片、设置面板缩放/轮询预设全铺实心深蓝块，而 `projects-mgr` 的总览卡片按钮采用暖纸白底悬停轻亮 `--accent-soft`，设置面板缩放预设选中态也采用柔和 `--accent-soft` 底 + `--accent` 边与字；且 `SettingsPanel` 三主题预览卡尚未包含 `projects-mgr` 的顶栏 + 侧栏 + 画布 + 浮卡四层缩略结构。
5. **用户级 Tauri 开发偏好对暖纸配色描述过粗（属实，`C:\Users\zengkaixiang\.agents\rules\tauri-desktop-standards.md`、`skills\tauri\references\ui-style-and-ux.md`、`skills\tauri\SKILL.md`）**：
   - 现有用户级偏好仅记录了 4 个浅色主色值（`#f8f4d8`、`#fcfcf3`、`#ddd6b8`、`#1b568e`），缺少 `projects-mgr` 的完整三套色板（含顶栏 `#f2eccd`、侧栏 `#f4efd2` + `color-mix(86% rail, elevated)`、抬升/底栏 `#efe9ca`、双边框与米黄羊皮纸 `warm_beige` 完整色值），更缺少「顶栏零实心蓝、侧栏透明贴纸行、主色克制与 MCP 双宿防漂白派生写法」的落位约束，导致后续新项目复刻跑偏。

## 二、方案设计与明确边界

### 明确不碰什么（红线）

- **零数据与 Schema 改动**：不修改 `preferences.json`、`registry.json` 或任何纯 Rust 核心数据结构。
- **不改外部业务仓库**：不越界改动 `F:\okzkx\projects-mgr`、`F:\Pook\dsh_dashboard` 等外部项目源码。
- **兼容既有 MCP 插件**：保持 `ui/src/mcp/hostContext.ts` 下发的 SEP-1865 标准 `--color-*` 变量完整可用，不破坏 `agy-art-studio` 等非暖纸兜底插件的显示，同时把「子应用顶栏/侧栏用 `color-mix` 防漂白」写入规范与 `app-platform` 自身 `theme.css`。
- **不替用户擅自提交 `.agents` 仓库**：按要求更新用户级 Tauri 偏好文档内容后保持改动清晰可读，不擅自对 `~/.agents` 执行 `git commit` / `git push`。

### 目标协同方案

1. **用户级 Tauri 开发偏好升级**：
   - 在 `tauri-desktop-standards.md`、`skills/tauri/references/ui-style-and-ux.md` 与 `skills/tauri/SKILL.md` 中完整沉淀 `projects-mgr` 标杆三主题（`light` 暖纸浅色 / `dark` 深色模式 / `warm_beige` 米黄羊皮纸）Token 表、6 级表面层级落位规则、顶栏零实心蓝原则、侧栏扁平透明贴纸行模板、强调色克制准则与双宿防漂白写法。
2. **`app-platform` 全套暖纸视觉协同**：
   - `theme.css`：对齐 `projects-mgr` 全部三主题表面、文字、边框、语义色、投影与 `--bg-rail-panel`（`color-mix(86% --bg-rail, --bg-elevated)`），并用 `color-mix` 派生防漂白。
   - `TopBar.tsx` + `shell.css`：高度 `40px`，`+ 添加应用` 改为暖纸轻卡按钮，Tab 槽位用 `--border-subtle` + 激活 `--bg-canvas`（含 600 字重宽度防抖），面包屑应用类型徽章用柔和暖纸微胶囊，折叠按钮激活态用 `--accent-soft`，窗口三键 `36px` 配左细线。
   - `AppSidebar.tsx` + `shell.css`：采用 `var(--bg-rail-panel)` 基底、紧凑 `36px` 标题头（含应用计数、快捷添加与紧凑排序下拉菜单）、暖纸 `--bg-canvas` `25px` 搜索框、带计数的无框轻筛选芯片、**扁平透明贴纸应用行**（仅选中态轻浮浅蓝纸卡、内缩 3px 圆角状态竖条、低饱和微托底状态行、克制胶囊语义配色）以及底部 `28px` 轻汇总状态脚栏。
   - `EmbeddedMcpHostView.tsx` + `OverviewView.tsx` + `SettingsPanel.tsx` + `CommandCardView.tsx` + `StatusBar.tsx`：内嵌控制条改 `--bg-surface` 配 `--bg-canvas` 轻按钮；总览与设置页取消满屏实心深蓝按钮改用暖纸轻卡按钮与柔和 `--accent-soft` 激活态；设置面板三主题色卡升级为四层迷你窗口缩略图并统一三主题命名（`暖纸浅色`、`深色模式`、`米黄羊皮纸`）；底栏高度对齐 `26px`。

## 三、小步拆解与过关判定线

| 小步 | 交付内容 | 独立过关判定线 |
|---|---|---|
| `5.4.1` | 更新用户级 Tauri 开发偏好（`tauri-desktop-standards.md`、`ui-style-and-ux.md`、`SKILL.md`），同步 `app-platform` 工程 `AGENTS.md` 与 `ui/src/styles/theme.css` 完整三主题变量 | 偏好文档完整包含 `projects-mgr` 三主题色板与表面/侧栏/顶栏/主色规范；`npm run check:arch`、`npm run typecheck` 与 `npm run build` 零错误 |
| `5.4.2` | 重构 `TopBar.tsx`、`AppSidebar.tsx`、`StatusBar.tsx`、`types.ts` 与 `shell.css` 顶栏/侧栏/底栏样式，达成与 `projects-mgr` 高度一致的暖纸扁平质感 | `npm run typecheck`、`npm run build` 零错误，左侧栏无未选中亮白厚卡与双蓝胶囊堆积，顶栏无实心深蓝大按钮 |
| `5.4.3` | 协同 `.ap-embed-strip`、`OverviewView.tsx`、`SettingsPanel.tsx`、`CommandCardView.tsx` 的表面层级、四层主题色卡与克制主色，同步更新 Vitest 单测 | `npm run check:arch`、`npm run typecheck`、`npm run test` 全绿 |
| `5.4.4` | 扩展 `scripts/verify-desktop.ps1`，执行 `cargo clippy`、`cargo test`、增量 Release 构建及多视角真机截屏目视对照 `projects-mgr` 审图与 `WM_CLOSE` 终验 | 全仓门禁全绿、Release 打包成功、全部真机截图实看与 `projects-mgr` 暖纸质感高度协同且每次 `WM_CLOSE` 3 秒内 `ExitCode=0` 零残留 |
