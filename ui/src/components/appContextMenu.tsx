import React from 'react';
import type { AppEntry, AppRuntimeSnapshot, FreshnessInfo } from '../types';
import type { ContextMenuEntry } from './ContextMenu';
import {
  IconBook,
  IconBuild,
  IconCopy,
  IconEmbed,
  IconExternal,
  IconFolder,
  IconLocate,
  IconPlay,
  IconRefresh,
  IconSettings,
  IconStar,
  IconStarFilled,
  IconStop,
  IconTerminal,
  IconX,
} from './Icons';

export interface AppContextMenuCallbacks {
  onSelectIntro?: (appId: string) => void;
  onOpenEmbedded?: (appId: string) => void;
  onStopEmbedded?: (appId: string, name: string) => void;
  onLaunchApp?: (appId: string) => void;
  onFocusApp?: (appId: string) => void;
  onGracefulCloseApp?: (appId: string) => void;
  onKillTreeApp?: (appId: string) => void;
  onRestartApp?: (appId: string) => void;
  onOpenUrl?: (url: string) => void;
  onStartBuild?: (appId: string) => void;
  onCancelBuild?: (appId: string) => void;
  onOpenInExplorer?: (path: string) => void;
  onRevealInExplorer?: (path: string) => void;
  onOpenInTerminal?: (path: string) => void;
  onCopyPath?: (path: string, label?: string) => void;
  onTogglePin?: (appId: string) => void;
  onEditApp?: (app: AppEntry) => void;
  onRedetectApp?: (appId: string) => void;
  onRemoveApp?: (appId: string, name: string) => void;
}

function normalizeCmp(path: string): string {
  return path.trim().replace(/[\\/]+/g, '\\').replace(/\\+$/, '').toLowerCase();
}

/** 构造应用卡片统一右键菜单项（左侧监控栏、应用管理中心、应用总览与运行进程台共用） */
export function buildAppContextMenuItems(
  app: AppEntry,
  rt: AppRuntimeSnapshot | undefined,
  isEmbedded: boolean,
  cb: AppContextMenuCallbacks,
  buildMeta?: { freshness?: FreshnessInfo | null; isBuilding?: boolean },
): ContextMenuEntry[] {
  const isMcp = app.kind === 'tauri_mcp';
  const isLocalService = app.kind === 'local_service';
  const activeProfile =
    app.profiles.find((p) => p.id === app.activeProfileId) ?? app.profiles[0] ?? null;
  const serviceUrl = activeProfile?.readyUrl || activeProfile?.links?.[0]?.url || null;
  const isRunning = Boolean(rt && rt.instanceCount > 0);
  const hasStandaloneExe = Boolean(
    app.mcp?.standaloneExe ||
      app.profiles.some((p) => p.exePath.trim().length > 0) ||
      (!isMcp && app.entryPath.trim().length > 0),
  );
  const entryDiffersFromRoot =
    app.entryPath.trim().length > 0 &&
    normalizeCmp(app.entryPath) !== normalizeCmp(app.rootPath);

  const items: ContextMenuEntry[] = [
    {
      kind: 'header',
      id: 'app-header',
      label: app.name,
      subtitle: app.rootPath || app.entryPath,
    },
  ];

  // 高频核心动作
  if (isMcp && cb.onOpenEmbedded) {
    items.push({
      kind: 'item',
      id: 'app-open-embed',
      label: isEmbedded ? '切入右侧直显画布' : '右侧直显打开',
      icon: <IconEmbed size={13} />,
      onSelect: () => cb.onOpenEmbedded?.(app.id),
    });
  }
  if (isMcp && isEmbedded && cb.onStopEmbedded) {
    items.push({
      kind: 'item',
      id: 'app-stop-embed',
      label: '停止右侧直显释放内存',
      icon: <IconStop size={12} />,
      onSelect: () => cb.onStopEmbedded?.(app.id, app.name),
    });
  }

  if (isRunning) {
    if (isLocalService) {
      if (serviceUrl && cb.onOpenUrl) {
        items.push({
          kind: 'item',
          id: 'app-open-service-url',
          label: '在浏览器中打开服务页面',
          icon: <IconExternal size={13} />,
          onSelect: () => cb.onOpenUrl?.(serviceUrl),
        });
      }
      if (cb.onKillTreeApp) {
        items.push({
          kind: 'item',
          id: 'app-stop-service',
          label: '停止服务（结束进程树）',
          icon: <IconStop size={12} />,
          danger: true,
          onSelect: () => cb.onKillTreeApp?.(app.id),
        });
      }
    } else {
      if (cb.onFocusApp) {
        items.push({
          kind: 'item',
          id: 'app-focus',
          label: '唤出置顶窗口',
          icon: <IconExternal size={13} />,
          onSelect: () => cb.onFocusApp?.(app.id),
        });
      }
      if (cb.onGracefulCloseApp) {
        items.push({
          kind: 'item',
          id: 'app-close',
          label: '温和关闭窗口',
          icon: <IconStop size={12} />,
          onSelect: () => cb.onGracefulCloseApp?.(app.id),
        });
      }
    }
    if (cb.onRestartApp) {
      items.push({
        kind: 'item',
        id: 'app-restart',
        label: isLocalService ? '重启服务' : '重启应用',
        icon: <IconRefresh size={13} />,
        onSelect: () => cb.onRestartApp?.(app.id),
      });
    }
  } else if (hasStandaloneExe && cb.onLaunchApp) {
    items.push({
      kind: 'item',
      id: 'app-launch',
      label: isMcp ? '另开独立桌面窗' : isLocalService ? '一键启动服务' : '一键启动应用',
      icon: isMcp ? <IconExternal size={13} /> : <IconPlay size={12} />,
      onSelect: () => cb.onLaunchApp?.(app.id),
    });
  }

  if (app.manifestPath && cb.onRevealInExplorer) {
    items.push({
      kind: 'item',
      id: 'app-reveal-manifest',
      label: '定位 app-platform.toml 清单',
      icon: <IconLocate size={13} />,
      onSelect: () => cb.onRevealInExplorer?.(app.manifestPath!),
    });
  }

  if (cb.onSelectIntro) {
    items.push({
      kind: 'item',
      id: 'app-intro',
      label: '查看应用介绍 (README)',
      icon: <IconBook size={13} />,
      onSelect: () => cb.onSelectIntro?.(app.id),
    });
  }

  const isBuildableSource = Boolean(
    buildMeta?.freshness?.isSourceProject ||
      app.kind === 'source_exe' ||
      app.kind === 'tauri_source' ||
      app.kind === 'local_service' ||
      app.buildConfig,
  );
  if (isBuildableSource) {
    if (buildMeta?.isBuilding && cb.onCancelBuild) {
      items.push({
        kind: 'item',
        id: 'app-cancel-build',
        label: '取消正在进行的构建',
        icon: <IconStop size={12} />,
        danger: true,
        onSelect: () => cb.onCancelBuild?.(app.id),
      });
    } else if (cb.onStartBuild) {
      const status = buildMeta?.freshness?.status;
      const buildLabel =
        status === 'missing_release'
          ? '构建 Release 产物'
          : status === 'outdated'
            ? '重新构建最新 Release'
            : '执行 Release 构建';
      items.push({
        kind: 'item',
        id: 'app-start-build',
        label: buildLabel,
        icon: <IconBuild size={13} />,
        title: buildMeta?.freshness?.hint || '按配置的构建指令生成最新 Release',
        onSelect: () => cb.onStartBuild?.(app.id),
      });
    }
  }

  // 系统位置与复制标配
  items.push({ kind: 'separator', id: 'sep-system' });

  if (cb.onOpenInExplorer && app.rootPath) {
    items.push({
      kind: 'item',
      id: 'app-open-explorer',
      label: '在资源管理器中打开',
      icon: <IconFolder size={13} />,
      title: `打开目录：${app.rootPath}`,
      onSelect: () => cb.onOpenInExplorer?.(app.rootPath),
    });
  }
  if (cb.onRevealInExplorer && entryDiffersFromRoot) {
    items.push({
      kind: 'item',
      id: 'app-reveal-entry',
      label: '在资源管理器中定位入口',
      icon: <IconLocate size={13} />,
      title: `定位并高亮：${app.entryPath}`,
      onSelect: () => cb.onRevealInExplorer?.(app.entryPath),
    });
  }
  if (cb.onOpenInTerminal && (app.rootPath || app.entryPath)) {
    items.push({
      kind: 'item',
      id: 'app-open-terminal',
      label: '在终端中打开',
      icon: <IconTerminal size={13} />,
      title: `在 ${app.rootPath || app.entryPath} 打开系统终端`,
      onSelect: () => cb.onOpenInTerminal?.(app.rootPath || app.entryPath),
    });
  }
  if (cb.onCopyPath && app.rootPath) {
    items.push({
      kind: 'item',
      id: 'app-copy-root',
      label: '复制应用目录路径',
      icon: <IconCopy size={13} />,
      onSelect: () => cb.onCopyPath?.(app.rootPath, '目录路径'),
    });
  }
  if (cb.onCopyPath && entryDiffersFromRoot) {
    items.push({
      kind: 'item',
      id: 'app-copy-entry',
      label: '复制入口文件路径',
      icon: <IconCopy size={13} />,
      onSelect: () => cb.onCopyPath?.(app.entryPath, '入口路径'),
    });
  }

  // 收藏置顶与管理维护
  items.push({ kind: 'separator', id: 'sep-manage' });

  if (cb.onTogglePin) {
    items.push({
      kind: 'item',
      id: 'app-toggle-pin',
      label: app.pinned ? '取消收藏置顶' : '收藏置顶',
      icon: app.pinned ? <IconStarFilled size={13} /> : <IconStar size={13} />,
      onSelect: () => cb.onTogglePin?.(app.id),
    });
  }
  if (cb.onEditApp) {
    items.push({
      kind: 'item',
      id: 'app-edit',
      label: '编辑应用与分组...',
      icon: <IconSettings size={13} />,
      onSelect: () => cb.onEditApp?.(app),
    });
  }
  if (cb.onRedetectApp) {
    items.push({
      kind: 'item',
      id: 'app-redetect',
      label: '重新探测应用',
      icon: <IconRefresh size={13} />,
      onSelect: () => cb.onRedetectApp?.(app.id),
    });
  }

  // 危险项：仅从平台清册移出
  if (cb.onRemoveApp) {
    items.push(
      { kind: 'separator', id: 'sep-danger' },
      {
        kind: 'item',
        id: 'app-remove',
        label: '从监控列表移除',
        icon: <IconX size={13} />,
        danger: true,
        title: '仅从平台清册移除，绝不删除磁盘原软件文件',
        onSelect: () => cb.onRemoveApp?.(app.id, app.name),
      },
    );
  }

  return items;
}
