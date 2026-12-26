import type { AppEntry, BuildConfig, FreshnessInfo } from './types';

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

/** 解析当前应用实际可执行的构建指令（用户保存优先，缺失时回落后端智能推荐）。 */
export function resolveEffectiveBuildConfig(
  app: AppEntry,
  freshness?: FreshnessInfo | null,
): BuildConfig | null {
  if (app.buildConfig && app.buildConfig.command.trim()) {
    return app.buildConfig;
  }
  if (freshness?.recommendedBuild && freshness.recommendedBuild.command.trim()) {
    return freshness.recommendedBuild;
  }
  return null;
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
  switch (freshness.status) {
    case 'missing_release':
      return {
        label: freshness.hasDebugOnly ? '仅 Debug · 未构建 Release' : '未构建 Release',
        shortLabel: '未构建',
        tone: 'is-danger',
      };
    case 'outdated':
      return {
        label: freshness.versionMismatch ? '版本待更新' : '源码已更新',
        shortLabel: '待更新',
        tone: 'is-warn',
      };
    case 'up_to_date':
      return {
        label: '最新 Release',
        shortLabel: '最新',
        tone: 'is-ok',
      };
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
