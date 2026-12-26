import React, { useCallback, useEffect, useState } from 'react';
import type { AppPlatformTransport } from '../transport';
import {
  appKindLabel,
  type AppEntry,
  type AppReadmeDto,
  type BuildJobSnapshot,
  type FreshnessInfo,
  type LaunchProfile,
  type LogLine,
  type SourceTargetInfo,
} from '../types';
import {
  IconBook,
  IconEmbed,
  IconExternal,
  IconFolder,
  IconPlay,
  IconPlus,
  IconRefresh,
  IconSettings,
  IconStop,
} from './Icons';
import { LogConsolePanel } from './LogConsolePanel';
import { MarkdownViewer } from './MarkdownViewer';

interface CommandCardViewProps {
  app: AppEntry;
  transport: AppPlatformTransport;
  isEmbeddedActive?: boolean;
  onOpenEmbedded?: () => void;
  onStopEmbedded?: () => void;
  onEditApp: () => void;
  onRedetect: () => void;
  onRegistryChanged: (next: import('../types').AppRegistryData) => void;
  onAppUsed?: (appId: string, alsoLaunched?: boolean) => void;
  onNotify: (msg: string, tone?: 'info' | 'ok' | 'error') => void;
  onOpenMcpGuide?: () => void;
  extraRuntimeSlot?: React.ReactNode;
}

type CardTab = 'intro' | 'config' | 'logs';

function formatModifiedDate(tsSec?: number | null): string {
  if (!tsSec || !Number.isFinite(tsSec) || tsSec <= 0) return '';
  const d = new Date(tsSec * 1000);
  const yyyy = d.getFullYear();
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  const dd = String(d.getDate()).padStart(2, '0');
  return `${yyyy}-${mm}-${dd}`;
}

function joinRelativeWindowsPath(rootPath: string, relHref: string): string {
  const cleanRel = relHref
    .split('#')[0]
    .split('?')[0]
    .trim()
    .replace(/^\.\/+/, '')
    .replace(/^\.\\+/, '')
    .replace(/\//g, '\\');
  const cleanRoot = rootPath.replace(/[\\/]+$/, '');
  return cleanRel ? `${cleanRoot}\\${cleanRel}` : cleanRoot;
}

export const CommandCardView: React.FC<CommandCardViewProps> = ({
  app,
  transport,
  isEmbeddedActive = false,
  onOpenEmbedded,
  onStopEmbedded,
  onEditApp,
  onRedetect,
  onRegistryChanged,
  onAppUsed,
  onNotify,
  onOpenMcpGuide,
  extraRuntimeSlot,
}) => {
  const [tab, setTab] = useState<CardTab>('intro');
  const [launching, setLaunching] = useState(false);
  const [readme, setReadme] = useState<AppReadmeDto | null>(null);
  const [readmeLoading, setReadmeLoading] = useState(true);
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
  const isMcp = app.kind === 'tauri_mcp';

  const loadReadme = useCallback(async () => {
    setReadmeLoading(true);
    try {
      const dto = await transport.getAppReadme(app.id);
      setReadme(dto);
    } catch {
      setReadme({
        found: false,
        fileName: null,
        filePath: null,
        content: '',
        truncated: false,
        modifiedAt: null,
        isPlainText: false,
      });
    } finally {
      setReadmeLoading(false);
    }
  }, [app.id, transport]);

  const loadAppContext = useCallback(async () => {
    void loadReadme();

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
  }, [app.id, isSource, loadReadme, transport]);

  useEffect(() => {
    setTab('intro');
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
      onAppUsed?.(app.id, true);
      onNotify(
        isMcp
          ? `已另开独立桌面窗「${app.name}」(PID ${inst.pid})`
          : `已启动「${app.name}」(PID ${inst.pid})`,
        'ok',
      );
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

  const handleOpenLocalHref = (relHref: string) => {
    const targetPath = joinRelativeWindowsPath(app.rootPath, relHref);
    void transport.openInExplorer(targetPath).catch(() => {
      onNotify(`未能在本地打开「${relHref}」，已定位应用根目录`, 'info');
      void transport.openInExplorer(app.rootPath).catch(() => {});
    });
  };

  return (
    <div className="ap-cmd-wrap">
      {/* 顶部应用概览与主操作头卡 */}
      <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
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
              <span className="ap-pill">{appKindLabel(app.kind)}</span>
              <span className="ap-pill">{app.group}</span>
              {app.peMeta.fileVersion && (
                <span className="ap-pill ap-mono">v{app.peMeta.fileVersion}</span>
              )}
              {isMcp && isEmbeddedActive && (
                <span className="ap-badge is-accent">右侧直显保活中</span>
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
              {app.rootPath}
            </div>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            {isMcp ? (
              <>
                {onOpenEmbedded && (
                  <button
                    type="button"
                    className="ap-btn ap-btn-primary"
                    onClick={onOpenEmbedded}
                    title={
                      isEmbeddedActive
                        ? '切入已保活的右侧 SEP-1865 内嵌画布'
                        : '按需拉起本地 MCP 服务并在右侧直显'
                    }
                  >
                    <IconEmbed size={13} />
                    <span>{isEmbeddedActive ? '进入右侧直显' : '右侧直显'}</span>
                    {isEmbeddedActive && <span className="ap-btn-live-dot" aria-hidden="true" />}
                  </button>
                )}
                {app.mcp?.standaloneExe && (
                  <button
                    type="button"
                    className="ap-btn"
                    disabled={launching}
                    onClick={() => void handleLaunch()}
                    title={`另开原生桌面独立窗：${app.mcp.standaloneExe}`}
                  >
                    <IconExternal size={12} />
                    <span>{launching ? '启动中...' : '另开独立窗'}</span>
                  </button>
                )}
                {isEmbeddedActive && onStopEmbedded && (
                  <button
                    type="button"
                    className="ap-btn"
                    onClick={onStopEmbedded}
                    title="停止后台保活的 MCP 内嵌服务并释放内存"
                  >
                    <IconStop size={10} />
                    <span>停止内嵌</span>
                  </button>
                )}
              </>
            ) : (
              <button
                type="button"
                className="ap-btn ap-btn-primary"
                disabled={launching}
                onClick={() => void handleLaunch()}
              >
                <IconPlay size={12} />
                <span>{launching ? '启动中...' : '一键启动'}</span>
              </button>
            )}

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

        {/* 未接 MCP 的自有源码 Tauri 温和引导条 */}
        {app.kind === 'tauri_source' && (
          <div className="ap-freshness-banner">
            <span>
              该 Tauri 源码应用尚未配置 <code className="ap-mono">mcp_config.json</code>
              ，当前以独立窗口启动与进程监控模式纳管；按统一规范补薄壳后点「重新探测」即可通过专门按钮在右侧直显。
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

      {/* 三页签切换：默认应用介绍（README）/ 启动与配置 / 实时输出日志 */}
      <div className="ap-cmd-tabs" role="tablist" aria-label="应用详情页签">
        <button
          type="button"
          role="tab"
          aria-selected={tab === 'intro'}
          className={`ap-topic-tab ${tab === 'intro' ? 'is-active' : ''}`}
          onClick={() => setTab('intro')}
        >
          <IconBook size={12} />
          <span>应用介绍</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === 'config'}
          className={`ap-topic-tab ${tab === 'config' ? 'is-active' : ''}`}
          onClick={() => setTab('config')}
        >
          <span>{isMcp ? 'MCP 与配置' : '启动与配置'}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === 'logs'}
          className={`ap-topic-tab ${tab === 'logs' ? 'is-active' : ''}`}
          onClick={() => setTab('logs')}
        >
          <span>实时输出日志 ({totalBuffered})</span>
        </button>
      </div>

      {tab === 'intro' && (
        <>
          {app.note.trim() && (
            <section className="ap-readme-note-bar">
              <span className="ap-pill">备注</span>
              <span>{app.note}</span>
            </section>
          )}

          {readmeLoading ? (
            <section className="ap-card ap-readme-placeholder">
              <span>正在读取应用目录 README 介绍...</span>
            </section>
          ) : readme?.found ? (
            <section className="ap-card ap-readme-card">
              <div className="ap-readme-head">
                <div className="ap-readme-head-meta">
                  <IconBook size={13} />
                  <strong className="ap-mono">{readme.fileName || 'README.md'}</strong>
                  {readme.modifiedAt && (
                    <span className="ap-readme-date ap-mono">
                      更新于 {formatModifiedDate(readme.modifiedAt)}
                    </span>
                  )}
                  {readme.truncated && (
                    <span className="ap-badge is-warn">文档超过 512 KB，已安全截断预览</span>
                  )}
                </div>
                <div className="ap-readme-head-actions">
                  {readme.filePath && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-subtle ap-btn-sm"
                      onClick={() => void transport.openInExplorer(readme.filePath!)}
                      title={`在资源管理器定位：${readme.filePath}`}
                    >
                      <IconFolder size={11} />
                      <span>定位 README</span>
                    </button>
                  )}
                  <button
                    type="button"
                    className="ap-btn ap-btn-subtle ap-btn-sm"
                    onClick={() => void loadReadme()}
                    title="重新读取磁盘最新 README 内容"
                  >
                    <IconRefresh size={11} />
                    <span>刷新</span>
                  </button>
                </div>
              </div>

              <MarkdownViewer
                appId={app.id}
                content={readme.content}
                isPlainText={readme.isPlainText}
                transport={transport}
                onNotify={onNotify}
                onOpenLocalHref={handleOpenLocalHref}
              />
            </section>
          ) : (
            <section className="ap-card ap-readme-fallback">
              <div className="ap-readme-fallback-head">
                <div>
                  <h3>{app.peMeta.productName || app.name}</h3>
                  <p>
                    {app.peMeta.fileDescription ||
                      (isMcp
                        ? '已接入统一 SEP-1865 MCP App 协议，点击右上角「右侧直显」按钮即可在右侧画布运行该应用。'
                        : '该应用目录未找到 README 说明文档，以下展示自动探测的本地档案信息。')}
                  </p>
                </div>
                <button type="button" className="ap-btn ap-btn-sm" onClick={onEditApp}>
                  编辑简介备注
                </button>
              </div>
              <div className="ap-readme-meta-grid">
                <div>
                  <span className="ap-meta-label">应用类型</span>
                  <span>{appKindLabel(app.kind)}</span>
                </div>
                <div>
                  <span className="ap-meta-label">所属分组</span>
                  <span>{app.group}</span>
                </div>
                {app.peMeta.companyName && (
                  <div>
                    <span className="ap-meta-label">开发商 / 厂商</span>
                    <span>{app.peMeta.companyName}</span>
                  </div>
                )}
                {app.peMeta.fileVersion && (
                  <div>
                    <span className="ap-meta-label">文件版本</span>
                    <span className="ap-mono">v{app.peMeta.fileVersion}</span>
                  </div>
                )}
                <div>
                  <span className="ap-meta-label">应用根目录</span>
                  <span className="ap-mono" style={{ wordBreak: 'break-all' }}>
                    {app.rootPath}
                  </span>
                </div>
                <div>
                  <span className="ap-meta-label">入口路径</span>
                  <span className="ap-mono" style={{ wordBreak: 'break-all' }}>
                    {app.entryPath}
                  </span>
                </div>
              </div>
            </section>
          )}
        </>
      )}

      {tab === 'config' && (
        <>
          {/* 源码新鲜度提示与按需用户构建 */}
          {isSource && freshness && (
            <section className="ap-card" style={{ padding: '12px 14px' }}>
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
            </section>
          )}

          {/* MCP 服务配置详情卡 */}
          {isMcp && app.mcp && (
            <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                <strong style={{ fontSize: 13.5 }}>SEP-1865 MCP 右侧直显配置</strong>
                <div style={{ display: 'flex', gap: 6 }}>
                  {onOpenEmbedded && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-accent-soft ap-btn-sm"
                      onClick={onOpenEmbedded}
                    >
                      <IconEmbed size={11} />
                      <span>{isEmbeddedActive ? '进入右侧直显' : '立即右侧直显'}</span>
                    </button>
                  )}
                </div>
              </div>
              <div className="ap-readme-meta-grid">
                <div>
                  <span className="ap-meta-label">MCP 服务名</span>
                  <span className="ap-mono">{app.mcp.serverName}</span>
                </div>
                <div>
                  <span className="ap-meta-label">运行状态</span>
                  <span>{isEmbeddedActive ? '右侧直显服务保活中' : '未拉起（点击「右侧直显」按需启动）'}</span>
                </div>
                <div>
                  <span className="ap-meta-label">配置文件</span>
                  <span className="ap-mono" style={{ wordBreak: 'break-all' }}>
                    {app.mcp.configPath}
                  </span>
                </div>
                <div>
                  <span className="ap-meta-label">启动命令</span>
                  <span className="ap-mono" style={{ wordBreak: 'break-all' }}>
                    {app.mcp.command} {app.mcp.args.join(' ')}
                  </span>
                </div>
                {app.mcp.standaloneExe && (
                  <div>
                    <span className="ap-meta-label">原生独立桌面程序</span>
                    <span className="ap-mono" style={{ wordBreak: 'break-all' }}>
                      {app.mcp.standaloneExe}
                    </span>
                  </div>
                )}
              </div>
            </section>
          )}

          {/* 多套启动方案卡片（非纯 MCP 或已配独立 EXE 时展示） */}
          {(!isMcp || app.profiles.length > 0 || app.mcp?.standaloneExe) && (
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
                            className="ap-btn ap-btn-sm ap-btn-accent-soft"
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
          )}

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
            <div className="ap-readme-meta-grid">
              <div>
                <span className="ap-meta-label">聚合根目录</span>
                <span className="ap-mono" style={{ wordBreak: 'break-all' }}>
                  {app.rootPath}
                </span>
              </div>
              <div>
                <span className="ap-meta-label">入口路径</span>
                <span className="ap-mono" style={{ wordBreak: 'break-all' }}>
                  {app.entryPath}
                </span>
              </div>
              <div>
                <span className="ap-meta-label">PE 产品与版本</span>
                <span>
                  {app.peMeta.productName || app.peMeta.fileDescription || '无内嵌版本说明'}
                  {app.peMeta.fileVersion ? ` · v${app.peMeta.fileVersion}` : ''}
                </span>
              </div>
              {app.note && (
                <div>
                  <span className="ap-meta-label">备注</span>
                  <span>{app.note}</span>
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
