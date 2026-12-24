import React from 'react';
import type { AppEntry } from '../types';
import { IconRefresh, IconX } from './Icons';

interface McpGuideModalProps {
  app: AppEntry;
  onRedetect: () => Promise<void>;
  onClose: () => void;
}

const SAMPLE_CONFIG = `{
  "mcpServers": {
    "my-app-mcp": {
      "command": "\${PLUGIN_ROOT}/target/release/my-app-mcp.exe",
      "args": ["--data-dir", "\${PLUGIN_DATA}"]
    }
  }
}`;

export const McpGuideModal: React.FC<McpGuideModalProps> = ({
  app,
  onRedetect,
  onClose,
}) => {
  const [checking, setChecking] = React.useState(false);

  const handleCheck = async () => {
    setChecking(true);
    try {
      await onRedetect();
      onClose();
    } finally {
      setChecking(false);
    }
  };

  return (
    <div className="ap-modal-overlay" onClick={onClose}>
      <div
        className="ap-modal"
        style={{ width: 'min(640px, 94vw)' }}
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label="Tauri 源码应用 MCP 右侧直显接入指南"
      >
        <div className="ap-modal-head">
          <h3>接入 SEP-1865 MCP 右侧直显 · {app.name}</h3>
          <button
            type="button"
            className="ap-icon-btn"
            onClick={onClose}
            aria-label="关闭指南"
          >
            <IconX size={13} />
          </button>
        </div>

        <div className="ap-modal-body" style={{ gap: 12 }}>
          <div style={{ fontSize: 12.5, color: 'var(--fg-secondary)', lineHeight: 1.6 }}>
            当前应用 <span className="ap-mono">{app.rootPath}</span> 已识别为 Tauri
            源码工程，但目录内暂未检测到 <code className="ap-mono">mcp_config.json</code>
            。只需补齐以下 3 项最小改造，即可同时在 <strong>app-platform 右侧</strong> 与{' '}
            <strong>Antigravity Global</strong> 中零损直显并自动同步暖纸/深色主题：
          </div>

          <div
            className="ap-card"
            style={{ padding: '12px 14px', display: 'flex', flexDirection: 'column', gap: 9 }}
          >
            <div style={{ fontSize: 12.5 }}>
              <strong>1. 根目录放置 mcp_config.json</strong>
              <span style={{ color: 'var(--fg-secondary)' }}>
                {' '}— 声明 stdio 本地 MCP 入口（支持 <code>*-mcp.exe</code> 或{' '}
                <code>node launch-mcp.mjs</code>）。
              </span>
            </div>
            <pre
              className="ap-mono"
              style={{
                margin: 0,
                padding: '9px 11px',
                borderRadius: 'var(--radius-sm)',
                background: 'var(--bg-canvas)',
                border: '1px solid var(--border-subtle)',
                fontSize: 11.5,
                overflowX: 'auto',
              }}
            >
              {SAMPLE_CONFIG}
            </pre>

            <div style={{ fontSize: 12.5 }}>
              <strong>2. 服务端暴露单文件 HTML 资源</strong>
              <span style={{ color: 'var(--fg-secondary)' }}>
                {' '}— 在 <code>resources/list</code> 与 <code>resources/read</code> 返回{' '}
                <code>ui://&lt;app&gt;/app.html</code>（推荐 <code>vite-plugin-singlefile</code>）。
              </span>
            </div>

            <div style={{ fontSize: 12.5 }}>
              <strong>3. 前端对接 SEP-1865 postMessage 桥</strong>
              <span style={{ color: 'var(--fg-secondary)' }}>
                {' '}— 发送 <code>ui/initialize</code>、通过 <code>tools/call</code> 调后端、隐藏独立窗口按钮并消费{' '}
                <code>ui/notifications/host-context-changed</code> 主题变量。
              </span>
            </div>
          </div>

          <div style={{ fontSize: 11.5, color: 'var(--fg-muted)' }}>
            完整接入规范文档已沉淀于本仓库 <span className="ap-mono">docs/tauri-mcp-embed-guide.md</span>。
          </div>
        </div>

        <div className="ap-modal-foot">
          <button type="button" className="ap-btn" onClick={onClose}>
            稍后再说
          </button>
          <button
            type="button"
            className="ap-btn ap-btn-primary"
            disabled={checking}
            onClick={() => void handleCheck()}
          >
            <IconRefresh size={12} />
            <span>{checking ? '检测中...' : '已改造？立即重新检测'}</span>
          </button>
        </div>
      </div>
    </div>
  );
};
