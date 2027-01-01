# 应用聚合平台

> **app-platform** · 基于 **Tauri v2 + 纯 Rust 核心 + React/TypeScript** 的 Windows 本地应用聚合与实时管理工作台。

`app-platform` 把本机散落各处的**源码 EXE 工程**、遵循 **SEP-1865 MCP App 协议**的 Tauri / 插件应用，以及**普通无源码桌面软件**统一收拢到一个暖纸浮卡无边框工作台中，实现 **一键拉起、右侧直显、版本新鲜度感知与一键构建、实时运行态可见、全生命周期进程可控**。

---

## 核心特性

1. **三类本地应用一站自动探测聚合**
   - **源码 EXE 工程**（如 `F:\okzkx\bevy`）：自动识别 Cargo Workspace / CMake / .NET / Electron 构建目标（优先锁定 `target\release\*.exe`），支持多套启动方案、源码与产物新鲜度对比及按需触发增量构建。
   - **Tauri / MCP 右侧原生直显**（如 `projects-mgr`、`agent-mgr`、`agy-scenes`、`dsh_dashboard` 等）：纯 Rust 原生实现 **SEP-1865 MCP App 宿主** + Tauri 独立隔离域协议 `mcp-embed`，左侧点击右侧无缝铺开完整交互界面，实时同步暖纸 / 深色 / 浅白三套主题、多应用隐藏保活秒切与 LRU 内存上限治理；对尚未接入 MCP 的自有源码 Tauri（如 `feishu-claude-app`）提供独立启动管控与一键「最小接入规范 + 重新检测」。
   - **普通无源码安装目录**（如 `C:\Program Files\Everything`）：只读扫描自动筛掉 `Uninstall.exe`/`unins*`/`updater`/`crashpad` 等辅助程序，提取 Windows PE 高清图标与版本信息并缓存至私有目录，绝不向被聚合目录写入任何文件。

2. **跨启动源实时进程监控与窗口管控**
   - 纯 Win32 Toolhelp32 + `QueryFullProcessImageNameW` + `GetProcessMemoryInfo` 实时采集，无论应用由平台启动还是用户从外部启动，均在 2 秒内同步左侧 3px 状态竖条与内存胶囊。
   - 支持**一键置顶唤出窗口**（自动恢复最小化、避开 `14×14` 辅助窗、兼容托盘单实例）、**温和关闭（`WM_CLOSE`）**、**安全进程树强杀**（严格校验 PID 归属，绝不误杀未托管进程）、**一键重启**与独立「运行与进程」总控台。

3. **顺手的全局调度与日常常驻**
   - **应用总览与场景工作集**：顶部 4 项全局态势 KPI + 分组可折叠卡片网格；可自定义场景工作集一键错峰批量启动或批量温和关闭。
   - **独立设置面板与清爽顶栏**：主题切换（暖纸 / 深色 / 浅白可视化色卡）、`80%–150%` 原生 WebView 缩放、侧栏布局与排序、托盘常驻、退出回收策略、即时热生效的进程轮询间隔、MCP 保活上限与私有目录直达统一收拢进右侧独立设置面板（顶栏「设置」按钮、`Ctrl+,` 或点击底栏「主题 · 缩放」直达，修改外观与缩放时左侧工作区实时联动预览），顶栏告别拥挤。
   - **键盘流秒搜与历史导航**：`Ctrl+K` 全局模糊检索应用/工作集/快捷命令、`Alt+←` / `Alt+→` 访问历史往返、`Ctrl+1/2/3` 视图直切、`Ctrl+,` 开关设置面板、`Ctrl+/` 快捷键速查表、`Ctrl+=/−/0` 与 `Ctrl+滚轮` 原生缩放。
   - **可选系统托盘常驻**：在设置面板「窗口与托盘」可切换关闭按钮最小化到托盘；托盘右键支持显示主窗、运行计数、置顶应用快捷启动、新版本快捷更新入口与统一安全退出（自动清理托管 MCP 子进程，零残留）。

4. **Windows 简体中文双模式 NSIS 安装包、无头 CLI 与应用内自动更新（参考 Argus）**
   - **标准 NSIS 安装包**：支持简体中文向导并可在安装时自由选择「仅当前用户」或「所有用户（系统目录）」（`installMode: "both"`），同时附带免安装绿色便携版与纯 Rust 无头 CLI（`app-platform-cli.exe`）。
   - **应用内自动更新**：支持稳定/测试双通道、GitHub 直连与加速代理（`gh-proxy.com` / `gh-proxy.org` / 自定义 HTTPS）多线路自动回退、私有仓库可选安全令牌鉴权、HTTP `Range` 断点续传、SHA-256 完整性校验、跨重启缓存、状态栏版本与下载进度/安装徽章（右键支持「此版本不再提醒」）、Argus 风格多版本折叠 Markdown 更新详情对话框与 UAC 取消零重复弹窗保护。

---

## 快速开始与常用命令

### 环境要求

- Windows 10 / 11（内置 WebView2 Runtime）
- Rust `1.88+`（Edition 2024）与 Node.js `20+`

### 开发与测试

```powershell
# 安装前端依赖
npm install

# 启动本地开发模式（Vite 127.0.0.1:1426 + Tauri 桌面窗）
npm run tauri:dev

# 全套质量检查与自动化测试
npm run check:arch                                       # 纯 Rust 零 tauri 耦合与权限边界检查
npm run typecheck                                        # TypeScript 严格类型检查
npm run test                                             # Vitest 前端单元测试
cargo clippy --workspace --all-targets -- -D warnings    # Rust 静态零警告检查
cargo test --workspace                                   # 纯 Rust 单元 + 真实本机集成 + 性能压测
```

### 内容指纹增量 Release 构建

```powershell
# 增量构建（未改动源码时秒级命中 SHA-256 指纹缓存跳过；若 exe 被占用自动同盘避让更名）
npm run build:release

# 仅检查缓存是否命中（不实际编译）
npm run build:release:check

# 强制全量重编
npm run build:release:force
```

编译产物位于 `target\release\app-platform.exe`；支持传入 `--state-dir <隔离目录>` 以独立配置目录运行，默认私有状态存放于 `%LOCALAPPDATA%\app-platform\`。

### 打包 NSIS 安装包、无头 CLI 与项目级 `/release` 发版

```powershell
# 1. 一键同步版本号（四处同步：package.json / Cargo.toml / src-tauri/Cargo.toml / tauri.conf.json）
npm run release:bump -- 0.2.0
npm run release:verify -- v0.2.0

# 2. 构建 Windows x64 简体中文双模式 NSIS 安装包 + 便携版 + 无头 CLI + latest.json + SHA256SUMS.txt
npm run build:installer

# 3. 使用项目级令牌发布到 GitHub Releases（将令牌配置在未入库的 .env.release，模板见 .env.release.example）
npm run release:publish -- -Version 0.2.0
```

- **项目级发版 Skill**：日常发版可直接在本仓库对话中调用 `/release <版本号>`（定义见 [.agents/skills/release/SKILL.md](.agents/skills/release/SKILL.md)），自动完成版本同步、全仓门禁、NSIS 打包、静默安装冒烟与项目令牌发布。
- **纯 Rust 无头 CLI**：`app-platform-cli.exe` 支持 `--self-check --json`、`list --json`、`update status|auth|check [--download] [--simulate-version <ver>] --json`，便于终端脚本与 AI Agent 自动化调用。

---

## 架构与文档

- **更新日志**：见 [CHANGELOG.md](CHANGELOG.md)。
- **分层约束**：见 [AGENTS.md](AGENTS.md)（纯 Rust 业务层 `src/` 零 `tauri::*` 耦合，前端仅 `transport.ts` 与 `tauriHostBridge.ts` 接触 Tauri API）。
- **`app-platform.toml` 文本驱动声明规范（推荐）**：见 [docs/app-platform-manifest-guide.md](docs/app-platform-manifest-guide.md)。
- **Tauri 源码接入 MCP 右侧直显最小规范**：见 [docs/tauri-mcp-embed-guide.md](docs/tauri-mcp-embed-guide.md)。
- **开发路线图与全步骤实测记录**：见 [.agents/steps/学习目标实现步骤.md](.agents/steps/学习目标实现步骤.md)。
