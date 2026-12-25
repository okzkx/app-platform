import React, { useMemo, useState } from 'react';
import {
  appKindLabel,
  formatMemoryMb,
  formatUptime,
  type AppEntry,
  type AppRuntimeSnapshot,
  type LaunchSource,
  type ProcessNodeDto,
  type RuntimeOverviewSnapshot,
} from '../types';
import { useContextMenu } from './ContextMenu';
import {
  buildAppContextMenuItems,
  type AppContextMenuCallbacks,
} from './appContextMenu';
import { IconRefresh, IconStop } from './Icons';

interface ProcessMonitorViewProps {
  apps: AppEntry[];
  runtime: RuntimeOverviewSnapshot;
  onRefresh: () => void;
  onSelectApp: (appId: string) => void;
  onFocusApp: (appId: string) => Promise<void>;
  onGracefulCloseApp: (appId: string) => Promise<void>;
  onKillTreeApp: (appId: string, pid?: number | null) => Promise<void>;
  onRestartApp: (appId: string) => Promise<void>;
  onBatchGracefulClose: (appIds: string[]) => Promise<void>;
  contextMenuCallbacks?: AppContextMenuCallbacks;
}

type SortKey = 'memory' | 'cpu' | 'uptime' | 'name';

function sourceLabel(src: LaunchSource): string {
  switch (src) {
    case 'platform':
      return '平台启动';
    case 'external':
      return '外部启动';
    case 'mcp_service':
      return 'MCP 服务';
  }
}

function formatEventTime(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}:${String(d.getSeconds()).padStart(2, '0')}`;
}

const ProcessTreeBranch: React.FC<{
  node: ProcessNodeDto;
  depth: number;
  appId: string;
  confirmPid: number | null;
  onRequestConfirmPid: (pid: number | null) => void;
  onKillPid: (appId: string, pid: number) => Promise<void>;
}> = ({ node, depth, appId, confirmPid, onRequestConfirmPid, onKillPid }) => {
  return (
    <>
      <div className="ap-proc-tree-row" style={{ paddingLeft: 12 + depth * 18 }}>
        <span className="ap-mono" style={{ fontSize: 11.5, color: 'var(--fg-muted)', minWidth: 62 }}>
          PID {node.pid}
        </span>
        <span style={{ fontWeight: depth === 0 ? 600 : 400, minWidth: 140 }}>
          {depth > 0 ? '└ ' : ''}
          {node.name}
        </span>
        <span className={`ap-badge ${node.source === 'mcp_service' ? 'is-accent' : node.source === 'platform' ? 'is-ok' : ''}`}>
          {sourceLabel(node.source)}
        </span>
        {node.isServiceOrRestricted && (
          <span className="ap-badge is-warn" title="该进程为系统或提权服务，仅展示监控不越权强杀">
            系统/受限
          </span>
        )}
        <span
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: 11.5,
            color: 'var(--fg-secondary)',
            whiteSpace: 'nowrap',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
          }}
          title={node.windowTitle || node.exePath}
        >
          {node.windowTitle ? `窗：${node.windowTitle}` : node.exePath}
        </span>
        <span className="ap-mono" style={{ fontSize: 11.5, minWidth: 64, textAlign: 'right' }}>
          {node.cpuPercent.toFixed(1)}%
        </span>
        <span className="ap-mono" style={{ fontSize: 11.5, minWidth: 74, textAlign: 'right' }}>
          {formatMemoryMb(node.memoryBytes)}
        </span>
        <span className="ap-mono" style={{ fontSize: 11, color: 'var(--fg-muted)', minWidth: 52, textAlign: 'right' }}>
          {formatUptime(node.startedAt)}
        </span>
        {!node.isServiceOrRestricted && (
          <div style={{ minWidth: 94, display: 'flex', justifyContent: 'flex-end', gap: 4 }}>
            {confirmPid === node.pid ? (
              <>
                <button
                  type="button"
                  className="ap-btn ap-btn-danger ap-btn-sm"
                  onClick={() => {
                    onRequestConfirmPid(null);
                    void onKillPid(appId, node.pid);
                  }}
                >
                  确认强杀
                </button>
                <button
                  type="button"
                  className="ap-btn ap-btn-sm"
                  onClick={() => onRequestConfirmPid(null)}
                >
                  取消
                </button>
              </>
            ) : (
              <button
                type="button"
                className="ap-btn ap-btn-sm"
                onClick={() => onRequestConfirmPid(node.pid)}
              >
                结束子树
              </button>
            )}
          </div>
        )}
      </div>
      {node.children.map((kid) => (
        <ProcessTreeBranch
          key={kid.pid}
          node={kid}
          depth={depth + 1}
          appId={appId}
          confirmPid={confirmPid}
          onRequestConfirmPid={onRequestConfirmPid}
          onKillPid={onKillPid}
        />
      ))}
    </>
  );
};

export const ProcessMonitorView: React.FC<ProcessMonitorViewProps> = ({
  apps,
  runtime,
  onRefresh,
  onSelectApp,
  onFocusApp,
  onGracefulCloseApp,
  onKillTreeApp,
  onRestartApp,
  onBatchGracefulClose,
  contextMenuCallbacks,
}) => {
  const { openContextMenu } = useContextMenu();
  const [query, setQuery] = useState('');
  const [sortKey, setSortKey] = useState<SortKey>('memory');
  const [onlyActive, setOnlyActive] = useState(true);
  const [expandedIds, setExpandedIds] = useState<Set<string>>(new Set());
  const [selectedBatch, setSelectedBatch] = useState<Set<string>>(new Set());
  const [confirmKillAppId, setConfirmKillAppId] = useState<string | null>(null);
  const [confirmKillPid, setConfirmKillPid] = useState<number | null>(null);

  const appById = useMemo(() => {
    const map = new Map<string, AppEntry>();
    for (const a of apps) map.set(a.id, a);
    return map;
  }, [apps]);

  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list: Array<{ app: AppEntry; rt: AppRuntimeSnapshot }> = [];
    for (const rt of runtime.apps) {
      const app = appById.get(rt.appId);
      if (!app) continue;
      const active = rt.totalProcessCount > 0;
      if (onlyActive && !active) continue;
      if (
        q &&
        !app.name.toLowerCase().includes(q) &&
        !app.entryPath.toLowerCase().includes(q) &&
        !(rt.primaryWindowTitle || '').toLowerCase().includes(q)
      ) {
        continue;
      }
      list.push({ app, rt });
    }
    list.sort((a, b) => {
      if (sortKey === 'memory') return b.rt.totalMemoryBytes - a.rt.totalMemoryBytes;
      if (sortKey === 'cpu') return b.rt.totalCpuPercent - a.rt.totalCpuPercent;
      if (sortKey === 'uptime') {
        const sa = a.rt.earliestStartedAt ?? Number.MAX_SAFE_INTEGER;
        const sb = b.rt.earliestStartedAt ?? Number.MAX_SAFE_INTEGER;
        return sa - sb;
      }
      return a.app.name.localeCompare(b.app.name, 'zh-CN');
    });
    return list;
  }, [runtime.apps, appById, onlyActive, query, sortKey]);

  const toggleExpand = (id: string) => {
    setExpandedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const toggleBatch = (id: string) => {
    setSelectedBatch((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  return (
    <div className="ap-cmd-wrap">
      {/* 顶部全局汇总 KPI */}
      <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 10 }}>
          <div>
            <h2 style={{ margin: 0, fontSize: 17 }}>运行与进程总控台</h2>
            <p style={{ margin: '3px 0 0', fontSize: 12, color: 'var(--fg-secondary)' }}>
              仅监控和管控已聚合到清册中的应用进程（跨启动源自动识别，绝不误触无关系统内核进程）。
            </p>
          </div>
          <div style={{ display: 'flex', gap: 6 }}>
            {selectedBatch.size > 0 && (
              <button
                type="button"
                className="ap-btn ap-btn-danger"
                onClick={() => {
                  const ids = Array.from(selectedBatch);
                  setSelectedBatch(new Set());
                  void onBatchGracefulClose(ids);
                }}
              >
                <IconStop size={11} />
                <span>批量温和关闭 ({selectedBatch.size})</span>
              </button>
            )}
            <button type="button" className="ap-btn" onClick={onRefresh}>
              <IconRefresh size={13} />
              <span>立即采集</span>
            </button>
          </div>
        </div>

        <div className="ap-kpi-grid">
          <div className="ap-kpi-card">
            <span className="ap-kpi-val ap-mono is-ok">{runtime.runningAppCount}</span>
            <span className="ap-kpi-label">运行中外部应用</span>
          </div>
          <div className="ap-kpi-card">
            <span className="ap-kpi-val ap-mono is-accent">{runtime.embeddedAppCount}</span>
            <span className="ap-kpi-label">右侧 MCP 内嵌服务</span>
          </div>
          <div className="ap-kpi-card">
            <span className="ap-kpi-val ap-mono">{runtime.totalProcessCount}</span>
            <span className="ap-kpi-label">受管活跃进程总数</span>
          </div>
          <div className="ap-kpi-card">
            <span className="ap-kpi-val ap-mono">{formatMemoryMb(runtime.totalMemoryBytes)}</span>
            <span className="ap-kpi-label">总工作集内存</span>
          </div>
          <div className="ap-kpi-card">
            <span className="ap-kpi-val ap-mono">{runtime.totalCpuPercent.toFixed(1)}%</span>
            <span className="ap-kpi-label">受管总 CPU 占比</span>
          </div>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
          <input
            className="ap-input"
            style={{ maxWidth: 260, height: 28 }}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="过滤应用名、路径或窗口标题..."
          />
          <select
            className="ap-select"
            style={{ width: 136, height: 28 }}
            value={sortKey}
            onChange={(e) => setSortKey(e.target.value as SortKey)}
            aria-label="进程排序方式"
          >
            <option value="memory">按内存占用降序</option>
            <option value="cpu">按 CPU 占用降序</option>
            <option value="uptime">按运行时长降序</option>
            <option value="name">按名称 A-Z</option>
          </select>
          <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, fontSize: 12, cursor: 'pointer' }}>
            <input
              type="checkbox"
              checked={onlyActive}
              onChange={(e) => setOnlyActive(e.target.checked)}
            />
            <span>仅显示运行中 ({rows.length})</span>
          </label>
        </div>
      </section>

      {/* 受管应用进程树清单 */}
      <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        <strong style={{ fontSize: 13.5 }}>受管应用运行清单 ({rows.length})</strong>
        {rows.length === 0 ? (
          <div style={{ padding: '24px 10px', textAlign: 'center', color: 'var(--fg-muted)', fontSize: 12.5 }}>
            当前没有运行中的受管应用。你可以从左侧栏一键启动应用，或直接从桌面打开已聚合软件，2 秒内会自动出现在这里。
          </div>
        ) : (
          rows.map(({ app, rt }) => {
            const expanded = expandedIds.has(app.id);
            const active = rt.totalProcessCount > 0;
            return (
              <div key={app.id} className="ap-proc-app-box">
                <div
                  className="ap-proc-app-head"
                  onContextMenu={(e) => {
                    if (!contextMenuCallbacks) return;
                    openContextMenu(
                      e,
                      buildAppContextMenuItems(app, rt, rt.mcpEmbeddedActive, contextMenuCallbacks),
                      { ariaLabel: `${app.name} 上下文菜单` },
                    );
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0, flex: 1 }}>
                    {active && (
                      <input
                        type="checkbox"
                        checked={selectedBatch.has(app.id)}
                        onChange={() => toggleBatch(app.id)}
                        aria-label={`勾选 ${app.name}`}
                      />
                    )}
                    <button
                      type="button"
                      className="ap-icon-btn"
                      style={{ width: 22, height: 22 }}
                      onClick={() => toggleExpand(app.id)}
                      disabled={!active}
                      aria-label={expanded ? '收起进程树' : '展开进程树'}
                    >
                      {expanded ? '▾' : '▸'}
                    </button>
                    <div className="ap-app-icon" style={{ width: 24, height: 24 }}>
                      {app.peMeta.iconDataUrl ? (
                        <img src={app.peMeta.iconDataUrl} alt="" style={{ width: 18, height: 18 }} />
                      ) : (
                        <span>{(app.name[0] || 'A').toUpperCase()}</span>
                      )}
                    </div>
                    <button
                      type="button"
                      style={{
                        border: 'none',
                        background: 'transparent',
                        fontWeight: 600,
                        fontSize: 13,
                        cursor: 'pointer',
                        padding: 0,
                      }}
                      onClick={() => onSelectApp(app.id)}
                    >
                      {app.name}
                    </button>
                    <span className="ap-badge">{appKindLabel(app.kind)}</span>
                    {rt.instanceCount > 0 && (
                      <span className="ap-badge is-ok ap-mono">
                        {rt.instanceCount > 1 ? `×${rt.instanceCount} 实例` : '运行中'} ·{' '}
                        {rt.totalProcessCount} 进程
                      </span>
                    )}
                    {rt.hasExternalInstance && <span className="ap-badge">外部启动</span>}
                    {rt.mcpEmbeddedActive && <span className="ap-badge is-accent">MCP 活跃</span>}
                  </div>

                  <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                    <span className="ap-mono" style={{ fontSize: 12 }}>
                      CPU {rt.totalCpuPercent.toFixed(1)}%
                    </span>
                    <span className="ap-mono" style={{ fontSize: 12, fontWeight: 600 }}>
                      {formatMemoryMb(rt.totalMemoryBytes)}
                    </span>
                    <span className="ap-mono" style={{ fontSize: 11.5, color: 'var(--fg-muted)' }}>
                      {formatUptime(rt.earliestStartedAt)}
                    </span>
                    {active && (
                      <div style={{ display: 'flex', gap: 5 }}>
                        <button
                          type="button"
                          className="ap-btn ap-btn-sm"
                          onClick={() => void onFocusApp(app.id)}
                        >
                          唤出
                        </button>
                        <button
                          type="button"
                          className="ap-btn ap-btn-sm"
                          onClick={() => void onGracefulCloseApp(app.id)}
                        >
                          温和关闭
                        </button>
                        <button
                          type="button"
                          className="ap-btn ap-btn-sm"
                          onClick={() => void onRestartApp(app.id)}
                        >
                          重启
                        </button>
                        {confirmKillAppId === app.id ? (
                          <>
                            <button
                              type="button"
                              className="ap-btn ap-btn-danger ap-btn-sm"
                              onClick={() => {
                                setConfirmKillAppId(null);
                                void onKillTreeApp(app.id, null);
                              }}
                            >
                              确认强杀整树
                            </button>
                            <button
                              type="button"
                              className="ap-btn ap-btn-sm"
                              onClick={() => setConfirmKillAppId(null)}
                            >
                              取消
                            </button>
                          </>
                        ) : (
                          <button
                            type="button"
                            className="ap-btn ap-btn-danger ap-btn-sm"
                            onClick={() => setConfirmKillAppId(app.id)}
                          >
                            结束进程树
                          </button>
                        )}
                      </div>
                    )}
                  </div>
                </div>

                {expanded && active && (
                  <div className="ap-proc-tree-body">
                    {rt.roots.map((root) => (
                      <ProcessTreeBranch
                        key={root.pid}
                        node={root}
                        depth={0}
                        appId={app.id}
                        confirmPid={confirmKillPid}
                        onRequestConfirmPid={setConfirmKillPid}
                        onKillPid={async (aid, pid) => onKillTreeApp(aid, pid)}
                      />
                    ))}
                  </div>
                )}
              </div>
            );
          })
        )}
      </section>

      {/* 近期生命周期流水 */}
      <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        <strong style={{ fontSize: 13.5 }}>近期启停与管控流水 ({runtime.recentEvents.length})</strong>
        {runtime.recentEvents.length === 0 ? (
          <div style={{ fontSize: 12, color: 'var(--fg-muted)' }}>
            尚无生命周期变化事件；启动、发现外部实例、唤出、温和关闭或退出都会实时记录在这里。
          </div>
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4, maxHeight: 220, overflowY: 'auto' }}>
            {runtime.recentEvents.slice(0, 40).map((ev) => (
              <div
                key={ev.id}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                  fontSize: 12,
                  padding: '4px 8px',
                  borderRadius: 'var(--radius-sm)',
                  background: 'var(--bg-canvas)',
                }}
              >
                <span className="ap-mono" style={{ fontSize: 11, color: 'var(--fg-muted)' }}>
                  {formatEventTime(ev.timestamp)}
                </span>
                <strong style={{ fontSize: 12 }}>{ev.appName}</strong>
                <span className="ap-badge">{ev.kind}</span>
                <span style={{ color: 'var(--fg-secondary)' }}>{ev.detail}</span>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
};
