/** app-platform 前后端统一强类型模型（与纯 Rust `src/model/` 严格对齐） */

export type AppKind = 'source_exe' | 'tauri_mcp' | 'tauri_source' | 'desktop_exe';
export type ThemeId = 'light' | 'dark' | 'clean_white';
export type MainView = 'workbench' | 'manage' | 'processes' | 'overview';
export type SidebarFilter =
  | 'all'
  | 'pinned'
  | 'running'
  | 'embedded'
  | 'source_exe'
  | 'desktop_exe'
  | 'tauri';
export type SidebarSort = 'default' | 'running_first' | 'recent' | 'name_asc' | 'group';
export type McpDataDirMode = 'share_native' | 'isolated_sandbox';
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

export function normalizeThemeId(theme: unknown): ThemeId {
  if (theme === 'dark') return 'dark';
  if (theme === 'clean_white' || theme === 'warm_beige') return 'clean_white';
  return 'light';
}

export function themeLabel(theme: ThemeId): string {
  switch (theme) {
    case 'light':
      return '暖纸浅色';
    case 'dark':
      return '深色模式';
    case 'clean_white':
      return '浅白模式';
  }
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

export type BuildFreshnessStatus = 'not_applicable' | 'missing_release' | 'outdated' | 'up_to_date';

export interface ArtifactCheckItem {
  label: string;
  path: string;
  exists: boolean;
  isRelease: boolean;
  modifiedAt?: number | null;
  isStale: boolean;
  optional?: boolean;
}

export interface BuildPreset {
  id: string;
  label: string;
  description: string;
  isDefault: boolean;
  config: BuildConfig;
}

export interface FreshnessInfo {
  exeExists: boolean;
  exeModifiedAt?: number | null;
  sourceModifiedAt?: number | null;
  sourceIsNewer: boolean;
  hint: string;
  status: BuildFreshnessStatus;
  isSourceProject: boolean;
  projectTech: string;
  releaseExists: boolean;
  hasDebugOnly: boolean;
  sourceVersion?: string | null;
  builtVersion?: string | null;
  versionMismatch: boolean;
  newestSourceFile?: string | null;
  gitHeadShort?: string | null;
  gitHeadTime?: number | null;
  gitDirty: boolean;
  artifacts: ArtifactCheckItem[];
  recommendedBuild?: BuildConfig | null;
  buildPresets?: BuildPreset[];
}

export interface BuildRefreshResult {
  app: AppEntry;
  registry: AppRegistryData;
  freshness: FreshnessInfo;
  targets: SourceTargetInfo[];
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

export interface AppReadmeDto {
  found: boolean;
  fileName?: string | null;
  filePath?: string | null;
  content: string;
  truncated: boolean;
  modifiedAt?: number | null;
  isPlainText: boolean;
}

export interface AppReadmeAssetDto {
  found: boolean;
  mime: string;
  dataUrl: string;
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
  verifiedArtifactSigs?: Record<string, string>;
}

export interface WorkSet {
  id: string;
  name: string;
  description: string;
  appIds: string[];
  staggerMs: number;
}

export interface WorkSetLaunchResult {
  workSetId: string;
  workSetName: string;
  launchedIds: string[];
  embeddedReadyIds: string[];
  skippedRunningIds: string[];
  errors: string[];
  message: string;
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
  mcpDataDirMode: McpDataDirMode;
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
  openSettings?: boolean;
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

export type LaunchSource = 'platform' | 'external' | 'mcp_service';
export type RuntimeStatus = 'stopped' | 'running' | 'multi_instance' | 'embedded_active';

export interface ProcessNodeDto {
  pid: number;
  parentPid: number;
  name: string;
  exePath: string;
  source: LaunchSource;
  cpuPercent: number;
  memoryBytes: number;
  startedAt?: number | null;
  windowTitle?: string | null;
  hasVisibleWindow: boolean;
  isServiceOrRestricted: boolean;
  children: ProcessNodeDto[];
}

export interface AppRuntimeSnapshot {
  appId: string;
  status: RuntimeStatus;
  instanceCount: number;
  totalProcessCount: number;
  totalCpuPercent: number;
  totalMemoryBytes: number;
  earliestStartedAt?: number | null;
  hasPlatformInstance: boolean;
  hasExternalInstance: boolean;
  mcpEmbeddedActive: boolean;
  mcpPid?: number | null;
  primaryWindowTitle?: string | null;
  roots: ProcessNodeDto[];
}

export interface ProcessEventRecord {
  id: number;
  timestamp: number;
  appId: string;
  appName: string;
  kind: string;
  detail: string;
}

export interface RuntimeOverviewSnapshot {
  collectedAt: number;
  runningAppCount: number;
  embeddedAppCount: number;
  totalProcessCount: number;
  totalCpuPercent: number;
  totalMemoryBytes: number;
  apps: AppRuntimeSnapshot[];
  recentEvents: ProcessEventRecord[];
}

export interface ProcessActionResult {
  ok: boolean;
  appId: string;
  affectedPids: number[];
  action: string;
  message: string;
}

export interface McpEmbeddedSessionDto {
  appId: string;
  serverName: string;
  pid: number;
  alive: boolean;
  uiResourceUri?: string | null;
  html: string;
  lastError?: string | null;
}

export interface McpSessionSummaryDto {
  appId: string;
  serverName: string;
  pid: number;
  alive: boolean;
  uiResourceUri?: string | null;
  lastError?: string | null;
}

export const EMPTY_RUNTIME_OVERVIEW: RuntimeOverviewSnapshot = {
  collectedAt: 0,
  runningAppCount: 0,
  embeddedAppCount: 0,
  totalProcessCount: 0,
  totalCpuPercent: 0,
  totalMemoryBytes: 0,
  apps: [],
  recentEvents: [],
};

export function formatMemoryMb(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 MB';
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} GB`;
  if (mb >= 10) return `${Math.round(mb)} MB`;
  return `${mb.toFixed(1)} MB`;
}

export function formatUptime(startedAtSec?: number | null): string {
  if (!startedAtSec || startedAtSec <= 0) return '-';
  const secs = Math.max(0, Math.floor(Date.now() / 1000) - startedAtSec);
  if (secs < 60) return `${secs}s`;
  const mins = Math.floor(secs / 60);
  if (mins < 60) return `${mins}m`;
  const hours = Math.floor(mins / 60);
  const remMins = mins % 60;
  return `${hours}h${remMins}m`;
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
  mcpDataDirMode: 'share_native',
  pollIntervalMs: 1500,
};
