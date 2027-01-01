import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import {
  SIDEBAR_SORT_OPTIONS,
  formatRelativeUsed,
  getAppRecentTimestamp,
  getSidebarSortOption,
  sortMonitoredApps,
} from '../appSort';
import {
  appKindLabel,
  formatMemoryMb,
  type AppEntry,
  type AppRuntimeSnapshot,
  type FreshnessInfo,
  type SidebarFilter,
  type SidebarSort,
} from '../types';
import {
  getFreshnessBadgeMeta,
  needsBuildForBatchMode,
  type BatchBuildMode,
  type BatchBuildProgress,
} from '../buildCommand';
import { useContextMenu } from './ContextMenu';
import {
  buildAppContextMenuItems,
  type AppContextMenuCallbacks,
} from './appContextMenu';
import {
  IconBuild,
  IconCheck,
  IconEmbed,
  IconFilter,
  IconManage,
  IconPlay,
  IconPlus,
  IconSearch,
  IconSort,
  IconStar,
  IconStarFilled,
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
  freshnessByApp?: Record<string, FreshnessInfo>;
  buildingAppIds?: Set<string>;
  batchMode?: BatchBuildMode;
  batchBuild?: BatchBuildProgress;
  onStartBuildAll?: (mode: BatchBuildMode) => void;
  onCancelBuildAll?: () => void;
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
  { id: 'pinned', label: '收藏', tone: 'has-pinned' },
  { id: 'running', label: '运行中', tone: 'has-running' },
  { id: 'embedded', label: '右侧内嵌', tone: 'has-embedded' },
  { id: 'local_service', label: '本地服务', tone: 'has-source' },
  { id: 'source_exe', label: '源码', tone: 'has-source' },
  { id: 'desktop_exe', label: '普通软件' },
];

function shortKindTag(kind: AppEntry['kind']): string {
  switch (kind) {
    case 'tauri_mcp':
      return 'MCP';
    case 'tauri_source':
      return 'Tauri';
    case 'local_service':
      return '本地服务';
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
  freshnessByApp,
  buildingAppIds,
  batchMode = 'mcp_default',
  batchBuild,
  onStartBuildAll,
  onCancelBuildAll,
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
  const [searchOpen, setSearchOpen] = useState(false);
  const [filterOpen, setFilterOpen] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [sortOpen, setSortOpen] = useState(false);
  const startXRef = useRef(0);
  const startWidthRef = useRef(width);
  const headerRef = useRef<HTMLDivElement>(null);
  const sortBtnRef = useRef<HTMLButtonElement>(null);
  const sortMenuRef = useRef<HTMLDivElement>(null);
  const filterBtnRef = useRef<HTMLButtonElement>(null);
  const filterMenuRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const [filterMenuLeft, setFilterMenuLeft] = useState<number | null>(null);

  useEffect(() => {
    if (!sortOpen && !filterOpen) return;
    const onDocDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        sortOpen &&
        !sortBtnRef.current?.contains(target) &&
        !sortMenuRef.current?.contains(target)
      ) {
        setSortOpen(false);
      }
      if (
        filterOpen &&
        !filterBtnRef.current?.contains(target) &&
        !filterMenuRef.current?.contains(target)
      ) {
        setFilterOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setSortOpen(false);
        setFilterOpen(false);
      }
    };
    document.addEventListener('mousedown', onDocDown);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('mousedown', onDocDown);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, [sortOpen, filterOpen]);

  // 依据筛选按钮相对侧栏顶栏的实际坐标自动夹紧水平位置，避免侧栏偏窄或高缩放时左边缘被裁切
  useLayoutEffect(() => {
    if (!filterOpen) {
      setFilterMenuLeft(null);
      return;
    }
    const updatePosition = () => {
      const header = headerRef.current;
      const btn = filterBtnRef.current;
      const menu = filterMenuRef.current;
      if (!header || !btn || !menu) return;
      const headerRect = header.getBoundingClientRect();
      const btnRect = btn.getBoundingClientRect();
      if (headerRect.width <= 0) return;
      const edgePad = 8;
      const menuW = menu.offsetWidth || 164;
      const desired = btnRect.right - headerRect.left - menuW;
      const maxLeft = Math.max(edgePad, headerRect.width - menuW - edgePad);
      setFilterMenuLeft(Math.round(Math.max(edgePad, Math.min(desired, maxLeft))));
    };
    updatePosition();
    window.addEventListener('resize', updatePosition);
    return () => window.removeEventListener('resize', updatePosition);
  }, [filterOpen, width]);

  useEffect(() => {
    if (searchOpen) {
      window.setTimeout(() => searchInputRef.current?.focus(), 0);
    }
  }, [searchOpen]);

  const isRunningApp = (appId: string) => {
    const rt = runtimeByApp[appId];
    return Boolean(
      (rt && (rt.instanceCount > 0 || rt.mcpEmbeddedActive)) || embeddedAppIds?.has(appId),
    );
  };

  const counts = useMemo(() => {
    let pinned = 0;
    let running = 0;
    let embedded = 0;
    let localService = 0;
    let source = 0;
    let desktop = 0;
    let activeEmbedded = 0;
    let totalMem = 0;

    for (const app of apps) {
      const rt = runtimeByApp[app.id];
      const hasInst = Boolean(rt && rt.instanceCount > 0);
      const hasEmbed = Boolean(rt?.mcpEmbeddedActive || embeddedAppIds?.has(app.id));
      if (app.pinned) pinned += 1;
      if (hasInst || hasEmbed) running += 1;
      if (hasEmbed) activeEmbedded += 1;
      if (app.kind === 'tauri_mcp') embedded += 1;
      if (app.kind === 'local_service') localService += 1;
      if (app.kind === 'source_exe') source += 1;
      if (app.kind === 'desktop_exe') desktop += 1;
      if (rt) totalMem += rt.totalMemoryBytes;
    }

    return {
      all: apps.length,
      pinned,
      running,
      embedded,
      local_service: localService,
      source_exe: source,
      desktop_exe: desktop,
      activeEmbedded,
      totalMem,
    };
  }, [apps, runtimeByApp, embeddedAppIds]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = apps.filter((app) => {
      const running = isRunningApp(app.id);
      if (filter === 'pinned' && !app.pinned) return false;
      if (filter === 'running' && !running) return false;
      if (filter === 'embedded' && app.kind !== 'tauri_mcp') return false;
      if (filter === 'local_service' && app.kind !== 'local_service') return false;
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

    return sortMonitoredApps(list, sort, isRunningApp);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [apps, filter, sort, query, runtimeByApp, embeddedAppIds]);

  const activeSortOpt = getSidebarSortOption(sort);
  const activeFilterOpt = FILTER_OPTIONS.find((o) => o.id === filter) ?? FILTER_OPTIONS[0];
  const pinnedInList = useMemo(() => filtered.filter((a) => a.pinned), [filtered]);
  const unpinnedInList = useMemo(() => filtered.filter((a) => !a.pinned), [filtered]);
  const showSectionSplit =
    filter !== 'pinned' && pinnedInList.length > 0 && unpinnedInList.length > 0;
  const pendingBuildCount = useMemo(
    () => apps.filter((a) => needsBuildForBatchMode(freshnessByApp?.[a.id], batchMode)).length,
    [apps, freshnessByApp, batchMode],
  );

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
        <div className="ap-sb-header" ref={headerRef}>
          <div className="ap-sb-title-wrap">
            <span className="ap-sb-title">监控应用</span>
            <span className="ap-sb-count ap-mono">{apps.length}</span>
          </div>
          <div className="ap-sb-actions">
            <button
              type="button"
              className={`ap-icon-btn ap-sb-icon-btn ${searchOpen || query ? 'is-active' : ''}`}
              onClick={() => {
                if (searchOpen) {
                  setQuery('');
                  setSearchOpen(false);
                } else {
                  setFilterOpen(false);
                  setSortOpen(false);
                  setSearchOpen(true);
                }
              }}
              title={searchOpen ? '收起并清空搜索' : '搜索应用名、路径或分组'}
              aria-label="搜索应用"
              aria-expanded={searchOpen}
            >
              <IconSearch size={12} />
            </button>

            <button
              ref={filterBtnRef}
              type="button"
              className={`ap-icon-btn ap-sb-icon-btn ${filterOpen || filter !== 'all' ? 'is-active' : ''}`}
              onClick={() => {
                setSortOpen(false);
                setFilterOpen((v) => !v);
              }}
              title={
                filter !== 'all'
                  ? `当前分类筛选：${activeFilterOpt.label}（点击切换或清除）`
                  : '按类型或状态筛选应用'
              }
              aria-label="分类筛选"
              aria-expanded={filterOpen}
            >
              <IconFilter size={12} />
              {filter !== 'all' && <span className="ap-sb-action-dot" aria-hidden="true" />}
            </button>

            <button
              type="button"
              className="ap-icon-btn ap-sb-icon-btn"
              onClick={onOpenAddModal}
              title="添加应用或扫描目录"
              aria-label="快捷新增监控项"
            >
              <IconPlus size={12} />
            </button>

            <button
              ref={sortBtnRef}
              type="button"
              className={`ap-sb-sort-pill ${sortOpen || sort !== 'default' ? 'is-active' : ''}`}
              onClick={() => {
                setFilterOpen(false);
                setSortOpen((v) => !v);
              }}
              title={`当前排序：${activeSortOpt.label}（点击切换，收藏置顶始终排在最前）`}
              aria-label={`排序方式：${activeSortOpt.label}`}
              aria-expanded={sortOpen}
            >
              <IconSort size={11} />
              <span>{activeSortOpt.shortLabel}</span>
            </button>
          </div>

          {filterOpen && (
            <div
              ref={filterMenuRef}
              className="ap-sort-menu ap-filter-menu"
              style={filterMenuLeft !== null ? { left: filterMenuLeft, right: 'auto' } : undefined}
              role="menu"
              aria-label="按类型筛选"
            >
              <div className="ap-sort-menu-label">分类筛选</div>
              {FILTER_OPTIONS.map((opt) => {
                const num = counts[opt.id as keyof typeof counts] ?? 0;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    role="menuitemradio"
                    aria-checked={filter === opt.id}
                    className={`ap-sort-item ${filter === opt.id ? 'is-active' : ''}`}
                    onClick={() => {
                      onChangeFilter(opt.id);
                      setFilterOpen(false);
                    }}
                  >
                    <span>{opt.label}</span>
                    <span className="ap-filter-menu-right">
                      <span className="ap-mono ap-filter-menu-num">{num}</span>
                      <span className="ap-filter-menu-check" aria-hidden="true">
                        {filter === opt.id && <IconCheck size={11} />}
                      </span>
                    </span>
                  </button>
                );
              })}
            </div>
          )}

          {sortOpen && (
            <div
              ref={sortMenuRef}
              className="ap-sort-menu"
              role="menu"
              aria-label="应用排序"
            >
              <div className="ap-sort-menu-label">排序方式 · 收藏置顶优先</div>
              {SIDEBAR_SORT_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  role="menuitemradio"
                  aria-checked={sort === opt.id}
                  className={`ap-sort-item ${sort === opt.id ? 'is-active' : ''}`}
                  title={opt.desc}
                  onClick={() => {
                    onChangeSort(opt.id);
                    setSortOpen(false);
                  }}
                >
                  <span className="ap-sort-item-text">
                    <strong>{opt.label}</strong>
                    <small>{opt.desc}</small>
                  </span>
                  {sort === opt.id && <IconCheck size={11} />}
                </button>
              ))}
            </div>
          )}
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

        {/* 默认收起不占空间：仅在点击搜索图标或激活分类筛选时按需展开 */}
        {(searchOpen || query || filter !== 'all') && (
          <div className="ap-sidebar-head">
            {(searchOpen || query) && (
              <div className="ap-search-box">
                <IconSearch size={12} className="ap-search-ico" />
                <input
                  ref={searchInputRef}
                  type="text"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') {
                      setQuery('');
                      setSearchOpen(false);
                    }
                  }}
                  placeholder="搜索应用名、路径或分组..."
                  aria-label="筛选应用"
                />
                <button
                  type="button"
                  className="ap-icon-btn ap-sb-clear-btn"
                  onClick={() => {
                    setQuery('');
                    setSearchOpen(false);
                  }}
                  aria-label="关闭搜索"
                  title="清空并收起搜索"
                >
                  <IconX size={10} />
                </button>
              </div>
            )}

            {filter !== 'all' && (
              <div className="ap-sb-active-filter">
                <span>
                  分类：<strong>{activeFilterOpt.label}</strong>
                  <span className="ap-mono" style={{ marginLeft: 4 }}>
                    ({counts[filter as keyof typeof counts] ?? filtered.length})
                  </span>
                </span>
                <button
                  type="button"
                  className="ap-icon-btn ap-sb-clear-btn"
                  onClick={() => onChangeFilter('all')}
                  aria-label="清除分类筛选"
                  title="恢复显示全部应用"
                >
                  <IconX size={10} />
                </button>
              </div>
            )}
          </div>
        )}

        {/* 仅当存在待更新/未构建工程或批量构建进行中时展示轻巧快捷队列条 */}
        {onStartBuildAll && (batchBuild?.active || pendingBuildCount > 0) && (
          <div className={`ap-sb-batch-bar ${batchBuild?.active ? 'is-running' : ''}`}>
            <span className="ap-sb-batch-text" title={batchBuild?.currentAppName || undefined}>
              {batchBuild?.active
                ? `构建 ${batchBuild.completed + 1}/${batchBuild.total} · ${batchBuild.currentAppName ?? ''}`
                : `${pendingBuildCount} 个工程待构建`}
            </span>
            {batchBuild?.active ? (
              onCancelBuildAll && (
                <button
                  type="button"
                  className="ap-btn ap-btn-danger ap-btn-sm"
                  style={{ height: 22, padding: '0 7px', fontSize: 11 }}
                  onClick={onCancelBuildAll}
                >
                  取消
                </button>
              )
            ) : (
              <button
                type="button"
                className="ap-btn ap-btn-accent-soft ap-btn-sm"
                style={{ height: 22, padding: '0 7px', fontSize: 11 }}
                onClick={() => onStartBuildAll(batchMode)}
                title="按顺序将全部待更新工程构建到最新"
              >
                <IconBuild size={10} />
                <span>全部构建</span>
              </button>
            )}
          </div>
        )}

        {/* 扁平透明贴纸应用列表（收藏置顶自动置顶区隔，仅选中态轻浮聚焦） */}
        <div className="ap-sidebar-list">
          {filtered.length === 0 ? (
            <div className="ap-sb-empty">
              <div>
                {apps.length === 0
                  ? '还没有聚合任何本地应用'
                  : filter === 'pinned'
                    ? '还没有收藏置顶的应用，点星标或右键即可收藏'
                    : '没有符合筛选条件的应用'}
              </div>
              {apps.length === 0 && (
                <button type="button" className="ap-btn" onClick={onOpenAddModal}>
                  <IconPlus size={12} />
                  <span>添加第一个应用</span>
                </button>
              )}
            </div>
          ) : (
            filtered.map((app, idx) => {
              const isSelected = app.id === selectedAppId;
              const rt = runtimeByApp[app.id];
              const isRunning = Boolean(rt && rt.instanceCount > 0);
              const isEmbedded = Boolean(rt?.mcpEmbeddedActive || embeddedAppIds?.has(app.id));
              const freshness = freshnessByApp?.[app.id];
              const isBuilding = Boolean(buildingAppIds?.has(app.id));
              const freshBadge = getFreshnessBadgeMeta(freshness, isBuilding);
              const showBuildPill = Boolean(
                freshBadge && (isBuilding || freshness?.status === 'missing_release' || freshness?.status === 'outdated'),
              );
              const health = isRunning ? 'running' : isEmbedded ? 'embedded' : 'idle';
              const initial = (app.name.trim()[0] || 'A').toUpperCase();
              const recentTs = getAppRecentTimestamp(app);
              const showPinnedHead = showSectionSplit && idx === 0;
              const showOtherHead = showSectionSplit && idx === pinnedInList.length;

              return (
                <React.Fragment key={app.id}>
                  {showPinnedHead && (
                    <div className="ap-sb-sec-label is-pinned" role="presentation">
                      <IconStarFilled size={9} />
                      <span>收藏置顶</span>
                      <span className="ap-mono">{pinnedInList.length}</span>
                    </div>
                  )}
                  {showOtherHead && (
                    <div className="ap-sb-sec-label" role="presentation">
                      <span>其他应用</span>
                      <span className="ap-mono">{unpinnedInList.length}</span>
                    </div>
                  )}
                  <div
                    role="button"
                    tabIndex={0}
                    data-health={health}
                    className={`ap-app-card ${isRunning ? 'st-running' : isEmbedded ? 'st-embedded' : ''} ${
                      app.pinned ? 'is-pinned' : ''
                    } ${isSelected ? 'is-selected' : ''}`}
                    onClick={() => onSelectApp(app.id)}
                    onContextMenu={(e) => {
                      if (!contextMenuCallbacks) return;
                      openContextMenu(
                        e,
                        buildAppContextMenuItems(app, rt, isEmbedded, contextMenuCallbacks, {
                          freshness,
                          isBuilding,
                        }),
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
                        <button
                          type="button"
                          className="ap-pc-pin-mark"
                          title="已收藏置顶（点击取消收藏）"
                          aria-label={`取消收藏置顶 ${app.name}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            onTogglePin(app.id);
                          }}
                        >
                          <IconStarFilled size={11} />
                        </button>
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
                          title={app.pinned ? '取消收藏置顶' : '收藏置顶'}
                          aria-label={app.pinned ? `取消收藏 ${app.name}` : `收藏置顶 ${app.name}`}
                        >
                          {app.pinned ? <IconStarFilled size={11} /> : <IconStar size={11} />}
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
                        {sort === 'recent' && (
                          <span className="ap-app-strip-recent ap-mono">
                            · {formatRelativeUsed(recentTs)}
                          </span>
                        )}
                      </span>
                      <div className="ap-app-strip-badges">
                        {showBuildPill && freshBadge && (
                          <span
                            className={`ap-pc-state-pill ${
                              isBuilding
                                ? 'is-info'
                                : freshness?.status === 'missing_release'
                                  ? 'is-missing'
                                  : 'is-stale'
                            }`}
                            title={freshness?.hint || freshBadge.label}
                          >
                            {freshBadge.shortLabel}
                          </span>
                        )}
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
                </React.Fragment>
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
