import React from 'react';
import { formatMemoryMb, themeLabel, type ThemeId } from '../types';
import { useContextMenu, type ContextMenuEntry } from './ContextMenu';
import { IconCopy, IconFolder, IconSettings } from './Icons';

interface StatusBarProps {
  totalApps: number;
  runningApps: number;
  embeddedApps: number;
  totalProcesses: number;
  totalMemoryBytes: number;
  theme: ThemeId;
  uiZoom: number;
  dataDir: string;
  onOpenDataDir?: () => void;
  onCopyDataDir?: () => void;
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
  onOpenDataDir,
  onCopyDataDir,
  onOpenAppearanceSettings,
}) => {
  const { openContextMenu } = useContextMenu();

  const handleDataDirContextMenu = (e: React.MouseEvent) => {
    const items: ContextMenuEntry[] = [
      { kind: 'header', id: 'sb-dir-head', label: '平台私有配置目录', subtitle: dataDir || '%LOCALAPPDATA%\\app-platform' },
    ];
    if (onOpenDataDir) {
      items.push({
        kind: 'item',
        id: 'sb-dir-open',
        label: '在资源管理器中打开目录',
        icon: <IconFolder size={13} />,
        onSelect: onOpenDataDir,
      });
    }
    if (onCopyDataDir) {
      items.push({
        kind: 'item',
        id: 'sb-dir-copy',
        label: '复制目录路径',
        icon: <IconCopy size={13} />,
        onSelect: onCopyDataDir,
      });
    }
    if (onOpenAppearanceSettings) {
      items.push(
        { kind: 'separator', id: 'sb-dir-sep' },
        {
          kind: 'item',
          id: 'sb-dir-settings',
          label: '打开设置面板',
          icon: <IconSettings size={13} />,
          shortcut: 'Ctrl+,',
          onSelect: onOpenAppearanceSettings,
        },
      );
    }
    openContextMenu(e, items, { ariaLabel: '数据目录上下文菜单' });
  };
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
          <>
            <span className="ap-status-sep" aria-hidden="true">
              ·
            </span>
            <span className="ap-mono">
              {totalProcesses} 进程 · {formatMemoryMb(totalMemoryBytes)}
            </span>
          </>
        )}
      </div>
      <div className="ap-status-group ap-mono" style={{ fontSize: 11, color: 'var(--fg-secondary)' }}>
        <span
          title={dataDir ? `平台私有目录：${dataDir}（右键打开或复制）` : '平台清册私有存储'}
          style={{ color: 'var(--fg-muted)', cursor: 'context-menu' }}
          onContextMenu={handleDataDirContextMenu}
        >
          平台清册隔离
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
