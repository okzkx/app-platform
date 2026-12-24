import type { ThemeId } from '../types';

export interface McpHostContextPayload {
  theme: 'light' | 'dark';
  displayMode: 'inline';
  availableDisplayModes: ['inline'];
  styles: {
    variables: Record<string, string>;
  };
}

/**
 * 将 `app-platform` 的三套主题（暖纸 / 深色 / 羊皮纸）精准映射为 SEP-1865 标准宿主 CSS 变量，
 * 使内嵌的 `projects-mgr` / `agent-mgr` / `agy-scenes` 等应用自动贴合当前画布且彻底杜绝暗/亮错配。
 */
export function buildMcpHostContext(themeId: ThemeId): McpHostContextPayload {
  const fontVars = {
    '--font-sans': '"Inter Variable"',
    '--font-mono': '"JetBrains Mono Variable"',
  };

  if (themeId === 'dark') {
    return {
      theme: 'dark',
      displayMode: 'inline',
      availableDisplayModes: ['inline'],
      styles: {
        variables: {
          ...fontVars,
          '--color-background-primary': '#121418',
          '--color-background-secondary': '#181b21',
          '--color-background-tertiary': '#20242d',
          '--color-text-primary': '#ebedf2',
          '--color-text-secondary': '#9aa3b2',
          '--color-text-tertiary': '#6d7687',
          '--color-border-primary': '#282d38',
          '--color-border-secondary': '#1f232c',
          '--color-text-info': '#6ea0ff',
          '--color-text-success': '#34d399',
          '--color-text-warning': '#f5b841',
          '--color-text-danger': '#f87171',
        },
      },
    };
  }

  if (themeId === 'warm_beige') {
    return {
      theme: 'light',
      displayMode: 'inline',
      availableDisplayModes: ['inline'],
      styles: {
        variables: {
          ...fontVars,
          '--color-background-primary': '#fbf8ee',
          '--color-background-secondary': '#fffdf7',
          '--color-background-tertiary': '#efe6ce',
          '--color-text-primary': '#252017',
          '--color-text-secondary': '#5a503e',
          '--color-text-tertiary': '#827660',
          '--color-border-primary': '#e1d6b8',
          '--color-border-secondary': '#ebe1c9',
          '--color-text-info': '#1e6a9e',
          '--color-text-success': '#157a55',
          '--color-text-warning': '#a8600b',
          '--color-text-danger': '#be2a46',
        },
      },
    };
  }

  // 默认暖纸浅色主视觉
  return {
    theme: 'light',
    displayMode: 'inline',
    availableDisplayModes: ['inline'],
    styles: {
      variables: {
        ...fontVars,
        '--color-background-primary': '#f8f4d8',
        '--color-background-secondary': '#fcfcf3',
        '--color-background-tertiary': '#efe9ca',
        '--color-text-primary': '#2c2a24',
        '--color-text-secondary': '#5a574d',
        '--color-text-tertiary': '#7f7b6e',
        '--color-border-primary': '#ddd6b8',
        '--color-border-secondary': '#eae4ca',
        '--color-text-info': '#1b568e',
        '--color-text-success': '#16794f',
        '--color-text-warning': '#a6520a',
        '--color-text-danger': '#c23030',
      },
    },
  };
}
