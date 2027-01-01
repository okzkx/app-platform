import React, { useMemo, useState } from 'react';
import {
  appKindLabel,
  formatMemoryMb,
  type AppEntry,
  type AppRuntimeSnapshot,
  type FreshnessInfo,
  type RuntimeOverviewSnapshot,
  type WorkSet,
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
import { IconBuild, IconPlay, IconPlus, IconStar, IconStarFilled, IconStop } from './Icons';

interface OverviewViewProps {
  apps: AppEntry[];
  workSets: WorkSet[];
  runtime: RuntimeOverviewSnapshot;
  runtimeByApp: Record<string, AppRuntimeSnapshot>;
  embeddedAppIds: Set<string>;
  freshnessByApp?: Record<string, FreshnessInfo>;
  buildingAppIds?: Set<string>;
  batchMode?: BatchBuildMode;
  batchBuild?: BatchBuildProgress;
  onChangeBatchMode?: (mode: BatchBuildMode) => void;
  onStartBuildAll?: (mode: BatchBuildMode) => void;
  onCancelBuildAll?: () => void;
  onSelectApp: (appId: string) => void;
  onOpenEmbedded?: (appId: string) => void;
  onLaunchApp: (appId: string) => void;
  onFocusApp: (appId: string) => void;
  onGracefulCloseApp: (appId: string) => void;
  onTogglePin: (appId: string) => void;
  onOpenAddModal: () => void;
  onCreateWorkSet?: () => void;
  onEditWorkSet?: (ws: WorkSet) => void;
  onLaunchWorkSet?: (workSetId: string) => void;
  onCloseWorkSet?: (workSetId: string) => void;
  busyWorkSetId?: string | null;
  contextMenuCallbacks?: AppContextMenuCallbacks;
}

export const OverviewView: React.FC<OverviewViewProps> = ({
  apps,
  workSets,
  runtime,
  runtimeByApp,
  embeddedAppIds,
  freshnessByApp,
  buildingAppIds,
  batchMode = 'mcp_default',
  batchBuild,
  onChangeBatchMode,
  onStartBuildAll,
  onCancelBuildAll,
  onSelectApp,
  onOpenEmbedded,
  onLaunchApp,
  onFocusApp,
  onGracefulCloseApp,
  onTogglePin,
  onOpenAddModal,
  onCreateWorkSet,
  onEditWorkSet,
  onLaunchWorkSet,
  onCloseWorkSet,
  busyWorkSetId = null,
  contextMenuCallbacks,
}) => {
  const { openContextMenu } = useContextMenu();
  const [collapsedGroups, setCollapsedGroups] = useState<Record<string, boolean>>({});
  const [onlyRunning, setOnlyRunning] = useState(false);

  const grouped = useMemo(() => {
    const map = new Map<string, AppEntry[]>();
    for (const app of apps) {
      const rt = runtimeByApp[app.id];
      const active = Boolean(
        (rt && (rt.instanceCount > 0 || rt.mcpEmbeddedActive)) || embeddedAppIds.has(app.id),
      );
      if (onlyRunning && !active) continue;
      const g = app.group.trim() || '默认分组';
      const arr = map.get(g) ?? [];
      arr.push(app);
      map.set(g, arr);
    }
    const entries = Array.from(map.entries()).map(([group, list]) => {
      const sorted = [...list].sort((a, b) => {
        if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
        return a.name.localeCompare(b.name, 'zh-CN');
      });
      return { group, apps: sorted };
    });
    entries.sort((a, b) => a.group.localeCompare(b.group, 'zh-CN'));
    return entries;
  }, [apps, runtimeByApp, embeddedAppIds, onlyRunning]);

  const embeddedTotal = Math.max(runtime.embeddedAppCount, embeddedAppIds.size);

  const batchTargetCount = useMemo(
    () => apps.filter((a) => needsBuildForBatchMode(freshnessByApp?.[a.id], batchMode)).length,
    [apps, freshnessByApp, batchMode],
  );

  const toggleGroup = (g: string) => {
    setCollapsedGroups((prev) => ({ ...prev, [g]: !prev[g] }));
  };

  return (
    <div className="ap-ov-wrap">
      {/* 顶部全局运行态势 KPI 浮卡 */}
      <section className="ap-ov-kpi-grid" aria-label="全局运行汇总">
        <div className="ap-card ap-ov-kpi">
          <span className="ap-ov-kpi-label">已聚合应用</span>
          <strong className="ap-ov-kpi-val ap-mono">{apps.length}</strong>
          <span className="ap-ov-kpi-sub">跨源码 EXE / MCP / 普通软件</span>
        </div>
        <div className="ap-card ap-ov-kpi">
          <span className="ap-ov-kpi-label">正在运行</span>
          <strong className="ap-ov-kpi-val ap-mono" style={{ color: 'var(--st-ok)' }}>
            {runtime.runningAppCount}
          </strong>
          <span className="ap-ov-kpi-sub">共 {runtime.totalProcessCount} 个受管进程</span>
        </div>
        <div className="ap-card ap-ov-kpi">
          <span className="ap-ov-kpi-label">右侧 MCP 活跃</span>
          <strong className="ap-ov-kpi-val ap-mono" style={{ color: 'var(--accent)' }}>
            {embeddedTotal}
          </strong>
          <span className="ap-ov-kpi-sub">SEP-1865 保活秒切画布</span>
        </div>
        <div className="ap-card ap-ov-kpi">
          <span className="ap-ov-kpi-label">受管总内存</span>
          <strong className="ap-ov-kpi-val ap-mono">
            {formatMemoryMb(runtime.totalMemoryBytes)}
          </strong>
          <span className="ap-ov-kpi-sub">CPU {runtime.totalCpuPercent.toFixed(1)}%</span>
        </div>
      </section>

      {/* 场景工作集（WorkSets）一键批量启停条 */}
      <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
          <div>
            <strong style={{ fontSize: 13.5 }}>场景工作集 ({workSets.length})</strong>
            <span style={{ fontSize: 11.5, color: 'var(--fg-muted)', marginLeft: 8 }}>
              按工作场景组合多款工具，一键错峰批量启动或批量温和关闭
            </span>
          </div>
          {onCreateWorkSet && (
            <button type="button" className="ap-btn ap-btn-sm ap-btn-accent-soft" onClick={onCreateWorkSet}>
              <IconPlus size={11} />
              <span>新建工作集</span>
            </button>
          )}
        </div>

        {workSets.length === 0 ? (
          <div style={{ fontSize: 12, color: 'var(--fg-muted)' }}>
            尚未创建场景工作集。例如可将「bevy + Projects Mgr + Everything」编成「日常研发」工作集，一键顺序拉起。
          </div>
        ) : (
          <div className="ap-ov-ws-grid">
            {workSets.map((ws) => {
              const memberApps = ws.appIds
                .map((id) => apps.find((a) => a.id === id))
                .filter((a): a is AppEntry => Boolean(a));
              const runningCount = memberApps.filter((a) => {
                const rt = runtimeByApp[a.id];
                return Boolean(
                  (rt && (rt.instanceCount > 0 || rt.mcpEmbeddedActive)) ||
                    embeddedAppIds.has(a.id),
                );
              }).length;
              const isBusy = busyWorkSetId === ws.id;

              return (
                <div key={ws.id} className="ap-ov-ws-card">
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
                    <strong style={{ fontSize: 13 }}>{ws.name}</strong>
                    <span className={`ap-badge ap-mono ${runningCount > 0 ? 'is-ok' : ''}`}>
                      {runningCount}/{memberApps.length} 运行中
                    </span>
                  </div>
                  {ws.description && (
                    <div style={{ fontSize: 11.5, color: 'var(--fg-secondary)' }}>{ws.description}</div>
                  )}
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
                    {memberApps.map((a) => (
                      <span key={a.id} className="ap-badge">
                        {a.name}
                      </span>
                    ))}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginTop: 'auto', paddingTop: 4 }}>
                    {onLaunchWorkSet && (
                      <button
                        type="button"
                        className="ap-btn ap-btn-accent-soft ap-btn-sm"
                        disabled={isBusy || memberApps.length === 0}
                        onClick={() => onLaunchWorkSet(ws.id)}
                      >
                        <IconPlay size={10} />
                        <span>{isBusy ? '执行中...' : '一键批量启动'}</span>
                      </button>
                    )}
                    {onCloseWorkSet && (
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm"
                        disabled={isBusy || runningCount === 0}
                        onClick={() => onCloseWorkSet(ws.id)}
                        title="仅发送温和关闭信号（WM_CLOSE），不默认强杀"
                      >
                        <IconStop size={10} />
                        <span>批量温和关闭</span>
                      </button>
                    )}
                    {onEditWorkSet && (
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm"
                        style={{ marginLeft: 'auto' }}
                        onClick={() => onEditWorkSet(ws)}
                      >
                        编辑
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* 分组工具条 */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <strong style={{ fontSize: 14 }}>应用分组总览</strong>
          <button
            type="button"
            className={`ap-chip ${onlyRunning ? 'is-active' : ''}`}
            onClick={() => setOnlyRunning((v) => !v)}
          >
            仅看活跃/运行中
          </button>
        </div>
        <div className="ap-batch-group">
          {onStartBuildAll && (batchTargetCount > 0 || batchBuild?.active) && (
            batchBuild?.active ? (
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
                    aria-label="总览全部构建方案"
                    value={batchMode}
                    onChange={(e) => onChangeBatchMode(e.target.value as BatchBuildMode)}
                  >
                    <option value="mcp_default">MCP 默认</option>
                    <option value="full_all">含桌面全套</option>
                  </select>
                )}
                <button
                  type="button"
                  className="ap-btn ap-btn-primary ap-btn-sm"
                  onClick={() => onStartBuildAll(batchMode)}
                >
                  <IconBuild size={11} />
                  <span>一键全部构建 ({batchTargetCount})</span>
                </button>
              </>
            )
          )}
          <button type="button" className="ap-btn ap-btn-sm" onClick={onOpenAddModal}>
            <IconPlus size={11} />
            <span>添加应用</span>
          </button>
        </div>
      </div>

      {/* 按分组折叠的浮卡网格 */}
      {grouped.length === 0 ? (
        <section className="ap-card" style={{ textAlign: 'center', padding: '32px 20px', color: 'var(--fg-muted)' }}>
          {apps.length === 0 ? '暂未聚合任何本地应用，点击右上角「添加应用」开始。' : '当前筛选下没有活跃应用。'}
        </section>
      ) : (
        grouped.map(({ group, apps: list }) => {
          const isCollapsed = Boolean(collapsedGroups[group]);
          return (
            <section key={group} style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              <button
                type="button"
                className="ap-ov-group-head"
                onClick={() => toggleGroup(group)}
                aria-expanded={!isCollapsed}
              >
                <span>{isCollapsed ? '▸' : '▾'}</span>
                <strong>{group}</strong>
                <span className="ap-badge ap-mono">{list.length}</span>
              </button>

              {!isCollapsed && (
                <div className="ap-ov-grid">
                  {list.map((app) => {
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

                    return (
                      <div
                        key={app.id}
                        className={`ap-card ap-ov-app-card ${
                          isRunning ? 'st-running' : isEmbedded ? 'st-embedded' : ''
                        }`}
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
                        <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
                          <div className="ap-app-icon" style={{ width: 34, height: 34, fontSize: 14 }}>
                            {app.peMeta.iconDataUrl ? (
                              <img src={app.peMeta.iconDataUrl} alt="" style={{ width: 24, height: 24 }} />
                            ) : (
                              <span>{(app.name[0] || 'A').toUpperCase()}</span>
                            )}
                          </div>
                          <div style={{ flex: 1, minWidth: 0 }}>
                            <div
                              style={{
                                fontWeight: 600,
                                fontSize: 13.5,
                                whiteSpace: 'nowrap',
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                              }}
                              title={app.name}
                            >
                              {app.name}
                            </div>
                            <div
                              className="ap-mono"
                              style={{
                                fontSize: 11,
                                color: 'var(--fg-muted)',
                                whiteSpace: 'nowrap',
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                              }}
                              title={app.rootPath}
                            >
                              {app.rootPath}
                            </div>
                          </div>
                          <button
                            type="button"
                            className={`ap-icon-btn ${app.pinned ? 'ap-star-active' : ''}`}
                            onClick={() => onTogglePin(app.id)}
                            title={app.pinned ? '取消收藏置顶' : '收藏置顶'}
                            aria-label={app.pinned ? `取消收藏置顶 ${app.name}` : `收藏置顶 ${app.name}`}
                          >
                            {app.pinned ? <IconStarFilled size={13} /> : <IconStar size={13} />}
                          </button>
                        </div>

                        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5 }}>
                          <span
                            className={`ap-badge ${
                              isMcp
                                ? 'is-accent'
                                : app.kind === 'source_exe' || app.kind === 'local_service'
                                  ? 'is-info'
                                  : ''
                            }`}
                          >
                            {appKindLabel(app.kind)}
                          </span>
                          {isRunning && rt && (
                            <span className="ap-badge is-ok ap-mono">
                              运行中 · {formatMemoryMb(rt.totalMemoryBytes)}
                            </span>
                          )}
                          {isEmbedded && <span className="ap-badge is-accent">右侧内嵌中</span>}
                          {showFreshBadge && freshBadge && (
                            <span
                              className={`ap-badge ${freshBadge.tone}`}
                              title={freshness?.hint || freshBadge.label}
                            >
                              {freshBadge.label}
                            </span>
                          )}
                        </div>

                        <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginTop: 'auto', paddingTop: 4 }}>
                          {isMcp ? (
                            <button
                              type="button"
                              className="ap-btn ap-ov-action-btn ap-btn-sm"
                              onClick={() =>
                                onOpenEmbedded ? onOpenEmbedded(app.id) : onSelectApp(app.id)
                              }
                            >
                              <span>{isEmbedded ? '切入右侧直显' : '右侧直显'}</span>
                            </button>
                          ) : isRunning ? (
                            app.kind === 'local_service' ? (
                              <button
                                type="button"
                                className="ap-btn ap-ov-action-btn ap-btn-sm"
                                onClick={() => onSelectApp(app.id)}
                              >
                                管理服务
                              </button>
                            ) : (
                              <>
                                <button
                                  type="button"
                                  className="ap-btn ap-ov-action-btn ap-btn-sm"
                                  onClick={() => onFocusApp(app.id)}
                                >
                                  唤出窗口
                                </button>
                                <button
                                  type="button"
                                  className="ap-btn ap-btn-sm"
                                  onClick={() => onGracefulCloseApp(app.id)}
                                >
                                  温和关闭
                                </button>
                              </>
                            )
                          ) : (
                            <button
                              type="button"
                              className="ap-btn ap-ov-action-btn ap-btn-sm"
                              onClick={() => onLaunchApp(app.id)}
                            >
                              <IconPlay size={10} />
                              <span>一键启动</span>
                            </button>
                          )}
                          <button
                            type="button"
                            className="ap-btn ap-btn-subtle ap-btn-sm"
                            style={{ marginLeft: 'auto' }}
                            onClick={() => onSelectApp(app.id)}
                          >
                            介绍
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </section>
          );
        })
      )}
    </div>
  );
};
