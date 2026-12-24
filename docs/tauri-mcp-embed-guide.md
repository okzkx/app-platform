# Tauri 源码应用接入 `app-platform` / AGY 统一 MCP 内嵌协议最小规范

> 适用对象：自有源码的纯 Tauri 桌面应用（如 `feishu-claude-app` 或任意新建 Tauri v2 工程），希望在 `app-platform` 右侧像 Antigravity Global 插件一样**原生零损直显、自动同步暖纸/深色主题、无双顶栏套娃、多应用保活秒切**。

## 为什么统一走 SEP-1865 MCP App 协议？

- **一改两用**：同一套 `mcp_config.json` + 单文件 UI + `McpAppTransport` 同时通吃 `app-platform` 和 Antigravity Global 插件，不必维护两套适配代码。
- **零窗口冲突**：不依赖脆弱的 Windows `SetParent` 跨进程 HWND 硬塞，不出现双标题栏套娃、弹窗穿帮、中文输入法抢焦点或每个应用多吃 200 MB WebView2 进程。
- **自动视觉融为一体**：宿主通过标准 `ui/initialize` 与 `ui/notifications/host-context-changed` 下发主题色板与字体变量，内嵌界面自动随平台切换暖纸 / 深色 / 羊皮纸。

---

## 最小接入三件套（Checklist）

### 1. 根目录放置 `mcp_config.json`

在应用源码根目录提供标准 `mcp_config.json`，声明一个 stdio 本地 MCP 服务入口（支持原生 Rust `*-mcp.exe` 或 `node` 引导脚本，自动替换 `${PLUGIN_ROOT}` 与 `${PLUGIN_DATA}`）：

```json
{
  "mcpServers": {
    "my-app-mcp": {
      "command": "${PLUGIN_ROOT}/target/release/my-app-mcp.exe",
      "args": ["--data-dir", "${PLUGIN_DATA}"]
    }
  }
}
```

> 说明：`app-platform` 会把 `${PLUGIN_DATA}` 自动隔离到 `%LOCALAPPDATA%\app-platform\mcp-data\<appId>\`，绝不污染原工程目录，也不破坏 Antigravity 既有插件状态。

### 2. 服务端暴露单文件 UI 资源与业务 Tools

MCP 服务端通过 stdio JSON-RPC 2.0 实现以下四个标准方法：

1. `initialize`：完成协议握手并返回 `capabilities: { tools: {}, resources: {} }`。
2. `resources/list`：返回一个 `ui://<app-name>/app.html` 条目，`mimeType` 建议设为 `text/html;profile=mcp-app`。
3. `resources/read`：返回打包好的单文件 HTML（推荐 Vite + `vite-plugin-singlefile` 将 JS/CSS 内联进单份 HTML，确保离线与沙箱零外链依赖）。
4. `tools/call`：承接前端传来的业务工具调用，返回标准 `{ content, structuredContent }`。

### 3. 前端接通 SEP-1865 `postMessage` 桥与主题变量

在前端 `Transport` 层判断运行环境：当 `window.__TAURI_INTERNALS__` 不存在且 `window.parent !== window` 时进入 MCP 内嵌模式：

1. **握手**：向 `window.parent` 发送 `{ jsonrpc: "2.0", id: 1, method: "ui/initialize", params: { protocolVersion: "2025-11-21", appInfo: { name, version } } }`。
2. **隐藏冗余外框**：检测到处于内嵌模式后，自动隐藏自身的窗口控制按钮（`— □ ×`）与手动主题切换按钮，将窗口和主题权统一交给宿主。
3. **消费宿主色板**：读取返回结果 `hostContext.styles.variables` 并写入 `document.documentElement.style`，同时监听宿主推送的 `ui/notifications/host-context-changed` 通知以实时换肤。宿主稳定提供以下标准变量：
   - 背景：`--color-background-primary`、`--color-background-secondary`、`--color-background-tertiary`
   - 文字：`--color-text-primary`、`--color-text-secondary`、`--color-text-tertiary`
   - 边框：`--color-border-primary`、`--color-border-secondary`
   - 语义色：`--color-text-info`、`--color-text-success`、`--color-text-warning`、`--color-text-danger`
   - 字体：`--font-sans`、`--font-mono`
4. **转发调用**：所有原 Tauri `invoke()` 改由 `postMessage` 发 `{ jsonrpc: "2.0", id, method: "tools/call", params: { name, arguments } }` 透传宿主。

---

## 接入完成如何生效？

无需删除重建应用记录：在 `app-platform` 中选中该应用，点击指挥卡右上角的 **「重新探测」**（或本引导窗内的 **「已改造？立即重新检测」**），平台探测到根目录 `mcp_config.json` 后会自动将其升级为 **「Tauri / MCP 右侧直显」**，即刻在右侧原生铺开。
