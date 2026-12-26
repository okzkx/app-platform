import type { AppEntry, BuildConfig, BuildPreset, FreshnessInfo } from './types';

export type BatchBuildMode = 'mcp_default' | 'full_all';

export interface BatchBuildProgress {
  active: boolean;
  mode: BatchBuildMode;
  total: number;
  completed: number;
  succeeded: number;
  failed: number;
  currentAppId: string | null;
  currentAppName: string | null;
}

/** 将 BuildConfig 格式化为便于展示与复制的命令行字符串（含空格参数自动加双引号）。 */
export function formatBuildCommand(cfg?: BuildConfig | null): string {
  if (!cfg || !cfg.command.trim()) return '';
  const parts = [cfg.command.trim(), ...cfg.args].map((part) => {
    if (/\s/.test(part) && !(part.startsWith('"') && part.endsWith('"'))) {
      return `"${part}"`;
    }
    return part;
  });
  return parts.join(' ');
}

/** 按空格切分命令行字符串（支持单双引号包裹含空格路径或参数）。 */
export function parseShellArgs(raw: string): string[] {
  const result: string[] = [];
  let cur = '';
  let quote: '"' | "'" | null = null;
  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i];
    if (quote) {
      if (ch === quote) quote = null;
      else cur += ch;
    } else if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (/\s/.test(ch)) {
      if (cur.length > 0) {
        result.push(cur);
        cur = '';
      }
    } else {
      cur += ch;
    }
  }
  if (cur.length > 0) result.push(cur);
  return result;
}

/** 将用户输入的单行构建指令解析为 BuildConfig。 */
export function parseBuildCommand(
  raw: string,
  workingDir?: string | null,
): BuildConfig | null {
  const parts = parseShellArgs(raw.trim());
  if (parts.length === 0) return null;
  return {
    command: parts[0],
    args: parts.slice(1),
    workingDir: workingDir?.trim() || null,
  };
}

/** 规范化比较两套 BuildConfig 是否指向同一指令。 */
export function buildConfigEquals(a?: BuildConfig | null, b?: BuildConfig | null): boolean {
  if (!a || !b) return false;
  return formatBuildCommand(a).trim() === formatBuildCommand(b).trim();
}

/** 解析当前应用实际可执行的默认构建指令（用户保存优先，缺失时回落后端智能推荐）。 */
export function resolveEffectiveBuildConfig(
  app: AppEntry,
  freshness?: FreshnessInfo | null,
): BuildConfig | null {
  if (app.buildConfig && app.buildConfig.command.trim()) {
    return app.buildConfig;
  }
  const defaultPreset = freshness?.buildPresets?.find((p) => p.isDefault);
  if (defaultPreset?.config.command.trim()) {
    return defaultPreset.config;
  }
  if (freshness?.recommendedBuild && freshness.recommendedBuild.command.trim()) {
    return freshness.recommendedBuild;
  }
  return null;
}

/** 构造可供前端下拉选择的构建方案列表（自动并入用户自定义已保存指令，确保默认方案排在最前）。 */
export function collectSelectableBuildPresets(
  app: AppEntry,
  freshness?: FreshnessInfo | null,
): BuildPreset[] {
  const presets: BuildPreset[] = [...(freshness?.buildPresets ?? [])];
  if (presets.length === 0 && freshness?.recommendedBuild?.command.trim()) {
    presets.push({
      id: 'recommended',
      label: '推荐默认方案',
      description: '使用系统自动推断的推荐构建指令',
      isDefault: true,
      config: freshness.recommendedBuild,
    });
  }
  if (
    app.buildConfig &&
    app.buildConfig.command.trim() &&
    !presets.some((p) => buildConfigEquals(p.config, app.buildConfig))
  ) {
    presets.unshift({
      id: '__custom__',
      label: '自定义指令（已保存）',
      description: '你在配置页或编辑弹窗手动保存的构建指令',
      isDefault: true,
      config: app.buildConfig,
    });
  }
  return presets;
}

/** 解析单应用当前默认应选中的构建方案 ID。 */
export function pickDefaultPresetId(
  app: AppEntry,
  freshness?: FreshnessInfo | null,
): string {
  const presets = collectSelectableBuildPresets(app, freshness);
  if (presets.length === 0) return '';
  if (app.buildConfig && app.buildConfig.command.trim()) {
    const matched = presets.find((p) => buildConfigEquals(p.config, app.buildConfig));
    if (matched) return matched.id;
  }
  return presets.find((p) => p.isDefault)?.id ?? presets[0].id;
}

/** 按全局批量模式（`mcp_default` 默认仅 MCP 服务+前端 / `full_all` 含桌面 Release 全套）挑选单个工程的构建指令。 */
export function resolveBatchBuildConfig(
  app: AppEntry,
  freshness: FreshnessInfo | undefined,
  mode: BatchBuildMode,
): BuildConfig | null {
  if (mode === 'full_all') {
    const full = freshness?.buildPresets?.find((p) => p.id === 'full_all');
    if (full?.config.command.trim()) return full.config;
  } else {
    const mcpDef = freshness?.buildPresets?.find((p) => p.isDefault);
    if (mcpDef?.config.command.trim()) return mcpDef.config;
  }
  return resolveEffectiveBuildConfig(app, freshness);
}

/** 判断某应用在指定批量模式下是否需要更新构建。 */
export function needsBuildForBatchMode(
  freshness: FreshnessInfo | undefined,
  mode: BatchBuildMode,
): boolean {
  if (!freshness || !freshness.isSourceProject || freshness.status === 'not_applicable') {
    return false;
  }
  if (freshness.status === 'missing_release' || freshness.status === 'outdated') {
    return true;
  }
  if (mode === 'full_all') {
    return freshness.artifacts.some((a) => !a.exists || !a.isRelease || a.isStale);
  }
  return false;
}

export interface FreshnessBadgeMeta {
  label: string;
  shortLabel: string;
  tone: 'is-ok' | 'is-warn' | 'is-danger' | 'is-info';
}

/** 将源码构建新鲜度状态映射为简洁中文徽标与色阶。 */
export function getFreshnessBadgeMeta(
  freshness?: FreshnessInfo | null,
  isBuilding = false,
): FreshnessBadgeMeta | null {
  if (isBuilding) {
    return { label: '构建中...', shortLabel: '构建中', tone: 'is-info' };
  }
  if (!freshness || !freshness.isSourceProject || freshness.status === 'not_applicable') {
    return null;
  }
  const isTauriMcp = freshness.projectTech === 'Tauri v2 + MCP';
  switch (freshness.status) {
    case 'missing_release':
      return {
        label: isTauriMcp
          ? 'MCP 未构建'
          : freshness.hasDebugOnly
            ? '仅 Debug · 未构建 Release'
            : '未构建 Release',
        shortLabel: '未构建',
        tone: 'is-danger',
      };
    case 'outdated':
      return {
        label: freshness.versionMismatch
          ? '版本待更新'
          : isTauriMcp
            ? 'MCP 待更新'
            : '源码已更新',
        shortLabel: '待更新',
        tone: 'is-warn',
      };
    case 'up_to_date': {
      const hasOptionalPending =
        isTauriMcp &&
        freshness.artifacts.some((a) => a.optional && (!a.exists || a.isStale));
      return {
        label: isTauriMcp ? (hasOptionalPending ? 'MCP 最新' : '全套最新') : '最新 Release',
        shortLabel: '最新',
        tone: 'is-ok',
      };
    }
    default:
      return null;
  }
}

export function formatShortTimestamp(tsSec?: number | null): string {
  if (!tsSec || !Number.isFinite(tsSec) || tsSec <= 0) return '-';
  const d = new Date(tsSec * 1000);
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  const dd = String(d.getDate()).padStart(2, '0');
  const hh = String(d.getHours()).padStart(2, '0');
  const mi = String(d.getMinutes()).padStart(2, '0');
  return `${mm}-${dd} ${hh}:${mi}`;
}
