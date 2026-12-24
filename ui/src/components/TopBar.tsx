import React, { useEffect, useRef, useState } from 'react';
import {
  DEFAULT_UI_ZOOM,
  MAX_UI_ZOOM,
  MIN_UI_ZOOM,
  UI_ZOOM_PRESETS,
  UI_ZOOM_STEP,
  appKindLabel,
  clampUiZoom,
  type AppEntry,
  type MainView,
  type ThemeId,
} from '../types';
import {
  IconActivity,
  IconOverview,
  IconPlus,
  IconRefresh,
  IconSettings,
  IconSidebar,
  IconWinClose,
  IconWinMaximize,
  IconWinMinimize,
  IconWinRestore,
  IconWorkbench,
} from './Icons';

interface TopBarProps {
  sidebarCollapsed: boolean;
  activeApp: AppEntry | null;
  activeView: MainView;
  themeId: ThemeId;
  uiZoom: number;
  refreshing: boolean;
  showWindowControls: boolean;
  windowMaximized: boolean;
  canZoomUi: boolean;
  canGoBack?: boolean;
  canGoForward?: boolean;
  onGoBack?: () => void;
  onGoForward?: () => void;
  onToggleSidebar: () => void;
  onSelectView: (view: MainView) => void;
  onChangeTheme: (theme: ThemeId) => void;
  onChangeZoom: (zoom: number) => void;
  onRefresh: () => void;
  onOpenAddModal: () => void;
  onOpenPalette?: () => void;
  onOpenSettings?: () => void;
  onMinimizeWindow: () => void;
  onToggleMaximizeWindow: () => void;
  onCloseWindow: () => void;
}

const THEME_OPTIONS: { id: ThemeId; label: string }[] = [
  { id: 'light', label: '暖纸' },
  { id: 'dark', label: '深色' },
  { id: 'warm_beige', label: '羊皮纸' },
];

export const TopBar: React.FC<TopBarProps> = ({
  sidebarCollapsed,
  activeApp,
  activeView,
  themeId,
  uiZoom,
  refreshing,
  showWindowControls,
  windowMaximized,
  canZoomUi,
  canGoBack = false,
  canGoForward = false,
  onGoBack,
  onGoForward,
  onToggleSidebar,
  onSelectView,
  onChangeTheme,
  onChangeZoom,
  onRefresh,
  onOpenAddModal,
  onOpenPalette,
  onOpenSettings,
  onMinimizeWindow,
  onToggleMaximizeWindow,
  onCloseWindow,
}) => {
  const [zoomMenuOpen, setZoomMenuOpen] = useState(false);
  const zoomWrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!zoomMenuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (zoomWrapRef.current && !zoomWrapRef.current.contains(e.target as Node)) {
        setZoomMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setZoomMenuOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [zoomMenuOpen]);

  const safeZoom = clampUiZoom(uiZoom);
  const zoomPercent = Math.round(safeZoom * 100);
  const dragOff = showWindowControls ? 'false' : undefined;

  return (
    <header
      className={`ap-topbar ${showWindowControls ? 'has-win-controls' : ''}`}
      data-tauri-drag-region={showWindowControls ? 'deep' : undefined}
    >
      <div className="ap-topbar-left">
        <button
          type="button"
          className={`ap-icon-btn ${!sidebarCollapsed ? 'is-active' : ''}`}
          onClick={onToggleSidebar}
          title={sidebarCollapsed ? '展开左侧应用栏 (Ctrl+B)' : '收起左侧应用栏 (Ctrl+B)'}
          aria-label="切换左侧应用栏"
        >
          <IconSidebar size={14} />
        </button>

        {onGoBack && onGoForward && (
          <div style={{ display: 'inline-flex', gap: 2 }}>
            <button
              type="button"
              className="ap-icon-btn"
              disabled={!canGoBack}
              onClick={onGoBack}
              title="后退 (Alt+←)"
              aria-label="后退"
            >
              ←
            </button>
            <button
              type="button"
              className="ap-icon-btn"
              disabled={!canGoForward}
              onClick={onGoForward}
              title="前进 (Alt+→)"
              aria-label="前进"
            >
              →
            </button>
          </div>
        )}

        <span className="ap-brand">
          <span className="ap-brand-dot" />
          <span className="ap-brand-text">app-platform</span>
        </span>

        {activeApp && (
          <>
            <span className="ap-crumb-sep">/</span>
            <div className="ap-active-crumb">
              <span className="ap-active-name" title={activeApp.entryPath}>
                {activeApp.name}
              </span>
              <span className="ap-badge is-accent">{appKindLabel(activeApp.kind)}</span>
            </div>
          </>
        )}
      </div>

      <nav className="ap-topbar-center" aria-label="主视图切换">
        <div className="ap-topic-tabs" role="tablist" data-tauri-drag-region={dragOff}>
          <button
            type="button"
            role="tab"
            aria-selected={activeView === 'workbench'}
            className={`ap-topic-tab ${activeView === 'workbench' ? 'is-active' : ''}`}
            onClick={() => onSelectView('workbench')}
          >
            <IconWorkbench size={13} />
            <span>应用工作台</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeView === 'processes'}
            className={`ap-topic-tab ${activeView === 'processes' ? 'is-active' : ''}`}
            onClick={() => onSelectView('processes')}
          >
            <IconActivity size={13} />
            <span>运行与进程</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeView === 'overview'}
            className={`ap-topic-tab ${activeView === 'overview' ? 'is-active' : ''}`}
            onClick={() => onSelectView('overview')}
          >
            <IconOverview size={13} />
            <span>应用总览</span>
          </button>
        </div>
      </nav>

      <div className="ap-topbar-right">
        {onOpenPalette && (
          <button
            type="button"
            className="ap-btn ap-btn-subtle ap-btn-hide-narrow"
            onClick={onOpenPalette}
            title="全局秒搜与快捷命令 (Ctrl+K)"
          >
            <span>检索 Ctrl+K</span>
          </button>
        )}

        {canZoomUi && (
          <div className="ap-zoom-wrap" ref={zoomWrapRef} data-tauri-drag-region={dragOff}>
            <div className="ap-zoom-capsule" role="group" aria-label="原生界面缩放">
              <button
                type="button"
                className="ap-zoom-btn"
                disabled={safeZoom <= MIN_UI_ZOOM}
                onClick={() => onChangeZoom(clampUiZoom(safeZoom - UI_ZOOM_STEP))}
                title="缩小界面 (Ctrl+-)"
                aria-label="缩小界面"
              >
                −
              </button>
              <button
                type="button"
                className={`ap-zoom-val ap-mono ${zoomPercent !== 100 ? 'is-custom' : ''}`}
                onClick={() => setZoomMenuOpen((v) => !v)}
                onDoubleClick={() => {
                  onChangeZoom(DEFAULT_UI_ZOOM);
                  setZoomMenuOpen(false);
                }}
                title="点击选缩放预设，双击或按 Ctrl+0 还原 100%"
                aria-expanded={zoomMenuOpen}
                aria-haspopup="menu"
              >
                {zoomPercent}%
              </button>
              <button
                type="button"
                className="ap-zoom-btn"
                disabled={safeZoom >= MAX_UI_ZOOM}
                onClick={() => onChangeZoom(clampUiZoom(safeZoom + UI_ZOOM_STEP))}
                title="放大界面 (Ctrl+=)"
                aria-label="放大界面"
              >
                +
              </button>
            </div>

            {zoomMenuOpen && (
              <div className="ap-zoom-menu" role="menu" data-tauri-drag-region="false">
                <div className="ap-zoom-menu-head">原生缩放比例</div>
                {UI_ZOOM_PRESETS.map((preset) => {
                  const pct = Math.round(preset * 100);
                  const active = pct === zoomPercent;
                  return (
                    <button
                      key={pct}
                      type="button"
                      role="menuitemradio"
                      aria-checked={active}
                      className={`ap-zoom-opt ap-mono ${active ? 'is-active' : ''}`}
                      onClick={() => {
                        onChangeZoom(preset);
                        setZoomMenuOpen(false);
                      }}
                    >
                      <span>
                        {pct}%{pct === 100 ? ' (默认)' : ''}
                      </span>
                      {active && <span>✓</span>}
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        )}

        <div
          className="ap-theme-switch"
          role="radiogroup"
          aria-label="主题切换"
          data-tauri-drag-region={dragOff}
        >
          {THEME_OPTIONS.map((opt) => (
            <button
              key={opt.id}
              type="button"
              role="radio"
              aria-checked={themeId === opt.id}
              className={`ap-theme-opt ${themeId === opt.id ? 'is-active' : ''}`}
              onClick={() => onChangeTheme(opt.id)}
            >
              {opt.label}
            </button>
          ))}
        </div>

        <button
          type="button"
          className="ap-icon-btn"
          onClick={onRefresh}
          disabled={refreshing}
          title="刷新应用清册与状态"
          aria-label="刷新"
        >
          <IconRefresh size={13} />
        </button>

        {onOpenSettings && (
          <button
            type="button"
            className="ap-icon-btn"
            onClick={onOpenSettings}
            title="平台设置"
            aria-label="平台设置"
          >
            <IconSettings size={13} />
          </button>
        )}

        <button
          type="button"
          className="ap-btn ap-btn-primary"
          onClick={onOpenAddModal}
          title="添加本地应用或批量扫描文件夹"
        >
          <IconPlus size={12} />
          <span>添加应用</span>
        </button>
      </div>

      {showWindowControls && (
        <div
          className="ap-win-controls"
          role="group"
          aria-label="窗口控制"
          data-tauri-drag-region="false"
        >
          <button
            type="button"
            className="ap-win-btn"
            onClick={onMinimizeWindow}
            title="最小化"
            aria-label="最小化窗口"
          >
            <IconWinMinimize size={12} />
          </button>
          <button
            type="button"
            className="ap-win-btn"
            onClick={onToggleMaximizeWindow}
            title={windowMaximized ? '向下还原' : '最大化'}
            aria-label={windowMaximized ? '向下还原窗口' : '最大化窗口'}
          >
            {windowMaximized ? <IconWinRestore size={12} /> : <IconWinMaximize size={12} />}
          </button>
          <button
            type="button"
            className="ap-win-btn is-close"
            onClick={onCloseWindow}
            title="关闭"
            aria-label="关闭窗口"
          >
            <IconWinClose size={12} />
          </button>
        </div>
      )}
    </header>
  );
};
