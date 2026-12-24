import React, { useCallback, useEffect, useState } from 'react';
import type { AppPlatformTransport } from '../transport';
import {
  appKindLabel,
  type AppEntry,
  type BuildJobSnapshot,
  type FreshnessInfo,
  type LaunchProfile,
  type LogLine,
  type SourceTargetInfo,
} from '../types';
import { IconFolder, IconPlay, IconPlus, IconRefresh, IconSettings, IconStop } from './Icons';
import { LogConsolePanel } from './LogConsolePanel';

interface CommandCardViewProps {
  app: AppEntry;
  transport: AppPlatformTransport;
  onEditApp: () => void;
  onRedetect: () => void;
  onRegistryChanged: (next: import('../types').AppRegistryData) => void;
  onNotify: (msg: string, tone?: 'info' | 'ok' | 'error') => void;
  onOpenMcpGuide?: () => void;
  extraRuntimeSlot?: React.ReactNode;
}

type CardTab = 'overview' | 'logs';

export const CommandCardView: React.FC<CommandCardViewProps> = ({
  app,
  transport,
  onEditApp,
  onRedetect,
  onRegistryChanged,
  onNotify,
  onOpenMcpGuide,
  extraRuntimeSlot,
}) => {
  const [tab, setTab] = useState<CardTab>('overview');
  const [launching, setLaunching] = useState(false);
  const [freshness, setFreshness] = useState<FreshnessInfo | null>(null);
  const [targets, setTargets] = useState<SourceTargetInfo[]>([]);
  const [buildJob, setBuildJob] = useState<BuildJobSnapshot | null>(null);
  const [logs, setLogs] = useState<LogLine[]>([]);
  const [totalBuffered, setTotalBuffered] = useState(0);
  const [addingProfile, setAddingProfile] = useState(false);
  const [newProfName, setNewProfName] = useState('');
  const [newProfExe, setNewProfExe] = useState(app.entryPath);
  const [newProfArgs, setNewProfArgs] = useState('');

  const isSource = app.kind === 'source_exe' || app.kind === 'tauri_source';

  const loadAppContext = useCallback(async () => {
    try {
      const logSnap = await transport.getAppLogs(app.id, null, 2000);
      setLogs(logSnap.lines);
      setTotalBuffered(logSnap.totalBuffered);
    } catch {
      // 忽略日志初始读取异常
    }

    if (isSource) {
      void transport
        .checkAppFreshness(app.id)
        .then(setFreshness)
        .catch(() => setFreshness(null));
      void transport
        .discoverAppTargets(app.id)
        .then(setTargets)
        .catch(() => setTargets([]));
      void transport
        .getBuildStatus(app.id)
        .then(setBuildJob)
        .catch(() => setBuildJob(null));
    } else {
      setFreshness(null);
      setTargets([]);
      setBuildJob(null);
    }
  }, [app.id, isSource, transport]);

  useEffect(() => {
    setNewProfExe(app.entryPath);
    setAddingProfile(false);
    void loadAppContext();
  }, [app.id, app.entryPath, loadAppContext]);

  // 订阅实时 stdout/stderr 环形日志流
  useEffect(() => {
    const unsub = transport.subscribeLogLines((ev) => {
      if (ev.appId !== app.id) return;
      setLogs((prev) => {
        if (prev.some((l) => l.seq === ev.line.seq)) return prev;
        const next = [...prev, ev.line];
        return next.length > 5000 ? next.slice(next.length - 5000) : next;
      });
      setTotalBuffered((n) => Math.min(5000, n + 1));
    });
    return unsub;
  }, [app.id, transport]);

  // 构建进行中时轮询构建结束态
  useEffect(() => {
    if (buildJob?.state !== 'running') return;
    const timer = window.setInterval(() => {
      void transport
        .getBuildStatus(app.id)
        .then((st) => {
          setBuildJob(st);
          if (st.state !== 'running') {
            void transport.checkAppFreshness(app.id).then(setFreshness).catch(() => {});
            void transport.discoverAppTargets(app.id).then(setTargets).catch(() => {});
          }
        })
        .catch(() => {});
    }, 1000);
    return () => window.clearInterval(timer);
  }, [app.id, buildJob?.state, transport]);

  const handleLaunch = async (profileId?: string | null) => {
    setLaunching(true);
    try {
      const inst = await transport.launchApp(app.id, profileId ?? null);
      onNotify(`已启动「${app.name}」(PID ${inst.pid})`, 'ok');
      const snap = await transport.getAppLogs(app.id, null, 2000);
      setLogs(snap.lines);
      setTotalBuffered(snap.totalBuffered);
    } catch (e) {
      onNotify(`启动失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    } finally {
      setLaunching(false);
    }
  };

  const handleStartBuild = async () => {
    try {
      const st = await transport.startBuild(app.id, null);
      setBuildJob(st);
      setTab('logs');
      onNotify(`已开始构建：${st.commandDisplay}`, 'info');
    } catch (e) {
      onNotify(`无法启动构建：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleCancelBuild = async () => {
    try {
      const st = await transport.cancelBuild(app.id);
      setBuildJob(st);
      onNotify('已取消构建并清理子进程树', 'info');
    } catch (e) {
      onNotify(`取消构建失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleCreateProfile = async () => {
    const cleanName = newProfName.trim() || '自定义方案';
    const cleanExe = newProfExe.trim() || app.entryPath;
    const args = newProfArgs
      .trim()
      .split(/\s+/)
      .filter(Boolean);
    const prof: LaunchProfile = {
      id: `prof_${Date.now()}`,
      name: cleanName,
      exePath: cleanExe,
      args,
      workingDir: app.rootPath,
      env: {},
      hideConsole: false,
    };
    try {
      const nextReg = await transport.saveLaunchProfile(app.id, prof, true);
      onRegistryChanged(nextReg);
      setAddingProfile(false);
      setNewProfName('');
      setNewProfArgs('');
      onNotify(`已新增并启用启动方案「${cleanName}」`, 'ok');
    } catch (e) {
      onNotify(`保存启动方案失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleQuickSwitchTarget = async (target: SourceTargetInfo) => {
    const existing = app.profiles.find(
      (p) => p.exePath.toLowerCase() === target.exePath.toLowerCase(),
    );
    try {
      if (existing) {
        const nextReg = await transport.setActiveProfile(app.id, existing.id);
        onRegistryChanged(nextReg);
      } else {
        const nextReg = await transport.saveLaunchProfile(
          app.id,
          {
            id: `target_${target.profileKind}_${target.name}`,
            name: `${target.profileKind.toUpperCase()} · ${target.name}`,
            exePath: target.exePath,
            args: [],
            workingDir: app.rootPath,
            env: {},
            hideConsole: false,
          },
          true,
        );
        onRegistryChanged(nextReg);
      }
      onNotify(`已切换默认目标为 ${target.name}.exe (${target.profileKind})`, 'ok');
      void transport.checkAppFreshness(app.id).then(setFreshness).catch(() => {});
    } catch (e) {
      onNotify(`切换目标失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  return (
    <div className="ap-cmd-wrap">
      {/* 顶部应用指挥卡头部 */}
      <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 13 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
          <div className="ap-app-icon" style={{ width: 44, height: 44, fontSize: 17 }}>
            {app.peMeta.iconDataUrl ? (
              <img src={app.peMeta.iconDataUrl} alt="" style={{ width: 32, height: 32 }} />
            ) : (
              <span>{(app.name[0] || 'A').toUpperCase()}</span>
            )}
          </div>
          <div style={{ flex: 1, minWidth: 220 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 7, flexWrap: 'wrap' }}>
              <h2 style={{ margin: 0, fontSize: 17.5 }}>{app.name}</h2>
              <span className="ap-badge is-accent">{appKindLabel(app.kind)}</span>
              <span className="ap-badge">{app.group}</span>
              {app.peMeta.fileVersion && (
                <span className="ap-badge ap-mono">v{app.peMeta.fileVersion}</span>
              )}
              {app.tags.map((t) => (
                <span key={t} className="ap-badge is-info">
                  #{t}
                </span>
              ))}
            </div>
            <div
              className="ap-mono"
              style={{
                fontSize: 11.5,
                color: 'var(--fg-muted)',
                marginTop: 4,
                wordBreak: 'break-all',
              }}
            >
              {app.entryPath}
            </div>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            <button
              type="button"
              className="ap-btn ap-btn-primary"
              disabled={launching}
              onClick={() => void handleLaunch()}
            >
              <IconPlay size={12} />
              <span>{launching ? '启动中...' : '一键启动'}</span>
            </button>
            <button
              type="button"
              className="ap-btn"
              onClick={() => void transport.openInExplorer(app.rootPath)}
            >
              <IconFolder size={13} />
              <span>打开目录</span>
            </button>
            <button type="button" className="ap-btn" onClick={onEditApp}>
              <IconSettings size={13} />
              <span>编辑配置</span>
            </button>
            <button type="button" className="ap-btn" onClick={onRedetect}>
              <IconRefresh size={13} />
              <span>重新探测</span>
            </button>
          </div>
        </div>

        {/* 源码新鲜度提示与按需用户构建 */}
        {isSource && freshness && (
          <div className={`ap-freshness-banner ${freshness.sourceIsNewer ? 'is-stale' : ''}`}>
            <span>{freshness.hint}</span>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              {buildJob?.state === 'running' ? (
                <button
                  type="button"
                  className="ap-btn ap-btn-danger ap-btn-sm"
                  onClick={() => void handleCancelBuild()}
                >
                  <IconStop size={11} />
                  <span>取消构建</span>
                </button>
              ) : (
                app.buildConfig && (
                  <button
                    type="button"
                    className="ap-btn ap-btn-sm"
                    onClick={() => void handleStartBuild()}
                  >
                    <span>
                      按需构建 ({app.buildConfig.command} {app.buildConfig.args.join(' ')})
                    </span>
                  </button>
                )
              )}
            </div>
          </div>
        )}

        {/* 未接 MCP 的自有源码 Tauri 温和引导条（供步骤 4.2 深化联动） */}
        {app.kind === 'tauri_source' && (
          <div className="ap-freshness-banner">
            <span>
              该 Tauri 源码应用尚未配置 <code className="ap-mono">mcp_config.json</code>
              ，当前以独立窗口启动与进程监控模式纳管；按统一规范补薄壳后点「重新探测」即可右侧零损直显。
            </span>
            {onOpenMcpGuide && (
              <button type="button" className="ap-btn ap-btn-sm" onClick={onOpenMcpGuide}>
                查看 MCP 接入指南
              </button>
            )}
          </div>
        )}
      </section>

      {/* 步骤 3 实时运行态进程树插槽 */}
      {extraRuntimeSlot}

      {/* 双页签切换：概览与启动方案 / 实时输出日志 */}
      <div className="ap-cmd-tabs" role="tablist" aria-label="应用指挥卡页签">
        <button
          type="button"
          role="tab"
          aria-selected={tab === 'overview'}
          className={`ap-topic-tab ${tab === 'overview' ? 'is-active' : ''}`}
          onClick={() => setTab('overview')}
        >
          概览与启动方案
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === 'logs'}
          className={`ap-topic-tab ${tab === 'logs' ? 'is-active' : ''}`}
          onClick={() => setTab('logs')}
        >
          实时输出日志 ({totalBuffered})
        </button>
      </div>

      {tab === 'overview' && (
        <>
          {/* 多套启动方案卡片 */}
          <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
              <strong style={{ fontSize: 13.5 }}>启动方案 ({app.profiles.length})</strong>
              <button
                type="button"
                className="ap-btn ap-btn-sm"
                onClick={() => setAddingProfile((v) => !v)}
              >
                <IconPlus size={11} />
                <span>{addingProfile ? '收起表单' : '新增方案'}</span>
              </button>
            </div>

            {addingProfile && (
              <div
                style={{
                  padding: '10px 12px',
                  borderRadius: 'var(--radius-md)',
                  border: '1px solid var(--border)',
                  background: 'var(--bg-canvas)',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 8,
                }}
              >
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 2fr', gap: 8 }}>
                  <input
                    className="ap-input"
                    value={newProfName}
                    onChange={(e) => setNewProfName(e.target.value)}
                    placeholder="方案名（如：调试日志模式）"
                  />
                  <input
                    className="ap-input ap-mono"
                    value={newProfArgs}
                    onChange={(e) => setNewProfArgs(e.target.value)}
                    placeholder="启动参数（如：--verbose --scene demo）"
                  />
                </div>
                <div style={{ display: 'flex', gap: 8 }}>
                  <input
                    className="ap-input ap-mono"
                    value={newProfExe}
                    onChange={(e) => setNewProfExe(e.target.value)}
                    placeholder="目标 .exe 路径"
                  />
                  <button
                    type="button"
                    className="ap-btn ap-btn-primary ap-btn-sm"
                    onClick={() => void handleCreateProfile()}
                  >
                    保存并启用
                  </button>
                </div>
              </div>
            )}

            {app.profiles.length === 0 ? (
              <div style={{ fontSize: 12, color: 'var(--fg-muted)' }}>
                当前使用默认主入口启动，点击右上角「新增方案」可保存多套参数与环境变量配置。
              </div>
            ) : (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                {app.profiles.map((prof) => {
                  const isActive =
                    app.activeProfileId === prof.id ||
                    (!app.activeProfileId && app.profiles[0]?.id === prof.id);
                  return (
                    <div
                      key={prof.id}
                      className={`ap-profile-row ${isActive ? 'is-active' : ''}`}
                    >
                      <div style={{ minWidth: 0, flex: 1 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                          <strong style={{ fontSize: 12.5 }}>{prof.name}</strong>
                          {isActive && <span className="ap-badge is-accent">当前默认</span>}
                        </div>
                        <div
                          className="ap-mono"
                          style={{
                            fontSize: 11,
                            color: 'var(--fg-muted)',
                            marginTop: 2,
                            wordBreak: 'break-all',
                          }}
                        >
                          {prof.exePath}
                          {prof.args.length > 0 ? ` ${prof.args.join(' ')}` : ''}
                        </div>
                      </div>
                      <div style={{ display: 'flex', gap: 5, flexShrink: 0 }}>
                        <button
                          type="button"
                          className="ap-btn ap-btn-sm ap-btn-primary"
                          onClick={() => void handleLaunch(prof.id)}
                        >
                          启动
                        </button>
                        {!isActive && (
                          <button
                            type="button"
                            className="ap-btn ap-btn-sm"
                            onClick={async () => {
                              const next = await transport.setActiveProfile(app.id, prof.id);
                              onRegistryChanged(next);
                              onNotify(`已设「${prof.name}」为默认方案`, 'ok');
                            }}
                          >
                            设为默认
                          </button>
                        )}
                        {app.profiles.length > 1 && (
                          <button
                            type="button"
                            className="ap-btn ap-btn-sm"
                            onClick={async () => {
                              const next = await transport.deleteLaunchProfile(app.id, prof.id);
                              onRegistryChanged(next);
                            }}
                          >
                            删除
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>

          {/* 源码工程已发现构建目标快捷切换 */}
          {isSource && targets.length > 0 && (
            <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              <strong style={{ fontSize: 13.5 }}>已扫描构建产物 ({targets.length})</strong>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                {targets.map((t) => (
                  <div key={t.exePath} className="ap-profile-row">
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                        <strong className="ap-mono" style={{ fontSize: 12 }}>
                          {t.name}.exe
                        </strong>
                        <span
                          className={`ap-badge ${
                            t.profileKind === 'release' ? 'is-ok' : 'is-warn'
                          }`}
                        >
                          {t.profileKind}
                        </span>
                        <span className="ap-mono" style={{ fontSize: 11, color: 'var(--fg-muted)' }}>
                          {(t.sizeBytes / (1024 * 1024)).toFixed(1)} MB
                        </span>
                      </div>
                      <div
                        className="ap-mono"
                        style={{ fontSize: 11, color: 'var(--fg-muted)', wordBreak: 'break-all' }}
                      >
                        {t.exePath}
                      </div>
                    </div>
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      onClick={() => void handleQuickSwitchTarget(t)}
                    >
                      切为此目标
                    </button>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* 基础档案与 PE 元数据 */}
          <section className="ap-card">
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))',
                gap: 12,
              }}
            >
              <div>
                <div style={{ fontSize: 11, color: 'var(--fg-muted)' }}>聚合根目录</div>
                <div className="ap-mono" style={{ fontSize: 12, wordBreak: 'break-all' }}>
                  {app.rootPath}
                </div>
              </div>
              <div>
                <div style={{ fontSize: 11, color: 'var(--fg-muted)' }}>PE 产品与版本</div>
                <div style={{ fontSize: 12 }}>
                  {app.peMeta.productName || app.peMeta.fileDescription || '无内嵌版本说明'}
                  {app.peMeta.fileVersion ? ` · v${app.peMeta.fileVersion}` : ''}
                </div>
              </div>
              {app.note && (
                <div>
                  <div style={{ fontSize: 11, color: 'var(--fg-muted)' }}>备注</div>
                  <div style={{ fontSize: 12 }}>{app.note}</div>
                </div>
              )}
            </div>
          </section>
        </>
      )}

      {tab === 'logs' && (
        <LogConsolePanel
          lines={logs}
          totalBuffered={totalBuffered}
          onClear={async () => {
            await transport.clearAppLogs(app.id);
            setLogs([]);
            setTotalBuffered(0);
          }}
          onCopySuccess={() => onNotify('已复制当前可见日志到剪贴板', 'ok')}
        />
      )}
    </div>
  );
};
