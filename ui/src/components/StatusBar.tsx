import React from 'react';
import { formatMemoryMb, themeLabel, type ThemeId } from '../types';

interface StatusBarProps {
  totalApps: number;
  runningApps: number;
  embeddedApps: number;
  totalProcesses: number;
  totalMemoryBytes: number;
  theme: ThemeId;
  uiZoom: number;
  dataDir: string;
  onOpenAppearanceSettings?: () => void;
}

export const StatusBar: React.FC<StatusBarProps> = ({
  totalApps,
  runningApps,
  embeddedApps,
  totalProcesses,
  totalMemoryBytes,
  theme,
  uiZoom,
  dataDir,
  onOpenAppearanceSettings,
}) => {
  return (
    <footer className="ap-statusbar">
      <div className="ap-status-group">
        <span>
          <span className="ap-dot" />
          监控 <strong className="ap-mono">{totalApps}</strong> 项
        </span>
        <span>
          <span className={`ap-dot ${runningApps > 0 ? 'is-ok' : ''}`} />
          运行中 <strong className="ap-mono">{runningApps}</strong>
        </span>
        <span>
          <span className={`ap-dot ${embeddedApps > 0 ? 'is-accent' : ''}`} />
          内嵌活跃 <strong className="ap-mono">{embeddedApps}</strong>
        </span>
        {totalProcesses > 0 && (
          <span className="ap-mono">
            {totalProcesses} 进程 · {formatMemoryMb(totalMemoryBytes)}
          </span>
        )}
      </div>
      <div className="ap-status-group ap-mono" style={{ fontSize: 11, color: 'var(--fg-secondary)' }}>
        <span title={dataDir} style={{ color: 'var(--fg-muted)' }}>
          私有目录隔离
        </span>
        {onOpenAppearanceSettings ? (
          <button
            type="button"
            className="ap-status-btn ap-mono"
            onClick={onOpenAppearanceSettings}
            title="点击打开设置面板调整主题与原生缩放 (Ctrl+,)"
            aria-label="外观与缩放设置"
          >
            <span>主题: {themeLabel(theme)}</span>
            <span>·</span>
            <span>缩放 {Math.round(uiZoom * 100)}%</span>
          </button>
        ) : (
          <span>
            主题: {themeLabel(theme)} · 缩放 {Math.round(uiZoom * 100)}%
          </span>
        )}
      </div>
    </footer>
  );
};
