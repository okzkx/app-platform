/** app-platform 前后端统一强类型模型（与纯 Rust `src/model/` 严格对齐） */

export type AppKind = 'source_exe' | 'tauri_mcp' | 'tauri_source' | 'desktop_exe';
export type ThemeId = 'light' | 'dark' | 'warm_beige';
export type MainView = 'workbench' | 'processes' | 'overview';
export type SidebarFilter = 'all' | 'running' | 'embedded' | 'source_exe' | 'desktop_exe' | 'tauri';
export type SidebarSort = 'default' | 'running_first' | 'recent' | 'name_asc';
export type ExitProcessPolicy = 'keep_external_stop_managed' | 'graceful_close_platform_launched';

export const MIN_UI_ZOOM = 0.8;
export const MAX_UI_ZOOM = 1.5;
export const DEFAULT_UI_ZOOM = 1.0;
export const UI_ZOOM_STEP = 0.1;
export const UI_ZOOM_PRESETS = [0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5] as const;

export function clampUiZoom(zoom: number): number {
  if (!Number.isFinite(zoom)) return DEFAULT_UI_ZOOM;
  const clamped = Math.min(MAX_UI_ZOOM, Math.max(MIN_UI_ZOOM, zoom));
  return Math.round(clamped * 100) / 100;
}

export function appKindLabel(kind: AppKind): string {
  switch (kind) {
    case 'source_exe':
      return '源码 EXE';
    case 'tauri_mcp':
      return 'Tauri / MCP 内嵌';
    case 'tauri_source':
      return 'Tauri 源码';
    case 'desktop_exe':
      return '普通软件';
  }
}

export interface LaunchProfile {
  id: string;
  name: string;
  exePath: string;
  args: string[];
  workingDir?: string | null;
  env: Record<string, string>;
  hideConsole: boolean;
}

export interface BuildConfig {
  command: string;
  args: string[];
  workingDir?: string | null;
}

export interface FreshnessInfo {
  exeExists: boolean;
  exeModifiedAt?: number | null;
  sourceModifiedAt?: number | null;
  sourceIsNewer: boolean;
  hint: string;
}

export interface McpMeta {
  configPath: string;
  serverName: string;
  pluginRoot: string;
  pluginId?: string | null;
  command: string;
  args: string[];
  uiResourceUri?: string | null;
  standaloneExe?: string | null;
}

export interface PeMetadata {
  fileDescription?: string | null;
  productName?: string | null;
  fileVersion?: string | null;
  companyName?: string | null;
  iconCachePath?: string | null;
  iconDataUrl?: string | null;
}

export interface AppEntry {
  id: string;
  name: string;
  originalName: string;
  kind: AppKind;
  rootPath: string;
  entryPath: string;
  candidateExes: string[];
  profiles: LaunchProfile[];
  activeProfileId?: string | null;
  buildConfig?: BuildConfig | null;
  mcp?: McpMeta | null;
  peMeta: PeMetadata;
  group: string;
  tags: string[];
  note: string;
  pinned: boolean;
  addedAt: number;
  lastLaunchedAt?: number | null;
  lastOpenedAt?: number | null;
}

export interface WorkSet {
  id: string;
  name: string;
  description: string;
  appIds: string[];
  staggerMs: number;
}

export interface AppRegistryData {
  schemaVersion: number;
  apps: AppEntry[];
  groups: string[];
  workSets: WorkSet[];
}

export interface AppPreferences {
  theme: ThemeId;
  uiZoom: number;
  sidebarWidth: number;
  sidebarCollapsed: boolean;
  windowX?: number | null;
  windowY?: number | null;
  windowWidth: number;
  windowHeight: number;
  maximized: boolean;
  activeView: MainView;
  selectedAppId?: string | null;
  sidebarFilter: SidebarFilter;
  sidebarSort: SidebarSort;
  exitProcessPolicy: ExitProcessPolicy;
  minimizeToTray: boolean;
  mcpKeepaliveLimit: number;
  pollIntervalMs: number;
}

export interface DetectedAppCandidate {
  suggestedName: string;
  kind: AppKind;
  rootPath: string;
  entryPath: string;
  candidateExes: string[];
  buildConfig?: BuildConfig | null;
  mcp?: McpMeta | null;
  peMeta: PeMetadata;
  reason: string;
  alreadyAdded: boolean;
}

export interface BootstrapPayload {
  registry: AppRegistryData;
  preferences: AppPreferences;
  dataDir: string;
  version: string;
}

export interface AddAppResult {
  app: AppEntry;
  updatedExisting: boolean;
  registry: AppRegistryData;
}

export interface BatchAddResult {
  added: AppEntry[];
  updated: AppEntry[];
  errors: string[];
  registry: AppRegistryData;
}

export interface SourceTargetInfo {
  exePath: string;
  name: string;
  profileKind: string;
  sizeBytes: number;
  modifiedAt?: number | null;
  isPrimary: boolean;
}

export type LogStream = 'stdout' | 'stderr' | 'system';

export interface LogLine {
  seq: number;
  timestamp: number;
  stream: LogStream;
  text: string;
}

export interface LogLineEvent {
  appId: string;
  line: LogLine;
}

export interface LogSnapshot {
  appId: string;
  lines: LogLine[];
  totalBuffered: number;
  latestSeq: number;
}

export interface LaunchedInstance {
  pid: number;
  appId: string;
  profileId: string;
  profileName: string;
  exePath: string;
  startedAt: number;
}

export type BuildJobState = 'idle' | 'running' | 'succeeded' | 'failed' | 'cancelled';

export interface BuildJobSnapshot {
  appId: string;
  state: BuildJobState;
  pid?: number | null;
  commandDisplay: string;
  startedAt?: number | null;
  finishedAt?: number | null;
  exitCode?: number | null;
  message: string;
}

export const DEFAULT_PREFERENCES: AppPreferences = {
  theme: 'light',
  uiZoom: DEFAULT_UI_ZOOM,
  sidebarWidth: 296,
  sidebarCollapsed: false,
  windowX: null,
  windowY: null,
  windowWidth: 1320,
  windowHeight: 840,
  maximized: false,
  activeView: 'workbench',
  selectedAppId: null,
  sidebarFilter: 'all',
  sidebarSort: 'default',
  exitProcessPolicy: 'keep_external_stop_managed',
  minimizeToTray: false,
  mcpKeepaliveLimit: 5,
  pollIntervalMs: 1500,
};
