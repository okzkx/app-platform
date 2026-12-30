# 施工计划：NSIS 安装包与 GitHub 自动更新发布体系

让 `app-platform` 严格遵循个人 Tauri 桌面规范完成 Windows NSIS 中文双模式安装包交付、参考 Argus 打造顺手可靠的应用内自动发现更新与断点续传下载体验，并正式发布首个 GitHub Release（`v0.2.0`），绝不触碰仓库可见性或破坏已有聚合/监控/MCP 核心能力。

> 状态：**✅ 全段收官**（2026-12-30 收官）｜ 归属：[步骤 6：NSIS 安装包与 GitHub 自动更新发布体系](README.md) ｜ 编号：`6.1`、`6.2`、`6.3`

## 一、当前现状核实

逐项核查工程源码、依赖、本机打包工具与远端仓库现状如下：

1. **NSIS 打包配置尚缺语言与安装模式规范** — 属实（出处：`src-tauri/tauri.conf.json`）
   - 当前 `bundle` 仅配置 `"active": true`、`"targets": ["nsis"]` 和图标列表，尚未声明 `bundle.windows.nsis.installMode: "both"` 与 `languages: ["SimpChinese", "English"]`，也未加入 `scripts/check-arch.mjs` 架构守护校验。
   - 本机已预装 Tauri NSIS 3.13（`%LOCALAPPDATA%\tauri\NSIS-3.13\makensis.exe`）及 `nsis_tauri_utils-0.6.1`，且 `@tauri-apps/cli` Schema 确认支持 `installMode: "both"`、`languages`、`displayLanguageSelector`、`installerIcon`、`uninstallerIcon`。
2. **纯 Rust 业务层已零耦合，具备直接落位更新引擎与无头 CLI 的基础** — 属实（出处：`Cargo.toml`、`src/lib.rs`、`scripts/check-arch.mjs`）
   - 根 crate `app-platform` 完全不含 `tauri` 依赖，本地 Cargo 缓存已存在 `ureq 3.6.0`（支持 `rustls-no-provider` + `ring` + `platform-verifier` + `win-system-proxy` + `gzip`，天然兼容 Windows 系统代理与系统根证书且零 Tokio 负担）、`semver 1.0.28`、`url 2.5.9`、`sha2 0.10.9`。
   - 仓库尚未提供独立的纯 Rust 无头 CLI 二进制（`app-platform-cli`），仅在主桌面 `src-tauri/src/main.rs` 具备 `--version` / `--self-check`。
3. **前端已有完善的设置面板、底部状态栏与暖纸/深色/浅白三主题体系** — 属实（出处：`ui/src/components/SettingsPanel.tsx`、`ui/src/components/StatusBar.tsx`、`ui/src/styles/theme.css`）
   - 顶栏已完成减负（仅留导航、高频动作、单个设置按钮与窗口三键）；设置面板已有 5 个分类标签，非常适合新增「应用更新」分组而不污染顶栏；状态栏具备自定义右键菜单能力，可直接承接 Argus 风格的版本号/更新进度/安装入口与「此版本不再提醒」。
4. **GitHub 远端仓库现状与私有仓库兼容要点** — 属实（出处：`gh repo view okzkx/app-platform` 与 `gh release list`）
   - 远端仓库 `okzkx/app-platform` 当前存在且已登录 `gh`（账号 `okzkx`，含 `repo`/`workflow` 权限），当前尚无任何 Release，且仓库属性为 `PRIVATE`。
   - 因此自动更新引擎必须同时兼顾两种场景：① 公开仓库下直接拉取 `releases/latest/download/latest.json`（及 `beta.json`）并支持 `gh-proxy.com` / `gh-proxy.org` / 自定义 HTTPS 加速代理（完全对齐 Argus）；② 仓库处于私有状态时（未鉴权直连返回 404），通过 GitHub REST API + 可选个人只读令牌 / 环境变量 / 本机已登录 `gh` 凭据（仅内存使用、绝不打印落日志）无缝发现并下载私有 Release 资产。

## 二、分段拆解与验收标准

### 6.1 NSIS 规范安装包与纯 Rust 自动更新引擎

- **一句话目标**：补齐 `/tauri` 规范的 NSIS 中文双模式配置与纯 Rust 无头 CLI，并在零 Tauri 耦合的核心层实现参考 Argus 的多线路发现、断点续传下载、SHA-256 校验与 UAC 容错安装引擎。
- **小步拆解**：
  - `6.1.1`：完善 `src-tauri/tauri.conf.json` 的 NSIS `both` + `SimpChinese`/`English` 与发布者元数据，扩展 `scripts/check-arch.mjs` 守护该规范；新增独立纯 Rust 无头 CLI（`app-platform-cli`，支持 `--help`/`--version`/`--self-check`/`--json` 与 `list`/`update` 子命令）。
  - `6.1.2`：在 `src/updater/` 实现更新状态机、偏好字段扩展（`autoCheckUpdates`/`updateNotify`/`showWhatsNewAfterUpdate`/`updateChannel`/`updateRoute`/`updateProxy`/`dismissedUpdateVersion`/`lastSeenVersion`，旧配置无损向后兼容）、多源路由（GitHub 直连 / 加速代理 / GitHub Releases API 与私有仓库安全鉴权）与版本比较/预发布通道过滤。
  - `6.1.3`：实现支持 HTTP `Range`/`If-Range`/重叠尾部校验的断点续传下载器（`update-download.part`）、SHA-256 完整性校验、跨重启 `pending.json` 缓存恢复与撤回清理、安装版/便携版探测，以及基于 Win32 `ShellExecuteExW` 的安全安装器拉起（捕获 `ERROR_CANCELLED` 取消 UAC，绝不二次弹窗）与后台定时检查线程。
  - `6.1.4`：接入 `AppPlatformService` 门面与 `src-tauri` 薄命令转发、`ap://update-status` 实时事件推送、系统托盘动态更新菜单/提示以及 `--updated` 重启标记；补齐覆盖本地 `TcpListener` 模拟断网续传、篡改拒绝、通道切换与 CLI 输出的纯 Rust 集成测试。
- **独立验收（判定线）**：`npm run check:arch`、`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace` 全绿；`app-platform-cli --self-check --json` 与本地模拟更新服务器全链路测试（发现 → 分段下载 → 断点续传 → SHA-256 校验 → 跨重启恢复 → 篡改拒绝）全部通过。
- **明确不碰**：本段不改动前端 UI 组件视觉与发版 GitHub Release 操作。

### 6.2 Argus 风格自动更新界面与全链路微动效

- **一句话目标**：按 Argus 的产品体验与 `/tauri` 暖纸/深色/浅白三主题和双态动效规范，把自动发现、下载进度、更新日志、一键更新与提醒克制地融进现有工作台。
- **小步拆解**：
  - `6.2.1`：同步扩展前端类型 `ui/src/types.ts`、`ui/src/transport.ts` 跨端接口与预览模式仿真，并落地遵循 `/tauri` 规范的双态进出场 Hook（`usePresence` + `useRetainedValue` + `prefers-reduced-motion` 降级）。
  - `6.2.2`：在 `SettingsPanel` 新增「应用更新」分类（当前版本与形态标签、状态卡片与实时下载进度条、检查/下载/取消/重启更新按钮、自动检查/后台下载/提醒/更新后展示开关、稳定/测试通道、下载线路与代理预设/自定义 HTTPS 校验、可选私有仓库令牌管理）。
  - `6.2.3`：升级 `StatusBar`（显示版本号、下载百分比胶囊、新版本/安装强调徽章及右键「查看更新内容 / 检查更新 / 此版本不再提醒」自定义菜单）、新增 Argus 风格 `UpdateDialog`（版本对比箭头、来源与 SHA-256 校验徽章、多版本可折叠 Markdown 更新日志、进度条与 UAC 提示）、右下角轻量 `UpdateNoticeToast` 与 `Ctrl+K` 命令入口，并接通更新后首次启动展示「本版本更新内容」。
  - `6.2.4`：补齐前端单元测试（覆盖各更新态、代理校验、右键不再提醒、对话框渲染与偏好保存）并启动本地 Vite 用内置浏览器检查暖纸/深色/浅白三主题排版与双态动效。
- **独立验收（判定线）**：`npm run check:arch`、`npm run typecheck`、`npm run test` 全绿；顶栏保持清爽零配置堆砌；内置浏览器三主题视觉与交互验收无遮挡、无溢出、无闪烁。
- **明确不碰**：本段不修改版本号或推送 GitHub Release。

### 6.3 发版流水线、NSIS 真机终验与 GitHub 首次 Release 发布

- **一句话目标**：补齐版本同步、清单生成与 GitHub Actions 自动发版流水线，打包并实机冒烟验证 `v0.2.0` NSIS 安装包与桌面多视角画面，最终合入主干并发布首个真实 GitHub Release 到 `okzkx/app-platform` 且实测连通闭环。
- **小步拆解**：
  - `6.3.1`：新增 `CHANGELOG.md`、发版辅助脚本 `scripts/release.mjs`（版本号一致性核验、`latest.json`/`beta.json` 与 `SHA256SUMS.txt` 自动生成）、打包脚本 `scripts/build-installer.ps1`（执行 `tauri build --bundles nsis` 并归档安装包与便携版执行文件），以及 `.github/workflows/release.yml` 自动发版工作流，更新 `README.md` 与 `package.json` 脚本入口。
  - `6.3.2`：将工程版本统一升级为 `0.2.0`，完成全量构建、NSIS 中文双模式安装包打包（`app-platform_0.2.0_x64-setup.exe`）与便携版归档（`app-platform_0.2.0_x64.exe`），在临时目录执行真实 NSIS 静默安装 + 安装产物核验 + 静默卸载冒烟测试，再扩展 `scripts/verify-desktop.ps1` 跑通暖纸/深色/浅白/`130%` 缩放与设置面板更新页多视角真机截屏审图及 `WM_CLOSE` 零残留终验。
  - `6.3.3`：完成步骤 `6.1`～`6.3` 及步骤 `6` 两级分支收官合入 `main` 并推送，创建 `v0.2.0` 标签并在 `okzkx/app-platform` 发布首个正式 GitHub Release（附 NSIS 安装包、便携版、`latest.json`、`SHA256SUMS.txt` 与中文说明），最后用 `app-platform-cli` 实测从真实 GitHub Release 发现更新（模拟旧版本 `0.1.0` 实测拉取、下载与 SHA-256 校验，以及以 `0.2.0` 实测返回已是最新）验证闭环彻底跑通。
- **独立验收（判定线）**：全仓静态检查与测试 0 警告全绿；NSIS 安装包可静默安装并干净卸载；真机多视角审图与 `WM_CLOSE` 全部通过；`gh release view v0.2.0` 资产完整且客户端对真实 GitHub Release 的检查与下载校验 100% 通过。
- **明确不碰**：不把 `target/`、`target/release-dist/`、安装测试临时目录或真机截屏入库；不修改仓库私有/公开属性。
