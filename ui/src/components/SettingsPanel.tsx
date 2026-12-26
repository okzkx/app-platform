import React, { useEffect, useState } from 'react';
import {
  DEFAULT_PREFERENCES,
  DEFAULT_UI_ZOOM,
  MAX_UI_ZOOM,
  MIN_UI_ZOOM,
  UI_ZOOM_PRESETS,
  UI_ZOOM_STEP,
  clampUiZoom,
  type AppPreferences,
  type ExitProcessPolicy,
  type McpDataDirMode,
  type SidebarSort,
  type ThemeId,
} from '../types';
import { IconFolder, IconSettings, IconX } from './Icons';

export type SettingsSection = 'all' | 'appearance' | 'window' | 'performance' | 'system';

interface SettingsPanelProps {
  prefs: AppPreferences;
  dataDir: string;
  version?: string;
  canZoomUi: boolean;
  initialSection?: SettingsSection;
  onUpdatePrefs: (patch: Partial<AppPreferences>) => void;
  onOpenDataDir?: () => void;
  onOpenShortcuts?: () => void;
  onClose: () => void;
}

const SECTION_TABS: { id: SettingsSection; label: string }[] = [
  { id: 'all', label: '全部' },
  { id: 'appearance', label: '外观与缩放' },
  { id: 'window', label: '窗口与托盘' },
  { id: 'performance', label: '性能与内嵌' },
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
    desc: '素净冷白画布与纯白浮卡',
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
  onUpdatePrefs,
  onOpenDataDir,
  onOpenShortcuts,
  onClose,
}) => {
  const [section, setSection] = useState<SettingsSection>(initialSection);
  const [confirmReset, setConfirmReset] = useState(false);

  useEffect(() => {
    setSection(initialSection);
  }, [initialSection]);

  const safeZoom = clampUiZoom(prefs.uiZoom);
  const zoomPercent = Math.round(safeZoom * 100);
  const show = (target: Exclude<SettingsSection, 'all'>) => section === 'all' || section === target;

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
    });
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
              {tab.label}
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
