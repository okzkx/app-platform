import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  DEFAULT_PREFERENCES,
  DEFAULT_UPDATE_AUTH_STATUS,
  EMPTY_RUNTIME_OVERVIEW,
  EMPTY_UPDATE_STATUS,
  type AddAppResult,
  type AppEntry,
  type AppPreferences,
  type AppReadmeAssetDto,
  type AppReadmeDto,
  type AppRegistryData,
  type BatchAddResult,
  type BootstrapPayload,
  type BuildConfig,
  type BuildJobSnapshot,
  type BuildRefreshResult,
  type DetectedAppCandidate,
  type FreshnessInfo,
  type LaunchProfile,
  type LaunchedInstance,
  type LogLineEvent,
  type LogSnapshot,
  type McpEmbeddedSessionDto,
  type McpSessionSummaryDto,
  type ProcessActionResult,
  type ReleaseEntry,
  type RuntimeOverviewSnapshot,
  type SourceTargetInfo,
  type UpdateAuthStatus,
  type UpdateInstallResult,
  type UpdateStatus,
  type UrlReadinessDto,
  type WorkSet,
  type WorkSetLaunchResult,
} from './types';

function isTauriRuntime(): boolean {
  return (
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
  );
}

/**
 * 统一跨端通信收口层（前端唯一允许调用 `@tauri-apps/api/core` 与 `event` 的业务入口）。
 */
export interface AppPlatformTransport {
  bootstrap(): Promise<BootstrapPayload>;
  listRegistry(): Promise<AppRegistryData>;
  detectPath(path: string): Promise<DetectedAppCandidate>;
  scanParentDir(parentDir: string): Promise<DetectedAppCandidate[]>;
  addAppFromPath(
    path: string,
    customName?: string | null,
    group?: string | null,
  ): Promise<AddAppResult>;
  addAppsBatch(paths: string[], group?: string | null): Promise<BatchAddResult>;
  updateApp(entry: AppEntry): Promise<AppRegistryData>;
  removeApp(appId: string): Promise<AppRegistryData>;
  togglePin(appId: string): Promise<AppRegistryData>;
  touchAppOpened(appId: string): Promise<AppRegistryData>;
  addGroup(groupName: string): Promise<AppRegistryData>;
  getAppReadme(appId: string): Promise<AppReadmeDto>;
  readAppReadmeAsset(appId: string, relativeSrc: string): Promise<AppReadmeAssetDto>;
  redetectApp(appId: string): Promise<AddAppResult>;
  getPreferences(): Promise<AppPreferences>;
  savePreferences(prefs: AppPreferences): Promise<AppPreferences>;
  openInExplorer(path: string): Promise<void>;
  revealInExplorer(path: string): Promise<void>;
  openInTerminal(path: string): Promise<void>;
  openUrl(url: string): Promise<void>;
  checkUrlReady(url: string): Promise<UrlReadinessDto>;
  launchApp(appId: string, profileId?: string | null): Promise<LaunchedInstance>;
  getAppLogs(appId: string, sinceSeq?: number | null, limit?: number | null): Promise<LogSnapshot>;
  clearAppLogs(appId: string): Promise<void>;
  saveLaunchProfile(
    appId: string,
    profile: LaunchProfile,
    setActive: boolean,
  ): Promise<AppRegistryData>;
  deleteLaunchProfile(appId: string, profileId: string): Promise<AppRegistryData>;
  setActiveProfile(appId: string, profileId: string): Promise<AppRegistryData>;
  discoverAppTargets(appId: string): Promise<SourceTargetInfo[]>;
  checkAppFreshness(appId: string): Promise<FreshnessInfo>;
  checkAllFreshness(): Promise<Record<string, FreshnessInfo>>;
  refreshAppAfterBuild(appId: string): Promise<BuildRefreshResult>;
  startBuild(appId: string, overrideCfg?: BuildConfig | null): Promise<BuildJobSnapshot>;
  cancelBuild(appId: string): Promise<BuildJobSnapshot>;
  getBuildStatus(appId: string): Promise<BuildJobSnapshot>;
  getRuntimeSnapshot(): Promise<RuntimeOverviewSnapshot>;
  refreshRuntimeNow(): Promise<RuntimeOverviewSnapshot>;
  focusAppWindow(appId: string): Promise<ProcessActionResult>;
  gracefulCloseApp(appId: string, timeoutMs?: number | null): Promise<ProcessActionResult>;
  killAppProcessTree(appId: string, targetPid?: number | null): Promise<ProcessActionResult>;
  restartApp(appId: string, profileId?: string | null): Promise<ProcessActionResult>;
  gracefulCloseBatch(appIds: string[]): Promise<ProcessActionResult[]>;
  mcpEnsureStarted(appId: string): Promise<McpEmbeddedSessionDto>;
  mcpRestart(appId: string): Promise<McpEmbeddedSessionDto>;
  mcpStop(appId: string): Promise<void>;
  mcpCallTool(appId: string, toolName: string, args: Record<string, unknown>): Promise<unknown>;
  mcpReadResource(appId: string, uri: string): Promise<unknown>;
  mcpListSessions(): Promise<McpSessionSummaryDto[]>;
  getMcpEmbedUrl?(appId: string, nonce: number): string | null;
  upsertWorkSet(workSet: WorkSet): Promise<AppRegistryData>;
  removeWorkSet(workSetId: string): Promise<AppRegistryData>;
  launchWorkSet(workSetId: string): Promise<WorkSetLaunchResult>;
  gracefulCloseWorkSet(workSetId: string): Promise<ProcessActionResult[]>;
  updateGetStatus(): Promise<UpdateStatus>;
  updateCheckNow(autoDownload?: boolean | null): Promise<UpdateStatus>;
  updateDownloadNow(): Promise<UpdateStatus>;
  updateCancelDownload(): Promise<UpdateStatus>;
  updateInstallNow(): Promise<UpdateInstallResult>;
  updateOpenReleasePage(): Promise<void>;
  updateRevealInstaller(): Promise<void>;
  updateDismissVersion(version?: string | null): Promise<AppPreferences>;
  updateGetAuthStatus(): Promise<UpdateAuthStatus>;
  updateSaveToken(token: string): Promise<UpdateAuthStatus>;
  updateClearToken(): Promise<UpdateAuthStatus>;
  updateGetChangelog(): Promise<ReleaseEntry[]>;
  subscribeRuntimeSnapshot(handler: (snap: RuntimeOverviewSnapshot) => void): () => void;
  subscribeLogLines(handler: (ev: LogLineEvent) => void): () => void;
  subscribeUpdateStatus(handler: (status: UpdateStatus) => void): () => void;
  subscribeOpenUpdateDialog(handler: () => void): () => void;
  subscribeEvent<T>(eventName: string, handler: (payload: T) => void): () => void;
}

class TauriAppTransport implements AppPlatformTransport {
  bootstrap(): Promise<BootstrapPayload> {
    return invoke<BootstrapPayload>('app_bootstrap');
  }

  listRegistry(): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_list_registry');
  }

  detectPath(path: string): Promise<DetectedAppCandidate> {
    return invoke<DetectedAppCandidate>('app_detect_path', { path });
  }

  scanParentDir(parentDir: string): Promise<DetectedAppCandidate[]> {
    return invoke<DetectedAppCandidate[]>('app_scan_parent_dir', { parentDir });
  }

  addAppFromPath(
    path: string,
    customName?: string | null,
    group?: string | null,
  ): Promise<AddAppResult> {
    return invoke<AddAppResult>('app_add_from_path', {
      path,
      customName: customName ?? null,
      group: group ?? null,
    });
  }

  addAppsBatch(paths: string[], group?: string | null): Promise<BatchAddResult> {
    return invoke<BatchAddResult>('app_add_batch', {
      paths,
      group: group ?? null,
    });
  }

  updateApp(entry: AppEntry): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_update', { entry });
  }

  removeApp(appId: string): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_remove', { appId });
  }

  togglePin(appId: string): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_toggle_pin', { appId });
  }

  touchAppOpened(appId: string): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_touch_opened', { appId });
  }

  addGroup(groupName: string): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_add_group', { groupName });
  }

  getAppReadme(appId: string): Promise<AppReadmeDto> {
    return invoke<AppReadmeDto>('app_get_readme', { appId });
  }

  readAppReadmeAsset(appId: string, relativeSrc: string): Promise<AppReadmeAssetDto> {
    return invoke<AppReadmeAssetDto>('app_read_readme_asset', { appId, relativeSrc });
  }

  redetectApp(appId: string): Promise<AddAppResult> {
    return invoke<AddAppResult>('app_redetect', { appId });
  }

  getPreferences(): Promise<AppPreferences> {
    return invoke<AppPreferences>('app_get_preferences');
  }

  savePreferences(prefs: AppPreferences): Promise<AppPreferences> {
    return invoke<AppPreferences>('app_save_preferences', { prefs });
  }

  openInExplorer(path: string): Promise<void> {
    return invoke<void>('app_open_in_explorer', { path });
  }

  revealInExplorer(path: string): Promise<void> {
    return invoke<void>('app_reveal_in_explorer', { path });
  }

  openInTerminal(path: string): Promise<void> {
    return invoke<void>('app_open_in_terminal', { path });
  }

  openUrl(url: string): Promise<void> {
    return invoke<void>('app_open_url', { url });
  }

  checkUrlReady(url: string): Promise<UrlReadinessDto> {
    return invoke<UrlReadinessDto>('app_check_url_ready', { url });
  }

  launchApp(appId: string, profileId?: string | null): Promise<LaunchedInstance> {
    return invoke<LaunchedInstance>('app_launch', { appId, profileId: profileId ?? null });
  }

  getAppLogs(
    appId: string,
    sinceSeq?: number | null,
    limit?: number | null,
  ): Promise<LogSnapshot> {
    return invoke<LogSnapshot>('app_get_logs', {
      appId,
      sinceSeq: sinceSeq ?? null,
      limit: limit ?? null,
    });
  }

  clearAppLogs(appId: string): Promise<void> {
    return invoke<void>('app_clear_logs', { appId });
  }

  saveLaunchProfile(
    appId: string,
    profile: LaunchProfile,
    setActive: boolean,
  ): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_save_launch_profile', { appId, profile, setActive });
  }

  deleteLaunchProfile(appId: string, profileId: string): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_delete_launch_profile', { appId, profileId });
  }

  setActiveProfile(appId: string, profileId: string): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_set_active_profile', { appId, profileId });
  }

  discoverAppTargets(appId: string): Promise<SourceTargetInfo[]> {
    return invoke<SourceTargetInfo[]>('app_discover_targets', { appId });
  }

  checkAppFreshness(appId: string): Promise<FreshnessInfo> {
    return invoke<FreshnessInfo>('app_check_freshness', { appId });
  }

  checkAllFreshness(): Promise<Record<string, FreshnessInfo>> {
    return invoke<Record<string, FreshnessInfo>>('app_check_all_freshness');
  }

  refreshAppAfterBuild(appId: string): Promise<BuildRefreshResult> {
    return invoke<BuildRefreshResult>('app_refresh_after_build', { appId });
  }

  startBuild(appId: string, overrideCfg?: BuildConfig | null): Promise<BuildJobSnapshot> {
    return invoke<BuildJobSnapshot>('app_start_build', {
      appId,
      overrideCfg: overrideCfg ?? null,
    });
  }

  cancelBuild(appId: string): Promise<BuildJobSnapshot> {
    return invoke<BuildJobSnapshot>('app_cancel_build', { appId });
  }

  getBuildStatus(appId: string): Promise<BuildJobSnapshot> {
    return invoke<BuildJobSnapshot>('app_get_build_status', { appId });
  }

  getRuntimeSnapshot(): Promise<RuntimeOverviewSnapshot> {
    return invoke<RuntimeOverviewSnapshot>('process_get_snapshot');
  }

  refreshRuntimeNow(): Promise<RuntimeOverviewSnapshot> {
    return invoke<RuntimeOverviewSnapshot>('process_refresh_now');
  }

  focusAppWindow(appId: string): Promise<ProcessActionResult> {
    return invoke<ProcessActionResult>('process_focus_window', { appId });
  }

  gracefulCloseApp(appId: string, timeoutMs?: number | null): Promise<ProcessActionResult> {
    return invoke<ProcessActionResult>('process_graceful_close', {
      appId,
      timeoutMs: timeoutMs ?? null,
    });
  }

  killAppProcessTree(appId: string, targetPid?: number | null): Promise<ProcessActionResult> {
    return invoke<ProcessActionResult>('process_kill_tree', {
      appId,
      targetPid: targetPid ?? null,
    });
  }

  restartApp(appId: string, profileId?: string | null): Promise<ProcessActionResult> {
    return invoke<ProcessActionResult>('process_restart', {
      appId,
      profileId: profileId ?? null,
    });
  }

  gracefulCloseBatch(appIds: string[]): Promise<ProcessActionResult[]> {
    return invoke<ProcessActionResult[]>('process_graceful_close_batch', { appIds });
  }

  mcpEnsureStarted(appId: string): Promise<McpEmbeddedSessionDto> {
    return invoke<McpEmbeddedSessionDto>('mcp_ensure_started', { appId });
  }

  mcpRestart(appId: string): Promise<McpEmbeddedSessionDto> {
    return invoke<McpEmbeddedSessionDto>('mcp_restart', { appId });
  }

  mcpStop(appId: string): Promise<void> {
    return invoke<void>('mcp_stop', { appId });
  }

  mcpCallTool(appId: string, toolName: string, args: Record<string, unknown>): Promise<unknown> {
    return invoke<unknown>('mcp_call_tool', { appId, toolName, arguments: args });
  }

  mcpReadResource(appId: string, uri: string): Promise<unknown> {
    return invoke<unknown>('mcp_read_resource', { appId, uri });
  }

  mcpListSessions(): Promise<McpSessionSummaryDto[]> {
    return invoke<McpSessionSummaryDto[]>('mcp_list_sessions');
  }

  getMcpEmbedUrl(appId: string, nonce: number): string {
    return `http://mcp-embed.localhost/app/${encodeURIComponent(appId)}/${nonce}`;
  }

  upsertWorkSet(workSet: WorkSet): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('workset_upsert', { workSet });
  }

  removeWorkSet(workSetId: string): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('workset_remove', { workSetId });
  }

  launchWorkSet(workSetId: string): Promise<WorkSetLaunchResult> {
    return invoke<WorkSetLaunchResult>('workset_launch', { workSetId });
  }

  gracefulCloseWorkSet(workSetId: string): Promise<ProcessActionResult[]> {
    return invoke<ProcessActionResult[]>('workset_graceful_close', { workSetId });
  }

  updateGetStatus(): Promise<UpdateStatus> {
    return invoke<UpdateStatus>('update_get_status');
  }

  updateCheckNow(autoDownload?: boolean | null): Promise<UpdateStatus> {
    return invoke<UpdateStatus>('update_check_now', {
      autoDownload: autoDownload ?? null,
    });
  }

  updateDownloadNow(): Promise<UpdateStatus> {
    return invoke<UpdateStatus>('update_download_now');
  }

  updateCancelDownload(): Promise<UpdateStatus> {
    return invoke<UpdateStatus>('update_cancel_download');
  }

  updateInstallNow(): Promise<UpdateInstallResult> {
    return invoke<UpdateInstallResult>('update_install_now');
  }

  updateOpenReleasePage(): Promise<void> {
    return invoke<void>('update_open_release_page');
  }

  updateRevealInstaller(): Promise<void> {
    return invoke<void>('update_reveal_installer');
  }

  updateDismissVersion(version?: string | null): Promise<AppPreferences> {
    return invoke<AppPreferences>('update_dismiss_version', {
      version: version ?? null,
    });
  }

  updateGetAuthStatus(): Promise<UpdateAuthStatus> {
    return invoke<UpdateAuthStatus>('update_get_auth_status');
  }

  updateSaveToken(token: string): Promise<UpdateAuthStatus> {
    return invoke<UpdateAuthStatus>('update_save_token', { token });
  }

  updateClearToken(): Promise<UpdateAuthStatus> {
    return invoke<UpdateAuthStatus>('update_clear_token');
  }

  updateGetChangelog(): Promise<ReleaseEntry[]> {
    return invoke<ReleaseEntry[]>('update_get_changelog');
  }

  subscribeRuntimeSnapshot(handler: (snap: RuntimeOverviewSnapshot) => void): () => void {
    return this.subscribeEvent<RuntimeOverviewSnapshot>('ap://runtime-snapshot', handler);
  }

  subscribeLogLines(handler: (ev: LogLineEvent) => void): () => void {
    return this.subscribeEvent<LogLineEvent>('ap://log-line', handler);
  }

  subscribeUpdateStatus(handler: (status: UpdateStatus) => void): () => void {
    return this.subscribeEvent<UpdateStatus>('ap://update-status', handler);
  }

  subscribeOpenUpdateDialog(handler: () => void): () => void {
    return this.subscribeEvent<boolean>('ap://open-update-dialog', () => handler());
  }

  subscribeEvent<T>(eventName: string, handler: (payload: T) => void): () => void {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listen<T>(eventName, (ev) => {
      if (!disposed) handler(ev.payload);
    })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }
}

/** 仅用于纯浏览器预览 / Vitest 兜底的轻量内存传输层 */
class MemoryPreviewTransport implements AppPlatformTransport {
  private registry: AppRegistryData = {
    schemaVersion: 1,
    apps: [],
    groups: ['默认分组', '源码工程', '桌面工具', '效率插件'],
    workSets: [],
  };
  private prefs: AppPreferences = { ...DEFAULT_PREFERENCES };
  private updateStatus: UpdateStatus = { ...EMPTY_UPDATE_STATUS };
  private updateAuth: UpdateAuthStatus = { ...DEFAULT_UPDATE_AUTH_STATUS };
  private updateListeners = new Set<(status: UpdateStatus) => void>();
  private previewChangelog: ReleaseEntry[] = [
    {
      version: '0.2.0',
      date: '2026-12-30',
      notes:
        '### 新功能\n- 新增 Windows NSIS 简体中文双模式安装包（支持选择仅当前用户或所有用户系统目录）\n- 参考 Argus 落地应用内自动发现更新、多线路/加速代理断点续传下载与 SHA-256 校验\n- 设置中心新增「应用更新」分组，状态栏与托盘同步展示版本进度与快捷升级入口\n\n### 体验优化\n- 弹窗与更新提醒全面接入双态弹入弹出过渡与减弱动画降级',
    },
    {
      version: '0.1.0',
      date: '2026-12-27',
      notes:
        '### 初始里程碑\n- 完成源码 EXE、SEP-1865 MCP 右侧直显与普通桌面软件一站聚合\n- 落地暖纸浅色、深色模式与浅白模式三套主题与 80%–150% 原生缩放',
    },
  ];

  constructor() {
    this.initPreviewUpdateFromUrl();
  }

  private initPreviewUpdateFromUrl(): void {
    if (typeof window === 'undefined') return;
    const params = new URLSearchParams(window.location.search);
    const mode = params.get('previewUpdate');
    const theme = params.get('previewTheme');
    if (theme === 'dark' || theme === 'clean_white' || theme === 'light') {
      this.prefs.theme = theme;
    }
    if (!mode) return;
    const baseOffer: UpdateStatus = {
      ...EMPTY_UPDATE_STATUS,
      currentVersion: '0.1.0',
      version: '0.2.0',
      releases: structuredClone(this.previewChangelog),
      pubDate: Date.parse('2026-12-30T12:00:00Z'),
      total: 12_845_056,
      checkedAt: Date.now(),
      source: 'GitHub',
      portable: false,
      sha256: '4a9f28e7c1049d6f8b3e12a0f5c4d2e9b8a7c6d5e4f3a2b1c0d9e8f7a6b5c4d3',
      installerName: 'app-platform_0.2.0_x64-setup.exe',
      releaseUrl: 'https://github.com/okzkx/app-platform/releases/tag/v0.2.0',
      checksEnded: 1,
    };
    if (mode === 'ready') {
      this.updateStatus = {
        ...baseOffer,
        state: 'ready',
        received: 12_845_056,
        verified: true,
        installerPath: 'C:\\Users\\demo\\AppData\\Local\\app-platform\\updates\\app-platform_0.2.0_x64-setup.exe',
      };
    } else if (mode === 'downloading') {
      this.updateStatus = {
        ...baseOffer,
        state: 'downloading',
        received: 7_964_000,
        verified: false,
      };
    } else if (mode === 'available') {
      this.updateStatus = {
        ...baseOffer,
        state: 'available',
        received: 0,
        verified: false,
      };
    } else if (mode === 'error') {
      this.updateStatus = {
        ...EMPTY_UPDATE_STATUS,
        state: 'error',
        checkedAt: Date.now(),
        error: 'GitHub：连接超时，请检查网络或切换至加速代理线路',
        checksEnded: 1,
      };
    }
  }

  private emitUpdate(): void {
    const snap = structuredClone(this.updateStatus);
    for (const fn of this.updateListeners) fn(snap);
  }

  async bootstrap(): Promise<BootstrapPayload> {
    const params =
      typeof window !== 'undefined' ? new URLSearchParams(window.location.search) : null;
    const openSection = params?.get('previewSettings') ?? null;
    return {
      registry: structuredClone(this.registry),
      preferences: structuredClone(this.prefs),
      dataDir: 'memory://preview',
      version: '0.1.0',
      openSettings: Boolean(openSection),
      openSettingsSection: openSection,
      launchedAfterUpdate: params?.get('previewUpdate') === 'whatsnew',
      updateStatus: structuredClone(this.updateStatus),
      updateAuth: structuredClone(this.updateAuth),
      currentChangelog: structuredClone(this.previewChangelog),
    };
  }

  async listRegistry(): Promise<AppRegistryData> {
    return structuredClone(this.registry);
  }

  async detectPath(path: string): Promise<DetectedAppCandidate> {
    const clean = path.trim();
    const parts = clean.split(/[\\/]+/).filter(Boolean);
    const name = parts[parts.length - 1]?.replace(/\.exe$/i, '') || 'DemoApp';
    return {
      suggestedName: name,
      kind: 'desktop_exe',
      rootPath: clean,
      entryPath: clean,
      candidateExes: [clean],
      peMeta: {},
      reason: '浏览器预览模式模拟探测结果',
      alreadyAdded: false,
    };
  }

  async scanParentDir(): Promise<DetectedAppCandidate[]> {
    return [];
  }

  async addAppFromPath(
    path: string,
    customName?: string | null,
    group?: string | null,
  ): Promise<AddAppResult> {
    const cand = await this.detectPath(path);
    const entry: AppEntry = {
      id: `mem_${Date.now()}`,
      name: customName?.trim() || cand.suggestedName,
      originalName: cand.suggestedName,
      kind: cand.kind,
      rootPath: cand.rootPath,
      entryPath: cand.entryPath,
      candidateExes: cand.candidateExes,
      profiles: [],
      peMeta: {},
      group: group?.trim() || '默认分组',
      tags: [],
      note: '',
      pinned: false,
      addedAt: Math.floor(Date.now() / 1000),
    };
    this.registry.apps.push(entry);
    return {
      app: structuredClone(entry),
      updatedExisting: false,
      registry: structuredClone(this.registry),
    };
  }

  async addAppsBatch(paths: string[], group?: string | null): Promise<BatchAddResult> {
    const added: AppEntry[] = [];
    for (const p of paths) {
      const res = await this.addAppFromPath(p, null, group);
      added.push(res.app);
    }
    return { added, updated: [], errors: [], registry: structuredClone(this.registry) };
  }

  async updateApp(entry: AppEntry): Promise<AppRegistryData> {
    const idx = this.registry.apps.findIndex((a) => a.id === entry.id);
    if (idx >= 0) this.registry.apps[idx] = structuredClone(entry);
    return structuredClone(this.registry);
  }

  async removeApp(appId: string): Promise<AppRegistryData> {
    this.registry.apps = this.registry.apps.filter((a) => a.id !== appId);
    return structuredClone(this.registry);
  }

  async togglePin(appId: string): Promise<AppRegistryData> {
    const found = this.registry.apps.find((a) => a.id === appId);
    if (found) found.pinned = !found.pinned;
    return structuredClone(this.registry);
  }

  async touchAppOpened(appId: string): Promise<AppRegistryData> {
    const found = this.registry.apps.find((a) => a.id === appId);
    if (found) found.lastOpenedAt = Math.floor(Date.now() / 1000);
    return structuredClone(this.registry);
  }

  async addGroup(groupName: string): Promise<AppRegistryData> {
    const clean = groupName.trim();
    if (clean && !this.registry.groups.includes(clean)) {
      this.registry.groups.push(clean);
    }
    return structuredClone(this.registry);
  }

  async getAppReadme(): Promise<AppReadmeDto> {
    return {
      found: false,
      fileName: null,
      filePath: null,
      content: '',
      truncated: false,
      modifiedAt: null,
      isPlainText: false,
    };
  }

  async readAppReadmeAsset(): Promise<AppReadmeAssetDto> {
    return { found: false, mime: '', dataUrl: '' };
  }

  async redetectApp(appId: string): Promise<AddAppResult> {
    const found = this.registry.apps.find((a) => a.id === appId);
    if (!found) throw new Error(`未找到应用：${appId}`);
    return {
      app: structuredClone(found),
      updatedExisting: true,
      registry: structuredClone(this.registry),
    };
  }

  async getPreferences(): Promise<AppPreferences> {
    return structuredClone(this.prefs);
  }

  async savePreferences(prefs: AppPreferences): Promise<AppPreferences> {
    this.prefs = structuredClone(prefs);
    return structuredClone(this.prefs);
  }

  async openInExplorer(): Promise<void> {}

  async revealInExplorer(): Promise<void> {}

  async openInTerminal(): Promise<void> {}

  async openUrl(url: string): Promise<void> {
    if (typeof window !== 'undefined') {
      window.open(url, '_blank', 'noopener,noreferrer');
    }
  }

  async checkUrlReady(url: string): Promise<UrlReadinessDto> {
    return { url, ready: false, statusCode: null, latencyMs: 0, error: '浏览器预览模式' };
  }

  async launchApp(appId: string, profileId?: string | null): Promise<LaunchedInstance> {
    return {
      pid: 9999,
      appId,
      profileId: profileId ?? 'default',
      profileName: '预览方案',
      exePath: 'preview.exe',
      startedAt: Math.floor(Date.now() / 1000),
    };
  }

  async getAppLogs(appId: string): Promise<LogSnapshot> {
    return { appId, lines: [], totalBuffered: 0, latestSeq: 0 };
  }

  async clearAppLogs(): Promise<void> {}

  async saveLaunchProfile(
    appId: string,
    profile: LaunchProfile,
    setActive: boolean,
  ): Promise<AppRegistryData> {
    const app = this.registry.apps.find((a) => a.id === appId);
    if (app) {
      const idx = app.profiles.findIndex((p) => p.id === profile.id);
      if (idx >= 0) app.profiles[idx] = structuredClone(profile);
      else app.profiles.push(structuredClone(profile));
      if (setActive) app.activeProfileId = profile.id;
    }
    return structuredClone(this.registry);
  }

  async deleteLaunchProfile(appId: string, profileId: string): Promise<AppRegistryData> {
    const app = this.registry.apps.find((a) => a.id === appId);
    if (app) {
      app.profiles = app.profiles.filter((p) => p.id !== profileId);
      if (app.activeProfileId === profileId) {
        app.activeProfileId = app.profiles[0]?.id ?? null;
      }
    }
    return structuredClone(this.registry);
  }

  async setActiveProfile(appId: string, profileId: string): Promise<AppRegistryData> {
    const app = this.registry.apps.find((a) => a.id === appId);
    if (app) app.activeProfileId = profileId;
    return structuredClone(this.registry);
  }

  async discoverAppTargets(): Promise<SourceTargetInfo[]> {
    return [];
  }

  async checkAppFreshness(): Promise<FreshnessInfo> {
    return {
      exeExists: true,
      sourceIsNewer: false,
      hint: '预览模式',
      status: 'not_applicable',
      isSourceProject: false,
      projectTech: '',
      releaseExists: true,
      hasDebugOnly: false,
      versionMismatch: false,
      gitDirty: false,
      artifacts: [],
    };
  }

  async checkAllFreshness(): Promise<Record<string, FreshnessInfo>> {
    return {};
  }

  async refreshAppAfterBuild(appId: string): Promise<BuildRefreshResult> {
    const app = this.registry.apps.find((a) => a.id === appId) ?? this.registry.apps[0];
    return {
      app: structuredClone(app),
      registry: structuredClone(this.registry),
      freshness: await this.checkAppFreshness(),
      targets: [],
    };
  }

  async startBuild(appId: string): Promise<BuildJobSnapshot> {
    return { appId, state: 'succeeded', commandDisplay: 'preview', message: '预览完成' };
  }

  async cancelBuild(appId: string): Promise<BuildJobSnapshot> {
    return { appId, state: 'cancelled', commandDisplay: 'preview', message: '已取消' };
  }

  async getBuildStatus(appId: string): Promise<BuildJobSnapshot> {
    return { appId, state: 'idle', commandDisplay: '', message: '' };
  }

  async getRuntimeSnapshot(): Promise<RuntimeOverviewSnapshot> {
    return structuredClone(EMPTY_RUNTIME_OVERVIEW);
  }

  async refreshRuntimeNow(): Promise<RuntimeOverviewSnapshot> {
    return structuredClone(EMPTY_RUNTIME_OVERVIEW);
  }

  async focusAppWindow(appId: string): Promise<ProcessActionResult> {
    return { ok: true, appId, affectedPids: [], action: 'focus', message: '预览模式已唤出' };
  }

  async gracefulCloseApp(appId: string): Promise<ProcessActionResult> {
    return { ok: true, appId, affectedPids: [], action: 'graceful_close', message: '预览模式已温和关闭' };
  }

  async killAppProcessTree(appId: string): Promise<ProcessActionResult> {
    return { ok: true, appId, affectedPids: [], action: 'kill_tree', message: '预览模式已清理进程树' };
  }

  async restartApp(appId: string): Promise<ProcessActionResult> {
    return { ok: true, appId, affectedPids: [], action: 'restart', message: '预览模式已重启' };
  }

  async gracefulCloseBatch(appIds: string[]): Promise<ProcessActionResult[]> {
    return appIds.map((id) => ({
      ok: true,
      appId: id,
      affectedPids: [],
      action: 'graceful_close',
      message: '预览模式已温和关闭',
    }));
  }

  async mcpEnsureStarted(appId: string): Promise<McpEmbeddedSessionDto> {
    return {
      appId,
      serverName: 'preview-mcp',
      pid: 8888,
      alive: true,
      uiResourceUri: 'ui://preview/app.html',
      html: '<!doctype html><html><body><p>MCP Preview</p></body></html>',
    };
  }

  async mcpRestart(appId: string): Promise<McpEmbeddedSessionDto> {
    return this.mcpEnsureStarted(appId);
  }

  async mcpStop(): Promise<void> {}

  async mcpCallTool(): Promise<unknown> {
    return { structuredContent: { data: {} } };
  }

  async mcpReadResource(): Promise<unknown> {
    return { contents: [] };
  }

  async mcpListSessions(): Promise<McpSessionSummaryDto[]> {
    return [];
  }

  async upsertWorkSet(workSet: WorkSet): Promise<AppRegistryData> {
    const idx = this.registry.workSets.findIndex((w) => w.id === workSet.id);
    if (idx >= 0) this.registry.workSets[idx] = workSet;
    else this.registry.workSets.push(workSet);
    return structuredClone(this.registry);
  }

  async removeWorkSet(workSetId: string): Promise<AppRegistryData> {
    this.registry.workSets = this.registry.workSets.filter((w) => w.id !== workSetId);
    return structuredClone(this.registry);
  }

  async launchWorkSet(workSetId: string): Promise<WorkSetLaunchResult> {
    return {
      workSetId,
      workSetName: '工作集',
      launchedIds: [],
      embeddedReadyIds: [],
      skippedRunningIds: [],
      errors: [],
      message: '预览模式已执行',
    };
  }

  async gracefulCloseWorkSet(): Promise<ProcessActionResult[]> {
    return [];
  }

  async updateGetStatus(): Promise<UpdateStatus> {
    return structuredClone(this.updateStatus);
  }

  async updateCheckNow(autoDownload?: boolean | null): Promise<UpdateStatus> {
    this.updateStatus = {
      ...this.updateStatus,
      state: 'available',
      currentVersion: '0.1.0',
      version: '0.2.0',
      releases: structuredClone(this.previewChangelog),
      pubDate: Date.parse('2026-12-30T12:00:00Z'),
      total: 12_845_056,
      received: 0,
      checkedAt: Date.now(),
      source: 'GitHub',
      portable: false,
      sha256: '4a9f28e7c1049d6f8b3e12a0f5c4d2e9b8a7c6d5e4f3a2b1c0d9e8f7a6b5c4d3',
      verified: false,
      installerName: 'app-platform_0.2.0_x64-setup.exe',
      releaseUrl: 'https://github.com/okzkx/app-platform/releases/tag/v0.2.0',
      error: null,
      checksEnded: this.updateStatus.checksEnded + 1,
    };
    this.emitUpdate();
    if (autoDownload ?? this.prefs.autoDownloadUpdates) {
      return this.updateDownloadNow();
    }
    return structuredClone(this.updateStatus);
  }

  async updateDownloadNow(): Promise<UpdateStatus> {
    const total = this.updateStatus.total ?? 12_845_056;
    this.updateStatus = {
      ...this.updateStatus,
      state: 'ready',
      received: total,
      total,
      verified: true,
      installerPath: 'memory://updates/app-platform_0.2.0_x64-setup.exe',
      error: null,
    };
    this.emitUpdate();
    return structuredClone(this.updateStatus);
  }

  async updateCancelDownload(): Promise<UpdateStatus> {
    this.updateStatus = {
      ...this.updateStatus,
      state: 'available',
      error: '下载已暂停，再次点击下载可从断点续传',
    };
    this.emitUpdate();
    return structuredClone(this.updateStatus);
  }

  async updateInstallNow(): Promise<UpdateInstallResult> {
    return {
      started: true,
      cancelled: false,
      shouldExit: false,
      message: '预览模式：已模拟启动 NSIS 安装程序',
    };
  }

  async updateOpenReleasePage(): Promise<void> {}

  async updateRevealInstaller(): Promise<void> {}

  async updateDismissVersion(version?: string | null): Promise<AppPreferences> {
    this.prefs = { ...this.prefs, dismissedUpdateVersion: version ?? null };
    return structuredClone(this.prefs);
  }

  async updateGetAuthStatus(): Promise<UpdateAuthStatus> {
    return structuredClone(this.updateAuth);
  }

  async updateSaveToken(token: string): Promise<UpdateAuthStatus> {
    if (token.trim().length > 0) {
      this.updateAuth = {
        hasToken: true,
        source: 'saved',
        hint: '预览模式：已保存个人访问令牌',
      };
    }
    return structuredClone(this.updateAuth);
  }

  async updateClearToken(): Promise<UpdateAuthStatus> {
    this.updateAuth = { ...DEFAULT_UPDATE_AUTH_STATUS };
    return structuredClone(this.updateAuth);
  }

  async updateGetChangelog(): Promise<ReleaseEntry[]> {
    return structuredClone(this.previewChangelog);
  }

  subscribeRuntimeSnapshot(): () => void {
    return () => {};
  }

  subscribeLogLines(): () => void {
    return () => {};
  }

  subscribeUpdateStatus(handler: (status: UpdateStatus) => void): () => void {
    this.updateListeners.add(handler);
    return () => {
      this.updateListeners.delete(handler);
    };
  }

  subscribeOpenUpdateDialog(): () => void {
    return () => {};
  }

  subscribeEvent(): () => void {
    return () => {};
  }
}

export const defaultTransport: AppPlatformTransport = isTauriRuntime()
  ? new TauriAppTransport()
  : new MemoryPreviewTransport();
