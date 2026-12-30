import React from 'react';
import {
  EMPTY_UPDATE_STATUS,
  formatMemoryMb,
  themeLabel,
  type ThemeId,
  type UpdateStatus,
} from '../types';
import { useContextMenu, type ContextMenuEntry } from './ContextMenu';
import {
  IconCopy,
  IconDownload,
  IconFolder,
  IconRefresh,
  IconSettings,
  IconShieldCheck,
  IconSparkles,
} from './Icons';

interface StatusBarProps {
  totalApps: number;
  runningApps: number;
  embeddedApps: number;
  totalProcesses: number;
  totalMemoryBytes: number;
  theme: ThemeId;
  uiZoom: number;
  dataDir: string;
  version?: string;
  updateStatus?: UpdateStatus;
  dismissedUpdateVersion?: string | null;
  onOpenDataDir?: () => void;
  onCopyDataDir?: () => void;
  onOpenAppearanceSettings?: () => void;
  onOpenUpdateDialog?: () => void;
  onOpenWhatsNew?: () => void;
  onOpenUpdateSettings?: () => void;
  onCheckUpdate?: () => void;
  onDownloadUpdate?: () => void;
  onInstallUpdate?: () => void;
  onDismissUpdateVersion?: (version: string) => void;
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
  version = '0.1.0',
  updateStatus = EMPTY_UPDATE_STATUS,
  dismissedUpdateVersion = null,
  onOpenDataDir,
  onCopyDataDir,
  onOpenAppearanceSettings,
  onOpenUpdateDialog,
  onOpenWhatsNew,
  onOpenUpdateSettings,
  onCheckUpdate,
  onDownloadUpdate,
  onInstallUpdate,
  onDismissUpdateVersion,
}) => {
  const { openContextMenu } = useContextMenu();

  const offeredVersion = updateStatus.version || null;
  const isDismissed = Boolean(offeredVersion && dismissedUpdateVersion === offeredVersion);
  const showDownloading = updateStatus.state === 'downloading' && Boolean(offeredVersion);
  const showReady = updateStatus.state === 'ready' && Boolean(offeredVersion) && !isDismissed;
  const showAvailable =
    updateStatus.state === 'available' && Boolean(offeredVersion) && !isDismissed;
  const downloadPct =
    updateStatus.total && updateStatus.total > 0
      ? Math.min(100, Math.floor((updateStatus.received / updateStatus.total) * 100))
      : null;

  const handleVersionClick = () => {
    if (showDownloading || showReady || showAvailable) {
      onOpenUpdateDialog?.();
    } else if (onOpenWhatsNew) {
      onOpenWhatsNew();
    } else {
      onOpenUpdateSettings?.();
    }
  };

  const handleVersionContextMenu = (e: React.MouseEvent) => {
    const items: ContextMenuEntry[] = [
      {
        kind: 'header',
        id: 'sb-ver-head',
        label: `app-platform v${version}`,
        subtitle: offeredVersion
          ? showReady
            ? `新版本 v${offeredVersion} 已校验就绪`
            : showDownloading
              ? `正在下载 v${offeredVersion}`
              : `发现新版本 v${offeredVersion}`
          : '应用版本与自动更新',
      },
    ];

    if (showReady || showAvailable || showDownloading) {
      if (onOpenUpdateDialog) {
        items.push({
          kind: 'item',
          id: 'sb-upd-view',
          label: '查看更新内容',
          icon: <IconSparkles size={13} />,
          onSelect: onOpenUpdateDialog,
        });
      }
      if (showReady && onInstallUpdate) {
        items.push({
          kind: 'item',
          id: 'sb-upd-install',
          label: updateStatus.portable ? `运行 v${offeredVersion} 安装包` : `重启并更新到 v${offeredVersion}`,
          icon: <IconShieldCheck size={13} />,
          onSelect: onInstallUpdate,
        });
      }
      if (showAvailable && onDownloadUpdate) {
        items.push({
          kind: 'item',
          id: 'sb-upd-download',
          label: `下载 v${offeredVersion} 安装包`,
          icon: <IconDownload size={13} />,
          onSelect: onDownloadUpdate,
        });
      }
      if (offeredVersion && onDismissUpdateVersion && (showReady || showAvailable)) {
        items.push(
          { kind: 'separator', id: 'sb-upd-sep1' },
          {
            kind: 'item',
            id: 'sb-upd-dismiss',
            label: '此版本不再提醒',
            onSelect: () => onDismissUpdateVersion(offeredVersion),
          },
        );
      }
    } else {
      if (onCheckUpdate) {
        items.push({
          kind: 'item',
          id: 'sb-upd-check',
          label: '检查更新',
          icon: <IconRefresh size={13} />,
          onSelect: onCheckUpdate,
        });
      }
      if (onOpenWhatsNew) {
        items.push({
          kind: 'item',
          id: 'sb-upd-whatsnew',
          label: '查看本版本更新内容',
          icon: <IconSparkles size={13} />,
          onSelect: onOpenWhatsNew,
        });
      }
    }

    if (onOpenUpdateSettings) {
      items.push(
        { kind: 'separator', id: 'sb-upd-sep2' },
        {
          kind: 'item',
          id: 'sb-upd-settings',
          label: '打开更新设置',
          icon: <IconSettings size={13} />,
          onSelect: onOpenUpdateSettings,
        },
      );
    }

    openContextMenu(e, items, { ariaLabel: '版本与更新菜单' });
  };

  const handleDataDirContextMenu = (e: React.MouseEvent) => {
    const items: ContextMenuEntry[] = [
      {
        kind: 'header',
        id: 'sb-dir-head',
        label: '平台私有配置目录',
        subtitle: dataDir || '%LOCALAPPDATA%\\app-platform',
      },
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

  const versionButtonLabel = showReady
    ? `安装 v${offeredVersion}`
    : showDownloading
      ? downloadPct !== null
        ? `下载 v${offeredVersion} · ${downloadPct}%`
        : `正在下载 v${offeredVersion}`
      : showAvailable
        ? `新版本 v${offeredVersion}`
        : `v${version}`;

  const versionButtonTitle = showReady
    ? `app-platform v${offeredVersion} 已准备就绪。单击查看更新内容并安装，右键可不再提醒`
    : showDownloading
      ? `正在下载 v${offeredVersion}，单击查看下载进度与更新内容`
      : showAvailable
        ? `发现新版本 v${offeredVersion}。单击查看更新内容并下载，右键可不再提醒`
        : `当前版本 v${version}（单击查看本版本更新，右键检查更新或打开更新设置）`;

  return (
    <footer className="ap-statusbar">
      <div className="ap-status-group">
        <button
          type="button"
          className={`ap-status-ver-btn ap-mono ${
            showReady ? 'is-ready' : showDownloading || showAvailable ? 'is-update' : ''
          }`}
          onClick={handleVersionClick}
          onContextMenu={handleVersionContextMenu}
          title={versionButtonTitle}
          aria-label={versionButtonLabel}
        >
          {showReady && <IconShieldCheck size={11} />}
          {showDownloading && <IconDownload size={11} />}
          {showAvailable && <IconSparkles size={11} />}
          <span>{versionButtonLabel}</span>
        </button>

        <span className="ap-status-sep" aria-hidden="true">
          ·
        </span>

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
