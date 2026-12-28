import { describe, expect, it } from 'vitest';
import { buildPaletteItems, fuzzyScore } from './paletteSearch';
import { PLATFORM_SHORTCUTS } from './shortcuts';
import type { AppEntry } from './types';

describe('PLATFORM_SHORTCUTS single source of truth', () => {
  it('has zero duplicate shortcut combos or ids', () => {
    const ids = new Set<string>();
    const combos = new Set<string>();
    for (const s of PLATFORM_SHORTCUTS) {
      expect(ids.has(s.id)).toBe(false);
      expect(combos.has(s.combo.toLowerCase())).toBe(false);
      ids.add(s.id);
      combos.add(s.combo.toLowerCase());
    }
    expect(PLATFORM_SHORTCUTS.length).toBeGreaterThanOrEqual(11);
    expect(combos.has('ctrl+,')).toBe(true);
  });
});

describe('paletteSearch fuzzy ranking', () => {
  const sampleApps: AppEntry[] = [
    {
      id: 'app_bevy',
      name: 'bevy (ash_renderer)',
      originalName: 'bevy (ash_renderer)',
      kind: 'source_exe',
      rootPath: 'F:\\okzkx\\bevy',
      entryPath: 'F:\\okzkx\\bevy\\target\\release\\ash_renderer.exe',
      candidateExes: [],
      profiles: [],
      peMeta: {},
      group: '源码工程',
      tags: ['Vulkan'],
      note: '',
      pinned: false,
      addedAt: 100,
    },
    {
      id: 'app_pm',
      name: 'Projects Mgr',
      originalName: 'Projects Mgr',
      kind: 'tauri_mcp',
      rootPath: 'F:\\okzkx\\projects-mgr',
      entryPath: 'F:\\okzkx\\projects-mgr',
      candidateExes: [],
      profiles: [],
      peMeta: {},
      group: '效率插件',
      tags: ['MCP'],
      note: '',
      pinned: true,
      addedAt: 200,
    },
  ];

  it('matches subsequence abbreviations and ranks exact/prefix matches highest', () => {
    expect(fuzzyScore('pm', 'Projects Mgr')).toBeGreaterThan(0);
    expect(fuzzyScore('bevy', 'bevy (ash_renderer)')).toBeGreaterThan(
      fuzzyScore('ash', 'bevy (ash_renderer)'),
    );
    expect(fuzzyScore('zzz_nonexistent', 'Projects Mgr')).toBe(0);
  });

  it('builds app, workset, and command entries with appropriate enter hints', () => {
    const activeItems = buildPaletteItems(
      'projects',
      sampleApps,
      [],
      {},
      new Set(['app_pm']),
    );
    expect(activeItems[0]?.id).toBe('app:app_pm');
    expect(activeItems[0]?.actionHint).toBe('回车：进入右侧直显');

    const idleItems = buildPaletteItems('projects', sampleApps, [], {}, new Set());
    expect(idleItems[0]?.id).toBe('app:app_pm');
    expect(idleItems[0]?.actionHint).toBe('回车：查看应用介绍');

    const darkCmds = buildPaletteItems('深色', sampleApps, [], {}, new Set());
    expect(darkCmds.some((i) => i.commandId === 'theme:dark')).toBe(true);

    const whiteCmds = buildPaletteItems('浅白', sampleApps, [], {}, new Set());
    expect(whiteCmds.some((i) => i.commandId === 'theme:clean_white')).toBe(true);
  });
});
