import React, { useMemo, useRef, useState } from 'react';
import {
  appKindLabel,
  formatMemoryMb,
  type AppEntry,
  type AppRuntimeSnapshot,
  type SidebarFilter,
  type SidebarSort,
} from '../types';
import { IconPin, IconPinFilled, IconPlay, IconPlus, IconSearch, IconStop, IconX } from './Icons';

interface AppSidebarProps {
  width: number;
  apps: AppEntry[];
  selectedAppId: string | null;
  filter: SidebarFilter;
  sort: SidebarSort;
  runtimeByApp: Record<string, AppRuntimeSnapshot>;
  embeddedAppIds?: Set<string>;
  onResizeWidth: (width: number) => void;
  onResizeCommit: (width: number) => void;
  onChangeFilter: (filter: SidebarFilter) => void;
  onChangeSort: (sort: SidebarSort) => void;
  onSelectApp: (appId: string) => void;
  onQuickLaunch?: (appId: string) => void;
  onQuickFocus?: (appId: string) => void;
  onQuickClose?: (appId: string) => void;
  onTogglePin: (appId: string) => void;
  onRemoveApp: (appId: string, name: string) => void;
  onOpenAddModal: () => void;
}

const FILTER_OPTIONS: { id: SidebarFilter; label: string }[] = [
  { id: 'all', label: '全部' },
  { id: 'running', label: '运行中' },
  { id: 'embedded', label: '右侧内嵌' },
  { id: 'source_exe', label: '源码 EXE' },
  { id: 'desktop_exe', label: '普通软件' },
];

export const AppSidebar: React.FC<AppSidebarProps> = ({
  width,
  apps,
  selectedAppId,
  filter,
  sort,
  runtimeByApp,
  embeddedAppIds,
  onResizeWidth,
  onResizeCommit,
  onChangeFilter,
  onChangeSort,
  onSelectApp,
  onQuickLaunch,
  onQuickFocus,
  onQuickClose,
  onTogglePin,
  onRemoveApp,
  onOpenAddModal,
}) => {
  const [query, setQuery] = useState('');
  const [dragging, setDragging] = useState(false);
  const startXRef = useRef(0);
  const startWidthRef = useRef(width);

  const isRunningApp = (appId: string) => {
    const rt = runtimeByApp[appId];
    return Boolean(rt && (rt.instanceCount > 0 || rt.mcpEmbeddedActive));
  };

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = apps.filter((app) => {
      const rt = runtimeByApp[app.id];
      const running = Boolean(rt && (rt.instanceCount > 0 || rt.mcpEmbeddedActive));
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
  }, [apps, filter, sort, query, runtimeByApp]);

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
        <div className="ap-sidebar-head">
          <div className="ap-search-row">
            <div className="ap-search-box">
              <IconSearch size={12} />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="筛选应用名、路径或分组..."
                aria-label="筛选应用"
              />
              {query && (
                <button
                  type="button"
                  className="ap-icon-btn"
                  style={{ width: 20, height: 20 }}
                  onClick={() => setQuery('')}
                  aria-label="清空筛选"
                >
                  <IconX size={10} />
                </button>
              )}
            </div>
            <select
              className="ap-select"
              style={{ width: 92, height: 28, padding: '0 6px', fontSize: 11.5 }}
              value={sort}
              onChange={(e) => onChangeSort(e.target.value as SidebarSort)}
              aria-label="排序方式"
            >
              <option value="default">默认排序</option>
              <option value="running_first">运行优先</option>
              <option value="recent">最近使用</option>
              <option value="name_asc">名称 A-Z</option>
            </select>
          </div>

          <div className="ap-filter-row" role="tablist" aria-label="按类型筛选">
            {FILTER_OPTIONS.map((opt) => (
              <button
                key={opt.id}
                type="button"
                role="tab"
                aria-selected={filter === opt.id}
                className={`ap-chip ${filter === opt.id ? 'is-active' : ''}`}
                onClick={() => onChangeFilter(opt.id)}
              >
                {opt.label}
              </button>
            ))}
          </div>
        </div>

        <div className="ap-sidebar-list">
          {filtered.length === 0 ? (
            <div
              style={{
                padding: '28px 14px',
                textAlign: 'center',
                color: 'var(--fg-muted)',
                fontSize: 12,
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                gap: 10,
              }}
            >
              <div>{apps.length === 0 ? '还没有聚合任何本地应用' : '没有符合筛选条件的应用'}</div>
              {apps.length === 0 && (
                <button type="button" className="ap-btn ap-btn-primary" onClick={onOpenAddModal}>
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
              const statusClass = isRunning
                ? 'st-running'
                : isEmbedded
                  ? 'st-embedded'
                  : '';
              const initial = (app.name.trim()[0] || 'A').toUpperCase();

              return (
                <div
                  key={app.id}
                  role="button"
                  tabIndex={0}
                  className={`ap-app-card ${statusClass} ${isSelected ? 'is-selected' : ''}`}
                  onClick={() => onSelectApp(app.id)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      onSelectApp(app.id);
                    }
                  }}
                >
                  <div className="ap-app-card-top">
                    <div className="ap-app-icon">
                      {app.peMeta.iconDataUrl ? (
                        <img src={app.peMeta.iconDataUrl} alt="" />
                      ) : (
                        <span>{initial}</span>
                      )}
                    </div>
                    <div className="ap-app-meta">
                      <div className="ap-app-title-row">
                        <span className="ap-app-title" title={app.name}>
                          {app.name}
                        </span>
                      </div>
                      <div className="ap-app-sub ap-mono" title={app.entryPath}>
                        {app.rootPath}
                      </div>
                    </div>
                    <div
                      className="ap-card-actions"
                      onClick={(e) => e.stopPropagation()}
                    >
                      {!isRunning && app.kind !== 'tauri_mcp' && onQuickLaunch && (
                        <button
                          type="button"
                          className="ap-icon-btn"
                          style={{ width: 22, height: 22 }}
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
                          className="ap-icon-btn"
                          style={{ width: 22, height: 22 }}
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
                          className="ap-icon-btn"
                          style={{ width: 22, height: 22 }}
                          onClick={() => onQuickClose(app.id)}
                          title="温和关闭"
                          aria-label={`关闭 ${app.name}`}
                        >
                          <IconStop size={10} />
                        </button>
                      )}
                      <button
                        type="button"
                        className="ap-icon-btn"
                        style={{ width: 22, height: 22 }}
                        onClick={() => onTogglePin(app.id)}
                        title={app.pinned ? '取消置顶' : '置顶此应用'}
                        aria-label={app.pinned ? '取消置顶' : '置顶'}
                      >
                        {app.pinned ? <IconPinFilled size={11} /> : <IconPin size={11} />}
                      </button>
                      <button
                        type="button"
                        className="ap-icon-btn"
                        style={{ width: 22, height: 22 }}
                        onClick={() => onRemoveApp(app.id, app.name)}
                        title="从平台移除（不删除磁盘文件）"
                        aria-label={`移除 ${app.name}`}
                      >
                        <IconX size={11} />
                      </button>
                    </div>
                  </div>

                  <div className="ap-app-badges">
                    <span
                      className={`ap-badge ${
                        app.kind === 'tauri_mcp'
                          ? 'is-accent'
                          : app.kind === 'source_exe'
                            ? 'is-info'
                            : ''
                      }`}
                    >
                      {appKindLabel(app.kind)}
                    </span>
                    {isRunning && rt && (
                      <span className="ap-badge is-ok ap-mono">
                        {rt.instanceCount > 1 ? `×${rt.instanceCount} 实例` : '运行中'} ·{' '}
                        {formatMemoryMb(rt.totalMemoryBytes)}
                      </span>
                    )}
                    {isRunning && rt && rt.hasExternalInstance && !rt.hasPlatformInstance && (
                      <span className="ap-badge">外部启动</span>
                    )}
                    {isEmbedded && <span className="ap-badge is-accent">右侧内嵌</span>}
                  </div>
                </div>
              );
            })
          )}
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
