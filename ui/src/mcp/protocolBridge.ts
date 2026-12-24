import type { AppPlatformTransport } from '../transport';
import type { ThemeId } from '../types';
import { buildMcpHostContext, type McpHostContextOptions } from './hostContext';

export interface JsonRpcRequestLike {
  jsonrpc?: string;
  id?: string | number | null;
  method?: string;
  params?: Record<string, unknown>;
}

export interface JsonRpcResponseLike {
  jsonrpc: '2.0';
  id: string | number | null;
  result?: unknown;
  error?: { code: number; message: string };
}

/**
 * 处理内嵌 MCP App `<iframe>` 发来的 SEP-1865 JSON-RPC 2.0 `postMessage` 请求。
 * 返回 `null` 表示该消息是无需回包的通知（如 `ui/notifications/initialized`）。
 */
export async function handleEmbeddedMcpMessage(
  appId: string,
  msg: JsonRpcRequestLike,
  themeId: ThemeId,
  transport: AppPlatformTransport,
  hostContextOptions?: McpHostContextOptions,
): Promise<JsonRpcResponseLike | null> {
  if (!msg || msg.jsonrpc !== '2.0' || typeof msg.method !== 'string') {
    return null;
  }

  // 无 id 属于 JSON-RPC 通知，按协议不回包
  if (msg.id === undefined) {
    return null;
  }

  const id = msg.id;
  const params = (msg.params ?? {}) as Record<string, unknown>;

  try {
    switch (msg.method) {
      case 'ui/initialize': {
        const requestedProto =
          typeof params.protocolVersion === 'string' && params.protocolVersion.trim()
            ? params.protocolVersion
            : '2025-11-21';
        return {
          jsonrpc: '2.0',
          id,
          result: {
            protocolVersion: requestedProto,
            hostInfo: {
              name: 'app-platform',
              version: '0.1.0',
            },
            // 对齐 Antigravity Global 模式：不声明对话会话能力，开放工具/资源转发与安全外链
            hostCapabilities: {
              openLinks: {},
              serverTools: {},
              serverResources: {},
            },
            hostContext: buildMcpHostContext(themeId, hostContextOptions),
          },
        };
      }

      case 'ping':
        return { jsonrpc: '2.0', id, result: {} };

      case 'ui/request-display-mode':
        return { jsonrpc: '2.0', id, result: { mode: 'inline' } };

      case 'tools/call': {
        const name = typeof params.name === 'string' ? params.name : '';
        if (!name) {
          return {
            jsonrpc: '2.0',
            id,
            error: { code: -32602, message: 'tools/call 缺少工具名 name' },
          };
        }
        const args =
          params.arguments && typeof params.arguments === 'object'
            ? (params.arguments as Record<string, unknown>)
            : {};
        const result = await transport.mcpCallTool(appId, name, args);
        return { jsonrpc: '2.0', id, result };
      }

      case 'resources/read': {
        const uri = typeof params.uri === 'string' ? params.uri : '';
        if (!uri) {
          return {
            jsonrpc: '2.0',
            id,
            error: { code: -32602, message: 'resources/read 缺少 uri' },
          };
        }
        const result = await transport.mcpReadResource(appId, uri);
        return { jsonrpc: '2.0', id, result };
      }

      case 'ui/open-link': {
        const url = typeof params.url === 'string' ? params.url.trim() : '';
        if (url.startsWith('http://') || url.startsWith('https://')) {
          window.open(url, '_blank', 'noopener,noreferrer');
          return { jsonrpc: '2.0', id, result: {} };
        }
        if (url.startsWith('file:///')) {
          const decoded = decodeURIComponent(url.slice('file:///'.length)).replace(/\//g, '\\');
          await transport.openInExplorer(decoded).catch(() => {});
          return { jsonrpc: '2.0', id, result: {} };
        }
        return {
          jsonrpc: '2.0',
          id,
          error: { code: -32602, message: '仅允许打开 http(s) 外链或本地 file:// 定位' },
        };
      }

      case 'com.google.antigravity/toggle-aux-pane': {
        const uri = typeof params.uri === 'string' ? params.uri.trim() : '';
        if (uri.startsWith('file:///')) {
          const decoded = decodeURIComponent(uri.slice('file:///'.length)).replace(/\//g, '\\');
          await transport.openInExplorer(decoded).catch(() => {});
          return { jsonrpc: '2.0', id, result: { isError: false } };
        }
        return { jsonrpc: '2.0', id, result: { isError: true } };
      }

      default:
        return {
          jsonrpc: '2.0',
          id,
          error: { code: -32601, message: `宿主暂不支持方法：${msg.method}` },
        };
    }
  } catch (err) {
    return {
      jsonrpc: '2.0',
      id,
      error: {
        code: -32603,
        message: err instanceof Error ? err.message : String(err),
      },
    };
  }
}

/** 构造发往全部保活 `<iframe>` 的主题实时切换通知帧。 */
export function buildHostContextChangedNotification(
  themeId: ThemeId,
  hostContextOptions?: McpHostContextOptions,
) {
  return {
    jsonrpc: '2.0' as const,
    method: 'ui/notifications/host-context-changed',
    params: buildMcpHostContext(themeId, hostContextOptions),
  };
}
