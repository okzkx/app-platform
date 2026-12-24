import React from 'react';
import { appKindLabel, type AppEntry, type MainView } from '../types';
import {
  IconActivity,
  IconOverview,
  IconPlus,
  IconRefresh,
  IconSearch,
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
  refreshing: boolean;
  settingsOpen?: boolean;
  showWindowControls: boolean;
  windowMaximized: boolean;
  canGoBack?: boolean;
  canGoForward?: boolean;
  onGoBack?: () => void;
  onGoForward?: () => void;
  onToggleSidebar: () => void;
  onSelectView: (view: MainView) => void;
  onRefresh: () => void;
  onOpenAddModal: () => void;
  onOpenPalette?: () => void;
  onToggleSettings?: () => void;
  onMinimizeWindow: () => void;
  onToggleMaximizeWindow: () => void;
  onCloseWindow: () => void;
}

export const TopBar: React.FC<TopBarProps> = ({
  sidebarCollapsed,
  activeApp,
  activeView,
  refreshing,
  settingsOpen = false,
  showWindowControls,
  windowMaximized,
  canGoBack = false,
  canGoForward = false,
  onGoBack,
  onGoForward,
  onToggleSidebar,
  onSelectView,
  onRefresh,
  onOpenAddModal,
  onOpenPalette,
  onToggleSettings,
  onMinimizeWindow,
  onToggleMaximizeWindow,
  onCloseWindow,
}) => {
  const dragOff = showWindowControls ? 'false' : undefined;

  return (
    <header
      className={`ap-topbar ${showWindowControls ? 'has-win-controls' : ''} ${
        activeApp ? 'has-active-app' : ''
      }`}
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
          <div className="ap-nav-btns">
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

        {activeApp ? (
          <>
            <span className="ap-crumb-sep">/</span>
            <div className="ap-active-crumb">
              <span className="ap-active-name" title={activeApp.entryPath}>
                {activeApp.name}
              </span>
              <span className="ap-pill ap-topbar-pill">{appKindLabel(activeApp.kind)}</span>
            </div>
          </>
        ) : (
          (activeView === 'manage' || activeView === 'workbench') && (
            <>
              <span className="ap-crumb-sep">/</span>
              <div className="ap-active-crumb">
                <span className="ap-active-name">应用管理</span>
              </div>
            </>
          )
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
            <span className="ap-topic-tab-label" data-label="应用工作台">
              应用工作台
            </span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeView === 'processes'}
            className={`ap-topic-tab ${activeView === 'processes' ? 'is-active' : ''}`}
            onClick={() => onSelectView('processes')}
          >
            <IconActivity size={13} />
            <span className="ap-topic-tab-label" data-label="运行与进程">
              运行与进程
            </span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeView === 'overview'}
            className={`ap-topic-tab ${activeView === 'overview' ? 'is-active' : ''}`}
            onClick={() => onSelectView('overview')}
          >
            <IconOverview size={13} />
            <span className="ap-topic-tab-label" data-label="应用总览">
              应用总览
            </span>
          </button>
        </div>
      </nav>

      <div className="ap-topbar-right">
        {onOpenPalette && (
          <button
            type="button"
            className="ap-btn ap-btn-subtle"
            onClick={onOpenPalette}
            title="全局秒搜与快捷命令 (Ctrl+K)"
            aria-label="全局检索"
          >
            <IconSearch size={12} />
            <span className="ap-btn-hide-narrow">检索</span>
            <span className="ap-topbar-kbd">Ctrl+K</span>
          </button>
        )}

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

        <button
          type="button"
          className="ap-btn"
          onClick={onOpenAddModal}
          title="添加本地应用或批量扫描文件夹"
        >
          <IconPlus size={12} />
          <span>添加应用</span>
        </button>

        {onToggleSettings && (
          <button
            type="button"
            className={`ap-btn ap-btn-subtle ap-settings-trigger ${settingsOpen ? 'is-active' : ''}`}
            onClick={onToggleSettings}
            title="打开或关闭设置面板（主题、缩放与平台设置 · Ctrl+,）"
            aria-label="设置面板"
            aria-expanded={settingsOpen}
          >
            <IconSettings size={13} />
            <span>设置</span>
          </button>
        )}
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
