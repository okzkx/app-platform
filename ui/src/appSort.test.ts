import { describe, expect, it } from 'vitest';
import {
  formatRelativeUsed,
  getAppRecentTimestamp,
  sortMonitoredApps,
} from './appSort';
import type { AppEntry } from './types';

function makeApp(overrides: Partial<AppEntry> & { id: string; name: string }): AppEntry {
  return {
    originalName: overrides.name,
    kind: 'desktop_exe',
    rootPath: `C:\\Apps\\${overrides.id}`,
    entryPath: `C:\\Apps\\${overrides.id}\\app.exe`,
    candidateExes: [],
    profiles: [],
    peMeta: {},
    group: '默认分组',
    tags: [],
    note: '',
    pinned: false,
    addedAt: 100,
    ...overrides,
  };
}

describe('appSort', () => {
  const sampleApps: AppEntry[] = [
    makeApp({
      id: 'a_old',
      name: 'Beta Tool',
      group: '工具',
      addedAt: 100,
      lastOpenedAt: 500,
    }),
    makeApp({
      id: 'b_recent',
      name: 'Alpha App',
      group: '源码工程',
      addedAt: 200,
      lastLaunchedAt: 900,
    }),
    makeApp({
      id: 'c_pinned_older',
      name: 'Zeta Pin',
      group: '效率插件',
      pinned: true,
      addedAt: 300,
      lastOpenedAt: 600,
    }),
    makeApp({
      id: 'd_pinned_newer',
      name: 'Gamma Pin',
      group: '工具',
      pinned: true,
      addedAt: 150,
      lastOpenedAt: 800,
    }),
  ];

  it('always keeps pinned apps ahead of unpinned apps and sorts both groups by recent usage', () => {
    const res = sortMonitoredApps(sampleApps, 'recent', () => false);
    expect(res.map((a) => a.id)).toEqual([
      'd_pinned_newer',
      'c_pinned_older',
      'b_recent',
      'a_old',
    ]);
    expect(getAppRecentTimestamp(sampleApps[1])).toBe(900);
  });

  it('prioritizes running apps within each pin tier under running_first mode', () => {
    const res = sortMonitoredApps(
      sampleApps,
      'running_first',
      (id) => id === 'a_old' || id === 'c_pinned_older',
    );
    expect(res.map((a) => a.id)).toEqual([
      'c_pinned_older',
      'd_pinned_newer',
      'a_old',
      'b_recent',
    ]);
  });

  it('supports name_asc, group, and default ordering while preserving pin priority', () => {
    const byName = sortMonitoredApps(sampleApps, 'name_asc', () => false);
    expect(byName.map((a) => a.id)).toEqual([
      'd_pinned_newer',
      'c_pinned_older',
      'b_recent',
      'a_old',
    ]);

    const byGroup = sortMonitoredApps(sampleApps, 'group', () => false);
    expect(byGroup.slice(0, 2).every((a) => a.pinned)).toBe(true);
    expect(byGroup[2].group).toBe('工具');
    expect(byGroup[3].group).toBe('源码工程');

    const byDefault = sortMonitoredApps(sampleApps, 'default', () => false);
    expect(byDefault.map((a) => a.id)).toEqual([
      'd_pinned_newer',
      'c_pinned_older',
      'a_old',
      'b_recent',
    ]);
  });

  it('formats relative usage timestamps concisely in Chinese', () => {
    const now = 1_766_500_000;
    expect(formatRelativeUsed(0, now)).toBe('未使用');
    expect(formatRelativeUsed(now - 15, now)).toBe('刚刚');
    expect(formatRelativeUsed(now - 300, now)).toBe('5分钟前');
    expect(formatRelativeUsed(now - 7200, now)).toBe('2小时前');
    expect(formatRelativeUsed(now - 86400 * 3, now)).toBe('3天前');
  });
});
