import React, { useMemo, useState } from 'react';
import {
  appKindLabel,
  formatMemoryMb,
  type AppEntry,
  type AppKind,
  type AppRuntimeSnapshot,
  type FreshnessInfo,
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
  IconBook,
  IconBuild,
  IconEmbed,
  IconFolder,
  IconManage,
  IconPlay,
  IconPlus,
  IconRefresh,
  IconSearch,
  IconSettings,
  IconStar,
  IconStarFilled,
  IconStop,
  IconX,
} from './Icons';

interface AppManagerViewProps {
  apps: AppEntry[];
  groups: string[];
  runtimeByApp: Record<string, AppRuntimeSnapshot>;
  embeddedAppIds: Set<string>;
  freshnessByApp?: Record<string, FreshnessInfo>;
  buildingAppIds?: Set<string>;
  batchMode?: BatchBuildMode;
  batchBuild?: BatchBuildProgress;
  onChangeBatchMode?: (mode: BatchBuildMode) => void;
  onStartBuildAll?: (mode: BatchBuildMode) => void;
  onCancelBuildAll?: () => void;
  onStartBuildApp?: (appId: string) => void;
  onCancelBuildApp?: (appId: string) => void;
  onOpenAddModal: () => void;
  onSelectApp?: (appId: string) => void;
  onSelectIntro: (appId: string) => void;
  onOpenEmbedded: (appId: string) => void;
  onLaunchApp: (appId: string) => void;
  onFocusApp: (appId: string) => void;
  onEditApp: (app: AppEntry) => void;
  onOpenFolder: (path: string) => void;
  onTogglePin: (appId: string) => Promise<void>;
  onRedetectApp: (appId: string) => Promise<void>;
  onRedetectAll: () => Promise<void>;
  onChangeAppGroup: (app: AppEntry, nextGroup: string) => Promise<void>;
  onAddGroup: (groupName: string) => Promise<void>;
  onRemoveApp: (appId: string, name: string) => Promise<void>;
  onRemoveBatch: (items: Array<{ id: string; name: string }>) => Promise<void>;
  contextMenuCallbacks?: AppContextMenuCallbacks;
}

export const AppManagerView: React.FC<AppManagerViewProps> = ({
  apps,
  groups,
  runtimeByApp,
  embeddedAppIds,
  freshnessByApp,
  buildingAppIds,
  batchMode = 'mcp_default',
  batchBuild,
  onChangeBatchMode,
  onStartBuildAll,
  onCancelBuildAll,
  onStartBuildApp,
  onCancelBuildApp,
  onOpenAddModal,
  onSelectApp,
  onSelectIntro,
  onOpenEmbedded,
  onLaunchApp,
  onFocusApp,
  onEditApp,
  onOpenFolder,
  onTogglePin,
  onRedetectApp,
  onRedetectAll,
  onChangeAppGroup,
  onAddGroup,
  onRemoveApp,
  onRemoveBatch,
  contextMenuCallbacks,
}) => {
  const { openContextMenu } = useContextMenu();
  const [query, setQuery] = useState('');
  const [kindFilter, setKindFilter] = useState<'all' | AppKind>('all');
  const [groupFilter, setGroupFilter] = useState<string>('all');
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [confirmRemoveId, setConfirmRemoveId] = useState<string | null>(null);
  const [confirmBatchRemove, setConfirmBatchRemove] = useState(false);
  const [batchGroupTarget, setBatchGroupTarget] = useState(groups[0] || '默认分组');
  const [addingGroup, setAddingGroup] = useState(false);
  const [newGroupName, setNewGroupName] = useState('');
  const [redetectingAll, setRedetectingAll] = useState(false);

  const allGroups = useMemo(() => {
    const set = new Set<string>(groups.length > 0 ? groups : ['默认分组']);
    for (const a of apps) {
      if (a.group.trim()) set.add(a.group.trim());
    }
    return Array.from(set);
  }, [groups, apps]);

  const stats = useMemo(() => {
    let running = 0;
    let mcpCount = 0;
    let embeddedLive = 0;
    for (const app of apps) {
      const rt = runtimeByApp[app.id];
      const isRun = Boolean(rt && rt.instanceCount > 0);
      const isEmb = Boolean(rt?.mcpEmbeddedActive || embeddedAppIds.has(app.id));
      if (isRun) running += 1;
      if (app.kind === 'tauri_mcp') mcpCount += 1;
      if (isEmb) embeddedLive += 1;
    }
    return { total: apps.length, running, mcpCount, embeddedLive, groupCount: allGroups.length };
  }, [apps, runtimeByApp, embeddedAppIds, allGroups.length]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return [...apps]
      .filter((app) => {
        if (kindFilter !== 'all' && app.kind !== kindFilter) return false;
        if (groupFilter !== 'all' && (app.group || '默认分组') !== groupFilter) return false;
        if (!q) return true;
        return (
          app.name.toLowerCase().includes(q) ||
          app.originalName.toLowerCase().includes(q) ||
          app.rootPath.toLowerCase().includes(q) ||
          app.entryPath.toLowerCase().includes(q) ||
          app.group.toLowerCase().includes(q) ||
          app.note.toLowerCase().includes(q) ||
          app.tags.some((t) => t.toLowerCase().includes(q))
        );
      })
      .sort((a, b) => {
        if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
        return a.name.localeCompare(b.name, 'zh-CN');
      });
  }, [apps, kindFilter, groupFilter, query]);

  const visibleSelectedIds = useMemo(
    () => filtered.filter((a) => selectedIds.has(a.id)).map((a) => a.id),
    [filtered, selectedIds],
  );
  const allVisibleSelected =
    filtered.length > 0 && visibleSelectedIds.length === filtered.length;

  const toggleSelectOne = (id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const toggleSelectAllVisible = () => {
    if (allVisibleSelected) {
      setSelectedIds((prev) => {
        const next = new Set(prev);
        for (const a of filtered) next.delete(a.id);
        return next;
      });
    } else {
      setSelectedIds((prev) => {
        const next = new Set(prev);
        for (const a of filtered) next.add(a.id);
        return next;
      });
    }
  };

  const handleBatchMoveGroup = async () => {
    const target = batchGroupTarget.trim() || '默认分组';
    const picked = apps.filter((a) => selectedIds.has(a.id));
    for (const app of picked) {
      if (app.group !== target) {
        await onChangeAppGroup(app, target);
      }
    }
    setSelectedIds(new Set());
  };

  const handleConfirmBatchRemove = async () => {
    const picked = apps
      .filter((a) => selectedIds.has(a.id))
      .map((a) => ({ id: a.id, name: a.name }));
    setConfirmBatchRemove(false);
    setSelectedIds(new Set());
    if (picked.length > 0) {
      await onRemoveBatch(picked);
    }
  };

  const handleCreateGroup = async (e: React.FormEvent) => {
    e.preventDefault();
    const clean = newGroupName.trim();
    if (!clean) return;
    await onAddGroup(clean);
    setBatchGroupTarget(clean);
    setNewGroupName('');
    setAddingGroup(false);
  };

  const batchTargetCount = useMemo(() => {
    let count = 0;
    for (const app of apps) {
      if (needsBuildForBatchMode(freshnessByApp?.[app.id], batchMode)) {
        count += 1;
      }
    }
    return count;
  }, [apps, freshnessByApp, batchMode]);

  const handleRedetectAllClick = async () => {
    setRedetectingAll(true);
    try {
      await onRedetectAll();
    } finally {
      setRedetectingAll(false);
    }
  };

  if (apps.length === 0) {
    return (
      <section className="ap-empty-hero" aria-label="应用管理空态">
        <div className="ap-mgr-empty-ico">
          <IconManage size={22} />
        </div>
        <h2>应用管理中心</h2>
        <p>
          还没有聚合任何本地应用。把带源码 EXE 工程、遵循 SEP-1865 MCP App 协议的 Tauri
          工具和普通桌面软件都收拢进来，点击任意项先看 README 介绍，需要时再点专门按钮右侧直显或启动。
        </p>
        <div className="ap-feature-grid">
          <div className="ap-feature-item">
            <strong>源码 EXE 工程</strong>
            <span>导入如 F:\okzkx\bevy，自动识别 target\release\ash_renderer.exe。</span>
          </div>
          <div className="ap-feature-item">
            <strong>Tauri / MCP 按需直显</strong>
            <span>点应用先看 README 介绍，点「右侧直显」专门按钮再拉起画布。</span>
          </div>
          <div className="ap-feature-item">
            <strong>普通桌面软件</strong>
            <span>只读扫描如 Program Files\Everything，自动筛掉卸载程序锁定主入口。</span>
          </div>
        </div>
        <button
          type="button"
          className="ap-btn ap-btn-primary"
          style={{ marginTop: 4 }}
          onClick={onOpenAddModal}
        >
          <IconPlus size={13} />
          <span>添加本地应用或批量扫描目录</span>
        </button>
      </section>
    );
  }

  return (
    <div className="ap-cmd-wrap" aria-label="应用管理中心">
      {/* 顶部应用管理头卡 */}
      <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
        <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 12, flexWrap: 'wrap' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 11, minWidth: 220 }}>
            <div className="ap-mgr-head-ico">
              <IconManage size={18} />
            </div>
            <div>
              <h2 style={{ margin: 0, fontSize: 17.5 }}>应用管理</h2>
              <p style={{ margin: '2px 0 0', fontSize: 12, color: 'var(--fg-secondary)' }}>
                无需选中单个应用即可集中管理全部聚合清册：分组归类、重新探测、批量维护或直达介绍与右侧直显。
              </p>
            </div>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            {onStartBuildAll && (
              <div className="ap-batch-group">
                {batchBuild?.active ? (
                  <>
                    <span className="ap-badge is-info ap-mono">
                      全部构建中 {batchBuild.completed + 1}/{batchBuild.total}
                      {batchBuild.currentAppName ? ` · ${batchBuild.currentAppName}` : ''}
                    </span>
                    {onCancelBuildAll && (
                      <button
                        type="button"
                        className="ap-btn ap-btn-danger ap-btn-sm"
                        onClick={onCancelBuildAll}
                      >
                        <IconStop size={10} />
                        <span>取消全部</span>
                      </button>
                    )}
                  </>
                ) : (
                  <>
                    {onChangeBatchMode && (
                      <select
                        className="ap-select ap-build-preset-select"
                        aria-label="全部构建方案"
                        value={batchMode}
                        onChange={(e) => onChangeBatchMode(e.target.value as BatchBuildMode)}
                        title="选择「一键全部构建到最新」使用的默认策略"
                      >
                        <option value="mcp_default">方案：MCP 默认</option>
                        <option value="full_all">方案：含桌面全套</option>
                      </select>
                    )}
                    <button
                      type="button"
                      className={`ap-btn ${batchTargetCount > 0 ? 'ap-btn-primary' : ''}`}
                      disabled={batchTargetCount === 0}
                      onClick={() => onStartBuildAll(batchMode)}
                      title={
                        batchTargetCount > 0
                          ? `按顺序依次把 ${batchTargetCount} 个待更新工程构建到最新`
                          : '当前所选方案下全部源码工程均已是最新'
                      }
                    >
                      <IconBuild size={12} />
                      <span>
                        {batchTargetCount > 0
                          ? `一键全部构建 (${batchTargetCount})`
                          : '全部已是最新'}
                      </span>
                    </button>
                  </>
                )}
              </div>
            )}
            <button
              type="button"
              className="ap-btn ap-btn-accent-soft"
              onClick={onOpenAddModal}
            >
              <IconPlus size={12} />
              <span>添加应用</span>
            </button>
            <button
              type="button"
              className="ap-btn"
              onClick={() => setAddingGroup((v) => !v)}
            >
              <IconPlus size={12} />
              <span>{addingGroup ? '收起新建分组' : '新建分组'}</span>
            </button>
            <button
              type="button"
              className="ap-btn"
              disabled={redetectingAll}
              onClick={() => void handleRedetectAllClick()}
              title="重新探测全部应用的类型、构建产物与 MCP 配置"
            >
              <IconRefresh size={12} />
              <span>{redetectingAll ? '探测中...' : '全部重新探测'}</span>
            </button>
          </div>
        </div>

        {/* 精简指标汇总条 */}
        <div className="ap-mgr-metrics">
          <div className="ap-mgr-metric">
            <span className="ap-mgr-metric-label">已聚合应用</span>
            <strong className="ap-mono">{stats.total}</strong>
          </div>
          <div className="ap-mgr-metric">
            <span className="ap-mgr-metric-label">运行中外部实例</span>
            <strong className="ap-mono" style={{ color: 'var(--st-ok)' }}>
              {stats.running}
            </strong>
          </div>
          <div className="ap-mgr-metric">
            <span className="ap-mgr-metric-label">支持右侧直显</span>
            <strong className="ap-mono" style={{ color: 'var(--accent)' }}>
              {stats.embeddedLive}/{stats.mcpCount}
            </strong>
          </div>
          <div className="ap-mgr-metric">
            <span className="ap-mgr-metric-label">清册分组</span>
            <strong className="ap-mono">{stats.groupCount}</strong>
          </div>
        </div>

        {/* 展开新建自定义分组 */}
        {addingGroup && (
          <form className="ap-mgr-inline-form" onSubmit={(e) => void handleCreateGroup(e)}>
            <input
              className="ap-input"
              value={newGroupName}
              onChange={(e) => setNewGroupName(e.target.value)}
              placeholder="输入新分组名称（如：AI 工具、渲染调试、日常效率）"
              aria-label="新分组名称"
              autoFocus
            />
            <button
              type="submit"
              className="ap-btn ap-btn-primary ap-btn-sm"
              disabled={!newGroupName.trim()}
            >
              确认添加分组
            </button>
            <button
              type="button"
              className="ap-btn ap-btn-sm"
              onClick={() => {
                setAddingGroup(false);
                setNewGroupName('');
              }}
            >
              取消
            </button>
          </form>
        )}

        {/* 筛选与批量操作栏 */}
        <div className="ap-mgr-toolbar">
          <div className="ap-mgr-search">
            <IconSearch size={12} className="ap-search-ico" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="按名称、路径、分组或备注筛选应用..."
              aria-label="管理列表筛选"
            />
            {query && (
              <button
                type="button"
                className="ap-icon-btn ap-sb-clear-btn"
                onClick={() => setQuery('')}
                aria-label="清空管理筛选"
              >
                <IconX size={10} />
              </button>
            )}
          </div>

          <select
            className="ap-select ap-mgr-select"
            value={kindFilter}
            onChange={(e) => setKindFilter(e.target.value as 'all' | AppKind)}
            aria-label="按应用类型筛选"
          >
            <option value="all">全部类型</option>
            <option value="tauri_mcp">Tauri / MCP 内嵌</option>
            <option value="local_service">本地服务</option>
            <option value="source_exe">源码 EXE</option>
            <option value="tauri_source">Tauri 源码</option>
            <option value="desktop_exe">普通软件</option>
          </select>

          <select
            className="ap-select ap-mgr-select"
            value={groupFilter}
            onChange={(e) => setGroupFilter(e.target.value)}
            aria-label="按分组筛选"
          >
            <option value="all">全部分组 ({allGroups.length})</option>
            {allGroups.map((g) => (
              <option key={g} value={g}>
                {g}
              </option>
            ))}
          </select>

          <label className="ap-mgr-select-all">
            <input
              type="checkbox"
              checked={allVisibleSelected}
              onChange={toggleSelectAllVisible}
            />
            <span>全选当前 ({filtered.length})</span>
          </label>
        </div>

        {/* 已勾选批量操作条 */}
        {selectedIds.size > 0 && (
          <div className="ap-mgr-batch-bar">
            <span style={{ fontSize: 12, fontWeight: 600 }}>
              已选择 {selectedIds.size} 个应用
            </span>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
              <select
                className="ap-select ap-mgr-select"
                value={batchGroupTarget}
                onChange={(e) => setBatchGroupTarget(e.target.value)}
                aria-label="批量目标分组"
              >
                {allGroups.map((g) => (
                  <option key={g} value={g}>
                    移至分组：{g}
                  </option>
                ))}
              </select>
              <button
                type="button"
                className="ap-btn ap-btn-sm"
                onClick={() => void handleBatchMoveGroup()}
              >
                应用分组
              </button>
              {confirmBatchRemove ? (
                <>
                  <button
                    type="button"
                    className="ap-btn ap-btn-danger ap-btn-sm"
                    onClick={() => void handleConfirmBatchRemove()}
                  >
                    确认批量移除 ({selectedIds.size})
                  </button>
                  <button
                    type="button"
                    className="ap-btn ap-btn-sm"
                    onClick={() => setConfirmBatchRemove(false)}
                  >
                    取消
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="ap-btn ap-btn-danger ap-btn-sm"
                  onClick={() => setConfirmBatchRemove(true)}
                  title="仅从平台清册移出，绝不删除磁盘原软件"
                >
                  批量移除
                </button>
              )}
              <button
                type="button"
                className="ap-btn ap-btn-subtle ap-btn-sm"
                onClick={() => {
                  setSelectedIds(new Set());
                  setConfirmBatchRemove(false);
                }}
              >
                取消选择
              </button>
            </div>
          </div>
        )}
      </section>

      {/* 清册管理高密度卡片列表 */}
      <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
          <strong style={{ fontSize: 13.5 }}>清册应用列表 ({filtered.length})</strong>
          <span style={{ fontSize: 11.5, color: 'var(--fg-muted)' }}>
            提示：移除仅移出平台清册，绝不会删除原软件文件
          </span>
        </div>

        {filtered.length === 0 ? (
          <div style={{ padding: '24px 12px', textAlign: 'center', color: 'var(--fg-muted)', fontSize: 12.5 }}>
            当前筛选条件下没有匹配的应用，可清空关键词或切换分组条件。
          </div>
        ) : (
          <div className="ap-mgr-list">
            {filtered.map((app) => {
              const rt = runtimeByApp[app.id];
              const isRunning = Boolean(rt && rt.instanceCount > 0);
              const isEmbedded = Boolean(rt?.mcpEmbeddedActive || embeddedAppIds.has(app.id));
              const isMcp = app.kind === 'tauri_mcp';
              const freshness = freshnessByApp?.[app.id];
              const isBuilding = Boolean(buildingAppIds?.has(app.id));
              const freshBadge = getFreshnessBadgeMeta(freshness, isBuilding);
              const showFreshBadge = Boolean(
                freshBadge &&
                  (isBuilding ||
                    freshness?.status === 'missing_release' ||
                    freshness?.status === 'outdated'),
              );
              const checked = selectedIds.has(app.id);

              return (
                <div
                  key={app.id}
                  className={`ap-mgr-row ${checked ? 'is-checked' : ''}`}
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
                >
                  <div className="ap-mgr-row-left">
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={() => toggleSelectOne(app.id)}
                      aria-label={`勾选管理 ${app.name}`}
                    />
                    <button
                      type="button"
                      className={`ap-icon-btn ap-sb-icon-btn ${app.pinned ? 'ap-star-active' : ''}`}
                      onClick={() => void onTogglePin(app.id)}
                      title={app.pinned ? '取消收藏置顶' : '收藏置顶到列表最前'}
                      aria-label={app.pinned ? `取消收藏置顶 ${app.name}` : `收藏置顶 ${app.name}`}
                    >
                      {app.pinned ? <IconStarFilled size={12} /> : <IconStar size={12} />}
                    </button>
                    <div className="ap-app-icon" style={{ width: 28, height: 28 }}>
                      {app.peMeta.iconDataUrl ? (
                        <img src={app.peMeta.iconDataUrl} alt="" style={{ width: 20, height: 20 }} />
                      ) : (
                        <span>{(app.name[0] || 'A').toUpperCase()}</span>
                      )}
                    </div>
                    <div className="ap-mgr-row-info">
                      <div className="ap-mgr-row-title-line">
                        <button
                          type="button"
                          className="ap-mgr-name-link"
                          onClick={() => (onSelectApp ? onSelectApp(app.id) : onSelectIntro(app.id))}
                          title={
                            isEmbedded && isMcp
                              ? '进入已在右侧直显保活的应用画布'
                              : isRunning
                                ? '直接唤出正在运行的应用窗口'
                                : '查看该应用 README 介绍与启动'
                          }
                        >
                          {app.name}
                        </button>
                        <span className={`ap-badge ${isMcp ? 'is-accent' : ''}`}>
                          {appKindLabel(app.kind)}
                        </span>
                        {isRunning && rt && (
                          <span className="ap-badge is-ok ap-mono">
                            运行中 · {formatMemoryMb(rt.totalMemoryBytes)}
                          </span>
                        )}
                        {isEmbedded && <span className="ap-badge is-accent">直显保活中</span>}
                        {showFreshBadge && freshBadge && (
                          <span
                            className={`ap-badge ${freshBadge.tone}`}
                            title={freshness?.hint || freshBadge.label}
                          >
                            {freshBadge.label}
                          </span>
                        )}
                      </div>
                      <div className="ap-mgr-row-path ap-mono" title={app.entryPath}>
                        {app.rootPath}
                      </div>
                    </div>
                  </div>

                  <div className="ap-mgr-row-right">
                    <select
                      className="ap-select ap-mgr-row-group"
                      value={app.group || '默认分组'}
                      onChange={(e) => void onChangeAppGroup(app, e.target.value)}
                      aria-label={`修改 ${app.name} 分组`}
                      title="快速切换所属分组"
                    >
                      {allGroups.map((g) => (
                        <option key={g} value={g}>
                          {g}
                        </option>
                      ))}
                    </select>

                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      onClick={() => onSelectIntro(app.id)}
                      title="查看该应用 README 介绍"
                    >
                      <IconBook size={11} />
                      <span>介绍</span>
                    </button>

                    {isBuilding && onCancelBuildApp ? (
                      <button
                        type="button"
                        className="ap-btn ap-btn-danger ap-btn-sm"
                        onClick={() => onCancelBuildApp(app.id)}
                        title="取消当前构建任务"
                      >
                        <IconStop size={10} />
                        <span>取消构建</span>
                      </button>
                    ) : (
                      needsBuildForBatchMode(freshness, batchMode) &&
                      onStartBuildApp && (
                        <button
                          type="button"
                          className="ap-btn ap-btn-sm"
                          onClick={() => onStartBuildApp(app.id)}
                          title={freshness?.hint || '按默认方案构建此工程到最新'}
                        >
                          <IconBuild size={11} />
                          <span>构建</span>
                        </button>
                      )
                    )}

                    {isMcp ? (
                      <button
                        type="button"
                        className="ap-btn ap-btn-accent-soft ap-btn-sm"
                        onClick={() => onOpenEmbedded(app.id)}
                        title={isEmbedded ? '切入已保活的右侧直显画布' : '打开右侧 MCP 直显画布'}
                      >
                        <IconEmbed size={11} />
                        <span>{isEmbedded ? '进入直显' : '右侧直显'}</span>
                      </button>
                    ) : isRunning ? (
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm"
                        onClick={() => onFocusApp(app.id)}
                      >
                        唤出窗口
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm"
                        onClick={() => onLaunchApp(app.id)}
                      >
                        <IconPlay size={10} />
                        <span>启动</span>
                      </button>
                    )}

                    <button
                      type="button"
                      className="ap-icon-btn"
                      onClick={() => onEditApp(app)}
                      title="编辑名称、标签、备注与启动配置"
                      aria-label={`编辑 ${app.name}`}
                    >
                      <IconSettings size={12} />
                    </button>
                    <button
                      type="button"
                      className="ap-icon-btn"
                      onClick={() => onOpenFolder(app.rootPath)}
                      title="在资源管理器打开根目录"
                      aria-label={`打开 ${app.name} 目录`}
                    >
                      <IconFolder size={12} />
                    </button>
                    <button
                      type="button"
                      className="ap-icon-btn"
                      onClick={() => void onRedetectApp(app.id)}
                      title="重新探测类型与配置"
                      aria-label={`重检 ${app.name}`}
                    >
                      <IconRefresh size={12} />
                    </button>

                    {confirmRemoveId === app.id ? (
                      <>
                        <button
                          type="button"
                          className="ap-btn ap-btn-danger ap-btn-sm"
                          onClick={() => {
                            setConfirmRemoveId(null);
                            void onRemoveApp(app.id, app.name);
                          }}
                        >
                          确认移除
                        </button>
                        <button
                          type="button"
                          className="ap-btn ap-btn-sm"
                          onClick={() => setConfirmRemoveId(null)}
                        >
                          取消
                        </button>
                      </>
                    ) : (
                      <button
                        type="button"
                        className="ap-icon-btn ap-mgr-remove-btn"
                        onClick={() => setConfirmRemoveId(app.id)}
                        title="从清册移除（绝不删除原文件）"
                        aria-label={`移除 ${app.name}`}
                      >
                        <IconX size={12} />
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
};
