import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AddAppModal } from './components/AddAppModal';
import { AppManagerView } from './components/AppManagerView';
import { AppSidebar } from './components/AppSidebar';
import { CommandCardView } from './components/CommandCardView';
import {
  ContextMenuProvider,
  copyTextToClipboard,
  type ContextMenuEntry,
} from './components/ContextMenu';
import { EditAppModal } from './components/EditAppModal';
import {
  EmbeddedMcpHostView,
  type EmbeddedMcpHostHandle,
} from './components/EmbeddedMcpHostView';
import {
  IconArrowLeft,
  IconArrowRight,
  IconCopy,
  IconFolder,
  IconManage,
  IconPlus,
  IconRefresh,
  IconSearch,
  IconSettings,
  IconTerminal,
} from './components/Icons';
import { McpGuideModal } from './components/McpGuideModal';
import { OverviewView } from './components/OverviewView';
import { PaletteModal } from './components/PaletteModal';
import { ProcessMonitorView } from './components/ProcessMonitorView';
import { SettingsPanel, type SettingsSection } from './components/SettingsPanel';
import { ShortcutsModal } from './components/ShortcutsModal';
import { StatusBar } from './components/StatusBar';
import { TopBar } from './components/TopBar';
import { UpdateDialog, type UpdateDialogMode } from './components/UpdateDialog';
import { UpdateNoticeToast } from './components/UpdateNoticeToast';
import { WorkSetModal } from './components/WorkSetModal';
import type { AppContextMenuCallbacks } from './components/appContextMenu';
import { defaultHostBridge } from './host/tauriHostBridge';
import type { HostBridge } from './host/types';
import { navEntryEquals, type NavEntry } from './shortcuts';
import { defaultTransport, type AppPlatformTransport } from './transport';
import {
  needsBuildForBatchMode,
  resolveBatchBuildConfig,
  type BatchBuildMode,
  type BatchBuildProgress,
} from './buildCommand';
import {
  DEFAULT_PREFERENCES,
  DEFAULT_UI_ZOOM,
  DEFAULT_UPDATE_AUTH_STATUS,
  EMPTY_RUNTIME_OVERVIEW,
  EMPTY_UPDATE_STATUS,
  UI_ZOOM_STEP,
  appKindLabel,
  clampUiZoom,
  formatMemoryMb,
  formatUptime,
  normalizeThemeId,
  type AppPreferences,
  type AppRegistryData,
  type AppRuntimeSnapshot,
  type BuildJobState,
  type FreshnessInfo,
  type MainView,
  type ReleaseEntry,
  type RuntimeOverviewSnapshot,
  type SidebarFilter,
  type SidebarSort,
  type UpdateAuthStatus,
  type UpdateStatus,
} from './types';

interface AppProps {
  transport?: AppPlatformTransport;
  hostBridge?: HostBridge;
}

interface ToastState {
  text: string;
  tone: 'info' | 'ok' | 'error';
}

export const App: React.FC<AppProps> = ({
  transport = defaultTransport,
  hostBridge = defaultHostBridge,
}) => {
  const [registry, setRegistry] = useState<AppRegistryData>({
    schemaVersion: 1,
    apps: [],
    groups: ['默认分组', '源码工程', '桌面工具', '效率插件'],
    workSets: [],
  });
  const [prefs, setPrefs] = useState<AppPreferences>(DEFAULT_PREFERENCES);
  const [prefsLoaded, setPrefsLoaded] = useState(false);
  const [dataDir, setDataDir] = useState('');
  const [appVersion, setAppVersion] = useState('0.1.0');
  const [refreshing, setRefreshing] = useState(false);
  const [windowMaximized, setWindowMaximized] = useState(false);
  const [addModalOpen, setAddModalOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsSection, setSettingsSection] = useState<SettingsSection>('all');
  const initialOpenSettingsRef = useRef(false);
  const [updateStatus, setUpdateStatus] = useState<UpdateStatus>(EMPTY_UPDATE_STATUS);
  const [updateAuth, setUpdateAuth] = useState<UpdateAuthStatus>(DEFAULT_UPDATE_AUTH_STATUS);
  const [currentChangelog, setCurrentChangelog] = useState<ReleaseEntry[]>([]);
  const [updateDialogState, setUpdateDialogState] = useState<{
    open: boolean;
    mode: UpdateDialogMode;
  }>({ open: false, mode: 'update' });
  const [updateNoticeOpen, setUpdateNoticeOpen] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const announcedUpdateVersionRef = useRef<string | null>(null);
  const whatsNewCheckedRef = useRef(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [mcpGuideOpen, setMcpGuideOpen] = useState(false);
  const [navHistory, setNavHistory] = useState<{ stack: NavEntry[]; cursor: number }>({
    stack: [],
    cursor: -1,
  });
  const navSkipRecordRef = useRef(false);
  const [workSetModalState, setWorkSetModalState] = useState<{ open: boolean; editing: import('./types').WorkSet | null }>({
    open: false,
    editing: null,
  });
  const [busyWorkSetId, setBusyWorkSetId] = useState<string | null>(null);
  const [embeddedAppIds, setEmbeddedAppIds] = useState<string[]>([]);
  const [activeEmbeddedAppId, setActiveEmbeddedAppId] = useState<string | null>(null);
  const [webPreview, setWebPreview] = useState<{
    appId: string;
    url: string;
    reloadNonce: number;
  } | null>(null);
  const embedHostRef = useRef<EmbeddedMcpHostHandle>(null);
  const [editingApp, setEditingApp] = useState<import('./types').AppEntry | null>(null);
  const [runtime, setRuntime] = useState<RuntimeOverviewSnapshot>(EMPTY_RUNTIME_OVERVIEW);
  const [freshnessByApp, setFreshnessByApp] = useState<Record<string, FreshnessInfo>>({});
  const [buildingAppIds, setBuildingAppIds] = useState<Set<string>>(new Set());
  const [batchMode, setBatchMode] = useState<BatchBuildMode>('mcp_default');
  const [batchBuild, setBatchBuild] = useState<BatchBuildProgress>({
    active: false,
    mode: 'mcp_default',
    total: 0,
    completed: 0,
    succeeded: 0,
    failed: 0,
    currentAppId: null,
    currentAppName: null,
  });
  const batchQueueRef = useRef<{
    active: boolean;
    mode: BatchBuildMode;
    total: number;
    completed: number;
    succeeded: number;
    failed: number;
    currentAppId: string | null;
    pendingIds: string[];
  }>({
    active: false,
    mode: 'mcp_default',
    total: 0,
    completed: 0,
    succeeded: 0,
    failed: 0,
    currentAppId: null,
    pendingIds: [],
  });
  const appsRef = useRef(registry.apps);
  appsRef.current = registry.apps;
  const freshnessRef = useRef(freshnessByApp);
  freshnessRef.current = freshnessByApp;
  const [forceLogsNonce, setForceLogsNonce] = useState(0);
  const [confirmKillActive, setConfirmKillActive] = useState(false);
  const [toast, setToast] = useState<ToastState | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const showToast = useCallback((text: string, tone: ToastState['tone'] = 'info') => {
    setToast({ text, tone });
    if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 3400);
  }, []);

  const refreshAllFreshness = useCallback(() => {
    void transport
      .checkAllFreshness()
      .then(setFreshnessByApp)
      .catch(() => {});
  }, [transport]);

  const handleFreshnessChanged = useCallback((appId: string, next: FreshnessInfo) => {
    setFreshnessByApp((prev) => ({ ...prev, [appId]: next }));
  }, []);

  const handleBuildStateChanged = useCallback((appId: string, state: BuildJobState) => {
    setBuildingAppIds((prev) => {
      const next = new Set(prev);
      if (state === 'running') next.add(appId);
      else next.delete(appId);
      return next;
    });
  }, []);

  const syncBatchSnapshot = useCallback(() => {
    const q = batchQueueRef.current;
    const curName = q.currentAppId
      ? appsRef.current.find((a) => a.id === q.currentAppId)?.name ?? q.currentAppId
      : null;
    setBatchBuild({
      active: q.active,
      mode: q.mode,
      total: q.total,
      completed: q.completed,
      succeeded: q.succeeded,
      failed: q.failed,
      currentAppId: q.currentAppId,
      currentAppName: curName,
    });
  }, []);

  const startNextInBatchQueue = useCallback(async () => {
    const q = batchQueueRef.current;
    while (q.active && q.pendingIds.length > 0) {
      const nextId = q.pendingIds.shift()!;
      const appObj = appsRef.current.find((a) => a.id === nextId);
      if (!appObj) {
        q.completed += 1;
        q.failed += 1;
        continue;
      }
      const cfg = resolveBatchBuildConfig(appObj, freshnessRef.current[nextId], q.mode);
      q.currentAppId = nextId;
      syncBatchSnapshot();
      try {
        const st = await transport.startBuild(nextId, cfg);
        handleBuildStateChanged(nextId, st.state);
        return;
      } catch (e) {
        q.completed += 1;
        q.failed += 1;
        q.currentAppId = null;
        showToast(
          `「${appObj.name}」启动构建失败（已跳过继续下一项）：${
            e instanceof Error ? e.message : String(e)
          }`,
          'error',
        );
      }
    }

    if (q.active) {
      const { succeeded, failed } = q;
      q.active = false;
      q.currentAppId = null;
      q.pendingIds = [];
      syncBatchSnapshot();
      refreshAllFreshness();
      showToast(
        failed > 0
          ? `全部构建完成：成功 ${succeeded} 项，失败 ${failed} 项`
          : `一键全部构建完成：${succeeded} 个工程均已更新到最新`,
        failed > 0 ? 'info' : 'ok',
      );
    }
  }, [transport, handleBuildStateChanged, syncBatchSnapshot, refreshAllFreshness, showToast]);

  const handleBuildFinishedForBatch = useCallback(
    (appId: string, state: BuildJobState) => {
      const q = batchQueueRef.current;
      if (!q.active || q.currentAppId !== appId) return;
      q.completed += 1;
      if (state === 'succeeded') q.succeeded += 1;
      else q.failed += 1;
      q.currentAppId = null;
      syncBatchSnapshot();
      void startNextInBatchQueue();
    },
    [syncBatchSnapshot, startNextInBatchQueue],
  );

  const handleStartBuildAll = useCallback(
    (mode: BatchBuildMode) => {
      if (batchQueueRef.current.active) return;
      const targets = appsRef.current
        .filter(
          (a) =>
            needsBuildForBatchMode(freshnessRef.current[a.id], mode) &&
            !buildingAppIds.has(a.id),
        )
        .map((a) => a.id);
      if (targets.length === 0) {
        showToast('当前方案下全部源码工程均已是最新，无需构建', 'ok');
        return;
      }
      batchQueueRef.current = {
        active: true,
        mode,
        total: targets.length,
        completed: 0,
        succeeded: 0,
        failed: 0,
        currentAppId: null,
        pendingIds: targets,
      };
      syncBatchSnapshot();
      showToast(
        `已启动顺序全部构建（共 ${targets.length} 个工程，${
          mode === 'full_all' ? '含桌面 Release 全套' : 'MCP 默认方案'
        }）`,
        'info',
      );
      void startNextInBatchQueue();
    },
    [buildingAppIds, syncBatchSnapshot, showToast, startNextInBatchQueue],
  );

  const handleCancelBuildAll = useCallback(() => {
    const q = batchQueueRef.current;
    const curId = q.currentAppId;
    q.active = false;
    q.pendingIds = [];
    q.currentAppId = null;
    syncBatchSnapshot();
    if (curId) {
      void transport
        .cancelBuild(curId)
        .then((st) => handleBuildStateChanged(curId, st.state))
        .catch(() => {});
    }
    showToast('已取消剩余全部构建队列并清理当前构建进程', 'info');
  }, [syncBatchSnapshot, transport, handleBuildStateChanged, showToast]);

  // 接管用户切离当前详情卡后仍在后台执行的构建任务，确保多工程并发/队列构建完成后自动刷新状态与清册
  useEffect(() => {
    if (buildingAppIds.size === 0) return;
    const timer = window.setInterval(() => {
      const ids = Array.from(buildingAppIds);
      for (const id of ids) {
        const isForegroundCard =
          prefs.activeView === 'workbench' &&
          prefs.selectedAppId === id &&
          activeEmbeddedAppId !== id;
        if (isForegroundCard) continue;
        void transport
          .getBuildStatus(id)
          .then(async (st) => {
            if (st.state === 'running') return;
            handleBuildStateChanged(id, st.state);
            const name = appsRef.current.find((a) => a.id === id)?.name ?? id;
            if (st.state === 'succeeded') {
              try {
                const refreshed = await transport.refreshAppAfterBuild(id);
                setRegistry(refreshed.registry);
                handleFreshnessChanged(id, refreshed.freshness);
                if (!batchQueueRef.current.active) {
                  showToast(`「${name}」构建成功，已自动刷新状态`, 'ok');
                }
              } catch {
                refreshAllFreshness();
              }
            } else if (st.state === 'failed') {
              refreshAllFreshness();
              showToast(st.message || `「${name}」构建失败，请切到日志页查看原因`, 'error');
            }
            handleBuildFinishedForBatch(id, st.state);
          })
          .catch(() => {});
      }
    }, 1500);
    return () => window.clearInterval(timer);
  }, [
    buildingAppIds,
    prefs.activeView,
    prefs.selectedAppId,
    activeEmbeddedAppId,
    transport,
    handleBuildStateChanged,
    handleFreshnessChanged,
    handleBuildFinishedForBatch,
    refreshAllFreshness,
    showToast,
  ]);

  const loadBootstrap = useCallback(async () => {
    setRefreshing(true);
    try {
      const payload = await transport.bootstrap();
      setRegistry(payload.registry);
      const normalizedPrefs: AppPreferences = {
        ...DEFAULT_PREFERENCES,
        ...payload.preferences,
        theme: normalizeThemeId(payload.preferences.theme),
      };
      setPrefs(normalizedPrefs);
      setDataDir(payload.dataDir);
      const ver = payload.version || '0.1.0';
      setAppVersion(ver);
      if (payload.updateStatus) {
        setUpdateStatus(payload.updateStatus);
      }
      if (payload.updateAuth) {
        setUpdateAuth(payload.updateAuth);
      }
      if (payload.currentChangelog) {
        setCurrentChangelog(payload.currentChangelog);
      }
      if (payload.openSettings && !initialOpenSettingsRef.current) {
        initialOpenSettingsRef.current = true;
        const sec = payload.openSettingsSection;
        const validSec: SettingsSection =
          sec === 'appearance' ||
          sec === 'window' ||
          sec === 'performance' ||
          sec === 'updates' ||
          sec === 'system'
            ? sec
            : 'all';
        setSettingsSection(validSec);
        setSettingsOpen(true);
      }

      // 更新后首次打开窗口展示本版本更新内容（每个版本至多弹一次）
      if (!whatsNewCheckedRef.current) {
        whatsNewCheckedRef.current = true;
        const upgraded =
          Boolean(payload.launchedAfterUpdate) ||
          (Boolean(normalizedPrefs.lastSeenVersion) && normalizedPrefs.lastSeenVersion !== ver);
        if (upgraded && normalizedPrefs.showWhatsNewAfterUpdate) {
          setUpdateDialogState({ open: true, mode: 'whatsnew' });
        }
        if (normalizedPrefs.lastSeenVersion !== ver) {
          const synced = { ...normalizedPrefs, lastSeenVersion: ver };
          setPrefs(synced);
          void transport.savePreferences(synced).catch(() => {});
        }
      }
      setPrefsLoaded(true);
      refreshAllFreshness();
    } catch (e) {
      showToast(`加载应用清册失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    } finally {
      setRefreshing(false);
    }
  }, [transport, showToast, refreshAllFreshness]);

  useEffect(() => {
    void loadBootstrap();
    void transport
      .refreshRuntimeNow()
      .then(setRuntime)
      .catch(() => {});
    const unsubRt = transport.subscribeRuntimeSnapshot((snap) => {
      setRuntime(snap);
    });
    const unsubUpd = transport.subscribeUpdateStatus((st) => {
      setUpdateStatus(st);
    });
    const unsubOpenUpd = transport.subscribeOpenUpdateDialog(() => {
      setUpdateNoticeOpen(false);
      setUpdateDialogState({ open: true, mode: 'update' });
    });
    return () => {
      unsubRt();
      unsubUpd();
      unsubOpenUpd();
    };
  }, [loadBootstrap, transport]);

  // 发现新版本或下载校验就绪后，每个版本至多在右下角轻提示一次（参考 Argus；设置面板或更新弹窗打开时暂不叠加遮挡）
  useEffect(() => {
    if (!prefsLoaded || !prefs.updateNotify) return;
    const ver = updateStatus.version;
    if (!ver) return;
    if (updateStatus.state !== 'ready' && updateStatus.state !== 'available') return;
    if (prefs.dismissedUpdateVersion === ver) return;
    if (announcedUpdateVersionRef.current === ver) return;
    if (updateDialogState.open) {
      announcedUpdateVersionRef.current = ver;
      return;
    }
    if (settingsOpen) {
      return;
    }
    announcedUpdateVersionRef.current = ver;
    setUpdateNoticeOpen(true);
  }, [
    prefsLoaded,
    prefs.updateNotify,
    prefs.dismissedUpdateVersion,
    updateStatus.state,
    updateStatus.version,
    updateDialogState.open,
    settingsOpen,
  ]);

  const handleCheckUpdateNow = useCallback(async () => {
    try {
      const st = await transport.updateCheckNow(null);
      setUpdateStatus(st);
      if (st.state === 'upToDate') {
        showToast(`当前 v${st.currentVersion} 已是最新版本`, 'ok');
      } else if (st.state === 'error' && st.error) {
        showToast(`检查更新失败：${st.error}`, 'error');
      } else if (st.state === 'available' || st.state === 'ready') {
        setUpdateNoticeOpen(false);
        setUpdateDialogState({ open: true, mode: 'update' });
      }
    } catch (e) {
      showToast(`检查更新失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  }, [transport, showToast]);

  const handleDownloadUpdateNow = useCallback(async () => {
    try {
      const st = await transport.updateDownloadNow();
      setUpdateStatus(st);
      if (st.state === 'ready' && st.version) {
        showToast(`v${st.version} 下载完成并通过 SHA-256 校验`, 'ok');
      }
    } catch (e) {
      showToast(`下载更新失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  }, [transport, showToast]);

  const handleCancelDownloadUpdate = useCallback(async () => {
    try {
      const st = await transport.updateCancelDownload();
      setUpdateStatus(st);
      showToast('已暂停更新下载，保留断点可随时继续', 'info');
    } catch (e) {
      showToast(`暂停下载失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  }, [transport, showToast]);

  const handleInstallUpdateNow = useCallback(async () => {
    if (installingUpdate) return;
    setInstallingUpdate(true);
    try {
      const res = await transport.updateInstallNow();
      if (res.cancelled) {
        showToast(res.message || '已取消管理员授权，可稍后再次点击更新', 'info');
      } else if (res.started) {
        setUpdateNoticeOpen(false);
        showToast(res.message || '已启动更新安装程序', 'ok');
      } else {
        showToast(res.message || '无法启动安装程序', 'error');
      }
    } catch (e) {
      showToast(`启动安装程序失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    } finally {
      setInstallingUpdate(false);
    }
  }, [installingUpdate, transport, showToast]);

  const handleOpenReleasePage = useCallback(() => {
    void transport.updateOpenReleasePage().catch((e) => {
      showToast(`打开 GitHub 发布页失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    });
  }, [transport, showToast]);

  const handleRevealInstaller = useCallback(() => {
    void transport.updateRevealInstaller().catch((e) => {
      showToast(`定位安装包缓存失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    });
  }, [transport, showToast]);

  const handleDismissUpdateVersion = useCallback(
    (ver: string) => {
      setUpdateNoticeOpen(false);
      void transport
        .updateDismissVersion(ver)
        .then((next) => {
          setPrefs({ ...DEFAULT_PREFERENCES, ...next, theme: normalizeThemeId(next.theme) });
          showToast(`已不再主动提醒 v${ver}（设置面板「应用更新」中仍可随时安装）`, 'info');
        })
        .catch(() => {});
    },
    [transport, showToast],
  );

  const handleSaveUpdateToken = useCallback(
    async (token: string) => {
      try {
        const auth = await transport.updateSaveToken(token);
        setUpdateAuth(auth);
        showToast('已安全保存私有仓库访问令牌', 'ok');
      } catch (e) {
        showToast(`保存令牌失败：${e instanceof Error ? e.message : String(e)}`, 'error');
        throw e;
      }
    },
    [transport, showToast],
  );

  const handleClearUpdateToken = useCallback(async () => {
    try {
      const auth = await transport.updateClearToken();
      setUpdateAuth(auth);
      showToast('已清除已保存的个人访问令牌', 'info');
    } catch (e) {
      showToast(`清除令牌失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  }, [transport, showToast]);

  const handleOpenWhatsNew = useCallback(() => {
    if (currentChangelog.length === 0) {
      void transport
        .updateGetChangelog()
        .then(setCurrentChangelog)
        .catch(() => {});
    }
    setUpdateDialogState({ open: true, mode: 'whatsnew' });
  }, [currentChangelog.length, transport]);

  const runtimeByApp = useMemo(() => {
    const map: Record<string, AppRuntimeSnapshot> = {};
    for (const item of runtime.apps) {
      map[item.appId] = item;
    }
    return map;
  }, [runtime.apps]);

  const embeddedAppIdSet = useMemo(() => new Set(embeddedAppIds), [embeddedAppIds]);

  const refreshRuntimeSafe = useCallback(() => {
    void transport.refreshRuntimeNow().then(setRuntime).catch(() => {});
  }, [transport]);

  // 同步文档主题与浏览器原生滚动条色板
  useEffect(() => {
    if (typeof document === 'undefined') return;
    document.documentElement.dataset.theme = prefs.theme;
    document.documentElement.style.colorScheme = prefs.theme === 'dark' ? 'dark' : 'light';
  }, [prefs.theme]);

  // 原生 WebView 缩放：严格门控在 prefsLoaded 之后执行，防止把 Rust setup() 恢复的缩放闪回 100%
  useEffect(() => {
    if (!prefsLoaded || !hostBridge.canZoomUi) return;
    void hostBridge.setUiZoom(clampUiZoom(prefs.uiZoom));
  }, [prefsLoaded, prefs.uiZoom, hostBridge]);

  // 订阅无边框窗口最大化状态、关闭请求与拖放导入（内部含 disposed 守卫防卸载竞态）
  useEffect(() => {
    const unsubMax = hostBridge.subscribeWindowMaximized((maximized) => {
      setWindowMaximized(maximized);
    });
    const unsubClose = hostBridge.subscribeWindowCloseRequested(() => true);
    const unsubDrop = hostBridge.subscribeFileDrop?.((paths) => {
      void transport
        .addAppsBatch(paths, null)
        .then((res) => {
          setRegistry(res.registry);
          const first = res.added[0] ?? res.updated[0];
          if (first) {
            setPrefs((prev) => {
              const next = { ...prev, selectedAppId: first.id, activeView: 'workbench' as const };
              void transport.savePreferences(next).catch(() => {});
              return next;
            });
          }
          showToast(
            `拖入导入完成：新增 ${res.added.length}、更新 ${res.updated.length}`,
            res.errors.length > 0 ? 'info' : 'ok',
          );
        })
        .catch((e) => {
          showToast(`拖入导入失败：${e instanceof Error ? e.message : String(e)}`, 'error');
        });
    });
    return () => {
      unsubMax();
      unsubClose();
      unsubDrop?.();
    };
  }, [hostBridge, transport, showToast]);

  const updatePrefs = useCallback(
    (patch: Partial<AppPreferences>) => {
      setPrefs((prev) => {
        const next: AppPreferences = { ...prev, ...patch };
        void transport.savePreferences(next).catch(() => {});
        return next;
      });
    },
    [transport],
  );

  const activeApp = useMemo(() => {
    if (!prefs.selectedAppId) return null;
    return registry.apps.find((a) => a.id === prefs.selectedAppId) ?? null;
  }, [registry.apps, prefs.selectedAppId]);

  const showingEmbedded =
    prefs.activeView === 'workbench' &&
    Boolean(
      activeApp &&
        activeApp.kind === 'tauri_mcp' &&
        activeEmbeddedAppId === activeApp.id,
    );

  const showingWebPreview =
    prefs.activeView === 'workbench' &&
    Boolean(activeApp && webPreview && webPreview.appId === activeApp.id);

  // 记录最近访问的应用与视图导航历史栈（供 Alt+← / Alt+→ 与顶栏按钮往返）
  useEffect(() => {
    if (!prefsLoaded) return;
    const entry: NavEntry = {
      view: prefs.activeView,
      appId: prefs.selectedAppId ?? null,
      embedded: showingEmbedded,
    };
    if (navSkipRecordRef.current) {
      navSkipRecordRef.current = false;
      return;
    }
    setNavHistory((prev) => {
      if (prev.cursor >= 0 && navEntryEquals(prev.stack[prev.cursor], entry)) {
        return prev;
      }
      const nextStack = [...prev.stack.slice(0, prev.cursor + 1), entry].slice(-40);
      return { stack: nextStack, cursor: nextStack.length - 1 };
    });
  }, [prefsLoaded, prefs.activeView, prefs.selectedAppId, showingEmbedded]);

  const canGoBack = navHistory.cursor > 0;
  const canGoForward = navHistory.cursor >= 0 && navHistory.cursor < navHistory.stack.length - 1;

  const restoreNavEntry = useCallback(
    (target: NavEntry) => {
      navSkipRecordRef.current = true;
      const canRestoreEmbed = Boolean(
        target.view === 'workbench' &&
          target.embedded &&
          target.appId &&
          (embeddedAppIdSet.has(target.appId) || runtimeByApp[target.appId]?.mcpEmbeddedActive),
      );
      setActiveEmbeddedAppId(canRestoreEmbed ? target.appId : null);
      updatePrefs({ activeView: target.view, selectedAppId: target.appId });
    },
    [embeddedAppIdSet, runtimeByApp, updatePrefs],
  );

  const handleGoBack = useCallback(() => {
    if (navHistory.cursor <= 0) return;
    const nextCursor = navHistory.cursor - 1;
    const target = navHistory.stack[nextCursor];
    if (!target) return;
    setNavHistory((prev) => ({ ...prev, cursor: nextCursor }));
    restoreNavEntry(target);
  }, [navHistory, restoreNavEntry]);

  const handleGoForward = useCallback(() => {
    if (navHistory.cursor < 0 || navHistory.cursor >= navHistory.stack.length - 1) return;
    const nextCursor = navHistory.cursor + 1;
    const target = navHistory.stack[nextCursor];
    if (!target) return;
    setNavHistory((prev) => ({ ...prev, cursor: nextCursor }));
    restoreNavEntry(target);
  }, [navHistory, restoreNavEntry]);

  // 统一快捷键分发（唯一真源定义见 ui/src/shortcuts.ts）
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (shortcutsOpen) {
          setShortcutsOpen(false);
          return;
        }
        if (settingsOpen) {
          setSettingsOpen(false);
          return;
        }
      }
      // Alt+← / Alt+→ 历史前进与后退
      if (e.altKey && !e.ctrlKey && !e.metaKey) {
        if (e.key === 'ArrowLeft') {
          e.preventDefault();
          handleGoBack();
          return;
        }
        if (e.key === 'ArrowRight') {
          e.preventDefault();
          handleGoForward();
          return;
        }
      }
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const key = e.key;
      if (hostBridge.canZoomUi && !addModalOpen) {
        if (key === '=' || key === '+') {
          e.preventDefault();
          updatePrefs({ uiZoom: clampUiZoom(prefs.uiZoom + UI_ZOOM_STEP) });
          return;
        }
        if (key === '-') {
          e.preventDefault();
          updatePrefs({ uiZoom: clampUiZoom(prefs.uiZoom - UI_ZOOM_STEP) });
          return;
        }
        if (key === '0') {
          e.preventDefault();
          updatePrefs({ uiZoom: DEFAULT_UI_ZOOM });
          return;
        }
      }
      if (key === '1') {
        e.preventDefault();
        if (prefs.selectedAppId) {
          updatePrefs({ activeView: 'workbench' });
        } else {
          updatePrefs({ activeView: 'manage', selectedAppId: null });
        }
        return;
      }
      if (key === '2') {
        e.preventDefault();
        updatePrefs({ activeView: 'processes' });
        return;
      }
      if (key === '3') {
        e.preventDefault();
        updatePrefs({ activeView: 'overview' });
        return;
      }
      if (key.toLowerCase() === 'b') {
        e.preventDefault();
        updatePrefs({ sidebarCollapsed: !prefs.sidebarCollapsed });
        return;
      }
      if (key.toLowerCase() === 'k') {
        e.preventDefault();
        setPaletteOpen((v) => !v);
        return;
      }
      if (key === '/') {
        e.preventDefault();
        setShortcutsOpen((v) => !v);
        return;
      }
      if (key === ',') {
        e.preventDefault();
        setSettingsSection('all');
        setSettingsOpen((v) => !v);
      }
    };

    const onWheel = (e: WheelEvent) => {
      if (!hostBridge.canZoomUi || addModalOpen) return;
      if (!(e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      const delta = e.deltaY < 0 ? UI_ZOOM_STEP : -UI_ZOOM_STEP;
      updatePrefs({ uiZoom: clampUiZoom(prefs.uiZoom + delta) });
    };

    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('wheel', onWheel, { passive: false });
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('wheel', onWheel);
    };
  }, [
    hostBridge.canZoomUi,
    addModalOpen,
    shortcutsOpen,
    settingsOpen,
    prefs.uiZoom,
    prefs.sidebarCollapsed,
    prefs.selectedAppId,
    updatePrefs,
    handleGoBack,
    handleGoForward,
  ]);

  const handleAddSingle = async (
    path: string,
    customName: string | null,
    group: string | null,
  ) => {
    const res = await transport.addAppFromPath(path, customName, group);
    setRegistry(res.registry);
    updatePrefs({ selectedAppId: res.app.id, activeView: 'workbench' });
    refreshAllFreshness();
    showToast(
      res.updatedExisting ? `已更新应用「${res.app.name}」` : `已添加应用「${res.app.name}」`,
      'ok',
    );
  };

  const handleAddBatch = async (paths: string[], group: string | null) => {
    const res = await transport.addAppsBatch(paths, group);
    setRegistry(res.registry);
    const first = res.added[0] ?? res.updated[0];
    if (first) {
      updatePrefs({ selectedAppId: first.id, activeView: 'workbench' });
    }
    refreshAllFreshness();
    showToast(
      `批量导入完成：新增 ${res.added.length}、更新 ${res.updated.length}${
        res.errors.length > 0 ? `、跳过 ${res.errors.length}` : ''
      }`,
      res.errors.length > 0 ? 'info' : 'ok',
    );
  };

  const handleOpenAppManager = useCallback(() => {
    setActiveEmbeddedAppId(null);
    updatePrefs({ selectedAppId: null, activeView: 'manage' });
  }, [updatePrefs]);

  const recordAppUsageLocal = useCallback((appId: string, alsoLaunched = false) => {
    const now = Math.floor(Date.now() / 1000);
    setRegistry((prev) => ({
      ...prev,
      apps: prev.apps.map((a) =>
        a.id === appId
          ? {
              ...a,
              lastOpenedAt: now,
              ...(alsoLaunched ? { lastLaunchedAt: now } : {}),
            }
          : a,
      ),
    }));
  }, []);

  const recordAppsUsedLocal = useCallback((launchedIds: string[], openedIds: string[]) => {
    if (launchedIds.length === 0 && openedIds.length === 0) return;
    const launchedSet = new Set(launchedIds);
    const openedSet = new Set(openedIds);
    const now = Math.floor(Date.now() / 1000);
    setRegistry((prev) => ({
      ...prev,
      apps: prev.apps.map((a) => {
        if (launchedSet.has(a.id)) {
          return { ...a, lastLaunchedAt: now, lastOpenedAt: now };
        }
        if (openedSet.has(a.id)) {
          return { ...a, lastOpenedAt: now };
        }
        return a;
      }),
    }));
  }, []);

  /** 仅切换查看应用介绍 / 配置 / 日志，不计入「最近使用」排序（供未打开应用或显式点「介绍」入口使用） */
  const handleSelectAppIntro = useCallback(
    (appId: string) => {
      setActiveEmbeddedAppId(null);
      setWebPreview(null);
      updatePrefs({ selectedAppId: appId, activeView: 'workbench' });
    },
    [updatePrefs],
  );

  const handleOpenWebPreview = useCallback(
    (appId: string, url: string) => {
      setActiveEmbeddedAppId(null);
      updatePrefs({ selectedAppId: appId, activeView: 'workbench' });
      setWebPreview((prev) => ({
        appId,
        url,
        reloadNonce: (prev?.reloadNonce ?? 0) + 1,
      }));
    },
    [updatePrefs],
  );

  /** 真正点开或重入右侧 MCP 直显画布：首次由 mcpEnsureStarted 成功后记录，重入已保活画布时即时补写落盘 */
  const handleOpenEmbedded = useCallback(
    (appId: string) => {
      const alreadyViewingEmbedded =
        prefs.activeView === 'workbench' &&
        prefs.selectedAppId === appId &&
        activeEmbeddedAppId === appId;
      updatePrefs({ selectedAppId: appId, activeView: 'workbench' });
      setActiveEmbeddedAppId(appId);
      if (!alreadyViewingEmbedded && embeddedAppIdSet.has(appId)) {
        recordAppUsageLocal(appId, false);
        void transport.touchAppOpened(appId).catch(() => {});
      }
    },
    [
      prefs.activeView,
      prefs.selectedAppId,
      activeEmbeddedAppId,
      updatePrefs,
      embeddedAppIdSet,
      recordAppUsageLocal,
      transport,
    ],
  );

  const handleBackToIntro = useCallback(() => {
    setActiveEmbeddedAppId(null);
  }, []);

  /** 停止某应用右侧直显后立即乐观清掉本地 mcpEmbeddedActive，防止在下次进程轮询前点选又被误判为仍在直显 */
  const handleEmbeddedStopped = useCallback((appId: string) => {
    setRuntime((prev) => {
      if (!prev.apps.some((item) => item.appId === appId && item.mcpEmbeddedActive)) {
        return prev;
      }
      const nextApps = prev.apps.map((item) =>
        item.appId === appId ? { ...item, mcpEmbeddedActive: false } : item,
      );
      return {
        ...prev,
        embeddedAppCount: nextApps.filter((item) => item.mcpEmbeddedActive).length,
        apps: nextApps,
      };
    });
  }, []);

  const handleFocusApp = useCallback(
    async (appId: string) => {
      try {
        const res = await transport.focusAppWindow(appId);
        if (res.ok) {
          recordAppUsageLocal(appId, res.action === 'focus_relaunch');
        }
        showToast(res.message, res.ok ? 'ok' : 'info');
        void transport.refreshRuntimeNow().then(setRuntime).catch(() => {});
      } catch (e) {
        showToast(`唤出窗口失败：${e instanceof Error ? e.message : String(e)}`, 'error');
      }
    },
    [transport, recordAppUsageLocal, showToast],
  );

  /**
   * 列表点击应用时的智能路由：
   * - 已右侧直显保活中：直接切入已在运行中的右侧直显画布，不跳介绍页；
   * - 已在运行中的独立桌面应用：直接唤出置顶其窗口，不跳介绍页；
   * - 未打开的应用：进入应用介绍与启动页。
   */
  const handleSelectAppSmart = useCallback(
    (appId: string) => {
      const app = appsRef.current.find((a) => a.id === appId);
      if (!app) {
        handleSelectAppIntro(appId);
        return;
      }
      const rt = runtimeByApp[appId];
      const isEmbedded =
        app.kind === 'tauri_mcp' &&
        (activeEmbeddedAppId === appId ||
          embeddedAppIdSet.has(appId) ||
          Boolean(rt?.mcpEmbeddedActive));
      if (isEmbedded) {
        handleOpenEmbedded(appId);
        return;
      }
      const isRunning = Boolean(rt && rt.instanceCount > 0);
      if (isRunning && app.kind !== 'local_service') {
        void handleFocusApp(appId);
        return;
      }
      handleSelectAppIntro(appId);
    },
    [
      runtimeByApp,
      activeEmbeddedAppId,
      embeddedAppIdSet,
      handleOpenEmbedded,
      handleFocusApp,
      handleSelectAppIntro,
    ],
  );

  const handleRemoveApp = async (appId: string, name: string) => {
    try {
      if (embeddedAppIdSet.has(appId) || activeEmbeddedAppId === appId) {
        await embedHostRef.current?.stopSession(appId, name);
      }
      if (activeEmbeddedAppId === appId) {
        setActiveEmbeddedAppId(null);
      }
      const next = await transport.removeApp(appId);
      setRegistry(next);
      if (prefs.selectedAppId === appId) {
        updatePrefs({ selectedAppId: null, activeView: 'manage' });
      }
      showToast(`已从清册移除「${name}」（原软件文件未做任何删除）`, 'info');
    } catch (e) {
      showToast(`移除失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleRemoveBatch = async (items: Array<{ id: string; name: string }>) => {
    let removedCount = 0;
    let latestReg = registry;
    for (const item of items) {
      try {
        if (embeddedAppIdSet.has(item.id) || activeEmbeddedAppId === item.id) {
          await embedHostRef.current?.stopSession(item.id, item.name);
        }
        latestReg = await transport.removeApp(item.id);
        removedCount += 1;
      } catch {
        // 继续处理其余选中项
      }
    }
    setRegistry(latestReg);
    if (prefs.selectedAppId && items.some((i) => i.id === prefs.selectedAppId)) {
      setActiveEmbeddedAppId(null);
      updatePrefs({ selectedAppId: null, activeView: 'manage' });
    }
    showToast(`已从清册批量移除 ${removedCount} 个应用（原软件文件未做任何删除）`, 'info');
  };

  const handleChangeAppGroup = async (app: import('./types').AppEntry, nextGroup: string) => {
    try {
      const next = await transport.updateApp({ ...app, group: nextGroup });
      setRegistry(next);
      showToast(`已将「${app.name}」移至分组「${nextGroup}」`, 'ok');
    } catch (e) {
      showToast(`修改分组失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleAddGroup = async (groupName: string) => {
    try {
      const next = await transport.addGroup(groupName);
      setRegistry(next);
      showToast(`已新建分组「${groupName}」`, 'ok');
    } catch (e) {
      showToast(`新建分组失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleRedetectAll = async () => {
    let okCount = 0;
    let latestReg = registry;
    for (const app of registry.apps) {
      try {
        const res = await transport.redetectApp(app.id);
        latestReg = res.registry;
        okCount += 1;
      } catch {
        // 单个路径失效不阻断其余探测
      }
    }
    setRegistry(latestReg);
    showToast(`全部重新探测完成：已更新 ${okCount}/${registry.apps.length} 个应用`, 'ok');
  };

  const handleTogglePin = async (appId: string) => {
    try {
      const next = await transport.togglePin(appId);
      setRegistry(next);
      const target = next.apps.find((a) => a.id === appId);
      if (target) {
        showToast(
          target.pinned ? `已收藏置顶「${target.name}」` : `已取消「${target.name}」收藏置顶`,
          'ok',
        );
      }
    } catch (e) {
      showToast(`切换收藏置顶失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleRedetect = async (appId: string) => {
    try {
      const res = await transport.redetectApp(appId);
      setRegistry(res.registry);
      void transport
        .checkAppFreshness(appId)
        .then((f) => handleFreshnessChanged(appId, f))
        .catch(() => {});
      showToast(`已重新探测「${res.app.name}」：${appKindLabel(res.app.kind)}`, 'ok');
    } catch (e) {
      showToast(`重新探测失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleGracefulCloseApp = async (appId: string) => {
    try {
      const res = await transport.gracefulCloseApp(appId, 2500);
      showToast(res.message, res.ok ? 'ok' : 'info');
      void transport.refreshRuntimeNow().then(setRuntime).catch(() => {});
    } catch (e) {
      showToast(`温和关闭失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleKillTreeApp = async (appId: string, pid?: number | null) => {
    try {
      const res = await transport.killAppProcessTree(appId, pid ?? null);
      showToast(res.message, res.ok ? 'ok' : 'error');
      void transport.refreshRuntimeNow().then(setRuntime).catch(() => {});
    } catch (e) {
      showToast(`结束进程树失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleRestartApp = async (appId: string) => {
    try {
      const res = await transport.restartApp(appId, null);
      if (res.ok) {
        recordAppUsageLocal(appId, true);
      }
      showToast(res.message, res.ok ? 'ok' : 'info');
      void transport.refreshRuntimeNow().then(setRuntime).catch(() => {});
    } catch (e) {
      showToast(`重启失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleBatchGracefulClose = async (appIds: string[]) => {
    try {
      const results = await transport.gracefulCloseBatch(appIds);
      const okCount = results.filter((r) => r.ok).length;
      showToast(`批量温和关闭完成：${okCount}/${results.length} 个应用已自然退出`, 'ok');
      void transport.refreshRuntimeNow().then(setRuntime).catch(() => {});
    } catch (e) {
      showToast(`批量关闭失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleSaveWorkSet = async (ws: import('./types').WorkSet) => {
    const next = await transport.upsertWorkSet(ws);
    setRegistry(next);
    showToast(`已保存工作集「${ws.name}」`, 'ok');
  };

  const handleDeleteWorkSet = async (workSetId: string) => {
    const next = await transport.removeWorkSet(workSetId);
    setRegistry(next);
    showToast('已删除场景工作集', 'info');
  };

  const handleLaunchWorkSet = async (workSetId: string) => {
    setBusyWorkSetId(workSetId);
    try {
      const res = await transport.launchWorkSet(workSetId);
      recordAppsUsedLocal(res.launchedIds, res.embeddedReadyIds);
      showToast(res.message, res.errors.length > 0 ? 'info' : 'ok');
      refreshRuntimeSafe();
    } catch (e) {
      showToast(`工作集启动失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    } finally {
      setBusyWorkSetId(null);
    }
  };

  const handleCloseWorkSet = async (workSetId: string) => {
    setBusyWorkSetId(workSetId);
    try {
      const results = await transport.gracefulCloseWorkSet(workSetId);
      const okCount = results.filter((r) => r.ok).length;
      showToast(`工作集批量温和关闭完成：${okCount}/${results.length} 项已退出`, 'ok');
      refreshRuntimeSafe();
    } catch (e) {
      showToast(`工作集批量关闭失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    } finally {
      setBusyWorkSetId(null);
    }
  };

  const handleOpenInExplorer = useCallback(
    (path: string) => {
      void transport
        .openInExplorer(path)
        .catch((e) =>
          showToast(`打开目录失败：${e instanceof Error ? e.message : String(e)}`, 'error'),
        );
    },
    [transport, showToast],
  );

  const handleRevealInExplorer = useCallback(
    (path: string) => {
      void transport
        .revealInExplorer(path)
        .catch((e) =>
          showToast(`定位文件失败：${e instanceof Error ? e.message : String(e)}`, 'error'),
        );
    },
    [transport, showToast],
  );

  const handleOpenInTerminal = useCallback(
    (path: string) => {
      void transport
        .openInTerminal(path)
        .catch((e) =>
          showToast(`打开终端失败：${e instanceof Error ? e.message : String(e)}`, 'error'),
        );
    },
    [transport, showToast],
  );

  const handleCopyText = useCallback(
    (text: string, label = '内容') => {
      void copyTextToClipboard(text).then((ok) => {
        showToast(ok ? `已复制${label}` : `复制${label}失败`, ok ? 'ok' : 'error');
      });
    },
    [showToast],
  );

  const handleLaunchAppSimple = useCallback(
    (id: string) => {
      void transport
        .launchApp(id, null)
        .then((inst) => {
          recordAppUsageLocal(id, true);
          showToast(`已启动 (PID ${inst.pid})`, 'ok');
          refreshRuntimeSafe();
        })
        .catch((e) =>
          showToast(`启动失败：${e instanceof Error ? e.message : String(e)}`, 'error'),
        );
    },
    [transport, recordAppUsageLocal, showToast, refreshRuntimeSafe],
  );

  const handleStartBuildFromMenu = useCallback(
    (appId: string) => {
      setActiveEmbeddedAppId(null);
      updatePrefs({ selectedAppId: appId, activeView: 'workbench' });
      void transport
        .startBuild(appId, null)
        .then((st) => {
          handleBuildStateChanged(appId, st.state);
          setForceLogsNonce((n) => n + 1);
          showToast(`已开始构建：${st.commandDisplay}`, 'info');
        })
        .catch((e) =>
          showToast(`无法启动构建：${e instanceof Error ? e.message : String(e)}`, 'error'),
        );
    },
    [transport, updatePrefs, handleBuildStateChanged, showToast],
  );

  const handleCancelBuildFromMenu = useCallback(
    (appId: string) => {
      void transport
        .cancelBuild(appId)
        .then((st) => {
          handleBuildStateChanged(appId, st.state);
          showToast('已取消构建并清理子进程树', 'info');
        })
        .catch((e) =>
          showToast(`取消构建失败：${e instanceof Error ? e.message : String(e)}`, 'error'),
        );
    },
    [transport, handleBuildStateChanged, showToast],
  );

  const appContextCallbacks: AppContextMenuCallbacks = useMemo(
    () => ({
      onSelectIntro: handleSelectAppIntro,
      onOpenEmbedded: handleOpenEmbedded,
      onStopEmbedded: (id, name) => {
        void embedHostRef.current?.stopSession(id, name);
      },
      onLaunchApp: handleLaunchAppSimple,
      onFocusApp: (id) => {
        void handleFocusApp(id);
      },
      onGracefulCloseApp: (id) => {
        void handleGracefulCloseApp(id);
      },
      onKillTreeApp: (id) => {
        void handleKillTreeApp(id, null);
      },
      onRestartApp: (id) => {
        void handleRestartApp(id);
      },
      onOpenUrl: (url) => {
        void transport
          .openUrl(url)
          .catch((e) =>
            showToast(`打开页面失败：${e instanceof Error ? e.message : String(e)}`, 'error'),
          );
      },
      onStartBuild: handleStartBuildFromMenu,
      onCancelBuild: handleCancelBuildFromMenu,
      onOpenInExplorer: handleOpenInExplorer,
      onRevealInExplorer: handleRevealInExplorer,
      onOpenInTerminal: handleOpenInTerminal,
      onCopyPath: (path, label) => handleCopyText(path, label ?? '路径'),
      onTogglePin: (id) => {
        void handleTogglePin(id);
      },
      onEditApp: (app) => setEditingApp(app),
      onRedetectApp: (id) => {
        void handleRedetect(id);
      },
      onRemoveApp: (id, name) => {
        void handleRemoveApp(id, name);
      },
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [
      handleSelectAppIntro,
      handleOpenEmbedded,
      handleLaunchAppSimple,
      handleStartBuildFromMenu,
      handleCancelBuildFromMenu,
      handleOpenInExplorer,
      handleRevealInExplorer,
      handleOpenInTerminal,
      handleCopyText,
    ],
  );

  const handleFallbackContextMenu = useCallback((): ContextMenuEntry[] => {
    const items: ContextMenuEntry[] = [];
    const selectedText =
      typeof window !== 'undefined' ? window.getSelection()?.toString().trim() ?? '' : '';

    if (selectedText) {
      items.push(
        {
          kind: 'item',
          id: 'ctx-copy-selection',
          label: '复制选中内容',
          icon: <IconCopy size={13} />,
          shortcut: 'Ctrl+C',
          onSelect: () => handleCopyText(selectedText, '选中内容'),
        },
        { kind: 'separator', id: 'ctx-sep-sel' },
      );
    }

    if (activeApp) {
      items.push(
        {
          kind: 'header',
          id: 'ctx-active-head',
          label: activeApp.name,
          subtitle: activeApp.rootPath || activeApp.entryPath,
        },
        {
          kind: 'item',
          id: 'ctx-active-explorer',
          label: '在资源管理器中打开当前应用',
          icon: <IconFolder size={13} />,
          onSelect: () => handleOpenInExplorer(activeApp.rootPath),
        },
        {
          kind: 'item',
          id: 'ctx-active-terminal',
          label: '在终端中打开当前应用',
          icon: <IconTerminal size={13} />,
          onSelect: () => handleOpenInTerminal(activeApp.rootPath || activeApp.entryPath),
        },
        {
          kind: 'item',
          id: 'ctx-active-copy',
          label: '复制当前应用路径',
          icon: <IconCopy size={13} />,
          onSelect: () => handleCopyText(activeApp.rootPath || activeApp.entryPath, '应用路径'),
        },
        { kind: 'separator', id: 'ctx-sep-nav' },
      );
    }

    items.push(
      {
        kind: 'item',
        id: 'ctx-back',
        label: '后退',
        icon: <IconArrowLeft size={13} />,
        shortcut: 'Alt+←',
        disabled: !canGoBack,
        onSelect: handleGoBack,
      },
      {
        kind: 'item',
        id: 'ctx-forward',
        label: '前进',
        icon: <IconArrowRight size={13} />,
        shortcut: 'Alt+→',
        disabled: !canGoForward,
        onSelect: handleGoForward,
      },
      {
        kind: 'item',
        id: 'ctx-refresh',
        label: '刷新应用与进程状态',
        icon: <IconRefresh size={13} />,
        onSelect: () => {
          void loadBootstrap();
          refreshRuntimeSafe();
        },
      },
      { kind: 'separator', id: 'ctx-sep-tools' },
      {
        kind: 'item',
        id: 'ctx-manage',
        label: '打开应用管理中心',
        icon: <IconManage size={13} />,
        onSelect: handleOpenAppManager,
      },
      {
        kind: 'item',
        id: 'ctx-add',
        label: '添加本地应用...',
        icon: <IconPlus size={13} />,
        onSelect: () => setAddModalOpen(true),
      },
      {
        kind: 'item',
        id: 'ctx-palette',
        label: '打开全局检索',
        icon: <IconSearch size={13} />,
        shortcut: 'Ctrl+K',
        onSelect: () => setPaletteOpen(true),
      },
      {
        kind: 'item',
        id: 'ctx-settings',
        label: '打开设置面板',
        icon: <IconSettings size={13} />,
        shortcut: 'Ctrl+,',
        onSelect: () => {
          setSettingsSection('all');
          setSettingsOpen(true);
        },
      },
    );

    return items;
  }, [
    activeApp,
    canGoBack,
    canGoForward,
    handleCopyText,
    handleGoBack,
    handleGoForward,
    handleOpenAppManager,
    handleOpenInExplorer,
    handleOpenInTerminal,
    loadBootstrap,
    refreshRuntimeSafe,
  ]);

  return (
    <div className="ap-root" data-theme={prefs.theme}>
      <ContextMenuProvider onFallbackContextMenu={handleFallbackContextMenu}>
      <TopBar
        sidebarCollapsed={prefs.sidebarCollapsed}
        activeApp={activeApp}
        activeView={prefs.activeView}
        refreshing={refreshing}
        settingsOpen={settingsOpen}
        showWindowControls={hostBridge.canControlWindow}
        windowMaximized={windowMaximized}
        canGoBack={canGoBack}
        canGoForward={canGoForward}
        onGoBack={handleGoBack}
        onGoForward={handleGoForward}
        onToggleSidebar={() => updatePrefs({ sidebarCollapsed: !prefs.sidebarCollapsed })}
        onSelectView={(v: MainView) => {
          if (v === 'workbench' && !activeApp) {
            handleOpenAppManager();
          } else {
            updatePrefs({ activeView: v });
          }
        }}
        onRefresh={() => {
          void loadBootstrap();
          void transport.refreshRuntimeNow().then(setRuntime).catch(() => {});
        }}
        onOpenAddModal={() => setAddModalOpen(true)}
        onOpenPalette={() => setPaletteOpen(true)}
        onToggleSettings={() => {
          setSettingsSection('all');
          setSettingsOpen((v) => !v);
        }}
        onMinimizeWindow={() => void hostBridge.minimizeWindow()}
        onToggleMaximizeWindow={() =>
          void hostBridge.toggleMaximizeWindow().then(setWindowMaximized)
        }
        onCloseWindow={() => void hostBridge.closeWindow()}
      />

      <div className="ap-body">
        {!prefs.sidebarCollapsed && (
          <AppSidebar
            width={prefs.sidebarWidth}
            apps={registry.apps}
            selectedAppId={activeApp?.id ?? null}
            manageActive={
              prefs.activeView === 'manage' ||
              (prefs.activeView === 'workbench' && !activeApp)
            }
            filter={prefs.sidebarFilter}
            sort={prefs.sidebarSort}
            runtimeByApp={runtimeByApp}
            embeddedAppIds={embeddedAppIdSet}
            freshnessByApp={freshnessByApp}
            buildingAppIds={buildingAppIds}
            batchMode={batchMode}
            batchBuild={batchBuild}
            onStartBuildAll={handleStartBuildAll}
            onCancelBuildAll={handleCancelBuildAll}
            onResizeWidth={(w) => setPrefs((p) => ({ ...p, sidebarWidth: w }))}
            onResizeCommit={(w) => updatePrefs({ sidebarWidth: w })}
            onChangeFilter={(sidebarFilter: SidebarFilter) => updatePrefs({ sidebarFilter })}
            onChangeSort={(sidebarSort: SidebarSort) => updatePrefs({ sidebarSort })}
            onSelectManage={handleOpenAppManager}
            onSelectApp={handleSelectAppSmart}
            onQuickEmbed={handleOpenEmbedded}
            onQuickLaunch={handleLaunchAppSimple}
            onQuickFocus={(id) => void handleFocusApp(id)}
            onQuickClose={(id) => void handleGracefulCloseApp(id)}
            onTogglePin={(id) => void handleTogglePin(id)}
            onRemoveApp={(id, name) => void handleRemoveApp(id, name)}
            onOpenAddModal={() => setAddModalOpen(true)}
            contextMenuCallbacks={appContextCallbacks}
          />
        )}

        <main className="ap-main">
          <>
            <EmbeddedMcpHostView
              ref={embedHostRef}
              targetApp={showingEmbedded ? activeApp : null}
              visible={showingEmbedded}
              themeId={prefs.theme}
              keepaliveLimit={prefs.mcpKeepaliveLimit}
              transport={transport}
              onNotify={showToast}
              onAppUsed={recordAppUsageLocal}
              onEmbeddedIdsChange={setEmbeddedAppIds}
              onEmbeddedStopped={handleEmbeddedStopped}
              onRefreshRuntime={refreshRuntimeSafe}
              onBackToIntro={handleBackToIntro}
              onStartBuild={handleStartBuildFromMenu}
            />

            {(prefs.activeView === 'manage' ||
              (prefs.activeView === 'workbench' && !activeApp)) && (
              <AppManagerView
                apps={registry.apps}
                groups={registry.groups}
                runtimeByApp={runtimeByApp}
                embeddedAppIds={embeddedAppIdSet}
                freshnessByApp={freshnessByApp}
                buildingAppIds={buildingAppIds}
                batchMode={batchMode}
                batchBuild={batchBuild}
                onChangeBatchMode={setBatchMode}
                onStartBuildAll={handleStartBuildAll}
                onCancelBuildAll={handleCancelBuildAll}
                onStartBuildApp={handleStartBuildFromMenu}
                onCancelBuildApp={handleCancelBuildFromMenu}
                onOpenAddModal={() => setAddModalOpen(true)}
                onSelectApp={handleSelectAppSmart}
                onSelectIntro={handleSelectAppIntro}
                    onOpenEmbedded={handleOpenEmbedded}
                    onLaunchApp={handleLaunchAppSimple}
                    onFocusApp={(id) => void handleFocusApp(id)}
                    onEditApp={(app) => setEditingApp(app)}
                    onOpenFolder={(path) => {
                      void transport
                        .openInExplorer(path)
                        .catch((e) =>
                          showToast(
                            `打开目录失败：${e instanceof Error ? e.message : String(e)}`,
                            'error',
                          ),
                        );
                    }}
                    onTogglePin={handleTogglePin}
                    onRedetectApp={handleRedetect}
                    onRedetectAll={handleRedetectAll}
                    onChangeAppGroup={handleChangeAppGroup}
                    onAddGroup={handleAddGroup}
                    onRemoveApp={handleRemoveApp}
                    onRemoveBatch={handleRemoveBatch}
                    contextMenuCallbacks={appContextCallbacks}
                  />
                )}

                {showingWebPreview && activeApp && webPreview && (() => {
                  const prof =
                    activeApp.profiles.find((p) => p.id === activeApp.activeProfileId) ??
                    activeApp.profiles[0] ??
                    null;
                  const links = prof?.links ?? [];
                  const isSvcRunning = Boolean(
                    runtimeByApp[activeApp.id] && runtimeByApp[activeApp.id].totalProcessCount > 0,
                  );
                  return (
                    <div className="ap-embed-stage">
                      <div className="ap-embed-strip">
                        <div className="ap-embed-strip-left">
                          <button
                            type="button"
                            className="ap-btn ap-btn-subtle ap-btn-sm"
                            onClick={() => setWebPreview(null)}
                          >
                            <IconArrowLeft size={12} />
                            <span>应用介绍</span>
                          </button>
                          <strong style={{ fontSize: 12.5 }}>{activeApp.name}</strong>
                          <span className="ap-mono" style={{ fontSize: 11, color: 'var(--fg-muted)' }}>
                            {webPreview.url}
                          </span>
                        </div>
                        <div className="ap-embed-strip-right">
                          {links.map((lnk) => (
                            <button
                              key={`${lnk.label}-${lnk.url}`}
                              type="button"
                              className={`ap-btn ap-btn-sm ${
                                webPreview.url === lnk.url ? 'ap-btn-accent-soft' : 'ap-btn-subtle'
                              }`}
                              onClick={() =>
                                setWebPreview((prev) =>
                                  prev
                                    ? { ...prev, url: lnk.url, reloadNonce: prev.reloadNonce + 1 }
                                    : null,
                                )
                              }
                            >
                              {lnk.label}
                            </button>
                          ))}
                          <button
                            type="button"
                            className="ap-btn ap-btn-sm"
                            onClick={() =>
                              setWebPreview((prev) =>
                                prev ? { ...prev, reloadNonce: prev.reloadNonce + 1 } : null,
                              )
                            }
                          >
                            刷新页面
                          </button>
                          <button
                            type="button"
                            className="ap-btn ap-btn-sm"
                            onClick={() =>
                              void transport
                                .openUrl(webPreview.url)
                                .catch((e) =>
                                  showToast(
                                    `打开浏览器失败：${e instanceof Error ? e.message : String(e)}`,
                                    'error',
                                  ),
                                )
                            }
                          >
                            浏览器打开
                          </button>
                          {isSvcRunning && (
                            <button
                              type="button"
                              className="ap-btn ap-btn-danger ap-btn-sm"
                              onClick={() => {
                                void handleKillTreeApp(activeApp.id, null);
                                setWebPreview(null);
                              }}
                            >
                              停止服务
                            </button>
                          )}
                        </div>
                      </div>
                      <div className="ap-embed-canvas-wrap">
                        <iframe
                          key={`${webPreview.appId}-${webPreview.url}-${webPreview.reloadNonce}`}
                          className="ap-embed-iframe"
                          title={`${activeApp.name} 本地服务预览`}
                          src={webPreview.url}
                        />
                      </div>
                    </div>
                  );
                })()}

                {prefs.activeView === 'workbench' && activeApp && !showingEmbedded && !showingWebPreview && (
                  <CommandCardView
                    app={activeApp}
                    transport={transport}
                    initialFreshness={freshnessByApp[activeApp.id] ?? null}
                    forceLogsNonce={forceLogsNonce}
                    isRunning={Boolean(
                      runtimeByApp[activeApp.id] && runtimeByApp[activeApp.id].instanceCount > 0,
                    )}
                    isEmbeddedActive={embeddedAppIdSet.has(activeApp.id)}
                    onOpenEmbedded={
                      activeApp.kind === 'tauri_mcp'
                        ? () => handleOpenEmbedded(activeApp.id)
                        : undefined
                    }
                    onStopEmbedded={
                      activeApp.kind === 'tauri_mcp' && embeddedAppIdSet.has(activeApp.id)
                        ? () => void embedHostRef.current?.stopSession(activeApp.id, activeApp.name)
                        : undefined
                    }
                    onRestartEmbedded={
                      activeApp.kind === 'tauri_mcp' && embeddedAppIdSet.has(activeApp.id)
                        ? () => {
                            void embedHostRef.current
                              ?.stopSession(activeApp.id, activeApp.name)
                              .then(() => handleOpenEmbedded(activeApp.id));
                          }
                        : undefined
                    }
                    onOpenWebPreview={(url) => handleOpenWebPreview(activeApp.id, url)}
                    onKillTree={() => void handleKillTreeApp(activeApp.id, null)}
                    onEditApp={() => setEditingApp(activeApp)}
                    onRedetect={() => void handleRedetect(activeApp.id)}
                    onRegistryChanged={setRegistry}
                    onAppUsed={recordAppUsageLocal}
                    onFreshnessChanged={handleFreshnessChanged}
                    onBuildStateChanged={handleBuildStateChanged}
                    onBuildFinished={(id, st) => handleBuildFinishedForBatch(id, st)}
                    onNotify={showToast}
                    onOpenMcpGuide={() => setMcpGuideOpen(true)}
                    extraRuntimeSlot={
                      runtimeByApp[activeApp.id] &&
                      runtimeByApp[activeApp.id].totalProcessCount > 0 ? (
                        <section
                          className="ap-card"
                          style={{
                            padding: '11px 16px',
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'space-between',
                            gap: 10,
                            flexWrap: 'wrap',
                          }}
                        >
                          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                            <span className="ap-badge is-ok ap-mono">
                              运行中 · {runtimeByApp[activeApp.id].totalProcessCount} 进程
                            </span>
                            <span className="ap-mono" style={{ fontSize: 12 }}>
                              内存 {formatMemoryMb(runtimeByApp[activeApp.id].totalMemoryBytes)}
                            </span>
                            <span className="ap-mono" style={{ fontSize: 12, color: 'var(--fg-secondary)' }}>
                              CPU {runtimeByApp[activeApp.id].totalCpuPercent.toFixed(1)}%
                            </span>
                            <span className="ap-mono" style={{ fontSize: 11.5, color: 'var(--fg-muted)' }}>
                              时长 {formatUptime(runtimeByApp[activeApp.id].earliestStartedAt)}
                            </span>
                          </div>
                          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                            <button
                              type="button"
                              className="ap-btn ap-btn-sm"
                              onClick={() => void handleFocusApp(activeApp.id)}
                            >
                              唤出窗口
                            </button>
                            <button
                              type="button"
                              className="ap-btn ap-btn-sm"
                              onClick={() => void handleGracefulCloseApp(activeApp.id)}
                            >
                              温和关闭
                            </button>
                            <button
                              type="button"
                              className="ap-btn ap-btn-sm"
                              onClick={() => void handleRestartApp(activeApp.id)}
                            >
                              重启
                            </button>
                            {confirmKillActive ? (
                              <>
                                <button
                                  type="button"
                                  className="ap-btn ap-btn-danger ap-btn-sm"
                                  onClick={() => {
                                    setConfirmKillActive(false);
                                    void handleKillTreeApp(activeApp.id, null);
                                  }}
                                >
                                  确认强杀进程树
                                </button>
                                <button
                                  type="button"
                                  className="ap-btn ap-btn-sm"
                                  onClick={() => setConfirmKillActive(false)}
                                >
                                  取消
                                </button>
                              </>
                            ) : (
                              <button
                                type="button"
                                className="ap-btn ap-btn-danger ap-btn-sm"
                                onClick={() => setConfirmKillActive(true)}
                              >
                                结束进程树
                              </button>
                            )}
                          </div>
                        </section>
                      ) : null
                    }
                  />
                )}
          </>

          {prefs.activeView === 'processes' && (
            <ProcessMonitorView
              apps={registry.apps}
              runtime={runtime}
              onRefresh={() => void transport.refreshRuntimeNow().then(setRuntime).catch(() => {})}
              onSelectApp={handleSelectAppSmart}
              onFocusApp={handleFocusApp}
              onGracefulCloseApp={handleGracefulCloseApp}
              onKillTreeApp={handleKillTreeApp}
              onRestartApp={handleRestartApp}
              onBatchGracefulClose={handleBatchGracefulClose}
              contextMenuCallbacks={appContextCallbacks}
            />
          )}

          {prefs.activeView === 'overview' && (
            <OverviewView
              apps={registry.apps}
              workSets={registry.workSets}
              runtime={runtime}
              runtimeByApp={runtimeByApp}
              embeddedAppIds={embeddedAppIdSet}
              freshnessByApp={freshnessByApp}
              buildingAppIds={buildingAppIds}
              batchMode={batchMode}
              batchBuild={batchBuild}
              onChangeBatchMode={setBatchMode}
              onStartBuildAll={handleStartBuildAll}
              onCancelBuildAll={handleCancelBuildAll}
              onSelectApp={handleSelectAppIntro}
              onOpenEmbedded={handleOpenEmbedded}
              onLaunchApp={handleLaunchAppSimple}
              onFocusApp={(id) => void handleFocusApp(id)}
              onGracefulCloseApp={(id) => void handleGracefulCloseApp(id)}
              onTogglePin={(id) => void handleTogglePin(id)}
              onOpenAddModal={() => setAddModalOpen(true)}
              onCreateWorkSet={() => setWorkSetModalState({ open: true, editing: null })}
              onEditWorkSet={(ws) => setWorkSetModalState({ open: true, editing: ws })}
              onLaunchWorkSet={(id) => void handleLaunchWorkSet(id)}
              onCloseWorkSet={(id) => void handleCloseWorkSet(id)}
              busyWorkSetId={busyWorkSetId}
              contextMenuCallbacks={appContextCallbacks}
            />
          )}
        </main>
      </div>

      <StatusBar
        totalApps={registry.apps.length}
        runningApps={runtime.runningAppCount}
        embeddedApps={Math.max(runtime.embeddedAppCount, embeddedAppIds.length)}
        totalProcesses={runtime.totalProcessCount}
        totalMemoryBytes={runtime.totalMemoryBytes}
        theme={prefs.theme}
        uiZoom={prefs.uiZoom}
        dataDir={dataDir}
        version={appVersion}
        updateStatus={updateStatus}
        dismissedUpdateVersion={prefs.dismissedUpdateVersion}
        onOpenDataDir={dataDir ? () => handleOpenInExplorer(dataDir) : undefined}
        onCopyDataDir={dataDir ? () => handleCopyText(dataDir, '数据目录路径') : undefined}
        onOpenAppearanceSettings={() => {
          setSettingsSection('appearance');
          setSettingsOpen(true);
        }}
        onOpenUpdateDialog={() => {
          setUpdateNoticeOpen(false);
          setUpdateDialogState({ open: true, mode: 'update' });
        }}
        onOpenWhatsNew={handleOpenWhatsNew}
        onOpenUpdateSettings={() => {
          setSettingsSection('updates');
          setSettingsOpen(true);
        }}
        onCheckUpdate={() => void handleCheckUpdateNow()}
        onDownloadUpdate={() => void handleDownloadUpdateNow()}
        onInstallUpdate={() => void handleInstallUpdateNow()}
        onDismissUpdateVersion={handleDismissUpdateVersion}
      />

      {addModalOpen && (
        <AddAppModal
          transport={transport}
          hostBridge={hostBridge}
          groups={registry.groups}
          onClose={() => setAddModalOpen(false)}
          onAddedSingle={handleAddSingle}
          onAddedBatch={handleAddBatch}
        />
      )}

      {editingApp && (
        <EditAppModal
          app={editingApp}
          groups={registry.groups}
          hostBridge={hostBridge}
          onClose={() => setEditingApp(null)}
          onSaveApp={async (updated) => {
            const next = await transport.updateApp(updated);
            setRegistry(next);
            showToast(`已保存「${updated.name}」配置`, 'ok');
          }}
          onRemoveApp={handleRemoveApp}
        />
      )}

      {settingsOpen && (
        <SettingsPanel
          prefs={prefs}
          dataDir={dataDir}
          version={appVersion}
          canZoomUi={hostBridge.canZoomUi}
          initialSection={settingsSection}
          updateStatus={updateStatus}
          updateAuth={updateAuth}
          installingUpdate={installingUpdate}
          onUpdatePrefs={updatePrefs}
          onCheckUpdate={() => void handleCheckUpdateNow()}
          onDownloadUpdate={() => void handleDownloadUpdateNow()}
          onCancelDownloadUpdate={() => void handleCancelDownloadUpdate()}
          onInstallUpdate={() => void handleInstallUpdateNow()}
          onOpenUpdateDialog={() => {
            setUpdateNoticeOpen(false);
            setUpdateDialogState({ open: true, mode: 'update' });
          }}
          onOpenWhatsNew={handleOpenWhatsNew}
          onOpenReleasePage={handleOpenReleasePage}
          onSaveUpdateToken={handleSaveUpdateToken}
          onClearUpdateToken={handleClearUpdateToken}
          onOpenDataDir={() => {
            if (!dataDir) return;
            void transport
              .openInExplorer(dataDir)
              .catch((e) =>
                showToast(`打开数据目录失败：${e instanceof Error ? e.message : String(e)}`, 'error'),
              );
          }}
          onOpenShortcuts={() => setShortcutsOpen(true)}
          onClose={() => setSettingsOpen(false)}
        />
      )}

      <UpdateDialog
        open={updateDialogState.open}
        mode={updateDialogState.mode}
        status={updateStatus}
        currentVersion={appVersion}
        channel={prefs.updateChannel}
        currentChangelog={currentChangelog}
        installing={installingUpdate}
        onDownload={() => void handleDownloadUpdateNow()}
        onCancelDownload={() => void handleCancelDownloadUpdate()}
        onInstall={() => void handleInstallUpdateNow()}
        onOpenReleasePage={handleOpenReleasePage}
        onRevealInstaller={handleRevealInstaller}
        onDismissVersion={handleDismissUpdateVersion}
        onClose={() => setUpdateDialogState((prev) => ({ ...prev, open: false }))}
      />

      <UpdateNoticeToast
        open={updateNoticeOpen && !updateDialogState.open && !settingsOpen}
        status={updateStatus}
        installing={installingUpdate}
        onViewDetails={() => {
          setUpdateNoticeOpen(false);
          setUpdateDialogState({ open: true, mode: 'update' });
        }}
        onPrimaryAction={() => {
          if (updateStatus.state === 'ready') {
            void handleInstallUpdateNow();
          } else {
            setUpdateNoticeOpen(false);
            setUpdateDialogState({ open: true, mode: 'update' });
            void handleDownloadUpdateNow();
          }
        }}
        onDismissVersion={handleDismissUpdateVersion}
        onClose={() => setUpdateNoticeOpen(false)}
      />

      {mcpGuideOpen && activeApp && (
        <McpGuideModal
          app={activeApp}
          onRedetect={() => handleRedetect(activeApp.id)}
          onClose={() => setMcpGuideOpen(false)}
        />
      )}

      {workSetModalState.open && (
        <WorkSetModal
          initial={workSetModalState.editing}
          apps={registry.apps}
          onSave={handleSaveWorkSet}
          onDelete={handleDeleteWorkSet}
          onClose={() => setWorkSetModalState({ open: false, editing: null })}
        />
      )}

      {paletteOpen && (
        <PaletteModal
          apps={registry.apps}
          workSets={registry.workSets}
          runtimeByApp={runtimeByApp}
          embeddedAppIds={embeddedAppIdSet}
          onClose={() => setPaletteOpen(false)}
          onExecute={(item) => {
            if (item.kind === 'app' && item.app) {
              const app = item.app;
              const rt = runtimeByApp[app.id];
              const isEmbedded =
                app.kind === 'tauri_mcp' &&
                (activeEmbeddedAppId === app.id ||
                  embeddedAppIdSet.has(app.id) ||
                  Boolean(rt?.mcpEmbeddedActive));
              if (isEmbedded) {
                handleOpenEmbedded(app.id);
                return;
              }
              const isRunning = Boolean(rt && rt.instanceCount > 0);
              if (isRunning) {
                void handleFocusApp(app.id);
                return;
              }
              handleSelectAppIntro(app.id);
              if (app.kind !== 'tauri_mcp') {
                handleLaunchAppSimple(app.id);
              }
              return;
            }
            if (item.kind === 'workset' && item.workSet) {
              void handleLaunchWorkSet(item.workSet.id);
              return;
            }
            switch (item.commandId) {
              case 'view:manage':
                handleOpenAppManager();
                break;
              case 'view:workbench':
                if (activeApp) {
                  updatePrefs({ activeView: 'workbench' });
                } else {
                  handleOpenAppManager();
                }
                break;
              case 'view:processes':
                updatePrefs({ activeView: 'processes' });
                break;
              case 'view:overview':
                updatePrefs({ activeView: 'overview' });
                break;
              case 'theme:light':
                updatePrefs({ theme: 'light' });
                break;
              case 'theme:dark':
                updatePrefs({ theme: 'dark' });
                break;
              case 'theme:clean_white':
                updatePrefs({ theme: 'clean_white' });
                break;
              case 'action:add':
                setAddModalOpen(true);
                break;
              case 'action:settings':
                setSettingsSection('all');
                setSettingsOpen(true);
                break;
              case 'action:update-settings':
                setSettingsSection('updates');
                setSettingsOpen(true);
                break;
              case 'action:check-update':
                void handleCheckUpdateNow();
                break;
              case 'action:whats-new':
                handleOpenWhatsNew();
                break;
              case 'action:shortcuts':
                setShortcutsOpen(true);
                break;
              case 'action:refresh':
                void loadBootstrap();
                refreshRuntimeSafe();
                break;
              default:
                break;
            }
          }}
        />
      )}

      {shortcutsOpen && <ShortcutsModal onClose={() => setShortcutsOpen(false)} />}

      {toast && (
        <div
          className={`ap-toast ${
            toast.tone === 'error' ? 'is-error' : toast.tone === 'ok' ? 'is-ok' : ''
          }`}
          role="status"
        >
          {toast.text}
        </div>
      )}
      </ContextMenuProvider>
    </div>
  );
};
