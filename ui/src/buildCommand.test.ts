import { describe, expect, it } from 'vitest';
import {
  collectSelectableBuildPresets,
  formatBuildCommand,
  getFreshnessBadgeMeta,
  needsBuildForBatchMode,
  parseBuildCommand,
  pickDefaultPresetId,
  resolveBatchBuildConfig,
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
      label: 'MCP 未构建',
      shortLabel: '未构建',
      tone: 'is-danger',
    });
    expect(
      getFreshnessBadgeMeta(
        makeFreshness({
          projectTech: 'Rust / Cargo',
          status: 'missing_release',
          hasDebugOnly: true,
        }),
      ),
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

  it('handles selectable build presets and distinguishes mcp_default vs full_all batch modes', () => {
    const mcpCfg = {
      command: 'powershell',
      args: ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'scripts/build-release.ps1', '-Target', 'agy,mcp'],
      workingDir: 'D:\\Workspace\\Demo',
    };
    const fullCfg = {
      command: 'powershell',
      args: ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'scripts/build-release.ps1'],
      workingDir: 'D:\\Workspace\\Demo',
    };
    const fresh = makeFreshness({
      status: 'up_to_date',
      artifacts: [
        { label: 'MCP 服务', path: 'mcp.exe', exists: true, isRelease: true, isStale: false, optional: false },
        { label: '桌面 Release', path: 'app.exe', exists: false, isRelease: true, isStale: true, optional: true },
      ],
      buildPresets: [
        { id: 'mcp_default', label: 'MCP 服务 + 前端（默认）', description: '仅构 MCP', isDefault: true, config: mcpCfg },
        { id: 'full_all', label: '全套构建（前端 + MCP + 桌面 Release）', description: '全套', isDefault: false, config: fullCfg },
      ],
    });
    const app = makeApp();
    expect(pickDefaultPresetId(app, fresh)).toBe('mcp_default');
    expect(collectSelectableBuildPresets(app, fresh)).toHaveLength(2);
    expect(needsBuildForBatchMode(fresh, 'mcp_default')).toBe(false);
    expect(needsBuildForBatchMode(fresh, 'full_all')).toBe(true);
    expect(resolveBatchBuildConfig(app, fresh, 'mcp_default')).toEqual(mcpCfg);
    expect(resolveBatchBuildConfig(app, fresh, 'full_all')).toEqual(fullCfg);
  });
});
