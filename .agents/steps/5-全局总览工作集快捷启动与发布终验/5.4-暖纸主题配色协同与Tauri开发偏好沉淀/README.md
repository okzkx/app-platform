---
schema: agy-steps/v1
kind: segment
id: "5.4"
step: 5
title: 暖纸主题配色协同与Tauri开发偏好沉淀
status: completed
status_label: 收官
summary: 把 app-platform 的暖纸浅色（兼顾深色与羊皮纸）表面层级、顶栏轻量按钮、扁平透明贴纸侧栏与二级控制条全面协同对齐 projects-mgr，并将 projects-mgr 的完整暖纸主题配色与表面规范沉淀写入用户级 Tauri 开发偏好
---

# 5.4 暖纸主题配色协同与 Tauri 开发偏好沉淀

> 状态：**✅ 收官（2026-12-24 已完成验收）** ｜ 上级：[步骤 5：全局总览、工作集快捷启动与发布终验](../README.md)

## 计划

针对当前 `app-platform` 与 `projects-mgr` 虽然共用同源暖纸基色却在视觉质感上差异悬殊的问题，按 `projects-mgr` 的实际呈现逐区做表面层级与主色克制协同（消除左侧栏「亮白厚卡砖墙」与顶栏/总览/设置页的刺眼实心蓝块），并把 `projects-mgr` 完整的三主题暖纸色板及表面落位规范沉淀进用户级 Tauri 开发偏好；本段为步骤 5 补齐统一的暖纸旗舰观感，不改任何后端清册/偏好 schema，也不改动外部兄弟仓库源码。

### 打算怎么做

1. **沉淀用户级 Tauri 暖纸开发偏好并补齐本体主题 Token（`5.4.1`）**：将 `projects-mgr` 实战验证的完整三主题色板（暖纸浅色 `light` / 深色模式 `dark` / 米黄羊皮纸 `warm_beige`）、6 级表面层级落位、顶栏零实心重蓝、侧栏透明贴纸行、主色克制与 MCP 双宿防漂白规则写入用户级 `~/.agents/rules/tauri-desktop-standards.md`、`~/.agents/skills/tauri/references/ui-style-and-ux.md` 与 `~/.agents/skills/tauri/SKILL.md`；同步补齐 `app-platform` 工程内 `AGENTS.md` 与 `ui/src/styles/theme.css` 的同源多层级 Token。
2. **顶栏、左侧高密度应用监控栏与底栏 1:1 视觉协同（`5.4.2`）**：顶栏收紧为 `40px`、取消 `+ 添加应用` 的实心深蓝大块改用暖纸轻卡按钮、Tab 槽位改用 `--border-subtle` + 激活态 `--bg-canvas`、贴边三键收齐 `36px` 配细竖线；左侧监控栏底色对齐 `color-mix(86% --bg-rail, --bg-elevated)`、增加紧凑标题栏与暖纸搜索框、筛选芯片改为无框轻筛选、列表项由亮白厚边框卡片重构为 `projects-mgr` 同款**扁平透明贴纸行 + 内缩 3px 圆角状态竖条 + 仅选中项轻浮高亮 + 低饱和微胶囊 + 底部轻汇总条**；底栏收齐 `26px` 与三主题完整名称。
3. **右侧内嵌控制条、主工作区、总览页与设置面板克制主色协同（`5.4.3`）**：内嵌顶沿控制条 `.ap-embed-strip` 底色改用通透 `--bg-surface` 配暖纸 `--bg-canvas` 轻按钮（对齐 `projects-mgr` 专题二级条）；消除应用总览卡片、工作集卡片与设置面板缩放/轮询预设中的成排实心深蓝按钮，改为暖纸轻卡按钮与柔和 `--accent-soft` 高亮；升级设置面板三主题色卡为与 `projects-mgr` 一致的四层迷你窗口缩略图，并同步更新前端自动化测试。
4. **全仓门禁、增量 Release 打包与多视角真机对比审图（`5.4.4`）**：跑通全套静态检查、前后端单测与增量 Release 构建，扩展真机验图脚本实跑 `app-platform.exe` 截取暖纸常规、暖纸 130% 最大化、含内嵌应用、应用总览、深色、羊皮纸与设置面板多视角截图，逐张目视对照 `projects-mgr` 验图并验证每次 `WM_CLOSE` 3 秒内零残留退出。

### 明确不碰什么

- 不改动 `preferences.json` / `registry.json` 的任何字段名与兼容格式，不删除或重置用户既有清册数据。
- 不越界修改 `F:\okzkx\projects-mgr`、`F:\Pook\dsh_dashboard` 等外部兄弟仓库源码，也不对用户级 `~/.agents` 仓库执行未经授权的 Git 提交或推送。
- 不破坏 SEP-1865 MCP 宿主标准 `--color-*` 变量下发对旧版或第三方插件（如 `agy-art-studio`）的向后兼容性。

## 结果

已完成 `app-platform` 与 `projects-mgr` 的暖纸主题 1:1 配色与表面层级协同，并将完整暖纸三主题色板与落位规范沉淀写入用户级 Tauri 开发偏好；全仓门禁、增量 Release 构建与 12 组多视角真机截屏审图及 `WM_CLOSE` 均一次通过：

1. **沉淀用户级 Tauri 暖纸开发偏好与主题变量对齐（`5.4.1`）**：将 `projects-mgr` 三主题（暖纸浅色 `light` / 深色模式 `dark` / 米黄羊皮纸 `warm_beige`）完整色板、六级表面层级落位、顶栏零实心重蓝、左侧栏扁平透明贴纸行、主色克制与 MCP 防漂白规则写入用户级 `~/.agents/rules/tauri-desktop-standards.md`、`~/.agents/skills/tauri/references/ui-style-and-ux.md` 与 `~/.agents/skills/tauri/SKILL.md`；同步 `app-platform` 工程 `AGENTS.md` 与 `ui/src/styles/theme.css`（采用防漂白派生顶栏/侧栏变量与 `--bg-rail-panel`）。
2. **顶栏、左侧高密度应用监控栏与底栏重构（`5.4.2`）**：顶栏收紧至 `40px`、取消「添加应用」实心深蓝块改为暖纸轻卡按钮、Tab 激活态用 `--bg-canvas` 并防字重微抖、窗口三键 `36px` 配左细线；左侧应用监控栏底色对齐 `--bg-rail-panel`，新增紧凑标题栏与排序菜单、暖纸搜索框、带计数无框轻筛选与底部汇总脚栏，列表项重构为扁平透明贴纸行（仅选中态轻浮浅墨蓝纸卡配内缩 3px 状态竖条与低饱和状态条）；底栏收齐 `26px` 并统一三主题完整名称。
3. **右侧内嵌控制条、主工作区、应用总览与设置面板协同（`5.4.3`）**：`.ap-embed-strip` 改用通透 `--bg-surface` 配暖纸轻按钮；应用总览、工作集与启动方案行消除满屏实心深蓝按钮改用暖纸轻卡与柔和 `--accent-soft` 高亮；设置面板升级为 `projects-mgr` 同款四层迷你窗口主题预览色卡与柔和缩放/轮询预设，并同步扩充 Vitest 单测。
4. **MCP 内嵌防漂白修复与 12 组真机审图终验（`5.4.4`）**：在 `ui/src/mcp/hostContext.ts`、`protocolBridge.ts` 与 `EmbeddedMcpHostView.tsx` 中自动识别自带暖纸多表面色板的双宿子应用（如 `projects-mgr`、`dsh-dashboard`、`agy-scenes`），在 `light`/`dark` 模式下以空串清空 `--color-background-secondary` 避免其顶栏与侧栏被漂白，同时保持 `agy-art-studio` 与羊皮纸主题完全兼容；全仓门禁全绿（`check:arch`、`tsc`、Vitest 14/14、`clippy` 0 警告、Rust 43/43）、增量 Release 产物 `11.3 MB`，12 组多视角真机截屏（含内嵌 `Projects Mgr` 与 `dsh-dashboard`）目视对照 `projects-mgr` 高度一致且全部 `WM_CLOSE` 3 秒内 `ExitCode=0` 零残留。

## 任务与记录

| 编号 | 打算做什么 | 结果 | 记录 |
|---|---|---|---|
| 5.4.1 | 将 `projects-mgr` 完整暖纸三主题色板与表面层级规范写入用户级 Tauri 偏好，并对齐 `app-platform` 的 `theme.css` 与 `AGENTS.md` | 已完成 | `02054f0`：更新用户级 `~/.agents` 三份 Tauri 偏好文档，对齐工程 `AGENTS.md` 与防漂白三主题 `theme.css` |
| 5.4.2 | 重构顶栏、左侧高密度应用监控栏（透明贴纸行与聚焦高亮）与底栏，视觉 1:1 协同 `projects-mgr` | 已完成 | `dd8f253`：40px 无重蓝顶栏、扁平透明贴纸侧栏与 26px 底栏重构完成，Vitest 14/14 全绿 |
| 5.4.3 | 协同右侧内嵌控制条、主工作区、应用总览与设置面板四层色卡及克制主色规范，同步更新 Vitest 单测 | 已完成 | `6332fec`：通透 `--bg-surface` 内嵌控制条、总览/设置页主色克制与四层主题色卡落地，Vitest 14/14 全绿 |
| 5.4.4 | 跑通全仓静态检查、前后端单测、增量 Release 构建与多视角真机对比审图及 `WM_CLOSE` 零残留终验 | 已完成 | `e08625c`：修复 MCP 内嵌子应用顶栏/侧栏暖纸漂白，完成 11.3 MB Release 构建、12 组真机对比审图及全仓 43 Rust + 14 前端全绿终验 |

## 详细材料

- [施工计划：暖纸主题配色协同与Tauri开发偏好沉淀](施工计划：暖纸主题配色协同与Tauri开发偏好沉淀.md)
- [步骤 5：全局总览、工作集快捷启动与发布终验](../README.md)
- [执行路线图](../../学习目标实现步骤.md)
