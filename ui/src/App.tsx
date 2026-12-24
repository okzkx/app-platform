import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AddAppModal } from './components/AddAppModal';
import { AppSidebar } from './components/AppSidebar';
import { IconFolder, IconPlus, IconRefresh } from './components/Icons';
import { StatusBar } from './components/StatusBar';
import { TopBar } from './components/TopBar';
import { defaultHostBridge } from './host/tauriHostBridge';
import type { HostBridge } from './host/types';
import { defaultTransport, type AppPlatformTransport } from './transport';
import {
  DEFAULT_PREFERENCES,
  DEFAULT_UI_ZOOM,
  UI_ZOOM_STEP,
  appKindLabel,
  clampUiZoom,
  type AppPreferences,
  type AppRegistryData,
  type MainView,
  type SidebarFilter,
  type SidebarSort,
  type ThemeId,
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
  const [refreshing, setRefreshing] = useState(false);
  const [windowMaximized, setWindowMaximized] = useState(false);
  const [addModalOpen, setAddModalOpen] = useState(false);
  const [toast, setToast] = useState<ToastState | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const showToast = useCallback((text: string, tone: ToastState['tone'] = 'info') => {
    setToast({ text, tone });
    if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 3400);
  }, []);

  const loadBootstrap = useCallback(async () => {
    setRefreshing(true);
    try {
      const payload = await transport.bootstrap();
      setRegistry(payload.registry);
      setPrefs(payload.preferences);
      setDataDir(payload.dataDir);
      setPrefsLoaded(true);
    } catch (e) {
      showToast(`加载应用清册失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    } finally {
      setRefreshing(false);
    }
  }, [transport, showToast]);

  useEffect(() => {
    void loadBootstrap();
  }, [loadBootstrap]);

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

  // 订阅无边框窗口最大化状态与关闭请求（内部含 disposed 守卫防卸载竞态）
  useEffect(() => {
    const unsubMax = hostBridge.subscribeWindowMaximized((maximized) => {
      setWindowMaximized(maximized);
    });
    const unsubClose = hostBridge.subscribeWindowCloseRequested(() => true);
    return () => {
      unsubMax();
      unsubClose();
    };
  }, [hostBridge]);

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

  // 原生缩放与基础工作台快捷键（Ctrl+= / Ctrl+- / Ctrl+0 / Ctrl+滚轮 / Ctrl+B）
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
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
      if (key.toLowerCase() === 'b') {
        e.preventDefault();
        updatePrefs({ sidebarCollapsed: !prefs.sidebarCollapsed });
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
  }, [hostBridge.canZoomUi, addModalOpen, prefs.uiZoom, prefs.sidebarCollapsed, updatePrefs]);

  const activeApp = useMemo(() => {
    if (registry.apps.length === 0) return null;
    if (prefs.selectedAppId) {
      const found = registry.apps.find((a) => a.id === prefs.selectedAppId);
      if (found) return found;
    }
    return registry.apps[0] ?? null;
  }, [registry.apps, prefs.selectedAppId]);

  const handleAddSingle = async (
    path: string,
    customName: string | null,
    group: string | null,
  ) => {
    const res = await transport.addAppFromPath(path, customName, group);
    setRegistry(res.registry);
    updatePrefs({ selectedAppId: res.app.id, activeView: 'workbench' });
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
    showToast(
      `批量导入完成：新增 ${res.added.length}、更新 ${res.updated.length}${
        res.errors.length > 0 ? `、跳过 ${res.errors.length}` : ''
      }`,
      res.errors.length > 0 ? 'info' : 'ok',
    );
  };

  const handleRemoveApp = async (appId: string, name: string) => {
    try {
      const next = await transport.removeApp(appId);
      setRegistry(next);
      if (prefs.selectedAppId === appId) {
        updatePrefs({ selectedAppId: next.apps[0]?.id ?? null });
      }
      showToast(`已从清册移除「${name}」（原软件文件未做任何删除）`, 'info');
    } catch (e) {
      showToast(`移除失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleTogglePin = async (appId: string) => {
    try {
      const next = await transport.togglePin(appId);
      setRegistry(next);
    } catch (e) {
      showToast(`切换置顶失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const handleRedetect = async (appId: string) => {
    try {
      const res = await transport.redetectApp(appId);
      setRegistry(res.registry);
      showToast(`已重新探测「${res.app.name}」：${appKindLabel(res.app.kind)}`, 'ok');
    } catch (e) {
      showToast(`重新探测失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  return (
    <div className="ap-root" data-theme={prefs.theme}>
      <TopBar
        sidebarCollapsed={prefs.sidebarCollapsed}
        activeApp={activeApp}
        activeView={prefs.activeView}
        themeId={prefs.theme}
        uiZoom={prefs.uiZoom}
        refreshing={refreshing}
        showWindowControls={hostBridge.canControlWindow}
        windowMaximized={windowMaximized}
        canZoomUi={hostBridge.canZoomUi}
        onToggleSidebar={() => updatePrefs({ sidebarCollapsed: !prefs.sidebarCollapsed })}
        onSelectView={(v: MainView) => updatePrefs({ activeView: v })}
        onChangeTheme={(theme: ThemeId) => updatePrefs({ theme })}
        onChangeZoom={(uiZoom: number) => updatePrefs({ uiZoom })}
        onRefresh={() => void loadBootstrap()}
        onOpenAddModal={() => setAddModalOpen(true)}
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
            filter={prefs.sidebarFilter}
            sort={prefs.sidebarSort}
            onResizeWidth={(w) => setPrefs((p) => ({ ...p, sidebarWidth: w }))}
            onResizeCommit={(w) => updatePrefs({ sidebarWidth: w })}
            onChangeFilter={(sidebarFilter: SidebarFilter) => updatePrefs({ sidebarFilter })}
            onChangeSort={(sidebarSort: SidebarSort) => updatePrefs({ sidebarSort })}
            onSelectApp={(id) => updatePrefs({ selectedAppId: id, activeView: 'workbench' })}
            onTogglePin={(id) => void handleTogglePin(id)}
            onRemoveApp={(id, name) => void handleRemoveApp(id, name)}
            onOpenAddModal={() => setAddModalOpen(true)}
          />
        )}

        <main className="ap-main">
          {prefs.activeView === 'workbench' && !activeApp && (
            <section className="ap-empty-hero">
              <h2>欢迎使用 app-platform 本地应用聚合工作台</h2>
              <p>
                把电脑里散落的带源码 EXE 工程、遵循 SEP-1865 MCP App 协议的 Tauri
                工具和普通无源码软件统一收拢到这一个窗口里，一键拉起、右侧直显、运行态实时可控。
              </p>
              <div className="ap-feature-grid">
                <div className="ap-feature-item">
                  <strong>源码 EXE 工程</strong>
                  <span>导入如 F:\okzkx\bevy，自动识别 target\release\ash_renderer.exe。</span>
                </div>
                <div className="ap-feature-item">
                  <strong>Tauri / MCP 直显</strong>
                  <span>识别 mcp_config.json，后续步骤将在右侧像 AGY Global 一样无缝运行。</span>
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
                onClick={() => setAddModalOpen(true)}
              >
                <IconPlus size={13} />
                <span>添加本地应用或批量扫描目录</span>
              </button>
            </section>
          )}

          {prefs.activeView === 'workbench' && activeApp && (
            <div className="ap-scroll-col" style={{ flex: 1, padding: '20px 24px', gap: 14 }}>
              <section className="ap-card" style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
                  <div className="ap-app-icon" style={{ width: 42, height: 42, fontSize: 16 }}>
                    {activeApp.peMeta.iconDataUrl ? (
                      <img src={activeApp.peMeta.iconDataUrl} alt="" style={{ width: 32, height: 32 }} />
                    ) : (
                      <span>{(activeApp.name[0] || 'A').toUpperCase()}</span>
                    )}
                  </div>
                  <div style={{ flex: 1, minWidth: 200 }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                      <h2 style={{ margin: 0, fontSize: 17 }}>{activeApp.name}</h2>
                      <span className="ap-badge is-accent">{appKindLabel(activeApp.kind)}</span>
                      <span className="ap-badge">{activeApp.group}</span>
                      {activeApp.peMeta.fileVersion && (
                        <span className="ap-badge ap-mono">v{activeApp.peMeta.fileVersion}</span>
                      )}
                    </div>
                    <div
                      className="ap-mono"
                      style={{ fontSize: 11.5, color: 'var(--fg-muted)', marginTop: 4, wordBreak: 'break-all' }}
                    >
                      {activeApp.entryPath}
                    </div>
                  </div>
                  <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                    <button
                      type="button"
                      className="ap-btn"
                      onClick={() => void transport.openInExplorer(activeApp.rootPath)}
                    >
                      <IconFolder size={13} />
                      <span>打开目录</span>
                    </button>
                    <button
                      type="button"
                      className="ap-btn"
                      onClick={() => void handleRedetect(activeApp.id)}
                    >
                      <IconRefresh size={13} />
                      <span>重新探测</span>
                    </button>
                  </div>
                </div>

                <div
                  style={{
                    display: 'grid',
                    gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))',
                    gap: 10,
                    paddingTop: 10,
                    borderTop: '1px solid var(--border-subtle)',
                  }}
                >
                  <div>
                    <div style={{ fontSize: 11, color: 'var(--fg-muted)' }}>聚合根目录</div>
                    <div className="ap-mono" style={{ fontSize: 12, wordBreak: 'break-all' }}>
                      {activeApp.rootPath}
                    </div>
                  </div>
                  <div>
                    <div style={{ fontSize: 11, color: 'var(--fg-muted)' }}>候选可执行文件</div>
                    <div className="ap-mono" style={{ fontSize: 12 }}>
                      {activeApp.candidateExes.length} 个
                    </div>
                  </div>
                  {activeApp.peMeta.productName && (
                    <div>
                      <div style={{ fontSize: 11, color: 'var(--fg-muted)' }}>PE 产品信息</div>
                      <div style={{ fontSize: 12 }}>
                        {activeApp.peMeta.productName}
                        {activeApp.peMeta.companyName ? ` · ${activeApp.peMeta.companyName}` : ''}
                      </div>
                    </div>
                  )}
                </div>
              </section>
            </div>
          )}

          {prefs.activeView !== 'workbench' && (
            <section className="ap-empty-hero">
              <h2>
                {prefs.activeView === 'processes' ? '运行与进程总控台' : '应用总览与工作集'}
              </h2>
              <p>
                {prefs.activeView === 'processes'
                  ? '实时跨启动源进程采集、父子进程树展开、窗口置顶唤出与温和关闭能力将在步骤 3 接入此视图。'
                  : '分组卡片网格仪表盘、场景工作集批量启停与 Ctrl+K 秒搜将在步骤 5 完整落地。'}
              </p>
              <button
                type="button"
                className="ap-btn"
                onClick={() => updatePrefs({ activeView: 'workbench' })}
              >
                返回应用工作台
              </button>
            </section>
          )}
        </main>
      </div>

      <StatusBar
        totalApps={registry.apps.length}
        runningApps={0}
        embeddedApps={0}
        uiZoom={prefs.uiZoom}
        dataDir={dataDir}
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
    </div>
  );
};
