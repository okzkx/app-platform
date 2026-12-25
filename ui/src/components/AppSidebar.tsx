import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  appKindLabel,
  formatMemoryMb,
  type AppEntry,
  type AppRuntimeSnapshot,
  type SidebarFilter,
  type SidebarSort,
} from '../types';
import { useContextMenu } from './ContextMenu';
import {
  buildAppContextMenuItems,
  type AppContextMenuCallbacks,
} from './appContextMenu';
import {
  IconCheck,
  IconEmbed,
  IconManage,
  IconPin,
  IconPinFilled,
  IconPlay,
  IconPlus,
  IconSearch,
  IconSort,
  IconStop,
  IconX,
} from './Icons';

interface AppSidebarProps {
  width: number;
  apps: AppEntry[];
  selectedAppId: string | null;
  manageActive?: boolean;
  filter: SidebarFilter;
  sort: SidebarSort;
  runtimeByApp: Record<string, AppRuntimeSnapshot>;
  embeddedAppIds?: Set<string>;
  onResizeWidth: (width: number) => void;
  onResizeCommit: (width: number) => void;
  onChangeFilter: (filter: SidebarFilter) => void;
  onChangeSort: (sort: SidebarSort) => void;
  onSelectManage?: () => void;
  onSelectApp: (appId: string) => void;
  onQuickEmbed?: (appId: string) => void;
  onQuickLaunch?: (appId: string) => void;
  onQuickFocus?: (appId: string) => void;
  onQuickClose?: (appId: string) => void;
  onTogglePin: (appId: string) => void;
  onRemoveApp: (appId: string, name: string) => void;
  onOpenAddModal: () => void;
  contextMenuCallbacks?: AppContextMenuCallbacks;
}

const FILTER_OPTIONS: { id: SidebarFilter; label: string; tone?: string }[] = [
  { id: 'all', label: '全部' },
  { id: 'running', label: '运行中', tone: 'has-running' },
  { id: 'embedded', label: '右侧内嵌', tone: 'has-embedded' },
  { id: 'source_exe', label: '源码', tone: 'has-source' },
  { id: 'desktop_exe', label: '普通软件' },
];

const SORT_OPTIONS: { id: SidebarSort; label: string }[] = [
  { id: 'default', label: '默认排序' },
  { id: 'running_first', label: '运行优先' },
  { id: 'recent', label: '最近使用' },
  { id: 'name_asc', label: '名称 A-Z' },
];

function shortKindTag(kind: AppEntry['kind']): string {
  switch (kind) {
    case 'tauri_mcp':
      return 'MCP';
    case 'tauri_source':
      return 'Tauri';
    case 'source_exe':
      return '源码 EXE';
    case 'desktop_exe':
      return '软件';
  }
}

export const AppSidebar: React.FC<AppSidebarProps> = ({
  width,
  apps,
  selectedAppId,
  manageActive = false,
  filter,
  sort,
  runtimeByApp,
  embeddedAppIds,
  onResizeWidth,
  onResizeCommit,
  onChangeFilter,
  onChangeSort,
  onSelectManage,
  onSelectApp,
  onQuickEmbed,
  onQuickLaunch,
  onQuickFocus,
  onQuickClose,
  onTogglePin,
  onRemoveApp,
  onOpenAddModal,
  contextMenuCallbacks,
}) => {
  const { openContextMenu } = useContextMenu();
  const [query, setQuery] = useState('');
  const [dragging, setDragging] = useState(false);
  const [sortOpen, setSortOpen] = useState(false);
  const startXRef = useRef(0);
  const startWidthRef = useRef(width);
  const sortWrapRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!sortOpen) return;
    const onDocDown = (e: MouseEvent) => {
      if (sortWrapRef.current && !sortWrapRef.current.contains(e.target as Node)) {
        setSortOpen(false);
      }
    };
    document.addEventListener('mousedown', onDocDown);
    return () => document.removeEventListener('mousedown', onDocDown);
  }, [sortOpen]);

  const isRunningApp = (appId: string) => {
    const rt = runtimeByApp[appId];
    return Boolean(rt && (rt.instanceCount > 0 || rt.mcpEmbeddedActive));
  };

  const counts = useMemo(() => {
    let running = 0;
    let embedded = 0;
    let source = 0;
    let desktop = 0;
    let activeEmbedded = 0;
    let totalMem = 0;

    for (const app of apps) {
      const rt = runtimeByApp[app.id];
      const hasInst = Boolean(rt && rt.instanceCount > 0);
      const hasEmbed = Boolean(rt?.mcpEmbeddedActive || embeddedAppIds?.has(app.id));
      if (hasInst || hasEmbed) running += 1;
      if (hasEmbed) activeEmbedded += 1;
      if (app.kind === 'tauri_mcp') embedded += 1;
      if (app.kind === 'source_exe') source += 1;
      if (app.kind === 'desktop_exe') desktop += 1;
      if (rt) totalMem += rt.totalMemoryBytes;
    }

    return {
      all: apps.length,
      running,
      embedded,
      source_exe: source,
      desktop_exe: desktop,
      activeEmbedded,
      totalMem,
    };
  }, [apps, runtimeByApp, embeddedAppIds]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = apps.filter((app) => {
      const rt = runtimeByApp[app.id];
      const running = Boolean(
        (rt && (rt.instanceCount > 0 || rt.mcpEmbeddedActive)) || embeddedAppIds?.has(app.id),
      );
      if (filter === 'running' && !running) return false;
      if (filter === 'embedded' && app.kind !== 'tauri_mcp') return false;
      if (filter === 'source_exe' && app.kind !== 'source_exe') return false;
      if (filter === 'desktop_exe' && app.kind !== 'desktop_exe') return false;
      if (filter === 'tauri' && app.kind !== 'tauri_mcp' && app.kind !== 'tauri_source') {
        return false;
      }
      if (!q) return true;
      return (
        app.name.toLowerCase().includes(q) ||
        app.rootPath.toLowerCase().includes(q) ||
        app.entryPath.toLowerCase().includes(q) ||
        app.group.toLowerCase().includes(q) ||
        app.tags.some((t) => t.toLowerCase().includes(q))
      );
    });

    const sorted = [...list];
    sorted.sort((a, b) => {
      if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
      if (sort === 'running_first') {
        const ra = isRunningApp(a.id) ? 0 : 1;
        const rb = isRunningApp(b.id) ? 0 : 1;
        if (ra !== rb) return ra - rb;
      }
      if (sort === 'recent') {
        return (b.lastOpenedAt ?? b.addedAt) - (a.lastOpenedAt ?? a.addedAt);
      }
      if (sort === 'name_asc') {
        return a.name.localeCompare(b.name, 'zh-CN');
      }
      return a.addedAt - b.addedAt;
    });
    return sorted;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [apps, filter, sort, query, runtimeByApp, embeddedAppIds]);

  const handleMouseDownResize = (e: React.MouseEvent) => {
    e.preventDefault();
    setDragging(true);
    startXRef.current = e.clientX;
    startWidthRef.current = width;
    let latest = width;

    const onMove = (ev: MouseEvent) => {
      latest = Math.max(220, Math.min(520, startWidthRef.current + (ev.clientX - startXRef.current)));
      onResizeWidth(latest);
    };
    const onUp = () => {
      setDragging(false);
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
      onResizeCommit(latest);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  };

  return (
    <>
      <aside className="ap-sidebar" style={{ width }} aria-label="已聚合应用栏">
        {/* 紧凑侧栏标题栏（1:1 对齐 projects-mgr .pm-sb-header） */}
        <div className="ap-sb-header">
          <div className="ap-sb-title-wrap">
            <span className="ap-sb-title">监控应用</span>
            <span className="ap-sb-count ap-mono">{apps.length}</span>
          </div>
          <div className="ap-sb-actions">
            <button
              type="button"
              className="ap-icon-btn ap-sb-icon-btn"
              onClick={onOpenAddModal}
              title="添加应用或扫描目录"
              aria-label="快捷新增监控项"
            >
              <IconPlus size={12} />
            </button>
            <div className="ap-sort-wrap" ref={sortWrapRef}>
              <button
                type="button"
                className={`ap-icon-btn ap-sb-icon-btn ${sortOpen || sort !== 'default' ? 'is-active' : ''}`}
                onClick={() => setSortOpen((v) => !v)}
                title={`排序方式：${SORT_OPTIONS.find((s) => s.id === sort)?.label ?? '默认排序'}`}
                aria-label="排序方式"
                aria-expanded={sortOpen}
              >
                <IconSort size={12} />
              </button>
              {sortOpen && (
                <div className="ap-sort-menu" role="menu" aria-label="应用排序">
                  <div className="ap-sort-menu-label">排序方式</div>
                  {SORT_OPTIONS.map((opt) => (
                    <button
                      key={opt.id}
                      type="button"
                      role="menuitemradio"
                      aria-checked={sort === opt.id}
                      className={`ap-sort-item ${sort === opt.id ? 'is-active' : ''}`}
                      onClick={() => {
                        onChangeSort(opt.id);
                        setSortOpen(false);
                      }}
                    >
                      <span>{opt.label}</span>
                      {sort === opt.id && <IconCheck size={11} />}
                    </button>
                  ))}
                </div>
              )}
            </div>
          </div>
        </div>

        {/* 左侧最上方固定「应用管理」总入口：支持不选择任何应用直接管理全部清册 */}
        {onSelectManage && (
          <div className="ap-sb-top-nav">
            <button
              type="button"
              className={`ap-sb-manage-entry ${manageActive ? 'is-active' : ''}`}
              aria-current={manageActive ? 'page' : undefined}
              onClick={onSelectManage}
              title="不选择任何应用，直接打开应用管理中心"
            >
              <span className="ap-sb-manage-ico" aria-hidden="true">
                <IconManage size={14} />
              </span>
              <span className="ap-sb-manage-text">
                <strong>应用管理</strong>
                <span>全部应用 · 分组与维护</span>
              </span>
              <span className="ap-sb-manage-count ap-mono">{apps.length}</span>
            </button>
          </div>
        )}

        {/* 暖纸搜索框与无框轻筛选条 */}
        <div className="ap-sidebar-head">
          <div className="ap-search-box">
            <IconSearch size={12} className="ap-search-ico" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="搜索应用名、路径或分组..."
              aria-label="筛选应用"
            />
            {query && (
              <button
                type="button"
                className="ap-icon-btn ap-sb-clear-btn"
                onClick={() => setQuery('')}
                aria-label="清空筛选"
              >
                <IconX size={10} />
              </button>
            )}
          </div>

          <div className="ap-filter-row" role="tablist" aria-label="按类型筛选">
            {FILTER_OPTIONS.map((opt) => {
              const num = counts[opt.id as keyof typeof counts] ?? 0;
              return (
                <button
                  key={opt.id}
                  type="button"
                  role="tab"
                  aria-selected={filter === opt.id}
                  className={`ap-chip ${opt.tone ?? ''} ${filter === opt.id ? 'is-active' : ''}`}
                  onClick={() => onChangeFilter(opt.id)}
                >
                  <span>{opt.label}</span>
                  <span className="ap-chip-num ap-mono">{num}</span>
                </button>
              );
            })}
          </div>
        </div>

        {/* 扁平透明贴纸应用列表（仅选中态轻浮聚焦） */}
        <div className="ap-sidebar-list">
          {filtered.length === 0 ? (
            <div className="ap-sb-empty">
              <div>{apps.length === 0 ? '还没有聚合任何本地应用' : '没有符合筛选条件的应用'}</div>
              {apps.length === 0 && (
                <button type="button" className="ap-btn" onClick={onOpenAddModal}>
                  <IconPlus size={12} />
                  <span>添加第一个应用</span>
                </button>
              )}
            </div>
          ) : (
            filtered.map((app) => {
              const isSelected = app.id === selectedAppId;
              const rt = runtimeByApp[app.id];
              const isRunning = Boolean(rt && rt.instanceCount > 0);
              const isEmbedded = Boolean(rt?.mcpEmbeddedActive || embeddedAppIds?.has(app.id));
              const health = isRunning ? 'running' : isEmbedded ? 'embedded' : 'idle';
              const initial = (app.name.trim()[0] || 'A').toUpperCase();

              return (
                <div
                  key={app.id}
                  role="button"
                  tabIndex={0}
                  data-health={health}
                  className={`ap-app-card ${isRunning ? 'st-running' : isEmbedded ? 'st-embedded' : ''} ${
                    isSelected ? 'is-selected' : ''
                  }`}
                  onClick={() => onSelectApp(app.id)}
                  onContextMenu={(e) => {
                    if (!contextMenuCallbacks) return;
                    openContextMenu(
                      e,
                      buildAppContextMenuItems(app, rt, isEmbedded, contextMenuCallbacks),
                      { ariaLabel: `${app.name} 上下文菜单` },
                    );
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      onSelectApp(app.id);
                    }
                  }}
                >
                  <div className="ap-app-card-top">
                    <span className={`ap-pc-dot is-${health}`} aria-hidden="true" />
                    <div className="ap-app-icon is-compact">
                      {app.peMeta.iconDataUrl ? (
                        <img src={app.peMeta.iconDataUrl} alt="" />
                      ) : (
                        <span>{initial}</span>
                      )}
                    </div>
                    {app.pinned && (
                      <span className="ap-pc-pin-mark" title="已置顶">
                        <IconPinFilled size={10} />
                      </span>
                    )}
                    <span className="ap-app-title" title={app.name}>
                      {app.name}
                    </span>
                    <span className="ap-pc-right-kind" title={appKindLabel(app.kind)}>
                      {shortKindTag(app.kind)}
                    </span>

                    <div className="ap-card-actions" onClick={(e) => e.stopPropagation()}>
                      {app.kind === 'tauri_mcp' && onQuickEmbed && (
                        <button
                          type="button"
                          className="ap-pc-act-btn"
                          onClick={() => onQuickEmbed(app.id)}
                          title={isEmbedded ? '切入右侧直显画布' : '右侧直显打开'}
                          aria-label={`右侧直显 ${app.name}`}
                        >
                          <IconEmbed size={11} />
                        </button>
                      )}
                      {!isRunning && app.kind !== 'tauri_mcp' && onQuickLaunch && (
                        <button
                          type="button"
                          className="ap-pc-act-btn"
                          onClick={() => onQuickLaunch(app.id)}
                          title="快捷启动"
                          aria-label={`启动 ${app.name}`}
                        >
                          <IconPlay size={10} />
                        </button>
                      )}
                      {isRunning && onQuickFocus && (
                        <button
                          type="button"
                          className="ap-pc-act-btn"
                          onClick={() => onQuickFocus(app.id)}
                          title="唤出置顶窗口"
                          aria-label={`唤出 ${app.name}`}
                        >
                          ↗
                        </button>
                      )}
                      {isRunning && onQuickClose && (
                        <button
                          type="button"
                          className="ap-pc-act-btn"
                          onClick={() => onQuickClose(app.id)}
                          title="温和关闭"
                          aria-label={`关闭 ${app.name}`}
                        >
                          <IconStop size={10} />
                        </button>
                      )}
                      <button
                        type="button"
                        className={`ap-pc-act-btn ${app.pinned ? 'is-pinned' : ''}`}
                        onClick={() => onTogglePin(app.id)}
                        title={app.pinned ? '取消置顶' : '置顶此应用'}
                        aria-label={app.pinned ? '取消置顶' : '置顶'}
                      >
                        {app.pinned ? <IconPinFilled size={10} /> : <IconPin size={10} />}
                      </button>
                      <button
                        type="button"
                        className="ap-pc-act-btn is-danger"
                        onClick={() => onRemoveApp(app.id, app.name)}
                        title="从平台移除（不删除磁盘文件）"
                        aria-label={`移除 ${app.name}`}
                      >
                        <IconX size={10} />
                      </button>
                    </div>
                  </div>

                  <div className="ap-app-sub-row">
                    <span className="ap-app-sub ap-mono" title={app.entryPath}>
                      {app.rootPath}
                    </span>
                  </div>

                  <div
                    className={`ap-app-status-strip ${
                      isRunning ? 'is-running' : isEmbedded ? 'is-embedded' : ''
                    }`}
                  >
                    <span className="ap-app-strip-group" title={appKindLabel(app.kind)}>
                      {app.group || appKindLabel(app.kind)}
                    </span>
                    <div className="ap-app-strip-badges">
                      {isRunning && rt ? (
                        <span className="ap-pc-state-pill is-ok ap-mono">
                          <span className="ap-pc-pill-dot" />
                          {rt.instanceCount > 1 ? `×${rt.instanceCount}` : '运行中'} ·{' '}
                          {formatMemoryMb(rt.totalMemoryBytes)}
                        </span>
                      ) : isEmbedded ? (
                        <span className="ap-pc-state-pill is-embedded">
                          <span className="ap-pc-pill-dot" />
                          右侧直显
                        </span>
                      ) : (
                        <span className="ap-pc-state-pill is-idle">
                          {app.kind === 'tauri_mcp' ? '可内嵌' : '待启动'}
                        </span>
                      )}
                      {isRunning && rt && rt.hasExternalInstance && !rt.hasPlatformInstance && (
                        <span className="ap-pc-state-pill is-idle">外部</span>
                      )}
                    </div>
                  </div>
                </div>
              );
            })
          )}
        </div>

        {/* 底部紧凑监控脚栏（1:1 对齐 projects-mgr .pm-ps-footer） */}
        <div className="ap-sb-footer">
          <div className="ap-sb-footer-summary">
            <button
              type="button"
              className={`ap-sb-foot-btn is-ok ${filter === 'running' ? 'is-active' : ''}`}
              onClick={() => onChangeFilter(filter === 'running' ? 'all' : 'running')}
              title="筛选运行中应用"
            >
              {counts.running} 活跃
            </button>
            <button
              type="button"
              className={`ap-sb-foot-btn is-accent ${filter === 'embedded' ? 'is-active' : ''}`}
              onClick={() => onChangeFilter(filter === 'embedded' ? 'all' : 'embedded')}
              title="筛选支持右侧内嵌的 MCP 应用"
            >
              {counts.activeEmbedded}/{counts.embedded} 内嵌
            </button>
          </div>
          <span className="ap-sb-footer-mem ap-mono">
            {counts.totalMem > 0 ? formatMemoryMb(counts.totalMem) : `${apps.length} 项`}
          </span>
        </div>
      </aside>
      <div
        className={`ap-resizer ${dragging ? 'is-dragging' : ''}`}
        onMouseDown={handleMouseDownResize}
        role="separator"
        aria-orientation="vertical"
        aria-label="调整左侧栏宽度"
      />
    </>
  );
};
