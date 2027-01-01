import React from 'react';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { App } from './App';
import type { HostBridge } from './host/types';
import type { AppPlatformTransport } from './transport';
import {
  DEFAULT_PREFERENCES,
  DEFAULT_UPDATE_AUTH_STATUS,
  EMPTY_RUNTIME_OVERVIEW,
  EMPTY_UPDATE_STATUS,
  type AppPreferences,
  type AppRegistryData,
} from './types';

function createMockHarness(
  initialZoom = 1.3,
  initialSelectedAppId: string | null = 'app_bevy',
  initialView: AppPreferences['activeView'] = 'workbench',
) {
  let registry: AppRegistryData = {
    schemaVersion: 1,
    apps: [
      {
        id: 'app_bevy',
        name: 'bevy (ash_renderer)',
        originalName: 'bevy (ash_renderer)',
        kind: 'source_exe',
        rootPath: 'F:\\okzkx\\bevy',
        entryPath: 'F:\\okzkx\\bevy\\target\\release\\ash_renderer.exe',
        candidateExes: ['F:\\okzkx\\bevy\\target\\release\\ash_renderer.exe'],
        profiles: [],
        peMeta: {},
        group: '源码工程',
        tags: [],
        note: '',
        pinned: false,
        addedAt: 1000,
      },
      {
        id: 'app_pm',
        name: 'Projects Mgr',
        originalName: 'Projects Mgr',
        kind: 'tauri_mcp',
        rootPath: 'F:\\okzkx\\projects-mgr',
        entryPath: 'F:\\okzkx\\projects-mgr\\mcp_config.json',
        candidateExes: [],
        profiles: [],
        mcp: {
          configPath: 'F:\\okzkx\\projects-mgr\\mcp_config.json',
          pluginRoot: 'F:\\okzkx\\projects-mgr',
          serverName: 'projects-mgr',
          command: 'projects-mgr-mcp.exe',
          args: [],
          standaloneExe: 'F:\\okzkx\\projects-mgr\\target\\release\\projects-mgr.exe',
        },
        peMeta: {},
        group: '效率插件',
        tags: [],
        note: '',
        pinned: false,
        addedAt: 1200,
      },
      {
        id: 'app_feishu',
        name: 'feishu-claude-app',
        originalName: 'feishu-claude-app',
        kind: 'tauri_source',
        rootPath: 'F:\\okzkx\\feishu-claude-app',
        entryPath: 'F:\\okzkx\\feishu-claude-app\\src-tauri\\target\\release\\feishu-claude-app.exe',
        candidateExes: [],
        profiles: [],
        peMeta: {},
        group: '源码工程',
        tags: [],
        note: '',
        pinned: false,
        addedAt: 1300,
      },
    ],
    groups: ['默认分组', '源码工程', '桌面工具', '效率插件'],
    workSets: [],
  };
  let prefs: AppPreferences = {
    ...DEFAULT_PREFERENCES,
    uiZoom: initialZoom,
    selectedAppId: initialSelectedAppId,
    activeView: initialView,
  };

  const setUiZoom = vi.fn(async (z: number) => z);
  const closeWindow = vi.fn(async () => {});
  const minimizeWindow = vi.fn(async () => {});
  const toggleMaximizeWindow = vi.fn(async () => true);

  const hostBridge: HostBridge = {
    hostKind: 'tauri',
    canPickFiles: true,
    canControlWindow: true,
    canToggleTheme: true,
    canZoomUi: true,
    pickDirectory: vi.fn(async () => null),
    pickExecutable: vi.fn(async () => null),
    setWindowTitle: vi.fn(async () => {}),
    setUiZoom,
    minimizeWindow,
    toggleMaximizeWindow,
    closeWindow,
    forceCloseWindow: vi.fn(async () => {}),
    isWindowMaximized: vi.fn(async () => false),
    subscribeWindowMaximized: vi.fn(() => () => {}),
    subscribeWindowCloseRequested: vi.fn(() => () => {}),
  };

  const transport: AppPlatformTransport = {
    bootstrap: vi.fn(async () => ({
      registry: structuredClone(registry),
      preferences: structuredClone(prefs),
      dataDir: 'C:\\Temp\\ap-test',
      version: '0.1.0',
    })),
    listRegistry: vi.fn(async () => structuredClone(registry)),
    detectPath: vi.fn(async (p: string) => ({
      suggestedName: 'Everything',
      kind: 'desktop_exe' as const,
      rootPath: p,
      entryPath: `${p}\\Everything.exe`,
      candidateExes: [`${p}\\Everything.exe`],
      peMeta: {},
      reason: '自动锁定 Everything.exe',
      alreadyAdded: false,
    })),
    scanParentDir: vi.fn(async () => []),
    addAppFromPath: vi.fn(async (p: string, name?: string | null) => {
      const app = {
        id: 'app_everything',
        name: name || 'Everything',
        originalName: 'Everything',
        kind: 'desktop_exe' as const,
        rootPath: p,
        entryPath: `${p}\\Everything.exe`,
        candidateExes: [`${p}\\Everything.exe`],
        profiles: [],
        peMeta: {},
        group: '桌面工具',
        tags: [],
        note: '',
        pinned: false,
        addedAt: 2000,
      };
      registry = { ...registry, apps: [...registry.apps, app] };
      return { app, updatedExisting: false, registry: structuredClone(registry) };
    }),
    addAppsBatch: vi.fn(async () => ({
      added: [],
      updated: [],
      errors: [],
      registry: structuredClone(registry),
    })),
    updateApp: vi.fn(async (updated) => {
      registry = {
        ...registry,
        apps: registry.apps.map((a) => (a.id === updated.id ? structuredClone(updated) : a)),
      };
      return structuredClone(registry);
    }),
    removeApp: vi.fn(async (id: string) => {
      registry = { ...registry, apps: registry.apps.filter((a) => a.id !== id) };
      return structuredClone(registry);
    }),
    togglePin: vi.fn(async (id: string) => {
      registry = {
        ...registry,
        apps: registry.apps.map((a) => (a.id === id ? { ...a, pinned: !a.pinned } : a)),
      };
      return structuredClone(registry);
    }),
    touchAppOpened: vi.fn(async (id: string) => {
      const now = Math.floor(Date.now() / 1000);
      registry = {
        ...registry,
        apps: registry.apps.map((a) => (a.id === id ? { ...a, lastOpenedAt: now } : a)),
      };
      return structuredClone(registry);
    }),
    addGroup: vi.fn(async (groupName: string) => {
      const clean = groupName.trim();
      if (clean && !registry.groups.includes(clean)) {
        registry = { ...registry, groups: [...registry.groups, clean] };
      }
      return structuredClone(registry);
    }),
    getAppReadme: vi.fn(async (appId: string) => ({
      found: true,
      fileName: 'README.md',
      filePath: `F:\\okzkx\\${appId}\\README.md`,
      content: `# ${appId}\n\n这是从 README.md 渲染的应用介绍内容。`,
      truncated: false,
      modifiedAt: 1766500000,
      isPlainText: false,
    })),
    readAppReadmeAsset: vi.fn(async () => ({
      found: false,
      mime: '',
      dataUrl: '',
    })),
    redetectApp: vi.fn(async () => ({
      app: registry.apps[0],
      updatedExisting: true,
      registry: structuredClone(registry),
    })),
    getPreferences: vi.fn(async () => structuredClone(prefs)),
    savePreferences: vi.fn(async (next: AppPreferences) => {
      prefs = structuredClone(next);
      return structuredClone(prefs);
    }),
    openInExplorer: vi.fn(async () => {}),
    revealInExplorer: vi.fn(async () => {}),
    openInTerminal: vi.fn(async () => {}),
    openUrl: vi.fn(async () => {}),
    checkUrlReady: vi.fn(async (url: string) => ({
      url,
      ready: false,
      statusCode: null,
      latencyMs: 1,
      error: null,
    })),
    launchApp: vi.fn(async (appId: string) => ({
      pid: 4321,
      appId,
      profileId: 'default',
      profileName: '默认启动',
      exePath: 'mock.exe',
      startedAt: 1000,
    })),
    getAppLogs: vi.fn(async (appId: string) => ({
      appId,
      lines: [],
      totalBuffered: 0,
      latestSeq: 0,
    })),
    clearAppLogs: vi.fn(async () => {}),
    saveLaunchProfile: vi.fn(async () => structuredClone(registry)),
    deleteLaunchProfile: vi.fn(async () => structuredClone(registry)),
    setActiveProfile: vi.fn(async () => structuredClone(registry)),
    discoverAppTargets: vi.fn(async () => []),
    checkAppFreshness: vi.fn(async () => ({
      exeExists: true,
      sourceIsNewer: false,
      hint: '当前 Release 构建已是最新版本，可直接启动或右侧直显。',
      status: 'up_to_date' as const,
      isSourceProject: true,
      projectTech: 'Rust / Cargo',
      releaseExists: true,
      hasDebugOnly: false,
      versionMismatch: false,
      gitDirty: false,
      artifacts: [],
    })),
    checkAllFreshness: vi.fn(async () => ({})),
    refreshAppAfterBuild: vi.fn(async (appId: string) => {
      const target = registry.apps.find((a) => a.id === appId) ?? registry.apps[0];
      return {
        app: structuredClone(target),
        registry: structuredClone(registry),
        freshness: {
          exeExists: true,
          sourceIsNewer: false,
          hint: '当前 Release 构建已是最新版本，可直接启动或右侧直显。',
          status: 'up_to_date' as const,
          isSourceProject: true,
          projectTech: 'Tauri v2 + MCP',
          releaseExists: true,
          hasDebugOnly: false,
          versionMismatch: false,
          gitDirty: false,
          artifacts: [],
        },
        targets: [],
      };
    }),
    startBuild: vi.fn(async (appId: string) => ({
      appId,
      state: 'running' as const,
      commandDisplay: 'cargo build --release',
      message: '构建中',
    })),
    cancelBuild: vi.fn(async (appId: string) => ({
      appId,
      state: 'cancelled' as const,
      commandDisplay: 'cargo build --release',
      message: '已取消',
    })),
    getBuildStatus: vi.fn(async (appId: string) => ({
      appId,
      state: 'idle' as const,
      commandDisplay: '',
      message: '',
    })),
    getRuntimeSnapshot: vi.fn(async () => structuredClone(EMPTY_RUNTIME_OVERVIEW)),
    refreshRuntimeNow: vi.fn(async () => structuredClone(EMPTY_RUNTIME_OVERVIEW)),
    focusAppWindow: vi.fn(async (appId: string) => ({
      ok: true,
      appId,
      affectedPids: [],
      action: 'focus',
      message: '已唤出',
    })),
    gracefulCloseApp: vi.fn(async (appId: string) => ({
      ok: true,
      appId,
      affectedPids: [],
      action: 'graceful_close',
      message: '已温和关闭',
    })),
    killAppProcessTree: vi.fn(async (appId: string) => ({
      ok: true,
      appId,
      affectedPids: [],
      action: 'kill_tree',
      message: '已强杀进程树',
    })),
    restartApp: vi.fn(async (appId: string) => ({
      ok: true,
      appId,
      affectedPids: [],
      action: 'restart',
      message: '已重启',
    })),
    gracefulCloseBatch: vi.fn(async () => []),
    mcpEnsureStarted: vi.fn(async (appId: string) => ({
      appId,
      serverName: 'mock-mcp',
      pid: 7777,
      alive: true,
      uiResourceUri: 'ui://mock/app.html',
      html: '<!doctype html><html><body>MOCK_EMBED</body></html>',
    })),
    mcpRestart: vi.fn(async (appId: string) => ({
      appId,
      serverName: 'mock-mcp',
      pid: 7778,
      alive: true,
      uiResourceUri: 'ui://mock/app.html',
      html: '<!doctype html><html><body>MOCK_EMBED</body></html>',
    })),
    mcpStop: vi.fn(async () => {}),
    mcpCallTool: vi.fn(async () => ({ structuredContent: { data: {} } })),
    mcpReadResource: vi.fn(async () => ({ contents: [] })),
    mcpListSessions: vi.fn(async () => []),
    upsertWorkSet: vi.fn(async (ws) => {
      registry = { ...registry, workSets: [...registry.workSets.filter((w) => w.id !== ws.id), ws] };
      return structuredClone(registry);
    }),
    removeWorkSet: vi.fn(async (id: string) => {
      registry = { ...registry, workSets: registry.workSets.filter((w) => w.id !== id) };
      return structuredClone(registry);
    }),
    launchWorkSet: vi.fn(async (id: string) => ({
      workSetId: id,
      workSetName: '研发联调',
      launchedIds: ['app_bevy'],
      embeddedReadyIds: [],
      skippedRunningIds: [],
      errors: [],
      message: '工作集已启动',
    })),
    gracefulCloseWorkSet: vi.fn(async () => []),
    updateGetStatus: vi.fn(async () => structuredClone(EMPTY_UPDATE_STATUS)),
    updateCheckNow: vi.fn(async () => structuredClone(EMPTY_UPDATE_STATUS)),
    updateDownloadNow: vi.fn(async () => structuredClone(EMPTY_UPDATE_STATUS)),
    updateCancelDownload: vi.fn(async () => structuredClone(EMPTY_UPDATE_STATUS)),
    updateInstallNow: vi.fn(async () => ({
      started: false,
      cancelled: false,
      shouldExit: false,
      message: '',
    })),
    updateOpenReleasePage: vi.fn(async () => {}),
    updateRevealInstaller: vi.fn(async () => {}),
    updateDismissVersion: vi.fn(async (ver?: string | null) => {
      prefs = { ...prefs, dismissedUpdateVersion: ver ?? null };
      return structuredClone(prefs);
    }),
    updateGetAuthStatus: vi.fn(async () => structuredClone(DEFAULT_UPDATE_AUTH_STATUS)),
    updateSaveToken: vi.fn(async () => ({
      hasToken: true,
      source: 'saved' as const,
      hint: '已保存个人访问令牌',
    })),
    updateClearToken: vi.fn(async () => structuredClone(DEFAULT_UPDATE_AUTH_STATUS)),
    updateGetChangelog: vi.fn(async () => []),
    subscribeRuntimeSnapshot: vi.fn(() => () => {}),
    subscribeLogLines: vi.fn(() => () => {}),
    subscribeUpdateStatus: vi.fn(() => () => {}),
    subscribeOpenUpdateDialog: vi.fn(() => () => {}),
    subscribeEvent: vi.fn(() => () => {}),
  };

  return { transport, hostBridge, setUiZoom, closeWindow };
}

describe('App workbench shell', () => {
  it('avoids initial 1.0 zoom flicker and restores persisted 1.3 zoom', async () => {
    const { transport, hostBridge, setUiZoom } = createMockHarness(1.3);
    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByText('缩放 130%')).toBeInTheDocument();
      // 确认未在 prefsLoaded 前用默认 1.0 调用 setUiZoom 造成闪烁
      expect(setUiZoom).toHaveBeenCalledWith(1.3);
    });

    expect(setUiZoom).not.toHaveBeenCalledWith(1.0);

    // 确认顶栏已减负且遵循 projects-mgr 暖纸轻卡原则：无主题/缩放堆积，无实心深蓝添加按钮
    expect(screen.queryByRole('radiogroup', { name: '主题切换' })).not.toBeInTheDocument();
    expect(screen.queryByRole('group', { name: '原生界面缩放' })).not.toBeInTheDocument();
    const topAddBtn = screen.getByRole('button', { name: /添加应用/ });
    expect(topAddBtn).not.toHaveClass('ap-btn-primary');
    expect(screen.getByText('监控应用')).toBeInTheDocument();
  });

  it('switches themes and zoom inside dedicated SettingsPanel, controls window buttons, and adds an app', async () => {
    const { transport, hostBridge, setUiZoom, closeWindow } = createMockHarness(1.0);
    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getAllByText('bevy (ash_renderer)').length).toBeGreaterThan(0);
    });

    // 打开右侧独立设置面板并核验三套主题（暖纸浅色 / 深色模式 / 浅白模式）切换与 120% 缩放
    fireEvent.click(screen.getByRole('button', { name: '设置面板' }));
    expect(screen.getByRole('dialog', { name: '设置面板' })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /暖纸浅色/ })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /浅白模式/ })).toBeInTheDocument();

    fireEvent.click(screen.getByRole('radio', { name: /浅白模式/ }));
    expect(document.documentElement.dataset.theme).toBe('clean_white');
    expect(screen.getByText('主题: 浅白模式')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('radio', { name: /深色模式/ }));
    expect(document.documentElement.dataset.theme).toBe('dark');

    fireEvent.click(screen.getByRole('radio', { name: '120%' }));
    await waitFor(() => {
      expect(setUiZoom).toHaveBeenCalledWith(1.2);
      expect(screen.getByText('缩放 120%')).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: '放大界面' }));
    await waitFor(() => {
      expect(setUiZoom).toHaveBeenCalledWith(1.3);
    });

    fireEvent.click(screen.getByRole('button', { name: '还原 100%' }));
    await waitFor(() => {
      expect(setUiZoom).toHaveBeenCalledWith(1.0);
    });

    // 关闭设置面板
    fireEvent.click(screen.getByRole('button', { name: '关闭设置面板' }));
    expect(screen.queryByRole('dialog', { name: '设置面板' })).not.toBeInTheDocument();

    // 打开添加弹窗并添加一个普通桌面软件
    fireEvent.click(screen.getByRole('button', { name: /添加应用/ }));
    const input = screen.getByPlaceholderText(/F:\\okzkx\\bevy/);
    fireEvent.change(input, { target: { value: 'C:\\Program Files\\Everything' } });
    fireEvent.click(screen.getByRole('button', { name: '确认添加到清册' }));

    await waitFor(() => {
      expect(screen.getAllByText('Everything').length).toBeGreaterThan(0);
    });

    // 触发贴边关闭按钮
    fireEvent.click(screen.getByRole('button', { name: '关闭窗口' }));
    expect(closeWindow).toHaveBeenCalledTimes(1);
  });

  it('launches from CommandCardView and switches to realtime logs tab', async () => {
    const { transport, hostBridge } = createMockHarness(1.0);
    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByRole('button', { name: /一键启动/ })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: /一键启动/ }));
    await waitFor(() => {
      expect(transport.launchApp).toHaveBeenCalledWith('app_bevy', null);
    });

    fireEvent.click(screen.getByRole('tab', { name: /实时输出日志/ }));
    expect(screen.getByLabelText('过滤日志关键词')).toBeInTheDocument();
  });

  it('switches to ProcessMonitorView and manages platform settings via SettingsPanel and shortcuts', async () => {
    const { transport, hostBridge } = createMockHarness(1.0);
    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByRole('tab', { name: /运行与进程/ })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('tab', { name: /运行与进程/ }));
    expect(screen.getByText('运行与进程总控台')).toBeInTheDocument();

    // 通过 Ctrl+, 打开设置面板并核验退出策略、轮询预设、打开目录与安全恢复默认
    fireEvent.keyDown(window, { key: ',', ctrlKey: true });
    expect(screen.getByRole('dialog', { name: '设置面板' })).toBeInTheDocument();
    expect(screen.getByText('平台退出时的进程回收策略')).toBeInTheDocument();

    // 切换到「性能与内嵌」分类并点选 3000 ms 省电档位
    fireEvent.click(screen.getByRole('tab', { name: '性能与内嵌' }));
    fireEvent.click(screen.getByRole('button', { name: /3000 ms/ }));
    expect(transport.savePreferences).toHaveBeenLastCalledWith(
      expect.objectContaining({ pollIntervalMs: 3000 }),
    );

    // 切换到「数据与快捷」分类，验证打开私有目录与二次确认恢复默认
    fireEvent.click(screen.getByRole('tab', { name: '数据与快捷' }));
    fireEvent.click(screen.getByRole('button', { name: /打开目录/ }));
    expect(transport.openInExplorer).toHaveBeenCalledWith('C:\\Temp\\ap-test');

    fireEvent.click(screen.getByRole('button', { name: '恢复默认' }));
    fireEvent.click(screen.getByRole('button', { name: '确认恢复默认' }));
    expect(transport.savePreferences).toHaveBeenLastCalledWith(
      expect.objectContaining({ theme: 'light', uiZoom: 1.0, pollIntervalMs: 1500 }),
    );

    // 按 ESC 关闭设置面板，再点底栏外观与缩放按钮直达「外观与缩放」分类
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog', { name: '设置面板' })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: '外观与缩放设置' }));
    expect(screen.getByRole('dialog', { name: '设置面板' })).toBeInTheDocument();
    expect(screen.getByRole('tab', { name: '外观与缩放' })).toHaveAttribute('aria-selected', 'true');
  });

  it('shows README intro on selecting tauri_mcp app without auto-launching MCP, and mounts iframe only via explicit button', async () => {
    const { transport, hostBridge } = createMockHarness(1.0);
    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByText('Projects Mgr')).toBeInTheDocument();
    });

    // 点击 MCP 应用列表项时只展示 README 应用介绍，绝不自动拉起 MCP 服务
    fireEvent.click(screen.getByText('Projects Mgr'));
    await waitFor(() => {
      expect(transport.getAppReadme).toHaveBeenCalledWith('app_pm');
      expect(screen.getByText(/这是从 README.md 渲染的应用介绍内容/)).toBeInTheDocument();
    });
    expect(transport.mcpEnsureStarted).not.toHaveBeenCalled();
    expect(screen.queryByTitle('Projects Mgr (SEP-1865 MCP App)')).not.toBeInTheDocument();

    // 只有点击专门的「右侧直显」按钮时才启动 MCP 服务并挂载右侧画布
    fireEvent.click(screen.getByRole('button', { name: '右侧直显' }));
    await waitFor(() => {
      expect(transport.mcpEnsureStarted).toHaveBeenCalledWith('app_pm');
      expect(screen.getByTitle('Projects Mgr (SEP-1865 MCP App)')).toBeInTheDocument();
    });

    // 点顶沿「应用介绍」返回按钮可切回介绍页，同时 iframe 仍在 DOM 保活不卸载
    fireEvent.click(screen.getByRole('button', { name: '应用介绍' }));
    await waitFor(() => {
      expect(screen.getByRole('button', { name: '进入右侧直显' })).toBeInTheDocument();
    });
    expect(screen.getByTitle('Projects Mgr (SEP-1865 MCP App)')).toBeInTheDocument();
    expect(transport.mcpEnsureStarted).toHaveBeenCalledTimes(1);

    // 切回普通源码应用时 iframe 仍保活留在 DOM 中，不触发重复启动
    fireEvent.click(screen.getByText('bevy (ash_renderer)'));
    await waitFor(() => {
      expect(screen.getByRole('button', { name: /一键启动/ })).toBeInTheDocument();
    });
    expect(screen.getByTitle('Projects Mgr (SEP-1865 MCP App)')).toBeInTheDocument();
    expect(transport.mcpEnsureStarted).toHaveBeenCalledTimes(1);

    // 再次点击左侧已右侧直显保活中的 Projects Mgr，直接进入右侧直显画布而不跳回介绍页
    const sidebar = screen.getByLabelText('已聚合应用栏');
    fireEvent.click(within(sidebar).getByText('Projects Mgr'));
    await waitFor(() => {
      expect(screen.getByLabelText('右侧 MCP 原生内嵌画布')).toHaveStyle({ display: 'flex' });
    });
    expect(screen.queryByRole('button', { name: '进入右侧直显' })).not.toBeInTheDocument();
    expect(transport.mcpEnsureStarted).toHaveBeenCalledTimes(1);

    // 停止释内存后回到未打开态，再次点击左侧栏恢复打开介绍与启动页
    fireEvent.click(screen.getByRole('button', { name: /停止释内存/ }));
    await waitFor(() => {
      expect(transport.mcpStop).toHaveBeenCalledWith('app_pm');
      expect(screen.getByRole('button', { name: '右侧直显' })).toBeInTheDocument();
    });
    fireEvent.click(within(sidebar).getByText('bevy (ash_renderer)'));
    await waitFor(() => {
      expect(screen.getByRole('button', { name: /一键启动/ })).toBeInTheDocument();
    });
    fireEvent.click(within(sidebar).getByText('Projects Mgr'));
    await waitFor(() => {
      expect(screen.getByRole('button', { name: '右侧直显' })).toBeInTheDocument();
    });
    expect(transport.mcpEnsureStarted).toHaveBeenCalledTimes(1);
  });

  it('focuses already-running external apps directly without jumping to intro page, and preserves embedded view in history navigation', async () => {
    const { transport, hostBridge } = createMockHarness(1.0, 'app_pm', 'workbench');
    vi.mocked(transport.refreshRuntimeNow).mockResolvedValue({
      ...EMPTY_RUNTIME_OVERVIEW,
      runningAppCount: 1,
      totalProcessCount: 1,
      apps: [
        {
          appId: 'app_bevy',
          status: 'running',
          instanceCount: 1,
          totalProcessCount: 1,
          totalMemoryBytes: 64 * 1024 * 1024,
          totalCpuPercent: 1.5,
          hasPlatformInstance: true,
          hasExternalInstance: false,
          mcpEmbeddedActive: false,
          earliestStartedAt: 1000,
          primaryWindowTitle: 'Ash Renderer',
          roots: [],
        },
      ],
    });

    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByRole('button', { name: '右侧直显' })).toBeInTheDocument();
    });

    // 先把 Projects Mgr 打开为右侧直显
    fireEvent.click(screen.getByRole('button', { name: '右侧直显' }));
    await waitFor(() => {
      expect(screen.getByLabelText('右侧 MCP 原生内嵌画布')).toHaveStyle({ display: 'flex' });
    });

    // 点击左侧已经在运行中的外部应用 bevy：直接唤出其原生窗口，不跳去 bevy 介绍页，右侧继续保持 Projects Mgr 直显画布
    const sidebar = screen.getByLabelText('已聚合应用栏');
    fireEvent.click(within(sidebar).getByText('bevy (ash_renderer)'));
    await waitFor(() => {
      expect(transport.focusAppWindow).toHaveBeenCalledWith('app_bevy');
    });
    expect(screen.getByLabelText('右侧 MCP 原生内嵌画布')).toHaveStyle({ display: 'flex' });
    expect(screen.queryByRole('button', { name: /一键启动/ })).not.toBeInTheDocument();

    // 切到未运行的 feishu-claude-app，再按 Alt+← 历史后退，应直接回到刚才的 Projects Mgr 右侧直显画布而非介绍页
    fireEvent.click(within(sidebar).getByText('feishu-claude-app'));
    await waitFor(() => {
      expect(screen.getByRole('button', { name: '查看 MCP 接入指南' })).toBeInTheDocument();
    });
    fireEvent.keyDown(window, { key: 'ArrowLeft', altKey: true });
    await waitFor(() => {
      expect(screen.getByLabelText('右侧 MCP 原生内嵌画布')).toHaveStyle({ display: 'flex' });
    });
    expect(screen.queryByRole('button', { name: '进入右侧直显' })).not.toBeInTheDocument();

    // Ctrl+K 搜索并回车选中已直显的 Projects Mgr（先退回应用管理再测），应直接进入直显而非介绍页
    fireEvent.click(screen.getByRole('button', { name: /应用管理/ }));
    await waitFor(() => {
      expect(screen.getByLabelText('应用管理中心')).toBeInTheDocument();
    });
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const paletteInput = screen.getByLabelText('全局检索输入框');
    fireEvent.change(paletteInput, { target: { value: 'Projects' } });
    fireEvent.keyDown(paletteInput, { key: 'Enter' });
    await waitFor(() => {
      expect(screen.getByLabelText('右侧 MCP 原生内嵌画布')).toHaveStyle({ display: 'flex' });
    });
  });

  it('opens MCP guide modal on tauri_source app and triggers redetect', async () => {
    const { transport, hostBridge } = createMockHarness(1.0);
    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByText('feishu-claude-app')).toBeInTheDocument();
    });

    fireEvent.click(screen.getByText('feishu-claude-app'));
    await waitFor(() => {
      expect(screen.getByRole('button', { name: '查看 MCP 接入指南' })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: '查看 MCP 接入指南' }));
    expect(screen.getByText(/接入 SEP-1865 MCP 右侧直显/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /已改造？立即重新检测/ }));
    await waitFor(() => {
      expect(transport.redetectApp).toHaveBeenCalledWith('app_feishu');
    });
  });

  it('opens OverviewView, Ctrl+K palette, Ctrl+/ shortcuts modal, and navigates history with Alt+Arrows', async () => {
    const { transport, hostBridge } = createMockHarness(1.0);
    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByRole('tab', { name: /应用总览/ })).toBeInTheDocument();
    });

    // 切到应用总览并检验 KPI 与工作集入口
    fireEvent.click(screen.getByRole('tab', { name: /应用总览/ }));
    expect(screen.getByText('应用分组总览')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /新建工作集/ })).toBeInTheDocument();

    // Alt+← 返回先前的工作台视图
    fireEvent.keyDown(window, { key: 'ArrowLeft', altKey: true });
    await waitFor(() => {
      expect(screen.getByRole('button', { name: /一键启动/ })).toBeInTheDocument();
    });

    // Ctrl+K 打开全局秒搜面板并切换深色主题
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const paletteInput = screen.getByLabelText('全局检索输入框');
    fireEvent.change(paletteInput, { target: { value: '深色' } });
    fireEvent.keyDown(paletteInput, { key: 'Enter' });
    expect(document.documentElement.dataset.theme).toBe('dark');

    // Ctrl+/ 打开快捷键速查弹窗
    fireEvent.keyDown(window, { key: '/', ctrlKey: true });
    expect(screen.getByRole('dialog', { name: '快捷键速查表' })).toBeInTheDocument();
  });

  it('supports unselected-app state via fixed top App Management entry without auto-selecting first app', async () => {
    // 模拟未选择任何应用启动（selectedAppId: null）
    const { transport, hostBridge } = createMockHarness(1.0, null, 'manage');
    render(<App transport={transport} hostBridge={hostBridge} />);

    // 确认左侧最上方「应用管理」激活，右侧展示应用管理中心，未强行选中第一个应用或启动 MCP
    await waitFor(() => {
      expect(screen.getByLabelText('应用管理中心')).toBeInTheDocument();
    });
    const manageEntry = screen.getByRole('button', { name: /应用管理/ });
    expect(manageEntry).toHaveAttribute('aria-current', 'page');
    expect(transport.mcpEnsureStarted).not.toHaveBeenCalled();

    // 在应用管理中心新建自定义分组并修改应用分组
    fireEvent.click(screen.getByRole('button', { name: /新建分组/ }));
    fireEvent.change(screen.getByLabelText('新分组名称'), { target: { value: 'AI 工具' } });
    fireEvent.click(screen.getByRole('button', { name: '确认添加分组' }));
    await waitFor(() => {
      expect(transport.addGroup).toHaveBeenCalledWith('AI 工具');
    });

    fireEvent.change(screen.getByLabelText('修改 Projects Mgr 分组'), {
      target: { value: 'AI 工具' },
    });
    await waitFor(() => {
      expect(transport.updateApp).toHaveBeenCalledWith(
        expect.objectContaining({ id: 'app_pm', group: 'AI 工具' }),
      );
    });

    // 从应用管理直达某应用 README 介绍页，再点左侧最上方「应用管理」取消选中任何应用
    fireEvent.click(screen.getAllByRole('button', { name: '介绍' })[0]);
    await waitFor(() => {
      expect(screen.getByRole('tab', { name: '应用介绍' })).toBeInTheDocument();
    });
    expect(manageEntry).not.toHaveAttribute('aria-current', 'page');

    fireEvent.click(manageEntry);
    await waitFor(() => {
      expect(screen.getByLabelText('应用管理中心')).toBeInTheDocument();
    });
    expect(manageEntry).toHaveAttribute('aria-current', 'page');
    expect(transport.savePreferences).toHaveBeenLastCalledWith(
      expect.objectContaining({ selectedAppId: null, activeView: 'manage' }),
    );
  });

  it('supports custom context menu, favorite-pin filtering, real-time recent sorting, and MCP data dir mode setting', async () => {
    const { transport, hostBridge } = createMockHarness(1.0);
    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByText('Projects Mgr')).toBeInTheDocument();
    });

    // 1. 右键左侧监控应用卡片弹出暖纸自定义菜单，验证在终端中打开与收藏置顶
    fireEvent.contextMenu(screen.getByText('Projects Mgr'), { clientX: 120, clientY: 220 });
    expect(screen.getByRole('menu', { name: 'Projects Mgr 上下文菜单' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('menuitem', { name: '在终端中打开' }));
    expect(transport.openInTerminal).toHaveBeenCalledWith('F:\\okzkx\\projects-mgr');

    fireEvent.contextMenu(screen.getByText('Projects Mgr'), { clientX: 120, clientY: 220 });
    fireEvent.click(screen.getByRole('menuitem', { name: '收藏置顶' }));
    await waitFor(() => {
      expect(transport.togglePin).toHaveBeenCalledWith('app_pm');
      expect(screen.getByText('收藏置顶')).toBeInTheDocument();
      expect(screen.getByText('其他应用')).toBeInTheDocument();
    });

    // 2. 通过功能栏「分类筛选」下拉切换「收藏」仅看已收藏应用（默认态搜索框与分类条已收拢隐藏）
    expect(screen.queryByLabelText('筛选应用')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: '分类筛选' }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: /收藏/ }));
    expect(screen.getByText('Projects Mgr')).toBeInTheDocument();
    expect(screen.queryByText('feishu-claude-app')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: '清除分类筛选' }));

    // 2b. 点击功能栏「搜索应用」图标可按需展开搜索框
    fireEvent.click(screen.getByRole('button', { name: '搜索应用' }));
    const sbSearch = screen.getByLabelText('筛选应用');
    fireEvent.change(sbSearch, { target: { value: 'bevy' } });
    expect(screen.queryByText('feishu-claude-app')).not.toBeInTheDocument();
    fireEvent.keyDown(sbSearch, { key: 'Escape' });
    expect(screen.queryByLabelText('筛选应用')).not.toBeInTheDocument();

    // 3. 切换显式排序胶囊为「最近使用」，仅点击应用查看介绍绝不计入最近使用
    fireEvent.click(screen.getByRole('button', { name: /排序方式/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: /最近使用/ }));
    expect(transport.savePreferences).toHaveBeenLastCalledWith(
      expect.objectContaining({ sidebarSort: 'recent' }),
    );

    fireEvent.click(screen.getByText('feishu-claude-app'));
    await waitFor(() => {
      expect(transport.getAppReadme).toHaveBeenCalledWith('app_feishu');
    });
    expect(transport.touchAppOpened).not.toHaveBeenCalled();
    expect(screen.queryByText(/刚刚/)).not.toBeInTheDocument();

    // 真正点开「一键启动」后才实时记录最近使用时间并展示相对时间
    fireEvent.click(screen.getByRole('button', { name: /一键启动/ }));
    await waitFor(() => {
      expect(transport.launchApp).toHaveBeenCalledWith('app_feishu', null);
      expect(screen.getAllByText(/刚刚/).length).toBeGreaterThan(0);
    });

    // 点选 MCP 应用看介绍也不计入，点「右侧直显」才计入；返介绍后再重入已保活直显则持久落盘 touchAppOpened
    fireEvent.click(screen.getByText('Projects Mgr'));
    await waitFor(() => {
      expect(screen.getByRole('button', { name: '右侧直显' })).toBeInTheDocument();
    });
    expect(transport.touchAppOpened).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: '右侧直显' }));
    await waitFor(() => {
      expect(transport.mcpEnsureStarted).toHaveBeenCalledWith('app_pm');
    });
    fireEvent.click(screen.getByRole('button', { name: '应用介绍' }));
    await waitFor(() => {
      expect(screen.getByRole('button', { name: '进入右侧直显' })).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole('button', { name: '进入右侧直显' }));
    await waitFor(() => {
      expect(transport.touchAppOpened).toHaveBeenCalledWith('app_pm');
    });

    // 4. 打开设置面板「性能与内嵌」切换 MCP 数据目录策略为沙箱隔离并持久化
    fireEvent.keyDown(window, { key: ',', ctrlKey: true });
    fireEvent.click(screen.getByRole('tab', { name: '性能与内嵌' }));
    const modeSelect = screen.getByLabelText('右侧 MCP 直显数据目录策略');
    expect(modeSelect).toHaveValue('share_native');
    fireEvent.change(modeSelect, { target: { value: 'isolated_sandbox' } });
    expect(transport.savePreferences).toHaveBeenLastCalledWith(
      expect.objectContaining({ mcpDataDirMode: 'isolated_sandbox' }),
    );
  });

  it('shows source build freshness & one-click build banner directly on intro page for tauri_mcp and supports editing build command', async () => {
    const { transport, hostBridge } = createMockHarness(1.0, 'app_pm', 'workbench');
    const missingMcpFreshness = {
      exeExists: false,
      sourceIsNewer: true,
      hint: 'Release 产物不完整（缺少：MCP 服务），点击「构建 Release」即可一键补全。',
      status: 'missing_release' as const,
      isSourceProject: true,
      projectTech: 'Tauri v2 + MCP',
      releaseExists: false,
      hasDebugOnly: false,
      sourceVersion: '0.2.0',
      builtVersion: '0.2.0',
      versionMismatch: false,
      gitHeadShort: 'abc1234',
      gitDirty: false,
      artifacts: [
        {
          label: 'MCP 服务',
          path: 'F:\\okzkx\\projects-mgr\\target\\release\\projects-mgr-mcp.exe',
          exists: false,
          isRelease: true,
          modifiedAt: null,
          isStale: true,
          optional: false,
        },
        {
          label: '桌面 Release',
          path: 'F:\\okzkx\\projects-mgr\\target\\release\\projects-mgr.exe',
          exists: true,
          isRelease: true,
          modifiedAt: 1766500000,
          isStale: false,
          optional: true,
        },
      ],
      recommendedBuild: {
        command: 'powershell',
        args: ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'scripts/build-release.ps1', '-Target', 'agy,mcp'],
        workingDir: 'F:\\okzkx\\projects-mgr',
      },
      buildPresets: [
        {
          id: 'mcp_default',
          label: 'MCP 服务 + 前端（默认）',
          description: '仅构 MCP 服务与前端',
          isDefault: true,
          config: {
            command: 'powershell',
            args: ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'scripts/build-release.ps1', '-Target', 'agy,mcp'],
            workingDir: 'F:\\okzkx\\projects-mgr',
          },
        },
        {
          id: 'full_all',
          label: '全套构建（前端 + MCP + 桌面 Release）',
          description: '全套构建含桌面',
          isDefault: false,
          config: {
            command: 'powershell',
            args: ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'scripts/build-release.ps1'],
            workingDir: 'F:\\okzkx\\projects-mgr',
          },
        },
      ],
    };
    const outdatedBevyFreshness = {
      exeExists: true,
      sourceIsNewer: true,
      hint: '源码 src/main.rs 在最近一次 Release 构建后有新改动，建议点击「重新构建 Release」。',
      status: 'outdated' as const,
      isSourceProject: true,
      projectTech: 'Rust / Cargo',
      releaseExists: true,
      hasDebugOnly: false,
      versionMismatch: false,
      newestSourceFile: 'src/main.rs',
      gitDirty: true,
      artifacts: [],
      recommendedBuild: {
        command: 'cargo',
        args: ['build', '--release'],
        workingDir: 'F:\\okzkx\\bevy',
      },
      buildPresets: [
        {
          id: 'release',
          label: '构建 Release（默认）',
          description: '构建正式 Release',
          isDefault: true,
          config: {
            command: 'cargo',
            args: ['build', '--release'],
            workingDir: 'F:\\okzkx\\bevy',
          },
        },
      ],
    };

    vi.mocked(transport.checkAllFreshness).mockResolvedValue({
      app_pm: missingMcpFreshness,
      app_bevy: outdatedBevyFreshness,
    });
    vi.mocked(transport.checkAppFreshness).mockImplementation(async (appId: string) =>
      appId === 'app_pm' ? missingMcpFreshness : outdatedBevyFreshness,
    );

    render(<App transport={transport} hostBridge={hostBridge} />);

    // 1. 默认停留在「应用介绍」页即可看到缺失 MCP 提醒条、缺失产物芯片、构建方案下拉与执行构建按钮，且侧栏显示「未构建 / 待更新」与全部构建条
    await waitFor(() => {
      expect(screen.getByText('MCP 核心产物尚未构建')).toBeInTheDocument();
      expect(screen.getByText('✗ MCP 服务（未构建）')).toBeInTheDocument();
      expect(screen.getByLabelText('选择构建方案')).toBeInTheDocument();
      expect(screen.getByRole('button', { name: /执行构建/ })).toBeInTheDocument();
      expect(screen.getByText('未构建')).toBeInTheDocument();
      expect(screen.getByText('待更新')).toBeInTheDocument();
    });

    // 2. 右键菜单对 tauri_mcp 源码工程直接提供「构建 Release 产物」快捷入口
    const sidebar = screen.getByLabelText('已聚合应用栏');
    fireEvent.contextMenu(within(sidebar).getByText('Projects Mgr'), { clientX: 120, clientY: 220 });
    expect(screen.getByRole('menuitem', { name: '构建 Release 产物' })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: 'Escape' });

    // 3. 在介绍页下拉切换构建方案为「全套构建（含桌面 Release）」，点击执行构建即传全套指令并自动切入实时日志页
    fireEvent.change(screen.getByLabelText('选择构建方案'), { target: { value: 'full_all' } });
    fireEvent.click(screen.getByRole('button', { name: /执行构建/ }));
    await waitFor(() => {
      expect(transport.startBuild).toHaveBeenCalledWith(
        'app_pm',
        expect.objectContaining({
          command: 'powershell',
          args: ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'scripts/build-release.ps1'],
        }),
      );
      expect(screen.getByLabelText('过滤日志关键词')).toBeInTheDocument();
    });

    // 4. 切到「应用管理」页可直接看到「一键全部构建」与方案选择器
    fireEvent.click(screen.getByRole('button', { name: /应用管理/ }));
    await waitFor(() => {
      expect(screen.getByLabelText('全部构建方案')).toBeInTheDocument();
      expect(screen.getByRole('button', { name: /一键全部构建/ })).toBeInTheDocument();
    });
  });

  it('reorders unpinned apps under recent sort only after real launch and not on intro click', async () => {
    const { transport, hostBridge } = createMockHarness(1.0, 'app_bevy', 'workbench');
    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByText('feishu-claude-app')).toBeInTheDocument();
    });

    // 切换为「最近使用」排序
    fireEvent.click(screen.getByRole('button', { name: /排序方式/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: /最近使用/ }));

    const sidebarTitles = () =>
      Array.from(document.querySelectorAll('.ap-sidebar-list .ap-app-title')).map((el) =>
        el.textContent?.trim(),
      );

    // 初始均未使用，按 addedAt 倒序：feishu (1300) -> pm (1200) -> bevy (1000)
    expect(sidebarTitles()).toEqual([
      'feishu-claude-app',
      'Projects Mgr',
      'bevy (ash_renderer)',
    ]);

    // 仅点击 bevy 查看介绍：顺序纹丝不动，也不触发 touchAppOpened
    const sidebar = screen.getByLabelText('已聚合应用栏');
    fireEvent.click(within(sidebar).getByText('bevy (ash_renderer)'));
    await waitFor(() => {
      expect(transport.getAppReadme).toHaveBeenCalledWith('app_bevy');
    });
    expect(transport.touchAppOpened).not.toHaveBeenCalled();
    expect(sidebarTitles()).toEqual([
      'feishu-claude-app',
      'Projects Mgr',
      'bevy (ash_renderer)',
    ]);

    // 真正点开「一键启动」bevy 后，bevy 立即跃升至最近使用第 1 位
    fireEvent.click(screen.getByRole('button', { name: /一键启动/ }));
    await waitFor(() => {
      expect(transport.launchApp).toHaveBeenCalledWith('app_bevy', null);
      expect(sidebarTitles()[0]).toBe('bevy (ash_renderer)');
    });
  });

  it('clamps sidebar filter popover inside header bounds on narrow widths and closes on Escape', async () => {
    const { transport, hostBridge } = createMockHarness(1.0, 'app_bevy', 'workbench');
    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByRole('button', { name: '分类筛选' })).toBeInTheDocument();
      expect(screen.getByRole('button', { name: /一键启动/ })).toBeInTheDocument();
    });

    const header = document.querySelector('.ap-sb-header') as HTMLElement;
    const filterBtn = screen.getByRole('button', { name: '分类筛选' });

    // 模拟侧栏偏窄（240px）且筛选按钮右边缘仅距左侧 130px，按 164px 弹层宽度右对齐会得到 -34px，必须夹紧至 >= 8px
    vi.spyOn(header, 'getBoundingClientRect').mockReturnValue({
      x: 0,
      y: 40,
      left: 0,
      top: 40,
      right: 240,
      bottom: 76,
      width: 240,
      height: 36,
      toJSON: () => ({}),
    });
    vi.spyOn(filterBtn, 'getBoundingClientRect').mockReturnValue({
      x: 109,
      y: 47,
      left: 109,
      top: 47,
      right: 130,
      bottom: 68,
      width: 21,
      height: 21,
      toJSON: () => ({}),
    });

    fireEvent.click(filterBtn);
    const menu = screen.getByRole('menu', { name: '按类型筛选' });
    expect(menu.style.left).toBe('8px');
    expect(menu.style.right).toBe('auto');

    // 按 Escape 关闭筛选浮层
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByRole('menu', { name: '按类型筛选' })).not.toBeInTheDocument();
  });

  it('handles Argus-style update discovery, SettingsPanel updates tab, custom proxy validation, StatusBar context dismiss, and UAC cancel', async () => {
    const { transport, hostBridge } = createMockHarness(1.0, 'app_bevy', 'workbench');
    const emitter: { fn: ((st: import('./types').UpdateStatus) => void) | null } = { fn: null };
    transport.subscribeUpdateStatus = vi.fn((cb) => {
      emitter.fn = cb;
      return () => {
        emitter.fn = null;
      };
    });
    transport.updateInstallNow = vi.fn(async () => ({
      started: false,
      cancelled: true,
      shouldExit: false,
      message: '已取消管理员授权，本次未安装',
    }));

    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'v0.1.0' })).toBeInTheDocument();
    });

    // 1. 打开设置面板「应用更新」分类，测试通道/线路切换、非法代理拦阻与合法自定义代理保存
    fireEvent.click(screen.getByRole('button', { name: '设置面板' }));
    fireEvent.click(screen.getByRole('tab', { name: /应用更新/ }));
    expect(screen.getByLabelText('更新通道')).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText('更新通道'), { target: { value: 'beta' } });
    expect(transport.savePreferences).toHaveBeenLastCalledWith(
      expect.objectContaining({ updateChannel: 'beta' }),
    );

    fireEvent.change(screen.getByLabelText('GitHub 加速代理'), {
      target: { value: '__custom__' },
    });
    const proxyInput = screen.getByLabelText('自定义加速代理地址');
    fireEvent.change(proxyInput, { target: { value: 'http://insecure.example.com' } });
    fireEvent.click(screen.getByRole('button', { name: '保存代理' }));
    expect(screen.getByText(/请输入合法的 https:\/\/ 代理前缀/)).toBeInTheDocument();

    fireEvent.change(proxyInput, { target: { value: 'https://mirror.example.com' } });
    fireEvent.click(screen.getByRole('button', { name: '保存代理' }));
    expect(transport.savePreferences).toHaveBeenLastCalledWith(
      expect.objectContaining({ updateProxy: 'https://mirror.example.com/' }),
    );

    // 2. 模拟后端推送已下载并校验通过的新版本事件 -> 右下角提醒卡出现 + 状态栏变为「安装 v0.2.0」
    fireEvent.click(screen.getByRole('button', { name: '关闭设置面板' }));
    emitter.fn?.({
      ...EMPTY_UPDATE_STATUS,
      state: 'ready',
      currentVersion: '0.1.0',
      version: '0.2.0',
      releases: [
        { version: '0.2.0', date: '2026-12-30', notes: '### 新功能\n- 自动更新闭环' },
      ],
      received: 12_500_000,
      total: 12_500_000,
      source: 'GitHub',
      portable: false,
      sha256: 'a'.repeat(64),
      verified: true,
      installerName: 'app-platform_0.2.0_x64-setup.exe',
      installerPath: 'C:\\Temp\\app-platform_0.2.0_x64-setup.exe',
      releaseUrl: 'https://github.com/okzkx/app-platform/releases/tag/v0.2.0',
      checksEnded: 1,
    });

    await waitFor(() => {
      expect(screen.getByRole('button', { name: '安装 v0.2.0' })).toBeInTheDocument();
      expect(screen.getByRole('status', { name: '新版本提醒' })).toBeInTheDocument();
    });

    // 3. 在右下角提醒卡点击「重启并更新」并验证 UAC 取消友好提示（无报错）
    const notice = screen.getByRole('status', { name: '新版本提醒' });
    fireEvent.click(within(notice).getByRole('button', { name: '重启并更新' }));
    await waitFor(() => {
      expect(transport.updateInstallNow).toHaveBeenCalledTimes(1);
      expect(screen.getByText('已取消管理员授权，本次未安装')).toBeInTheDocument();
    });

    // 4. 右键状态栏「安装 v0.2.0」选择「此版本不再提醒」-> 状态栏回退 v0.1.0 并持久化忽略版本
    fireEvent.contextMenu(screen.getByRole('button', { name: '安装 v0.2.0' }));
    const ctxMenu = screen.getByRole('menu', { name: '版本与更新菜单' });
    fireEvent.click(within(ctxMenu).getByRole('menuitem', { name: '此版本不再提醒' }));
    await waitFor(() => {
      expect(transport.updateDismissVersion).toHaveBeenCalledWith('0.2.0');
      expect(screen.getByRole('button', { name: 'v0.1.0' })).toBeInTheDocument();
    });
  });

  it('renders manifest-driven local_service app with app-platform.toml badge, readiness, links and web preview', async () => {
    const { transport, hostBridge } = createMockHarness(1.0, 'app_maple', 'workbench');
    const baseBootstrap = await transport.bootstrap();
    const mapleApp = {
      id: 'app_maple',
      name: 'MapleHeart',
      originalName: 'MapleHeart',
      kind: 'local_service' as const,
      rootPath: 'D:\\Games\\MapleHeart',
      entryPath: 'pnpm',
      candidateExes: [],
      profiles: [
        {
          id: 'dev',
          name: '开发模式（含 Editor）',
          exePath: 'pnpm',
          args: ['dev'],
          workingDir: 'D:\\Games\\MapleHeart',
          env: {},
          hideConsole: true,
          readyUrl: 'http://127.0.0.1:5173/studio',
          openMode: 'embed' as const,
          links: [
            { label: '打开 Editor', url: 'http://127.0.0.1:5173/studio' },
            { label: '进入游戏', url: 'http://127.0.0.1:5173/' },
          ],
        },
      ],
      activeProfileId: 'dev',
      manifestPath: 'D:\\Games\\MapleHeart\\app-platform.toml',
      tech: 'Node / TypeScript',
      peMeta: {},
      group: '游戏工程',
      tags: [],
      note: '',
      pinned: false,
      addedAt: 3000,
    };
    vi.mocked(transport.bootstrap).mockResolvedValue({
      ...baseBootstrap,
      registry: {
        ...baseBootstrap.registry,
        apps: [...baseBootstrap.registry.apps, mapleApp],
      },
      preferences: {
        ...baseBootstrap.preferences,
        selectedAppId: 'app_maple',
        activeView: 'workbench',
      },
    });
    vi.mocked(transport.checkUrlReady).mockResolvedValue({
      url: 'http://127.0.0.1:5173/studio',
      ready: true,
      statusCode: 200,
      latencyMs: 5,
      error: null,
    });

    render(<App transport={transport} hostBridge={hostBridge} />);

    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'app-platform.toml' })).toBeInTheDocument();
      expect(screen.getByText(/服务就绪 · HTTP 200/)).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole('button', { name: '打开 Editor' }));
    expect(transport.openUrl).toHaveBeenCalledWith('http://127.0.0.1:5173/studio');

    fireEvent.click(screen.getByRole('button', { name: '右侧预览' }));
    await waitFor(() => {
      expect(screen.getByTitle('MapleHeart 本地服务预览')).toHaveAttribute(
        'src',
        'http://127.0.0.1:5173/studio',
      );
    });
  });
});
