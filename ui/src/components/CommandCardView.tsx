import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  collectSelectableBuildPresets,
  formatBuildCommand,
  formatShortTimestamp,
  getFreshnessBadgeMeta,
  parseBuildCommand,
  pickDefaultPresetId,
  resolveEffectiveBuildConfig,
} from '../buildCommand';
import type { AppPlatformTransport } from '../transport';
import {
  appKindLabel,
  type AppEntry,
  type AppReadmeDto,
  type BuildConfig,
  type BuildJobSnapshot,
  type BuildJobState,
  type FreshnessInfo,
  type LaunchProfile,
  type LogLine,
  type SourceTargetInfo,
  type UrlReadinessDto,
} from '../types';
import { copyTextToClipboard } from './ContextMenu';
import {
  IconBook,
  IconBuild,
  IconCopy,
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
  initialFreshness?: FreshnessInfo | null;
  forceLogsNonce?: number;
  isRunning?: boolean;
  isEmbeddedActive?: boolean;
  onOpenEmbedded?: () => void;
  onStopEmbedded?: () => void;
  onRestartEmbedded?: () => void;
  onOpenWebPreview?: (url: string) => void;
  onKillTree?: () => void;
  onEditApp: () => void;
  onRedetect: () => void;
  onRegistryChanged: (next: import('../types').AppRegistryData) => void;
  onAppUsed?: (appId: string, alsoLaunched?: boolean) => void;
  onFreshnessChanged?: (appId: string, next: FreshnessInfo) => void;
  onBuildStateChanged?: (appId: string, state: BuildJobState) => void;
  onBuildFinished?: (appId: string, state: BuildJobState, message?: string) => void;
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
  initialFreshness = null,
  forceLogsNonce = 0,
  isRunning = false,
  isEmbeddedActive = false,
  onOpenEmbedded,
  onStopEmbedded,
  onRestartEmbedded,
  onOpenWebPreview,
  onKillTree,
  onEditApp,
  onRedetect,
  onRegistryChanged,
  onAppUsed,
  onFreshnessChanged,
  onBuildStateChanged,
  onBuildFinished,
  onNotify,
  onOpenMcpGuide,
  extraRuntimeSlot,
}) => {
  const [tab, setTab] = useState<CardTab>('intro');
  const [launching, setLaunching] = useState(false);
  const [readme, setReadme] = useState<AppReadmeDto | null>(null);
  const [readmeLoading, setReadmeLoading] = useState(true);
  const [freshness, setFreshness] = useState<FreshnessInfo | null>(initialFreshness);
  const [checkingFreshness, setCheckingFreshness] = useState(false);
  const [targets, setTargets] = useState<SourceTargetInfo[]>([]);
  const [buildJob, setBuildJob] = useState<BuildJobSnapshot | null>(null);
  const [selectedPresetId, setSelectedPresetId] = useState('');
  const [buildCmdDraft, setBuildCmdDraft] = useState('');
  const [savingBuildCmd, setSavingBuildCmd] = useState(false);
  const [logs, setLogs] = useState<LogLine[]>([]);
  const [totalBuffered, setTotalBuffered] = useState(0);
  const [addingProfile, setAddingProfile] = useState(false);
  const [newProfName, setNewProfName] = useState('');
  const [newProfExe, setNewProfExe] = useState(app.entryPath);
  const [newProfArgs, setNewProfArgs] = useState('');
  const [urlReadyState, setUrlReadyState] = useState<UrlReadinessDto | null>(null);
  const prevBuildStateRef = useRef<BuildJobState | null>(null);

  const isMcp = app.kind === 'tauri_mcp';
  const isLocalService = app.kind === 'local_service';
  const activeProfile = useMemo(
    () => app.profiles.find((p) => p.id === app.activeProfileId) ?? app.profiles[0] ?? null,
    [app.profiles, app.activeProfileId],
  );
  const readyUrl = activeProfile?.readyUrl ?? null;
  const profileLinks = useMemo(() => activeProfile?.links ?? [], [activeProfile]);
  const primaryServiceUrl = readyUrl || profileLinks[0]?.url || null;
  const showServiceBar = isLocalService || Boolean(readyUrl) || profileLinks.length > 0;
  const shouldProbeSource =
    app.kind === 'source_exe' ||
    app.kind === 'tauri_source' ||
    app.kind === 'tauri_mcp' ||
    app.kind === 'local_service' ||
    Boolean(app.manifestPath) ||
    Boolean(app.buildConfig);
  const isSourceProject = Boolean(
    freshness
      ? freshness.isSourceProject
      : app.kind === 'source_exe' || app.kind === 'tauri_source',
  );
  const effectiveBuild = resolveEffectiveBuildConfig(app, freshness);
  const effectiveBuildText = formatBuildCommand(effectiveBuild);
  const recommendedBuildText = formatBuildCommand(freshness?.recommendedBuild);
  const selectablePresets = useMemo(
    () => collectSelectableBuildPresets(app, freshness),
    [app, freshness],
  );
  const activePreset = useMemo(() => {
    if (selectablePresets.length === 0) return null;
    return (
      selectablePresets.find((p) => p.id === selectedPresetId) ??
      selectablePresets.find((p) => p.isDefault) ??
      selectablePresets[0]
    );
  }, [selectablePresets, selectedPresetId]);
  const selectedBuildConfig = activePreset?.config ?? effectiveBuild;
  const selectedBuildText = formatBuildCommand(selectedBuildConfig);
  const isBuilding = buildJob?.state === 'running';
  const freshBadge = getFreshnessBadgeMeta(freshness, isBuilding);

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

  const refreshFreshnessOnly = useCallback(async () => {
    if (!shouldProbeSource) return;
    setCheckingFreshness(true);
    try {
      const next = await transport.checkAppFreshness(app.id);
      setFreshness(next);
      onFreshnessChanged?.(app.id, next);
    } catch {
      // 忽略单次探测异常
    } finally {
      setCheckingFreshness(false);
    }
  }, [app.id, shouldProbeSource, transport, onFreshnessChanged]);

  const loadAppContext = useCallback(async () => {
    void loadReadme();

    try {
      const logSnap = await transport.getAppLogs(app.id, null, 2000);
      setLogs(logSnap.lines);
      setTotalBuffered(logSnap.totalBuffered);
    } catch {
      // 忽略日志初始读取异常
    }

    if (shouldProbeSource) {
      setCheckingFreshness(true);
      void transport
        .checkAppFreshness(app.id)
        .then((next) => {
          setFreshness(next);
          onFreshnessChanged?.(app.id, next);
        })
        .catch(() => setFreshness(null))
        .finally(() => setCheckingFreshness(false));
      void transport
        .discoverAppTargets(app.id)
        .then(setTargets)
        .catch(() => setTargets([]));
      void transport
        .getBuildStatus(app.id)
        .then((st) => {
          prevBuildStateRef.current = st.state;
          setBuildJob(st);
          onBuildStateChanged?.(app.id, st.state);
        })
        .catch(() => setBuildJob(null));
    } else {
      setFreshness(null);
      setTargets([]);
      setBuildJob(null);
      prevBuildStateRef.current = null;
    }
  }, [
    app.id,
    shouldProbeSource,
    loadReadme,
    transport,
    onFreshnessChanged,
    onBuildStateChanged,
  ]);

  useEffect(() => {
    setTab('intro');
    setNewProfExe(app.entryPath);
    setAddingProfile(false);
    setFreshness(initialFreshness);
    void loadAppContext();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [app.id, app.entryPath]);

  // 同步默认选中的构建方案（应用切换或新鲜度方案更新时自动对齐）
  useEffect(() => {
    const defId = pickDefaultPresetId(app, freshness);
    setSelectedPresetId((cur) => {
      if (cur && selectablePresets.some((p) => p.id === cur)) return cur;
      return defId;
    });
  }, [app.id, freshness, selectablePresets, app]);

  // 切换应用时强制复位默认方案
  useEffect(() => {
    setSelectedPresetId(pickDefaultPresetId(app, freshness));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [app.id]);

  // 同步当前构建命令草稿（应用切换或配置更新后自动对齐）
  useEffect(() => {
    setBuildCmdDraft(effectiveBuildText);
  }, [app.id, effectiveBuildText]);

  // 外部（如右键菜单）触发构建时，立即拉取运行态并切到实时日志页
  useEffect(() => {
    if (forceLogsNonce <= 0) return;
    setTab('logs');
    void transport
      .getBuildStatus(app.id)
      .then((st) => {
        prevBuildStateRef.current = st.state;
        setBuildJob(st);
        onBuildStateChanged?.(app.id, st.state);
      })
      .catch(() => {});
  }, [forceLogsNonce, app.id, transport, onBuildStateChanged]);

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

  // 本地服务 URL 探活（仅在声明了 readyUrl 时轻量探测，服务运行且未就绪前每 2.2s 轮询，就绪后停止高频轮询）
  useEffect(() => {
    if (!readyUrl) {
      setUrlReadyState(null);
      return;
    }
    let disposed = false;
    let timer: number | null = null;
    const probe = async () => {
      try {
        const res = await transport.checkUrlReady(readyUrl);
        if (disposed) return;
        setUrlReadyState(res);
        if (isRunning && !res.ready) {
          timer = window.setTimeout(() => void probe(), 2200);
        }
      } catch {
        if (!disposed) {
          setUrlReadyState({
            url: readyUrl,
            ready: false,
            statusCode: null,
            latencyMs: 0,
            error: '探测异常',
          });
        }
      }
    };
    void probe();
    return () => {
      disposed = true;
      if (timer !== null) window.clearTimeout(timer);
    };
  }, [app.id, readyUrl, isRunning, transport]);

  // 构建进行中时轮询构建结束态，构建成功后自动刷新目标产物、独立窗入口与新鲜度
  useEffect(() => {
    if (buildJob?.state !== 'running') return;
    const timer = window.setInterval(() => {
      void transport
        .getBuildStatus(app.id)
        .then(async (st) => {
          const prev = prevBuildStateRef.current;
          prevBuildStateRef.current = st.state;
          setBuildJob(st);
          onBuildStateChanged?.(app.id, st.state);
          if (st.state !== 'running' && prev === 'running') {
            if (st.state === 'succeeded') {
              try {
                const refreshed = await transport.refreshAppAfterBuild(app.id);
                onRegistryChanged(refreshed.registry);
                setFreshness(refreshed.freshness);
                onFreshnessChanged?.(app.id, refreshed.freshness);
                setTargets(refreshed.targets);
                onNotify(`「${app.name}」Release 构建成功，已自动刷新产物与状态`, 'ok');
              } catch {
                void refreshFreshnessOnly();
                void transport.discoverAppTargets(app.id).then(setTargets).catch(() => {});
              }
            } else {
              void refreshFreshnessOnly();
              void transport.discoverAppTargets(app.id).then(setTargets).catch(() => {});
              if (st.state === 'failed') {
                onNotify(st.message || `「${app.name}」构建失败，请查看实时日志`, 'error');
              }
            }
            onBuildFinished?.(app.id, st.state, st.message);
          }
        })
        .catch(() => {});
    }, 1000);
    return () => window.clearInterval(timer);
  }, [
    app.id,
    app.name,
    buildJob?.state,
    transport,
    onBuildStateChanged,
    onBuildFinished,
    onRegistryChanged,
    onFreshnessChanged,
    onNotify,
    refreshFreshnessOnly,
  ]);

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

  const handleStartBuild = async (overrideCfg?: BuildConfig | null) => {
    try {
      const targetCfg = overrideCfg ?? effectiveBuild ?? null;
      const st = await transport.startBuild(app.id, targetCfg);
      prevBuildStateRef.current = st.state;
      setBuildJob(st);
      onBuildStateChanged?.(app.id, st.state);
      setTab('logs');
      onNotify(`已开始构建：${st.commandDisplay}`, 'info');
    } catch (e) {
      onNotify(`无法启动构建：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleCancelBuild = async () => {
    try {
      const st = await transport.cancelBuild(app.id);
      prevBuildStateRef.current = st.state;
      setBuildJob(st);
      onBuildStateChanged?.(app.id, st.state);
      onNotify('已取消构建并清理子进程树', 'info');
    } catch (e) {
      onNotify(`取消构建失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleSaveBuildCommand = async (cfgToSave?: BuildConfig | null) => {
    const parsed =
      cfgToSave !== undefined
        ? cfgToSave
        : parseBuildCommand(buildCmdDraft, app.buildConfig?.workingDir ?? app.rootPath);
    setSavingBuildCmd(true);
    try {
      const nextReg = await transport.updateApp({
        ...app,
        buildConfig: parsed,
      });
      onRegistryChanged(nextReg);
      onNotify(
        parsed ? `已保存构建指令：${formatBuildCommand(parsed)}` : '已清空自定义构建指令，将使用推荐指令',
        'ok',
      );
    } catch (e) {
      onNotify(`保存构建指令失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    } finally {
      setSavingBuildCmd(false);
    }
  };

  const handleCopyBuildCommand = (cmdText: string) => {
    if (!cmdText.trim()) return;
    void copyTextToClipboard(cmdText).then((ok) => {
      onNotify(ok ? '已复制构建指令到剪贴板' : '复制构建指令失败', ok ? 'ok' : 'error');
    });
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
              {app.manifestPath && (
                <button
                  type="button"
                  className="ap-pill ap-mono"
                  style={{ cursor: 'pointer' }}
                  onClick={() => void transport.revealInExplorer(app.manifestPath!)}
                  title={`由文本清单驱动：${app.manifestPath}（点击定位）`}
                >
                  app-platform.toml
                </button>
              )}
              {app.peMeta.fileVersion && (
                <span className="ap-pill ap-mono">v{app.peMeta.fileVersion}</span>
              )}
              {isSourceProject && freshBadge && (
                <span
                  className={`ap-badge ${freshBadge.tone}`}
                  title={freshness?.hint || freshBadge.label}
                >
                  {freshBadge.label}
                </span>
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
            ) : isLocalService && isRunning ? (
              <>
                {primaryServiceUrl && onOpenWebPreview && (
                  <button
                    type="button"
                    className="ap-btn ap-btn-primary"
                    onClick={() => onOpenWebPreview(primaryServiceUrl)}
                    title={`在右侧画布预览：${primaryServiceUrl}`}
                  >
                    <IconEmbed size={13} />
                    <span>右侧预览</span>
                  </button>
                )}
                {primaryServiceUrl && (
                  <button
                    type="button"
                    className="ap-btn"
                    onClick={() =>
                      void transport
                        .openUrl(primaryServiceUrl)
                        .catch((e) =>
                          onNotify(`打开页面失败：${e instanceof Error ? e.message : String(e)}`, 'error'),
                        )
                    }
                    title={`在系统浏览器打开：${primaryServiceUrl}`}
                  >
                    <IconExternal size={12} />
                    <span>浏览器打开</span>
                  </button>
                )}
                {onKillTree && (
                  <button
                    type="button"
                    className="ap-btn ap-btn-danger"
                    onClick={onKillTree}
                    title="终止该本地服务及其全部子进程树"
                  >
                    <IconStop size={10} />
                    <span>停止服务</span>
                  </button>
                )}
              </>
            ) : (
              <button
                type="button"
                className={`ap-btn ${
                  isSourceProject && freshness?.status === 'missing_release' && !isLocalService
                    ? ''
                    : 'ap-btn-primary'
                }`}
                disabled={launching}
                onClick={() => void handleLaunch()}
              >
                <IconPlay size={12} />
                <span>{launching ? '启动中...' : isLocalService ? '启动服务' : '一键启动'}</span>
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

        {/* 本地服务 / Web 启动方案与快捷入口条（文本驱动自 app-platform.toml） */}
        {showServiceBar && (
          <div
            className="ap-freshness-banner"
            style={{ flexDirection: 'column', alignItems: 'stretch', gap: 8 }}
            role="region"
            aria-label="本地服务与快捷入口"
          >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 7, flexWrap: 'wrap' }}>
                <strong style={{ fontSize: 12.5 }}>
                  {activeProfile?.name || '本地服务'}
                </strong>
                {urlReadyState?.ready ? (
                  <span className="ap-badge is-ok ap-mono">
                    服务就绪 · HTTP {urlReadyState.statusCode ?? 200}
                  </span>
                ) : isRunning ? (
                  <span className="ap-badge is-info">运行中 · 等待端口就绪...</span>
                ) : (
                  <span className="ap-badge">未启动</span>
                )}
                {readyUrl && (
                  <span className="ap-mono" style={{ fontSize: 11.5, color: 'var(--fg-muted)' }}>
                    {readyUrl}
                  </span>
                )}
              </div>

              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                {app.profiles.length > 1 && (
                  <select
                    className="ap-select ap-build-preset-select"
                    aria-label="切换启动方案"
                    value={activeProfile?.id ?? ''}
                    onChange={(e) => {
                      const pid = e.target.value;
                      void transport
                        .setActiveProfile(app.id, pid)
                        .then((next) => {
                          onRegistryChanged(next);
                          onNotify('已切换启动方案', 'ok');
                        })
                        .catch((err) =>
                          onNotify(`切换启动方案失败：${err instanceof Error ? err.message : String(err)}`, 'error'),
                        );
                    }}
                  >
                    {app.profiles.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </select>
                )}
                {readyUrl && (
                  <button
                    type="button"
                    className="ap-btn ap-btn-subtle ap-btn-sm"
                    onClick={() =>
                      void transport
                        .checkUrlReady(readyUrl)
                        .then(setUrlReadyState)
                        .catch(() => {})
                    }
                    title="重新探测服务端口状态"
                  >
                    <IconRefresh size={11} />
                    <span>检测端口</span>
                  </button>
                )}
                {primaryServiceUrl && onOpenWebPreview && (
                  <button
                    type="button"
                    className="ap-btn ap-btn-accent-soft ap-btn-sm"
                    onClick={() => onOpenWebPreview(primaryServiceUrl)}
                  >
                    <IconEmbed size={11} />
                    <span>右侧预览</span>
                  </button>
                )}
              </div>
            </div>

            {profileLinks.length > 0 && (
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                <span style={{ fontSize: 11.5, color: 'var(--fg-muted)' }}>快捷入口：</span>
                {profileLinks.map((lnk) => (
                  <button
                    key={`${lnk.label}-${lnk.url}`}
                    type="button"
                    className="ap-btn ap-btn-sm"
                    onClick={() =>
                      void transport
                        .openUrl(lnk.url)
                        .catch((e) =>
                          onNotify(`打开链接失败：${e instanceof Error ? e.message : String(e)}`, 'error'),
                        )
                    }
                    title={`在浏览器打开：${lnk.url}`}
                  >
                    <IconExternal size={11} />
                    <span>{lnk.label}</span>
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        {/* 源码工程构建与版本感知提醒条（覆盖全部源码工程；支持按需下拉切换构建方案，即使已最新也能随时切全套/仅前端/Debug 构建） */}
        {isSourceProject && (
          <div
            className={`ap-freshness-banner ${
              isBuilding
                ? 'is-building'
                : buildJob?.state === 'failed' || freshness?.status === 'missing_release'
                  ? 'is-missing'
                  : freshness?.status === 'outdated'
                    ? 'is-stale'
                    : buildJob?.state === 'succeeded'
                      ? 'is-ok'
                      : 'is-ok-compact'
            }`}
            role="region"
            aria-label="源码构建状态提醒"
          >
            <div className="ap-freshness-top">
              <div className="ap-freshness-line">
                <strong className="ap-freshness-title">
                  {isBuilding
                    ? '正在执行构建...'
                    : buildJob?.state === 'failed'
                      ? buildJob.message || '构建失败'
                      : freshness?.status === 'missing_release'
                        ? freshness.projectTech === 'Tauri v2 + MCP'
                          ? 'MCP 核心产物尚未构建'
                          : freshness.hasDebugOnly
                            ? '仅有 Debug 产物 · 尚未构建 Release'
                            : '尚未构建完整 Release 产物'
                        : freshness?.status === 'outdated'
                          ? freshness.versionMismatch
                            ? '源码版本号已变更 · 当前构建已过期'
                            : freshness.projectTech === 'Tauri v2 + MCP'
                              ? '源码有新改动 · MCP 产物待更新'
                              : '源码有新改动 · 当前不是最新 Release 构建'
                          : buildJob?.state === 'succeeded'
                            ? '构建已完成，当前已是最新版本'
                            : freshness?.projectTech === 'Tauri v2 + MCP'
                              ? 'MCP 已是最新 · 可按需下拉切换方案构建'
                              : '已是最新 Release · 可按需下拉切换构建方案'}
                </strong>
                {freshness?.projectTech && (
                  <span className="ap-pill">{freshness.projectTech}</span>
                )}
                {freshness?.sourceVersion && (
                  <span className="ap-pill ap-mono">
                    源码 v{freshness.sourceVersion}
                    {freshness.versionMismatch && freshness.builtVersion
                      ? ` ≠ 已构 v${freshness.builtVersion}`
                      : ''}
                  </span>
                )}
                {freshness?.gitHeadShort && (
                  <span className="ap-pill ap-mono">
                    HEAD {freshness.gitHeadShort}
                    {freshness.gitDirty ? ' · 未提交' : ''}
                  </span>
                )}
              </div>

              <div className="ap-freshness-actions">
                {isBuilding ? (
                  <>
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      onClick={() => setTab('logs')}
                    >
                      查看构建日志
                    </button>
                    <button
                      type="button"
                      className="ap-btn ap-btn-danger ap-btn-sm"
                      onClick={() => void handleCancelBuild()}
                    >
                      <IconStop size={10} />
                      <span>取消构建</span>
                    </button>
                  </>
                ) : (
                  <>
                    {selectablePresets.length > 0 && (
                      <select
                        className="ap-select ap-build-preset-select"
                        aria-label="选择构建方案"
                        value={activePreset?.id ?? ''}
                        onChange={(e) => setSelectedPresetId(e.target.value)}
                        title={activePreset?.description || '选择本次构建要执行的方案'}
                      >
                        {selectablePresets.map((preset) => (
                          <option key={preset.id} value={preset.id}>
                            {preset.label}
                          </option>
                        ))}
                      </select>
                    )}
                    {selectedBuildConfig && (
                      <button
                        type="button"
                        className={`ap-btn ap-btn-sm ${
                          freshness?.status === 'missing_release' ||
                          freshness?.status === 'outdated' ||
                          buildJob?.state === 'failed'
                            ? 'ap-btn-primary'
                            : 'ap-btn-accent-soft'
                        }`}
                        onClick={() => void handleStartBuild(selectedBuildConfig)}
                        title={activePreset?.description || selectedBuildText}
                      >
                        <IconBuild size={11} />
                        <span>
                          {buildJob?.state === 'failed'
                            ? '重试构建'
                            : freshness?.status === 'missing_release'
                              ? '执行构建'
                              : freshness?.status === 'outdated'
                                ? '构建更新'
                                : '执行所选方案'}
                        </span>
                      </button>
                    )}
                    {buildJob?.state === 'failed' && (
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm"
                        onClick={() => setTab('logs')}
                      >
                        查看错误日志
                      </button>
                    )}
                    {buildJob?.state === 'succeeded' &&
                      isMcp &&
                      isEmbeddedActive &&
                      onRestartEmbedded && (
                        <button
                          type="button"
                          className="ap-btn ap-btn-accent-soft ap-btn-sm"
                          onClick={onRestartEmbedded}
                        >
                          重启右侧直显加载新版
                        </button>
                      )}
                    <button
                      type="button"
                      className="ap-btn ap-btn-subtle ap-btn-sm"
                      onClick={() => setTab('config')}
                    >
                      配置指令
                    </button>
                  </>
                )}
              </div>
            </div>

            <div className="ap-freshness-desc">
              {isBuilding
                ? buildJob?.message || `正在执行：${buildJob?.commandDisplay}`
                : activePreset?.description &&
                    freshness?.status === 'up_to_date' &&
                    !activePreset.isDefault
                  ? `${activePreset.label}：${activePreset.description}`
                  : freshness?.hint}
            </div>

            {freshness && freshness.artifacts.length > 0 && (
              <div className="ap-freshness-artifacts">
                {freshness.artifacts.map((art) => {
                  const chipClass = art.optional
                    ? art.exists && art.isRelease && !art.isStale
                      ? 'is-ok'
                      : 'is-optional'
                    : !art.exists || !art.isRelease
                      ? 'is-missing'
                      : art.isStale
                        ? 'is-stale'
                        : 'is-ok';
                  const chipText = art.optional
                    ? !art.exists
                      ? `${art.label}（未构建 · 可选）`
                      : art.isStale
                        ? `${art.label}（可更新 · 可选）`
                        : `✓ ${art.label}`
                    : !art.exists
                      ? `✗ ${art.label}（未构建）`
                      : !art.isRelease
                        ? `! ${art.label}（非 Release）`
                        : art.isStale
                          ? `● ${art.label}（待更新）`
                          : `✓ ${art.label}`;
                  return (
                    <span
                      key={`${art.label}-${art.path}`}
                      className={`ap-artifact-chip ${chipClass}`}
                      title={art.path}
                    >
                      {chipText}
                    </span>
                  );
                })}
              </div>
            )}

            {selectedBuildText && (
              <div className="ap-build-cmd-preview">
                <span className="ap-build-cmd-label">
                  {activePreset ? '当前方案' : '构建指令'}
                </span>
                <code className="ap-mono ap-build-cmd-code">{selectedBuildText}</code>
                <button
                  type="button"
                  className="ap-icon-btn ap-sb-icon-btn"
                  onClick={() => handleCopyBuildCommand(selectedBuildText)}
                  title="复制构建指令"
                  aria-label="复制构建指令"
                >
                  <IconCopy size={11} />
                </button>
              </div>
            )}
          </div>
        )}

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
          {/* 源码版本新鲜度检测、逐项产物核验与构建指令工作卡（覆盖 Tauri+MCP / Tauri 源码 / 源码 EXE 等全部源码工程） */}
          {isSourceProject && (
            <section
              className="ap-card"
              style={{ display: 'flex', flexDirection: 'column', gap: 11 }}
              aria-label="源码版本与构建指令"
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                  flexWrap: 'wrap',
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 7, flexWrap: 'wrap' }}>
                  <strong style={{ fontSize: 13.5 }}>源码版本检测与 Release 构建指令</strong>
                  {freshness?.projectTech && <span className="ap-pill">{freshness.projectTech}</span>}
                  {freshBadge && (
                    <span className={`ap-badge ${freshBadge.tone}`}>{freshBadge.label}</span>
                  )}
                </div>
                <button
                  type="button"
                  className="ap-btn ap-btn-sm"
                  disabled={checkingFreshness}
                  onClick={() => void refreshFreshnessOnly()}
                >
                  <IconRefresh size={11} />
                  <span>{checkingFreshness ? '检测中...' : '重新检测版本'}</span>
                </button>
              </div>

              {freshness && (
                <div style={{ fontSize: 12, color: 'var(--fg-secondary)', lineHeight: 1.5 }}>
                  {freshness.hint}
                  {freshness.newestSourceFile && freshness.status === 'outdated' && (
                    <span className="ap-mono" style={{ marginLeft: 6, color: 'var(--fg-muted)' }}>
                      （最新变动：{freshness.newestSourceFile}）
                    </span>
                  )}
                </div>
              )}

              {freshness && freshness.artifacts.length > 0 && (
                <div className="ap-artifact-list">
                  {freshness.artifacts.map((art) => (
                    <div key={`${art.label}-${art.path}`} className="ap-artifact-row">
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                        <span
                          className={`ap-badge ${
                            art.optional
                              ? art.exists && art.isRelease && !art.isStale
                                ? 'is-ok'
                                : ''
                              : !art.exists || !art.isRelease
                                ? 'is-danger'
                                : art.isStale
                                  ? 'is-warn'
                                  : 'is-ok'
                          }`}
                        >
                          {art.optional
                            ? !art.exists
                              ? '可选·未构'
                              : art.isStale
                                ? '可选·可更新'
                                : '最新'
                            : !art.exists
                              ? '缺失'
                              : !art.isRelease
                                ? '非 Release'
                                : art.isStale
                                  ? '已过期'
                                  : '最新'}
                        </span>
                        <strong style={{ fontSize: 12 }}>{art.label}</strong>
                        <span
                          className="ap-mono"
                          style={{
                            fontSize: 11,
                            color: 'var(--fg-muted)',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                          title={art.path}
                        >
                          {art.path}
                        </span>
                      </div>
                      <span className="ap-mono" style={{ fontSize: 11, color: 'var(--fg-muted)', flexShrink: 0 }}>
                        {art.modifiedAt ? formatShortTimestamp(art.modifiedAt) : '未生成'}
                      </span>
                    </div>
                  ))}
                </div>
              )}

              {/* 可编辑的 Release 构建指令区 */}
              <div className="ap-build-editor-box">
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    flexWrap: 'wrap',
                  }}
                >
                  <label
                    htmlFor="ap-cmd-build-input"
                    style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--fg-secondary)' }}
                  >
                    默认构建指令（工作目录：
                    <span className="ap-mono">{app.buildConfig?.workingDir || app.rootPath}</span>）
                  </label>
                  <div style={{ display: 'flex', gap: 5, alignItems: 'center', flexWrap: 'wrap' }}>
                    {selectablePresets.length > 0 && (
                      <select
                        className="ap-select ap-build-preset-select"
                        aria-label="套用推荐构建方案"
                        value=""
                        onChange={(e) => {
                          const picked = selectablePresets.find((p) => p.id === e.target.value);
                          if (picked) {
                            setSelectedPresetId(picked.id);
                            setBuildCmdDraft(formatBuildCommand(picked.config));
                          }
                        }}
                      >
                        <option value="">套用方案模板...</option>
                        {selectablePresets.map((preset) => (
                          <option key={preset.id} value={preset.id}>
                            {preset.label}
                          </option>
                        ))}
                      </select>
                    )}
                    {recommendedBuildText && recommendedBuildText !== buildCmdDraft.trim() && (
                      <button
                        type="button"
                        className="ap-btn ap-btn-subtle ap-btn-sm"
                        onClick={() => {
                          setBuildCmdDraft(recommendedBuildText);
                          void handleSaveBuildCommand(freshness?.recommendedBuild ?? null);
                        }}
                        title={`恢复为自动推荐指令：${recommendedBuildText}`}
                      >
                        恢复推荐指令
                      </button>
                    )}
                    <button
                      type="button"
                      className="ap-btn ap-btn-subtle ap-btn-sm"
                      disabled={!buildCmdDraft.trim()}
                      onClick={() => handleCopyBuildCommand(buildCmdDraft)}
                    >
                      <IconCopy size={11} />
                      <span>复制</span>
                    </button>
                  </div>
                </div>

                <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                  <input
                    id="ap-cmd-build-input"
                    aria-label="Release 构建指令"
                    className="ap-input ap-mono"
                    style={{ flex: '1 1 280px', fontSize: 12 }}
                    value={buildCmdDraft}
                    onChange={(e) => setBuildCmdDraft(e.target.value)}
                    placeholder="如：powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build-release.ps1 或 npm run tauri:build"
                  />
                  <button
                    type="button"
                    className="ap-btn ap-btn-sm"
                    disabled={savingBuildCmd || buildCmdDraft.trim() === effectiveBuildText}
                    onClick={() => void handleSaveBuildCommand()}
                  >
                    {savingBuildCmd ? '保存中...' : '保存指令'}
                  </button>
                  {isBuilding ? (
                    <button
                      type="button"
                      className="ap-btn ap-btn-danger ap-btn-sm"
                      onClick={() => void handleCancelBuild()}
                    >
                      <IconStop size={11} />
                      <span>取消构建</span>
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="ap-btn ap-btn-primary ap-btn-sm"
                      disabled={!buildCmdDraft.trim()}
                      onClick={() => {
                        const parsed = parseBuildCommand(
                          buildCmdDraft,
                          app.buildConfig?.workingDir ?? app.rootPath,
                        );
                        void handleStartBuild(parsed);
                      }}
                    >
                      <IconBuild size={11} />
                      <span>
                        {freshness?.status === 'missing_release' ? '构建 Release' : '执行构建'}
                      </span>
                    </button>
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
          {isSourceProject && targets.length > 0 && (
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
