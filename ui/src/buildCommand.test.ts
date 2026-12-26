import { describe, expect, it } from 'vitest';
import {
  formatBuildCommand,
  getFreshnessBadgeMeta,
  parseBuildCommand,
  resolveEffectiveBuildConfig,
} from './buildCommand';
import type { AppEntry, FreshnessInfo } from './types';

function makeApp(overrides: Partial<AppEntry> = {}): AppEntry {
  return {
    id: 'app_1',
    name: 'Demo',
    originalName: 'Demo',
    kind: 'tauri_mcp',
    rootPath: 'D:\\Workspace\\Demo',
    entryPath: 'D:\\Workspace\\Demo',
    candidateExes: [],
    profiles: [],
    peMeta: {},
    group: '效率插件',
    tags: [],
    note: '',
    pinned: false,
    addedAt: 1000,
    ...overrides,
  };
}

function makeFreshness(overrides: Partial<FreshnessInfo> = {}): FreshnessInfo {
  return {
    exeExists: true,
    sourceIsNewer: false,
    hint: '',
    status: 'up_to_date',
    isSourceProject: true,
    projectTech: 'Tauri v2 + MCP',
    releaseExists: true,
    hasDebugOnly: false,
    versionMismatch: false,
    gitDirty: false,
    artifacts: [],
    ...overrides,
  };
}

describe('buildCommand helpers', () => {
  it('formats and parses build commands preserving quoted arguments with spaces', () => {
    const cfg = {
      command: 'powershell',
      args: ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'scripts/build release.ps1'],
      workingDir: 'D:\\Workspace\\Demo',
    };
    const formatted = formatBuildCommand(cfg);
    expect(formatted).toBe(
      'powershell -NoProfile -ExecutionPolicy Bypass -File "scripts/build release.ps1"',
    );
    const parsed = parseBuildCommand(formatted, 'D:\\Workspace\\Demo');
    expect(parsed).toEqual(cfg);
    expect(parseBuildCommand('   ')).toBeNull();
  });

  it('prefers saved app buildConfig and falls back to recommendedBuild', () => {
    const rec = { command: 'npm', args: ['run', 'tauri:build'], workingDir: 'D:\\Workspace\\Demo' };
    const custom = { command: 'cargo', args: ['build', '--release'], workingDir: 'D:\\Workspace\\Demo' };
    const fresh = makeFreshness({ recommendedBuild: rec });

    expect(resolveEffectiveBuildConfig(makeApp(), fresh)).toEqual(rec);
    expect(resolveEffectiveBuildConfig(makeApp({ buildConfig: custom }), fresh)).toEqual(custom);
  });

  it('maps freshness states and building flag to accurate Chinese badge metadata', () => {
    expect(getFreshnessBadgeMeta(makeFreshness({ status: 'up_to_date' }), true)).toEqual({
      label: '构建中...',
      shortLabel: '构建中',
      tone: 'is-info',
    });
    expect(
      getFreshnessBadgeMeta(makeFreshness({ status: 'missing_release', hasDebugOnly: false })),
    ).toEqual({
      label: '未构建 Release',
      shortLabel: '未构建',
      tone: 'is-danger',
    });
    expect(
      getFreshnessBadgeMeta(makeFreshness({ status: 'missing_release', hasDebugOnly: true })),
    ).toEqual({
      label: '仅 Debug · 未构建 Release',
      shortLabel: '未构建',
      tone: 'is-danger',
    });
    expect(
      getFreshnessBadgeMeta(makeFreshness({ status: 'outdated', versionMismatch: true })),
    ).toEqual({
      label: '版本待更新',
      shortLabel: '待更新',
      tone: 'is-warn',
    });
    expect(
      getFreshnessBadgeMeta(makeFreshness({ status: 'not_applicable', isSourceProject: false })),
    ).toBeNull();
  });
});
