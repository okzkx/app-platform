# `app-platform.toml` 声明式接入规范（`app-platform/v1`）

> **单一真相文本驱动**：任意本地应用（Tauri v2 双宿、纯 MCP 插件、Rust/C++/Go 源码 EXE、Node/Python 全栈 Web 本地服务、脚手架工具）只要在项目根目录放置一份 `app-platform.toml`，`app-platform` 即可零猜测完成自动识别、构建、启停、日志采集、进程树监控与页面直达。

## 为什么采用 `app-platform.toml`？

- **零跨技术栈膨胀**：平台不再猜测 `Cargo.toml` / `package.json` / `build-release.ps1` / 各种语言框架目录结构，所有启动、构建与产物核验口径统一由应用自行声明。
- **改文件即生效**：`app-platform` 在启动加载、重新探测与构建刷新时直接读取最新 `app-platform.toml` 同步元数据与方案。
- **与 `mcp_config.json` 兼容**：Tauri / MCP 双宿工程仍保留 `mcp_config.json` 供 Antigravity 插件宿主识别，同时在 `app-platform.toml` 的 `[mcp]` 节给出完整右侧直显、独立窗与构建方案声明。

---

## 完整字段说明（`schema = "app-platform/v1"`）

```toml
schema = "app-platform/v1"
name = "应用显示名"                 # 可选；省略时依次回退 README 一级标题 -> 目录名
kind = "tauri_mcp"                  # 可选：tauri_mcp | source_exe | local_service | tauri_source | desktop_exe（省略时按声明字段自动归类）
group = "效率插件"                  # 可选默认分组：效率插件 / 源码工程 / 游戏工程 / 桌面工具 / 默认分组
tech = "Tauri v2 + MCP"             # 可选技术形态标签（展示在指挥卡徽标）
readme = "README.md"                # 可选介绍文档相对路径，默认自动识别 README.md
icon = "src-tauri/icons/icon.ico"   # 可选应用图标相对路径（支持 .ico/.png/.exe）

# 可选：SEP-1865 MCP 右侧直显配置（声明此节后自动支持右侧原生直显）
[mcp]
server_name = "my-app"
command = "./target/release/my-app-mcp.exe"
args = ["--mcp", "--plugin-root=${PLUGIN_ROOT}", "--data_dir=${PLUGIN_DATA}"]
standalone_exe = "./target/release/my-app.exe"   # 可选：顶沿「另开独立窗」可执行文件

# 可选：一套或多套启动方案（支持 .exe 路径，也支持 PATH 命令如 pnpm / node / python / pwsh）
[[profiles]]
id = "dev"
name = "开发模式"
command = "pnpm"                    # 相对路径按项目根展开；裸命令自动走系统 PATH（Windows 自动兼容 .cmd/.bat）
args = ["dev"]
working_dir = "."                   # 可选，相对项目根，默认 "."
hide_console = true                 # 可选，后台服务建议 true；原生 GUI exe 建议 false
ready_url = "http://127.0.0.1:5173" # 可选：本地 HTTP 服务就绪探活地址
open_mode = "browser"               # 可选："none"（默认）| "browser"（一键浏览器打开）| "embed"（支持右侧 iframe 预览）
links = [                           # 可选：快捷入口链接
  { label = "打开主界面", url = "http://127.0.0.1:5173/" },
]
# [profiles.env]
# NODE_ENV = "development"

# 可选：按需触发的构建方案（default = true 为默认推荐方案，严禁静默自动编译）
[[builds]]
id = "mcp_default"
label = "MCP 服务 + 前端（默认）"
description = "仅更新右侧直显所需的 MCP 服务端与单文件前端"
command = "pwsh"                    # Windows 缺 pwsh 时平台自动回退 powershell
args = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "scripts/build-release.ps1", "-Target", "agy,mcp"]
working_dir = "."
default = true

# 可选：需要校验新鲜度的 Release 产物列表（存在此节时直接按声明核验，跳过旧启发式猜测）
[[artifacts]]
label = "MCP 服务"
path = "target/release/my-app-mcp.exe"
watch = ["src", "Cargo.toml", "Cargo.lock"]   # 可选：限定关注的源码目录/文件；省略时扫描工程常见源码目录
optional = false                              # 可选：true 表示未构建或过期不阻断整体「最新」判定
```

---

## 三类常见最小模板

### 1. Tauri v2 + MCP 双宿工程（`/tauri` 标配）

```toml
schema = "app-platform/v1"
name = "我的工作台"
group = "效率插件"
tech = "Tauri v2 + MCP"

[mcp]
server_name = "my-workbench"
command = "./target/release/my-workbench-mcp.exe"
args = ["--mcp", "--plugin-root=${PLUGIN_ROOT}", "--data_dir=${PLUGIN_DATA}"]
standalone_exe = "./target/release/my-workbench.exe"

[[builds]]
id = "mcp_default"
label = "MCP 服务 + 前端（默认）"
description = "构建右侧直显所需的 MCP 服务端与单文件前端"
command = "pwsh"
args = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "scripts/build-release.ps1", "-Target", "agy,mcp"]
default = true

[[builds]]
id = "full_all"
label = "全套构建（含桌面 Release）"
description = "同步构建前端、MCP 服务端与独立桌面 Release"
command = "pwsh"
args = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "scripts/build-release.ps1", "-Target", "all"]

[[artifacts]]
label = "MCP 服务"
path = "target/release/my-workbench-mcp.exe"
watch = ["src", "Cargo.toml", "Cargo.lock"]

[[artifacts]]
label = "MCP 前端包"
path = "dist/agy-app.html"
watch = ["ui/src", "package.json"]

[[artifacts]]
label = "桌面 Release"
path = "target/release/my-workbench.exe"
watch = ["src", "src-tauri/src", "src-tauri/tauri.conf.json", "ui/src"]
optional = true
```

### 2. 源码 EXE 工程（Rust / C++ / Go / .NET）

```toml
schema = "app-platform/v1"
name = "灰烬渲染器"
group = "源码工程"
tech = "Rust / Cargo"

[[profiles]]
id = "release"
name = "Release 默认"
command = "./target/release/ash_renderer.exe"
hide_console = false

[[builds]]
id = "release"
label = "Release 构建"
command = "cargo"
args = ["build", "--release", "--bin", "ash_renderer"]
default = true

[[artifacts]]
label = "Release 主程序"
path = "target/release/ash_renderer.exe"
watch = ["ash_renderer", "Cargo.toml", "Cargo.lock"]
```

### 3. 全栈 Web / 本地服务工程（Node / Python / Go Web）

```toml
schema = "app-platform/v1"
name = "MapleHeart"
group = "游戏工程"
tech = "Node / TypeScript"

[[profiles]]
id = "dev"
name = "开发模式（含 Editor）"
command = "pnpm"
args = ["dev"]
hide_console = true
ready_url = "http://127.0.0.1:5173/studio"
open_mode = "embed"
links = [
  { label = "打开 Editor", url = "http://127.0.0.1:5173/studio" },
  { label = "进入游戏", url = "http://127.0.0.1:5173/" },
  { label = "非代码测试台", url = "http://127.0.0.1:5173/studio/tests" },
]

[[profiles]]
id = "release"
name = "纯净正式游戏包"
command = "node"
args = ["dist-release/server/index.mjs"]
hide_console = true
ready_url = "http://127.0.0.1:3000/"
open_mode = "browser"
links = [
  { label = "进入游戏", url = "http://127.0.0.1:3000/" },
]

[[builds]]
id = "game"
label = "导出纯净游戏包"
command = "pnpm"
args = ["build:game"]
default = true

[[artifacts]]
label = "纯净服务端入口"
path = "dist-release/server/index.mjs"
watch = ["apps/server/src", "packages/shared/src"]

[[artifacts]]
label = "纯净前端入口"
path = "dist-release/public/index.html"
watch = ["apps/client/src", "packages/shared/src"]
```
