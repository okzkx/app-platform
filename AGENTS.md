# app-platform 工程指南与验证口径

`app-platform` 是基于 **Tauri v2 + 纯 Rust 核心 + React/TypeScript** 的 Windows 本地应用聚合与实时管理桌面平台。

## 架构铁律

1. **纯 Rust 业务层零 `tauri::*` 耦合**：根目录 crate `app-platform`（`src/`）承载全部业务逻辑（清册存储、三类应用探测、PE 图标提取、多方案启动与环形日志、跨启动源进程监控与窗口管控、SEP-1865 MCP 宿主、工作集与导航）。`src-tauri/` 仅作为极薄 Tauri v2 命令与事件转发壳。
2. **前端跨端调用统一收口**：除 `ui/src/transport.ts` 与 `ui/src/host/tauriHostBridge.ts` 外，禁止任何组件直接导入 `@tauri-apps/*`。
3. **私有状态零侵入**：应用清册、图标缓存、运行日志与偏好统一落盘至 `%LOCALAPPDATA%\app-platform\`（支持 `--state-dir` 隔离），严禁向被聚合的源码目录或软件安装目录写入任何私有文件。
4. **安全操作红线**：移除应用只移出清册绝不删除磁盘原软件；进程终止严格校验 PID 归属受管应用进程树；所有 Windows 子进程后台调用附带 `CREATE_NO_WINDOW`。
5. **暖纸浮卡与无边框规范**：严格对齐 `projects-mgr` 标杆主视觉，提供三套清晰区分的主题（默认暖纸浅色：画布 `#f8f4d8` / 顶栏 `#f2eccd` / 侧栏 `color-mix(86% #f4efd2, #efe9ca)` / 浮卡与二级控制条 `#fcfcf3` / 抬升与底栏 `#efe9ca` / 边 `#ddd6b8` / 深墨蓝 `#1b568e`，兼配深色模式与清爽浅白模式 `clean_white`）；顶栏零实心重蓝大块、左侧监控栏坚持透明扁平贴纸行仅选中项轻浮高亮；离线拉丁可变字体 + 防截断中文回退栈；`decorations: false` + `shadow: true` 无边框自定义集成标题栏；`80%–150%` 原生 `WebviewWindow::set_zoom`。

## 权威验证命令

- 前端类型检查：`npm run typecheck`
- 前端单元测试：`npm run test`
- Rust 静态检查：`cargo clippy --workspace --all-targets -- -D warnings`
- Rust 自动化测试：`cargo test --workspace`
- 架构零耦合检查：`npm run check:arch`
- 前端生产构建：`npm run build`
- 桌面 Release 打包：`npm run tauri:build`（或步骤 5.2 后的 `npm run build:release`）
- 真机验收：启动编译产物 `target/release/app-platform.exe`（配 `--state-dir` 临时隔离），调用 DPI 感知 `EnumWindows` + `PrintWindow` 截屏落 `%TEMP%` 实看审图，并发送 `WM_CLOSE` 验证 3 秒内 `ExitCode=0` 退出。
