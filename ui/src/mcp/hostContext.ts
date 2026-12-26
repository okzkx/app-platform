import type { ThemeId } from '../types';

export interface McpHostContextPayload {
  theme: 'light' | 'dark';
  displayMode: 'inline';
  availableDisplayModes: ['inline'];
  styles: {
    variables: Record<string, string>;
  };
}

export interface McpHostContextOptions {
  /**
   * 针对已自带多层级暖纸/深色兜底色板的子应用（如 projects-mgr / dsh-dashboard / agy-scenes），
   * 在 light/dark 模式下传空串清空 `--color-background-secondary`，防止把子应用的顶栏与侧栏漂白成纯卡片色。
   */
  preserveNativeSecondary?: boolean;
}

/**
 * 探测内嵌单文件 MCP 应用是否自带暖纸多表面（顶栏 + 侧栏）原生色板。
 * 第三方或无暖纸兜底的插件（如 agy-art-studio）返回 false，仍接收完整三槽暖纸变量。
 */
export function hasNativeWarmPaperMultiSurface(html: string | null | undefined): boolean {
  if (!html) return false;
  const hasMultiTokens =
    (html.includes('--bg-rail') || html.includes('--ae-bg-rail')) &&
    (html.includes('--bg-topbar') || html.includes('--ae-bg-topbar'));
  const hasWarmPalette = html.includes('#f4efd2') || html.includes('#f2eccd');
  return hasMultiTokens && hasWarmPalette;
}

/**
 * 将 `app-platform` 的三套主题（暖纸 / 深色 / 浅白）精准映射为 SEP-1865 标准宿主 CSS 变量，
 * 使内嵌的 `projects-mgr` / `dsh-dashboard` / `agent-mgr` / `agy-scenes` 等应用自动贴合当前画布且彻底杜绝暗/亮错配与顶栏侧栏漂白。
 */
export function buildMcpHostContext(
  themeId: ThemeId,
  options?: McpHostContextOptions,
): McpHostContextPayload {
  const preserveSecondary = Boolean(options?.preserveNativeSecondary);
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
          '--color-background-secondary': preserveSecondary ? '' : '#181b21',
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

  if (themeId === 'clean_white') {
    return {
      theme: 'light',
      displayMode: 'inline',
      availableDisplayModes: ['inline'],
      styles: {
        variables: {
          ...fontVars,
          '--color-background-primary': '#f8f9fb',
          '--color-background-secondary': '#ffffff',
          '--color-background-tertiary': '#eaeef4',
          '--color-text-primary': '#1a1d22',
          '--color-text-secondary': '#4f5664',
          '--color-text-tertiary': '#7b8392',
          '--color-border-primary': '#dce1e9',
          '--color-border-secondary': '#e8ecf2',
          '--color-text-info': '#1f5fa6',
          '--color-text-success': '#157f56',
          '--color-text-warning': '#b05a0c',
          '--color-text-danger': '#c42b3c',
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
        '--color-background-secondary': preserveSecondary ? '' : '#fcfcf3',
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
