import React, { useEffect, useState } from 'react';
import {
  DEFAULT_PREFERENCES,
  DEFAULT_UI_ZOOM,
  DEFAULT_UPDATE_AUTH_STATUS,
  EMPTY_UPDATE_STATUS,
  MAX_UI_ZOOM,
  MIN_UI_ZOOM,
  UI_ZOOM_PRESETS,
  UI_ZOOM_STEP,
  UPDATE_PROXY_PRESETS,
  clampUiZoom,
  formatBytes,
  formatShortTime,
  isValidProxyPrefix,
  type AppPreferences,
  type ExitProcessPolicy,
  type McpDataDirMode,
  type SidebarSort,
  type ThemeId,
  type UpdateAuthStatus,
  type UpdateChannel,
  type UpdateRoute,
  type UpdateStatus,
} from '../types';
import {
  IconCheck,
  IconDownload,
  IconExternal,
  IconFolder,
  IconRefresh,
  IconSettings,
  IconShieldCheck,
  IconSparkles,
  IconX,
} from './Icons';

export type SettingsSection =
  | 'all'
  | 'appearance'
  | 'window'
  | 'performance'
  | 'updates'
  | 'system';

interface SettingsPanelProps {
  prefs: AppPreferences;
  dataDir: string;
  version?: string;
  canZoomUi: boolean;
  initialSection?: SettingsSection;
  updateStatus?: UpdateStatus;
  updateAuth?: UpdateAuthStatus;
  installingUpdate?: boolean;
  onUpdatePrefs: (patch: Partial<AppPreferences>) => void;
  onCheckUpdate?: () => void;
  onDownloadUpdate?: () => void;
  onCancelDownloadUpdate?: () => void;
  onInstallUpdate?: () => void;
  onOpenUpdateDialog?: () => void;
  onOpenWhatsNew?: () => void;
  onOpenReleasePage?: () => void;
  onSaveUpdateToken?: (token: string) => Promise<void>;
  onClearUpdateToken?: () => Promise<void>;
  onOpenDataDir?: () => void;
  onOpenShortcuts?: () => void;
  onClose: () => void;
}

const SECTION_TABS: { id: SettingsSection; label: string }[] = [
  { id: 'all', label: '全部' },
  { id: 'appearance', label: '外观与缩放' },
  { id: 'window', label: '窗口与托盘' },
  { id: 'performance', label: '性能与内嵌' },
  { id: 'updates', label: '应用更新' },
  { id: 'system', label: '数据与快捷' },
];

const THEME_CARDS: {
  id: ThemeId;
  label: string;
  badge?: string;
  desc: string;
  topbar: string;
  canvas: string;
  rail: string;
  card: string;
  border: string;
  accent: string;
  text: string;
}[] = [
  {
    id: 'light',
    label: '暖纸浅色',
    badge: '默认推荐',
    desc: '暖米画布配象牙白浮卡',
    topbar: '#f2eccd',
    canvas: '#f8f4d8',
    rail: '#f4efd2',
    card: '#fcfcf3',
    border: '#ddd6b8',
    accent: '#1b568e',
    text: '#2c2a24',
  },
  {
    id: 'dark',
    label: '深色模式',
    desc: '低眩光炭黑工作台',
    topbar: '#16191f',
    canvas: '#121418',
    rail: '#16191f',
    card: '#1d2129',
    border: '#282d38',
    accent: '#6ea0ff',
    text: '#ebedf2',
  },
  {
    id: 'clean_white',
    label: '浅白模式',
    desc: '清爽浅白配纯白浮卡',
    topbar: '#f0f3f7',
    canvas: '#f8f9fb',
    rail: '#f0f3f7',
    card: '#ffffff',
    border: '#dce1e9',
    accent: '#1f5fa6',
    text: '#1a1d22',
  },
];

const POLL_PRESETS: { ms: number; label: string; hint: string }[] = [
  { ms: 1000, label: '1000 ms', hint: '高频灵敏' },
  { ms: 1500, label: '1500 ms', hint: '推荐均衡' },
  { ms: 3000, label: '3000 ms', hint: '低耗省电' },
];

export const SettingsPanel: React.FC<SettingsPanelProps> = ({
  prefs,
  dataDir,
  version,
  canZoomUi,
  initialSection = 'all',
  updateStatus = EMPTY_UPDATE_STATUS,
  updateAuth = DEFAULT_UPDATE_AUTH_STATUS,
  installingUpdate = false,
  onUpdatePrefs,
  onCheckUpdate,
  onDownloadUpdate,
  onCancelDownloadUpdate,
  onInstallUpdate,
  onOpenUpdateDialog,
  onOpenWhatsNew,
  onOpenReleasePage,
  onSaveUpdateToken,
  onClearUpdateToken,
  onOpenDataDir,
  onOpenShortcuts,
  onClose,
}) => {
  const [section, setSection] = useState<SettingsSection>(initialSection);
  const [confirmReset, setConfirmReset] = useState(false);
  const isPresetProxy = (UPDATE_PROXY_PRESETS as readonly string[]).includes(prefs.updateProxy);
  const [useCustomProxy, setUseCustomProxy] = useState(!isPresetProxy);
  const [proxyDraft, setProxyDraft] = useState(isPresetProxy ? 'https://' : prefs.updateProxy);
  const [proxyError, setProxyError] = useState<string | null>(null);
  const [tokenDraft, setTokenDraft] = useState('');
  const [tokenBusy, setTokenBusy] = useState(false);

  useEffect(() => {
    setSection(initialSection);
  }, [initialSection]);

  useEffect(() => {
    const presetHit = (UPDATE_PROXY_PRESETS as readonly string[]).includes(prefs.updateProxy);
    if (!presetHit) {
      setUseCustomProxy(true);
      setProxyDraft(prefs.updateProxy);
    }
  }, [prefs.updateProxy]);

  const safeZoom = clampUiZoom(prefs.uiZoom);
  const zoomPercent = Math.round(safeZoom * 100);
  const show = (target: Exclude<SettingsSection, 'all'>) => section === 'all' || section === target;

  const hasOfferedUpdate =
    updateStatus.state === 'available' ||
    updateStatus.state === 'downloading' ||
    updateStatus.state === 'ready' ||
    updateStatus.state === 'installing';
  const updateBusy =
    updateStatus.state === 'checking' ||
    updateStatus.state === 'downloading' ||
    updateStatus.state === 'installing' ||
    installingUpdate;
  const downloadPercent =
    updateStatus.total && updateStatus.total > 0
      ? Math.min(100, Math.floor((updateStatus.received / updateStatus.total) * 100))
      : null;

  const updateTitle = (() => {
    const ver = updateStatus.version ? `v${updateStatus.version}` : '';
    switch (updateStatus.state) {
      case 'checking':
        return '正在检查新版本…';
      case 'upToDate':
        return '当前已是最新版本';
      case 'available':
        return `发现新版本 ${ver}`;
      case 'downloading':
        return downloadPercent !== null
          ? `正在下载 ${ver}（${downloadPercent}%）`
          : `正在下载 ${ver}…`;
      case 'ready':
        return `${ver} 已准备就绪`;
      case 'installing':
        return '正在启动安装程序…';
      case 'error':
        return '检查或下载更新失败';
      case 'disabled':
        return '自动更新已禁用';
      default:
        return '检查 GitHub Release 新版本';
    }
  })();

  const updateDetail = (() => {
    const src = updateStatus.source || 'GitHub';
    if (updateStatus.state === 'downloading') {
      return updateStatus.total
        ? `已下载 ${formatBytes(updateStatus.received)} / ${formatBytes(updateStatus.total)} · 来自 ${src}`
        : `已下载 ${formatBytes(updateStatus.received)} · 来自 ${src}`;
    }
    if (updateStatus.state === 'ready') {
      const sizeText = updateStatus.total ? ` · ${formatBytes(updateStatus.total)}` : '';
      return `${updateStatus.verified ? 'SHA-256 校验通过' : '已完成下载'}${sizeText} · 来自 ${src}`;
    }
    if (updateStatus.state === 'available') {
      const sizeText = updateStatus.total ? ` · 安装包约 ${formatBytes(updateStatus.total)}` : '';
      return `来源 ${src}${sizeText}，点击「立即下载」或开启后台自动下载`;
    }
    if (updateStatus.checkedAt) {
      return `上次检查 ${formatShortTime(updateStatus.checkedAt)}${updateStatus.source ? ` · 来自 ${updateStatus.source}` : ''}`;
    }
    return '从 GitHub Releases 自动发现正式版或测试版更新，支持加速代理与断点续传';
  })();

  const handleSaveCustomProxy = () => {
    const trimmed = proxyDraft.trim();
    if (!isValidProxyPrefix(trimmed)) {
      setProxyError('请输入合法的 https:// 代理前缀，且不可包含 ? 或 # 参数');
      return;
    }
    const normalized = trimmed.endsWith('/') ? trimmed : `${trimmed}/`;
    setProxyError(null);
    setProxyDraft(normalized);
    onUpdatePrefs({ updateProxy: normalized });
  };

  const handleSaveToken = async () => {
    if (!onSaveUpdateToken || !tokenDraft.trim()) return;
    setTokenBusy(true);
    try {
      await onSaveUpdateToken(tokenDraft.trim());
      setTokenDraft('');
    } finally {
      setTokenBusy(false);
    }
  };

  const handleClearToken = async () => {
    if (!onClearUpdateToken) return;
    setTokenBusy(true);
    try {
      await onClearUpdateToken();
    } finally {
      setTokenBusy(false);
    }
  };

  const handleResetDefaults = () => {
    onUpdatePrefs({
      theme: DEFAULT_PREFERENCES.theme,
      uiZoom: DEFAULT_PREFERENCES.uiZoom,
      sidebarWidth: DEFAULT_PREFERENCES.sidebarWidth,
      sidebarCollapsed: DEFAULT_PREFERENCES.sidebarCollapsed,
      sidebarSort: DEFAULT_PREFERENCES.sidebarSort,
      exitProcessPolicy: DEFAULT_PREFERENCES.exitProcessPolicy,
      minimizeToTray: DEFAULT_PREFERENCES.minimizeToTray,
      mcpKeepaliveLimit: DEFAULT_PREFERENCES.mcpKeepaliveLimit,
      mcpDataDirMode: DEFAULT_PREFERENCES.mcpDataDirMode,
      pollIntervalMs: DEFAULT_PREFERENCES.pollIntervalMs,
      autoCheckUpdates: DEFAULT_PREFERENCES.autoCheckUpdates,
      autoDownloadUpdates: DEFAULT_PREFERENCES.autoDownloadUpdates,
      updateNotify: DEFAULT_PREFERENCES.updateNotify,
      showWhatsNewAfterUpdate: DEFAULT_PREFERENCES.showWhatsNewAfterUpdate,
      updateChannel: DEFAULT_PREFERENCES.updateChannel,
      updateRoute: DEFAULT_PREFERENCES.updateRoute,
      updateProxy: DEFAULT_PREFERENCES.updateProxy,
    });
    setUseCustomProxy(false);
    setProxyError(null);
    setConfirmReset(false);
  };

  return (
    <div className="ap-settings-backdrop" onClick={onClose}>
      <aside
        className="ap-settings-panel"
        role="dialog"
        aria-modal="true"
        aria-label="设置面板"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="ap-settings-head">
          <div className="ap-settings-title-wrap">
            <span className="ap-settings-title-icon">
              <IconSettings size={14} />
            </span>
            <div>
              <h3>设置面板</h3>
              <p>集中管理外观主题、原生缩放与平台运行偏好，修改即刻生效</p>
            </div>
          </div>
          <button
            type="button"
            className="ap-icon-btn"
            onClick={onClose}
            title="关闭设置面板 (ESC / Ctrl+,)"
            aria-label="关闭设置面板"
          >
            <IconX size={13} />
          </button>
        </div>

        <div className="ap-settings-tabs" role="tablist" aria-label="设置分类">
          {SECTION_TABS.map((tab) => (
            <button
              key={tab.id}
              type="button"
              role="tab"
              aria-selected={section === tab.id}
              className={`ap-settings-tab ${section === tab.id ? 'is-active' : ''}`}
              onClick={() => setSection(tab.id)}
            >
              <span>{tab.label}</span>
              {tab.id === 'updates' && hasOfferedUpdate && (
                <span className="ap-tab-dot" aria-label="有可用更新" />
              )}
            </button>
          ))}
        </div>

        <div className="ap-settings-body ap-scroll-col">
          {show('appearance') && (
            <section className="ap-settings-section" aria-label="外观与缩放">
              <div className="ap-settings-sec-head">
                <h4>外观与缩放</h4>
                <span>左侧工作区与 MCP 内嵌实时同步预览</span>
              </div>

              <div className="ap-settings-card">
                <div className="ap-settings-subhead">
                  <span>界面主题</span>
                  <span className="ap-settings-hint">暖纸 / 深色 / 浅白三套色板</span>
                </div>
                <div className="ap-theme-card-grid" role="radiogroup" aria-label="界面主题">
                  {THEME_CARDS.map((card) => {
                    const active = prefs.theme === card.id;
                    return (
                      <button
                        key={card.id}
                        type="button"
                        role="radio"
                        aria-checked={active}
                        className={`ap-theme-card ${active ? 'is-active' : ''}`}
                        onClick={() => onUpdatePrefs({ theme: card.id })}
                      >
                        <div
                          className="ap-theme-preview"
                          style={{ background: card.canvas, borderColor: card.border }}
                          aria-hidden="true"
                        >
                          <div
                            className="ap-theme-preview-top"
                            style={{ background: card.topbar, borderBottomColor: card.border }}
                          >
                            <span
                              className="ap-theme-preview-dot"
                              style={{ background: card.accent }}
                            />
                            <span
                              className="ap-theme-preview-bar"
                              style={{ background: card.text, opacity: 0.32 }}
                            />
                          </div>
                          <div className="ap-theme-preview-body">
                            <div
                              className="ap-theme-preview-rail"
                              style={{ background: card.rail, borderRightColor: card.border }}
                            >
                              <span
                                className="ap-theme-preview-pill"
                                style={{ background: card.accent, opacity: 0.85 }}
                              />
                              <span
                                className="ap-theme-preview-line"
                                style={{ background: card.border }}
                              />
                            </div>
                            <div className="ap-theme-preview-main">
                              <div
                                className="ap-theme-preview-card"
                                style={{ background: card.card, borderColor: card.border }}
                              >
                                <span
                                  className="ap-theme-preview-textline"
                                  style={{ background: card.text, opacity: 0.72, width: '68%' }}
                                />
                                <span
                                  className="ap-theme-preview-textline"
                                  style={{ background: card.text, opacity: 0.34, width: '90%' }}
                                />
                                <span
                                  className="ap-theme-preview-textline"
                                  style={{ background: card.accent, opacity: 0.82, width: '44%' }}
                                />
                              </div>
                            </div>
                          </div>
                        </div>
                        <div className="ap-theme-card-meta">
                          <strong>{card.label}</strong>
                          <span>{card.desc}</span>
                        </div>
                        {active && <span className="ap-theme-card-check">✓</span>}
                      </button>
                    );
                  })}
                </div>
              </div>

              <div className="ap-settings-card">
                <div className="ap-settings-zoom-head">
                  <div>
                    <div className="ap-settings-label">原生界面缩放</div>
                    <div className="ap-settings-hint">
                      {canZoomUi
                        ? '基于 WebView2 原生缩放，字体锐利无模糊，支持 80%–150%'
                        : '当前为纯浏览器预览模式，打包桌面端后启用原生 WebView 缩放'}
                    </div>
                  </div>
                  <span className={`ap-settings-zoom-badge ap-mono ${zoomPercent !== 100 ? 'is-custom' : ''}`}>
                    {zoomPercent}%
                  </span>
                </div>

                {canZoomUi && (
                  <>
                    <div className="ap-settings-zoom-bar" role="group" aria-label="原生界面缩放步进">
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm"
                        disabled={safeZoom <= MIN_UI_ZOOM}
                        onClick={() => onUpdatePrefs({ uiZoom: clampUiZoom(safeZoom - UI_ZOOM_STEP) })}
                        aria-label="缩小界面"
                      >
                        − 缩小
                      </button>
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm"
                        disabled={safeZoom >= MAX_UI_ZOOM}
                        onClick={() => onUpdatePrefs({ uiZoom: clampUiZoom(safeZoom + UI_ZOOM_STEP) })}
                        aria-label="放大界面"
                      >
                        + 放大
                      </button>
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm ap-btn-subtle"
                        disabled={zoomPercent === 100}
                        onClick={() => onUpdatePrefs({ uiZoom: DEFAULT_UI_ZOOM })}
                        style={{ marginLeft: 'auto' }}
                      >
                        还原 100%
                      </button>
                    </div>

                    <div className="ap-zoom-preset-grid" role="radiogroup" aria-label="缩放预设比例">
                      {UI_ZOOM_PRESETS.map((preset) => {
                        const pct = Math.round(preset * 100);
                        const active = pct === zoomPercent;
                        return (
                          <button
                            key={pct}
                            type="button"
                            role="radio"
                            aria-checked={active}
                            className={`ap-zoom-preset-btn ap-mono ${active ? 'is-active' : ''}`}
                            onClick={() => onUpdatePrefs({ uiZoom: preset })}
                          >
                            {pct}%
                          </button>
                        );
                      })}
                    </div>

                    <div className="ap-settings-hint">
                      快捷操作：<span className="ap-kbd">Ctrl + =</span> 放大、
                      <span className="ap-kbd">Ctrl + -</span> 缩小、
                      <span className="ap-kbd">Ctrl + 0</span> 还原，或按住 Ctrl 滚动滚轮。
                    </div>
                  </>
                )}
              </div>
            </section>
          )}

          {show('window') && (
            <section className="ap-settings-section" aria-label="窗口与托盘">
              <div className="ap-settings-sec-head">
                <h4>窗口、布局与托盘</h4>
                <span>控制左侧应用栏、托盘常驻与安全退出策略</span>
              </div>

              <div className="ap-settings-card">
                <div className="ap-settings-row">
                  <div className="ap-settings-row-text">
                    <div className="ap-settings-label">左侧应用监控栏</div>
                    <div className="ap-settings-hint">
                      当前宽度 <span className="ap-mono">{Math.round(prefs.sidebarWidth)} px</span>，可拖拽分割线或按 Ctrl+B 折叠
                    </div>
                  </div>
                  <div style={{ display: 'inline-flex', gap: 6, flexShrink: 0 }}>
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      onClick={() => onUpdatePrefs({ sidebarCollapsed: !prefs.sidebarCollapsed })}
                    >
                      {prefs.sidebarCollapsed ? '展开侧栏' : '收起侧栏'}
                    </button>
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm ap-btn-subtle"
                      disabled={
                        !prefs.sidebarCollapsed &&
                        Math.round(prefs.sidebarWidth) === DEFAULT_PREFERENCES.sidebarWidth
                      }
                      onClick={() =>
                        onUpdatePrefs({
                          sidebarCollapsed: false,
                          sidebarWidth: DEFAULT_PREFERENCES.sidebarWidth,
                        })
                      }
                    >
                      重置宽度
                    </button>
                  </div>
                </div>

                <div className="ap-settings-divider" />

                <div className="ap-field">
                  <label htmlFor="ap-setting-sidebar-sort">左侧应用默认排序</label>
                  <select
                    id="ap-setting-sidebar-sort"
                    className="ap-select"
                    value={prefs.sidebarSort}
                    onChange={(e) => onUpdatePrefs({ sidebarSort: e.target.value as SidebarSort })}
                  >
                    <option value="recent">最近使用（收藏置顶优先 · 仅真实启动/直显/唤出计入）</option>
                    <option value="running_first">运行优先（收藏置顶优先 + 运行中排最前）</option>
                    <option value="default">默认顺序（收藏置顶优先 + 添加顺序）</option>
                    <option value="name_asc">名称 A-Z（收藏置顶优先）</option>
                    <option value="group">按分组归类（收藏置顶优先）</option>
                  </select>
                </div>

                <div className="ap-settings-divider" />

                <label className="ap-settings-toggle-row">
                  <input
                    type="checkbox"
                    checked={prefs.minimizeToTray}
                    onChange={(e) => onUpdatePrefs({ minimizeToTray: e.target.checked })}
                  />
                  <div>
                    <div className="ap-settings-label">关闭按钮最小化到系统托盘常驻</div>
                    <div className="ap-settings-hint">
                      开启后点右上角关闭键隐入右下角托盘并自动降频，右键托盘图标可一键彻底退出
                    </div>
                  </div>
                </label>

                <div className="ap-settings-divider" />

                <div className="ap-field">
                  <label htmlFor="ap-setting-exit-policy">平台退出时的进程回收策略</label>
                  <select
                    id="ap-setting-exit-policy"
                    className="ap-select"
                    value={prefs.exitProcessPolicy}
                    onChange={(e) =>
                      onUpdatePrefs({ exitProcessPolicy: e.target.value as ExitProcessPolicy })
                    }
                  >
                    <option value="keep_external_stop_managed">
                      保留独立运行应用，仅清理平台托管后台服务（推荐默认）
                    </option>
                    <option value="graceful_close_platform_launched">
                      退出时向平台启动的外部应用发送温和关闭（WM_CLOSE）
                    </option>
                  </select>
                  <span className="ap-settings-hint">
                    任何策略都不会误杀从平台外部打开的软件，也绝不默认强杀丢数据。
                  </span>
                </div>
              </div>
            </section>
          )}

          {show('performance') && (
            <section className="ap-settings-section" aria-label="性能与内嵌">
              <div className="ap-settings-sec-head">
                <h4>监控与 MCP 内嵌性能</h4>
                <span>平衡运行态响应速度与后台内存占用</span>
              </div>

              <div className="ap-settings-card">
                <div className="ap-field">
                  <label htmlFor="ap-setting-poll-interval">进程监控轮询间隔（ms）</label>
                  <div className="ap-poll-preset-row">
                    {POLL_PRESETS.map((preset) => (
                      <button
                        key={preset.ms}
                        type="button"
                        className={`ap-btn ap-btn-sm ${
                          prefs.pollIntervalMs === preset.ms ? 'ap-btn-accent-soft' : ''
                        }`}
                        onClick={() => onUpdatePrefs({ pollIntervalMs: preset.ms })}
                      >
                        <span className="ap-mono">{preset.label}</span>
                        <span style={{ opacity: 0.82 }}>{preset.hint}</span>
                      </button>
                    ))}
                  </div>
                  <input
                    id="ap-setting-poll-interval"
                    type="number"
                    className="ap-input ap-mono"
                    min={800}
                    max={5000}
                    step={250}
                    value={prefs.pollIntervalMs}
                    onChange={(e) =>
                      onUpdatePrefs({
                        pollIntervalMs: Math.max(
                          800,
                          Math.min(5000, Number(e.target.value) || 1500),
                        ),
                      })
                    }
                  />
                  <span className="ap-settings-hint">
                    修改后即时热生效，无需重启；窗口隐藏或失焦时自动降频 3 倍省电。
                  </span>
                </div>

                <div className="ap-settings-divider" />

                <div className="ap-field">
                  <label htmlFor="ap-setting-mcp-data-mode">右侧 MCP 直显数据目录策略</label>
                  <select
                    id="ap-setting-mcp-data-mode"
                    className="ap-select"
                    value={prefs.mcpDataDirMode}
                    onChange={(e) =>
                      onUpdatePrefs({ mcpDataDirMode: e.target.value as McpDataDirMode })
                    }
                  >
                    <option value="share_native">
                      共享应用原生数据目录（推荐默认 · 与独立窗口和 AGY 同步）
                    </option>
                    <option value="isolated_sandbox">
                      按应用独立沙箱隔离（写入 app-platform\mcp-data）
                    </option>
                  </select>
                  <span className="ap-settings-hint">
                    默认对齐 Antigravity 宿主将 {'${PLUGIN_DATA}'} 展开为空，右侧直显与应用独立窗口共享同一份清册与配置；切换后重启已开启的内嵌服务即可生效。
                  </span>
                </div>

                <div className="ap-settings-divider" />

                <div className="ap-settings-row">
                  <div className="ap-settings-row-text">
                    <label htmlFor="ap-setting-mcp-keepalive" className="ap-settings-label">
                      右侧 MCP 内嵌保活上限（LRU）
                    </label>
                    <div className="ap-settings-hint">
                      超出上限时自动回收最久未切换的后台内嵌服务，防止内存无限增长（1–12）
                    </div>
                  </div>
                  <div className="ap-stepper-box">
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      disabled={prefs.mcpKeepaliveLimit <= 1}
                      onClick={() =>
                        onUpdatePrefs({
                          mcpKeepaliveLimit: Math.max(1, prefs.mcpKeepaliveLimit - 1),
                        })
                      }
                      aria-label="减少保活上限"
                    >
                      −
                    </button>
                    <input
                      id="ap-setting-mcp-keepalive"
                      type="number"
                      className="ap-input ap-mono"
                      style={{ width: 56, textAlign: 'center', padding: '4px 6px' }}
                      min={1}
                      max={12}
                      value={prefs.mcpKeepaliveLimit}
                      onChange={(e) =>
                        onUpdatePrefs({
                          mcpKeepaliveLimit: Math.max(
                            1,
                            Math.min(12, Number(e.target.value) || 5),
                          ),
                        })
                      }
                    />
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      disabled={prefs.mcpKeepaliveLimit >= 12}
                      onClick={() =>
                        onUpdatePrefs({
                          mcpKeepaliveLimit: Math.min(12, prefs.mcpKeepaliveLimit + 1),
                        })
                      }
                      aria-label="增加保活上限"
                    >
                      +
                    </button>
                  </div>
                </div>
              </div>
            </section>
          )}

          {show('updates') && (
            <section className="ap-settings-section" aria-label="应用更新">
              <div className="ap-settings-sec-head">
                <h4>应用更新</h4>
                <span>
                  当前 v{version || updateStatus.currentVersion || '0.1.0'} ·{' '}
                  {updateStatus.portable ? '便携运行态' : 'NSIS 安装版'}
                </span>
              </div>

              <div className="ap-settings-card ap-update-status-card">
                <div className="ap-update-status-top">
                  <div className="ap-update-status-main">
                    <div className="ap-update-status-title-row">
                      <span
                        className={`ap-update-status-icon ${
                          updateStatus.state === 'ready'
                            ? 'is-ok'
                            : updateStatus.state === 'error'
                              ? 'is-danger'
                              : hasOfferedUpdate
                                ? 'is-accent'
                                : ''
                        }`}
                      >
                        {updateStatus.state === 'ready' ? (
                          <IconShieldCheck size={15} />
                        ) : updateStatus.state === 'checking' ? (
                          <IconRefresh size={14} className="ap-spin" />
                        ) : updateStatus.state === 'downloading' ? (
                          <IconDownload size={14} />
                        ) : (
                          <IconSparkles size={14} />
                        )}
                      </span>
                      <strong className="ap-update-status-title">{updateTitle}</strong>
                      {updateStatus.verified && updateStatus.state === 'ready' && (
                        <span className="ap-badge is-ok">
                          <IconCheck size={11} />
                          <span>SHA-256 已校验</span>
                        </span>
                      )}
                    </div>
                    <div className="ap-settings-hint">{updateDetail}</div>
                  </div>
                </div>

                {updateStatus.state === 'downloading' && (
                  <div className="ap-update-progress-wrap" aria-label="更新下载进度">
                    <div className="ap-update-progress-track">
                      <div
                        className={`ap-update-progress-fill ${
                          downloadPercent === null ? 'is-indeterminate' : ''
                        }`}
                        style={{
                          width: downloadPercent !== null ? `${downloadPercent}%` : '42%',
                        }}
                      />
                    </div>
                  </div>
                )}

                {updateStatus.error && (
                  <div className="ap-update-error-box" role="alert">
                    {updateStatus.error}
                  </div>
                )}

                <div className="ap-update-actions">
                  {hasOfferedUpdate && onOpenUpdateDialog && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      onClick={onOpenUpdateDialog}
                    >
                      查看更新内容
                    </button>
                  )}

                  {updateStatus.state === 'ready' && onInstallUpdate && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm ap-btn-primary"
                      disabled={installingUpdate}
                      onClick={onInstallUpdate}
                    >
                      {installingUpdate
                        ? '正在启动安装程序…'
                        : updateStatus.portable
                          ? '运行安装包'
                          : '重启并更新'}
                    </button>
                  )}

                  {updateStatus.state === 'available' && onDownloadUpdate && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm ap-btn-primary"
                      onClick={onDownloadUpdate}
                    >
                      <IconDownload size={12} />
                      <span>立即下载</span>
                    </button>
                  )}

                  {updateStatus.state === 'downloading' && onCancelDownloadUpdate && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      onClick={onCancelDownloadUpdate}
                    >
                      暂停下载
                    </button>
                  )}

                  {!hasOfferedUpdate && onCheckUpdate && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      disabled={updateBusy}
                      onClick={onCheckUpdate}
                    >
                      <IconRefresh size={12} className={updateStatus.state === 'checking' ? 'ap-spin' : undefined} />
                      <span>{updateStatus.state === 'error' ? '重试检查' : '检查更新'}</span>
                    </button>
                  )}

                  {onOpenReleasePage && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm ap-btn-subtle"
                      onClick={onOpenReleasePage}
                      style={{ marginLeft: 'auto' }}
                    >
                      <IconExternal size={11} />
                      <span>GitHub 发布页</span>
                    </button>
                  )}
                </div>
              </div>

              <div className="ap-settings-card">
                <label className="ap-settings-toggle-row">
                  <input
                    type="checkbox"
                    checked={prefs.autoCheckUpdates}
                    onChange={(e) => onUpdatePrefs({ autoCheckUpdates: e.target.checked })}
                  />
                  <div>
                    <div className="ap-settings-label">自动检查更新</div>
                    <div className="ap-settings-hint">
                      启动约 45 秒后检查一次，此后每 24 小时检查一次；失败后 6 小时自动重试
                    </div>
                  </div>
                </label>

                <div className="ap-settings-divider" />

                <label className="ap-settings-toggle-row">
                  <input
                    type="checkbox"
                    checked={prefs.autoDownloadUpdates}
                    onChange={(e) => onUpdatePrefs({ autoDownloadUpdates: e.target.checked })}
                  />
                  <div>
                    <div className="ap-settings-label">发现新版本时自动在后台下载</div>
                    <div className="ap-settings-hint">
                      下载中断时自动保留断点，校验 SHA-256 通过后再提示安装，绝不强行打断当前工作
                    </div>
                  </div>
                </label>

                <div className="ap-settings-divider" />

                <label className="ap-settings-toggle-row">
                  <input
                    type="checkbox"
                    checked={prefs.updateNotify}
                    onChange={(e) => onUpdatePrefs({ updateNotify: e.target.checked })}
                  />
                  <div>
                    <div className="ap-settings-label">有新版本时在右下角提醒</div>
                    <div className="ap-settings-hint">
                      每个新版本仅提醒一次；右键状态栏更新标记可选择「此版本不再提醒」
                    </div>
                  </div>
                </label>

                <div className="ap-settings-divider" />

                <div className="ap-settings-row">
                  <label className="ap-settings-toggle-row" style={{ flex: 1 }}>
                    <input
                      type="checkbox"
                      checked={prefs.showWhatsNewAfterUpdate}
                      onChange={(e) =>
                        onUpdatePrefs({ showWhatsNewAfterUpdate: e.target.checked })
                      }
                    />
                    <div>
                      <div className="ap-settings-label">更新后首次打开显示更新内容</div>
                      <div className="ap-settings-hint">
                        升级完成重新打开窗口时展示本版本亮点，每个版本仅弹一次
                      </div>
                    </div>
                  </label>
                  {onOpenWhatsNew && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      onClick={onOpenWhatsNew}
                    >
                      查看本版本更新
                    </button>
                  )}
                </div>

                <div className="ap-settings-divider" />

                <div className="ap-field">
                  <label htmlFor="ap-setting-update-channel">更新通道</label>
                  <select
                    id="ap-setting-update-channel"
                    className="ap-select"
                    value={prefs.updateChannel}
                    onChange={(e) =>
                      onUpdatePrefs({ updateChannel: e.target.value as UpdateChannel })
                    }
                  >
                    <option value="stable">稳定版（推荐 · 仅接收正式发行版本）</option>
                    <option value="beta">测试版（同时接收预发布版本，如 0.2.0-beta.1）</option>
                  </select>
                </div>

                <div className="ap-settings-divider" />

                <div className="ap-field">
                  <label htmlFor="ap-setting-update-route">下载线路</label>
                  <select
                    id="ap-setting-update-route"
                    className="ap-select"
                    value={prefs.updateRoute}
                    onChange={(e) =>
                      onUpdatePrefs({ updateRoute: e.target.value as UpdateRoute })
                    }
                  >
                    <option value="auto">自动（优先 GitHub 直连，失败自动切换加速代理）</option>
                    <option value="direct">仅连接 GitHub 官方线路</option>
                    <option value="proxy">仅使用加速代理</option>
                  </select>
                </div>

                {(prefs.updateRoute === 'auto' || prefs.updateRoute === 'proxy') && (
                  <>
                    <div className="ap-settings-divider" />
                    <div className="ap-field">
                      <label htmlFor="ap-setting-update-proxy">GitHub 加速代理</label>
                      <select
                        id="ap-setting-update-proxy"
                        className="ap-select"
                        value={useCustomProxy ? '__custom__' : prefs.updateProxy}
                        onChange={(e) => {
                          const val = e.target.value;
                          if (val === '__custom__') {
                            setUseCustomProxy(true);
                            setProxyDraft(
                              (UPDATE_PROXY_PRESETS as readonly string[]).includes(prefs.updateProxy)
                                ? 'https://'
                                : prefs.updateProxy,
                            );
                            setProxyError(null);
                          } else {
                            setUseCustomProxy(false);
                            setProxyError(null);
                            onUpdatePrefs({ updateProxy: val });
                          }
                        }}
                      >
                        <option value="https://gh-proxy.com/">gh-proxy.com（默认预设）</option>
                        <option value="https://gh-proxy.org/">gh-proxy.org（备用预设）</option>
                        <option value="__custom__">自定义 HTTPS 代理前缀</option>
                      </select>
                      {useCustomProxy && (
                        <div className="ap-proxy-custom-row">
                          <input
                            type="url"
                            className="ap-input ap-mono"
                            placeholder="https://mirror.example.com/"
                            aria-label="自定义加速代理地址"
                            value={proxyDraft}
                            onChange={(e) => {
                              setProxyDraft(e.target.value);
                              setProxyError(null);
                            }}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter') {
                                e.preventDefault();
                                handleSaveCustomProxy();
                              }
                            }}
                          />
                          <button
                            type="button"
                            className="ap-btn ap-btn-sm"
                            onClick={handleSaveCustomProxy}
                          >
                            保存代理
                          </button>
                        </div>
                      )}
                      {proxyError && <span className="ap-field-error">{proxyError}</span>}
                      <span className="ap-settings-hint">
                        仅接受 https:// 代理前缀；所有安装包下载后均经过严格 SHA-256 校验。
                      </span>
                    </div>
                  </>
                )}

                <div className="ap-settings-divider" />

                <div className="ap-field">
                  <div className="ap-settings-subhead">
                    <label htmlFor="ap-setting-update-token">私有仓库鉴权（可选）</label>
                    <span className={`ap-badge ${updateAuth.hasToken ? 'is-ok' : ''}`}>
                      {updateAuth.source === 'saved'
                        ? '已保存个人令牌'
                        : updateAuth.source === 'env'
                          ? '环境变量已就绪'
                          : updateAuth.source === 'gh_cli'
                            ? '已复用 gh 登录'
                            : '公开直连'}
                    </span>
                  </div>
                  <div className="ap-settings-hint">{updateAuth.hint}</div>
                  {onSaveUpdateToken && (
                    <div className="ap-proxy-custom-row">
                      <input
                        id="ap-setting-update-token"
                        type="password"
                        className="ap-input ap-mono"
                        placeholder="粘贴只读 GitHub Token（仅本机私有目录保存，绝不外泄）"
                        value={tokenDraft}
                        onChange={(e) => setTokenDraft(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            void handleSaveToken();
                          }
                        }}
                      />
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm"
                        disabled={tokenBusy || tokenDraft.trim().length < 8}
                        onClick={() => void handleSaveToken()}
                      >
                        保存令牌
                      </button>
                      {updateAuth.source === 'saved' && onClearUpdateToken && (
                        <button
                          type="button"
                          className="ap-btn ap-btn-sm ap-btn-danger"
                          disabled={tokenBusy}
                          onClick={() => void handleClearToken()}
                        >
                          清除
                        </button>
                      )}
                    </div>
                  )}
                </div>
              </div>
            </section>
          )}

          {show('system') && (
            <section className="ap-settings-section" aria-label="数据与快捷">
              <div className="ap-settings-sec-head">
                <h4>数据目录与快捷工具</h4>
                <span>私有目录零侵入隔离 · 版本 {version ? `v${version}` : 'v0.1.0'}</span>
              </div>

              <div className="ap-settings-card">
                <div className="ap-field">
                  <div className="ap-settings-subhead">
                    <label>私有状态隔离目录</label>
                    {onOpenDataDir && dataDir && (
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm"
                        onClick={onOpenDataDir}
                      >
                        <IconFolder size={12} />
                        <span>打开目录</span>
                      </button>
                    )}
                  </div>
                  <div className="ap-settings-path-box ap-mono">
                    {dataDir || '%LOCALAPPDATA%\\app-platform'}
                  </div>
                  <span className="ap-settings-hint">
                    应用清册、图标缓存与偏好统一存放在此目录，绝不向被聚合源码或软件安装目录写入文件。
                  </span>
                </div>

                <div className="ap-settings-divider" />

                <div className="ap-settings-row">
                  <div className="ap-settings-row-text">
                    <div className="ap-settings-label">快捷键速查表</div>
                    <div className="ap-settings-hint">
                      查看全局检索、视图切换、缩放、历史往返与设置面板全部快捷键
                    </div>
                  </div>
                  {onOpenShortcuts && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      onClick={onOpenShortcuts}
                    >
                      查看 Ctrl+/
                    </button>
                  )}
                </div>

                <div className="ap-settings-divider" />

                <div className="ap-settings-row">
                  <div className="ap-settings-row-text">
                    <div className="ap-settings-label">恢复默认外观与偏好</div>
                    <div className="ap-settings-hint">
                      仅重置主题、缩放、侧栏与监控偏好，绝不删除任何应用清册与工作集
                    </div>
                  </div>
                  {confirmReset ? (
                    <div style={{ display: 'inline-flex', gap: 6, flexShrink: 0 }}>
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm ap-btn-danger"
                        onClick={handleResetDefaults}
                      >
                        确认恢复默认
                      </button>
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm"
                        onClick={() => setConfirmReset(false)}
                      >
                        取消
                      </button>
                    </div>
                  ) : (
                    <button
                      type="button"
                      className="ap-btn ap-btn-sm"
                      onClick={() => setConfirmReset(true)}
                    >
                      恢复默认
                    </button>
                  )}
                </div>
              </div>
            </section>
          )}
        </div>

        <div className="ap-settings-foot">
          <span className="ap-settings-hint">
            所有配置自动原子保存 · <span className="ap-kbd">Ctrl + ,</span> 随时开关
          </span>
          <button type="button" className="ap-btn ap-btn-subtle ap-btn-sm" onClick={onClose}>
            完成 Esc
          </button>
        </div>
      </aside>
    </div>
  );
};
