import { describe, expect, it } from 'vitest';
import { clampUiZoom, appKindLabel, normalizeThemeId, themeLabel } from './types';

describe('types helpers', () => {
  it('clamps ui zoom to 0.8-1.5 safely', () => {
    expect(clampUiZoom(0.4)).toBe(0.8);
    expect(clampUiZoom(1.0)).toBe(1.0);
    expect(clampUiZoom(1.30004)).toBe(1.3);
    expect(clampUiZoom(2.1)).toBe(1.5);
    expect(clampUiZoom(Number.NaN)).toBe(1.0);
  });

  it('normalizes legacy warm_beige to clean_white and exposes plain Chinese theme labels', () => {
    expect(normalizeThemeId('light')).toBe('light');
    expect(normalizeThemeId('dark')).toBe('dark');
    expect(normalizeThemeId('clean_white')).toBe('clean_white');
    expect(normalizeThemeId('warm_beige')).toBe('clean_white');
    expect(normalizeThemeId('unknown')).toBe('light');

    expect(themeLabel('light')).toBe('暖纸浅色');
    expect(themeLabel('dark')).toBe('深色模式');
    expect(themeLabel('clean_white')).toBe('浅白模式');
  });

  it('returns plain Chinese labels for all four app kinds', () => {
    expect(appKindLabel('source_exe')).toBe('源码 EXE');
    expect(appKindLabel('tauri_mcp')).toBe('Tauri / MCP 内嵌');
    expect(appKindLabel('tauri_source')).toBe('Tauri 源码');
    expect(appKindLabel('desktop_exe')).toBe('普通软件');
  });
});
