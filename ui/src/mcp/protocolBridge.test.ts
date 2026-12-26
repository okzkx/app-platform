import { describe, expect, it, vi } from 'vitest';
import type { AppPlatformTransport } from '../transport';
import { buildMcpHostContext, hasNativeWarmPaperMultiSurface } from './hostContext';
import {
  buildHostContextChangedNotification,
  handleEmbeddedMcpMessage,
} from './protocolBridge';

describe('SEP-1865 MCP host bridge & theme sync', () => {
  it('maps warm paper, dark, and clean white themes to standard SEP-1865 variables', () => {
    const warm = buildMcpHostContext('light');
    expect(warm.theme).toBe('light');
    expect(warm.styles.variables['--color-background-primary']).toBe('#f8f4d8');
    expect(warm.styles.variables['--color-background-secondary']).toBe('#fcfcf3');
    expect(warm.styles.variables['--color-text-info']).toBe('#1b568e');

    const dark = buildMcpHostContext('dark');
    expect(dark.theme).toBe('dark');
    expect(dark.styles.variables['--color-background-primary']).toBe('#121418');

    const cleanWhite = buildMcpHostContext('clean_white');
    expect(cleanWhite.theme).toBe('light');
    expect(cleanWhite.styles.variables['--color-background-primary']).toBe('#f8f9fb');
    expect(cleanWhite.styles.variables['--color-background-secondary']).toBe('#ffffff');
    expect(cleanWhite.styles.variables['--color-background-tertiary']).toBe('#eaeef4');
    expect(cleanWhite.styles.variables['--color-text-info']).toBe('#1f5fa6');

    const notif = buildHostContextChangedNotification('dark');
    expect(notif.method).toBe('ui/notifications/host-context-changed');
    expect(notif.params.theme).toBe('dark');

    // 针对已自带多表面暖纸兜底的子应用（projects-mgr / dsh-dashboard），light/dark 清空 secondary 避免漂白顶栏与侧栏
    expect(
      hasNativeWarmPaperMultiSurface('--bg-rail: var(--color-background-secondary, #f4efd2); --bg-topbar: #f2eccd;'),
    ).toBe(true);
    expect(hasNativeWarmPaperMultiSurface('--bg-surface: var(--color-background-secondary, #f6f7f9);')).toBe(false);

    const warmNative = buildMcpHostContext('light', { preserveNativeSecondary: true });
    expect(warmNative.styles.variables['--color-background-primary']).toBe('#f8f4d8');
    expect(warmNative.styles.variables['--color-background-secondary']).toBe('');
    expect(buildMcpHostContext('dark', { preserveNativeSecondary: true }).styles.variables['--color-background-secondary']).toBe('');
    expect(buildMcpHostContext('clean_white', { preserveNativeSecondary: true }).styles.variables['--color-background-secondary']).toBe('#ffffff');
  });

  it('handles ui/initialize, tools/call, and notifications cleanly', async () => {
    const mcpCallTool = vi.fn(async () => ({
      structuredContent: { data: { ok: true } },
    }));
    const transport = {
      mcpCallTool,
      mcpReadResource: vi.fn(async () => ({ contents: [] })),
      openInExplorer: vi.fn(async () => {}),
    } as unknown as AppPlatformTransport;

    const initResp = await handleEmbeddedMcpMessage(
      'app_pm',
      { jsonrpc: '2.0', id: 1, method: 'ui/initialize', params: { protocolVersion: '2025-11-21' } },
      'light',
      transport,
    );
    expect(initResp?.id).toBe(1);
    expect((initResp?.result as { hostContext: { theme: string } }).hostContext.theme).toBe('light');

    // 通知无 id 不应回包
    const notifResp = await handleEmbeddedMcpMessage(
      'app_pm',
      { jsonrpc: '2.0', method: 'ui/notifications/initialized', params: {} },
      'light',
      transport,
    );
    expect(notifResp).toBeNull();

    const callResp = await handleEmbeddedMcpMessage(
      'app_pm',
      {
        jsonrpc: '2.0',
        id: 2,
        method: 'tools/call',
        params: { name: 'pm_workspace_bootstrap', arguments: { force: false } },
      },
      'light',
      transport,
    );
    expect(mcpCallTool).toHaveBeenCalledWith('app_pm', 'pm_workspace_bootstrap', { force: false });
    expect(callResp?.error).toBeUndefined();
  });
});
