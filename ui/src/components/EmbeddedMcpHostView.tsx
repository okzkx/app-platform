import React, { useCallback, useEffect, useRef, useState } from 'react';
import { hasNativeWarmPaperMultiSurface } from '../mcp/hostContext';
import {
  buildHostContextChangedNotification,
  handleEmbeddedMcpMessage,
  type JsonRpcRequestLike,
} from '../mcp/protocolBridge';
import type { AppPlatformTransport } from '../transport';
import type { AppEntry, LogLine, McpEmbeddedSessionDto, ThemeId } from '../types';
import { IconPlay, IconRefresh, IconStop, IconX } from './Icons';
import { LogConsolePanel } from './LogConsolePanel';

interface EmbeddedMcpHostViewProps {
  activeApp: AppEntry | null;
  visible: boolean;
  themeId: ThemeId;
  keepaliveLimit: number;
  transport: AppPlatformTransport;
  onNotify: (msg: string, tone?: 'info' | 'ok' | 'error') => void;
  onEmbeddedIdsChange?: (ids: string[]) => void;
  onRefreshRuntime?: () => void;
}

interface MountedFrameState {
  appId: string;
  appName: string;
  standaloneExe?: string | null;
  session: McpEmbeddedSessionDto | null;
  loading: boolean;
  error: string | null;
  reloadNonce: number;
}

export const EmbeddedMcpHostView: React.FC<EmbeddedMcpHostViewProps> = ({
  activeApp,
  visible,
  themeId,
  keepaliveLimit,
  transport,
  onNotify,
  onEmbeddedIdsChange,
  onRefreshRuntime,
}) => {
  const [frames, setFrames] = useState<Record<string, MountedFrameState>>({});
  const [lruOrder, setLruOrder] = useState<string[]>([]);
  const [stripCollapsed, setStripCollapsed] = useState(false);
  const [logDrawerAppId, setLogDrawerAppId] = useState<string | null>(null);
  const [drawerLogs, setDrawerLogs] = useState<LogLine[]>([]);
  const [drawerBuffered, setDrawerBuffered] = useState(0);

  const iframeRefs = useRef<Map<string, HTMLIFrameElement>>(new Map());
  const preserveSecondaryByAppRef = useRef<Map<string, boolean>>(new Map());
  const themeRef = useRef<ThemeId>(themeId);
  themeRef.current = themeId;

  const mountedIds = Object.keys(frames);

  useEffect(() => {
    onEmbeddedIdsChange?.(
      Object.values(frames)
        .filter((f) => f.session?.alive)
        .map((f) => f.appId),
    );
  }, [frames, onEmbeddedIdsChange]);

  const startOrAttach = useCallback(
    async (app: AppEntry, forceRestart = false) => {
      setFrames((prev) => ({
        ...prev,
        [app.id]: {
          appId: app.id,
          appName: app.name,
          standaloneExe: app.mcp?.standaloneExe ?? null,
          session: forceRestart ? null : prev[app.id]?.session ?? null,
          loading: true,
          error: null,
          reloadNonce: (prev[app.id]?.reloadNonce ?? 0) + 1,
        },
      }));

      setLruOrder((prev) => {
        const filtered = prev.filter((id) => id !== app.id);
        return [...filtered, app.id];
      });

      try {
        const dto = forceRestart
          ? await transport.mcpRestart(app.id)
          : await transport.mcpEnsureStarted(app.id);
        preserveSecondaryByAppRef.current.set(
          app.id,
          hasNativeWarmPaperMultiSurface(dto.html),
        );
        setFrames((prev) => ({
          ...prev,
          [app.id]: {
            appId: app.id,
            appName: app.name,
            standaloneExe: app.mcp?.standaloneExe ?? null,
            session: dto,
            loading: false,
            error: null,
            reloadNonce: (prev[app.id]?.reloadNonce ?? 0) + 1,
          },
        }));
        onRefreshRuntime?.();
      } catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        setFrames((prev) => ({
          ...prev,
          [app.id]: {
            appId: app.id,
            appName: app.name,
            standaloneExe: app.mcp?.standaloneExe ?? null,
            session: null,
            loading: false,
            error: msg,
            reloadNonce: prev[app.id]?.reloadNonce ?? 0,
          },
        }));
        onNotify(`加载内嵌应用「${app.name}」失败：${msg}`, 'error');
      }
    },
    [transport, onNotify, onRefreshRuntime],
  );

  // 选中已接入 MCP 的应用时自动按需懒启动，切走时仅隐藏保活不卸载
  useEffect(() => {
    if (!visible || !activeApp || activeApp.kind !== 'tauri_mcp') return;
    const existing = frames[activeApp.id];
    if (!existing) {
      void startOrAttach(activeApp, false);
    } else {
      setLruOrder((prev) => {
        if (prev[prev.length - 1] === activeApp.id) return prev;
        return [...prev.filter((id) => id !== activeApp.id), activeApp.id];
      });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [visible, activeApp?.id, activeApp?.kind]);

  // 前端保活 LRU 数量与后端偏好同步对齐，防止长时间挂载过多 iframe 占内存
  useEffect(() => {
    const limit = Math.max(1, keepaliveLimit);
    if (lruOrder.length <= limit) return;
    const excess = lruOrder.slice(0, lruOrder.length - limit);
    setLruOrder((prev) => prev.slice(prev.length - limit));
    setFrames((prev) => {
      const next = { ...prev };
      for (const id of excess) {
        delete next[id];
        iframeRefs.current.delete(id);
        preserveSecondaryByAppRef.current.delete(id);
      }
      return next;
    });
  }, [lruOrder, keepaliveLimit]);

  // 平台主题切换时，向全部保活的 iframe 实时推送 SEP-1865 host-context-changed 通知
  useEffect(() => {
    for (const [appId, iframe] of iframeRefs.current.entries()) {
      const notif = buildHostContextChangedNotification(themeId, {
        preserveNativeSecondary: Boolean(preserveSecondaryByAppRef.current.get(appId)),
      });
      try {
        iframe.contentWindow?.postMessage(notif, '*');
      } catch {
        // 忽略尚未完成初始化的 iframe
      }
    }
  }, [themeId]);

  // 统一监听全部保活 iframe 发出的 SEP-1865 postMessage 请求并转发到纯 Rust MCP 宿主
  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      const data = event.data as JsonRpcRequestLike | null;
      if (!data || typeof data !== 'object' || data.jsonrpc !== '2.0') return;

      let matchedAppId: string | null = null;
      let targetWin: Window | null = null;
      for (const [appId, iframe] of iframeRefs.current.entries()) {
        if (iframe.contentWindow && iframe.contentWindow === event.source) {
          matchedAppId = appId;
          targetWin = iframe.contentWindow;
          break;
        }
      }
      if (!matchedAppId || !targetWin) return;

      const replyWin = targetWin;
      const appId = matchedAppId;
      const preserveNativeSecondary = Boolean(preserveSecondaryByAppRef.current.get(appId));
      void handleEmbeddedMcpMessage(appId, data, themeRef.current, transport, {
        preserveNativeSecondary,
      }).then((resp) => {
        if (!resp) return;
        try {
          replyWin.postMessage(resp, '*');
        } catch {
          // 忽略已卸载窗口
        }
      });
    };

    window.addEventListener('message', onMessage);
    return () => window.removeEventListener('message', onMessage);
  }, [transport]);

  // MCP 日志抽屉数据订阅
  useEffect(() => {
    if (!logDrawerAppId) return;
    void transport
      .getAppLogs(logDrawerAppId, null, 1500)
      .then((snap) => {
        setDrawerLogs(snap.lines);
        setDrawerBuffered(snap.totalBuffered);
      })
      .catch(() => {});
    const unsub = transport.subscribeLogLines((ev) => {
      if (ev.appId !== logDrawerAppId) return;
      setDrawerLogs((prev) => {
        if (prev.some((l) => l.seq === ev.line.seq)) return prev;
        const next = [...prev, ev.line];
        return next.length > 5000 ? next.slice(next.length - 5000) : next;
      });
      setDrawerBuffered((n) => Math.min(5000, n + 1));
    });
    return unsub;
  }, [logDrawerAppId, transport]);

  const handleStopAndFree = async (appId: string, name: string) => {
    try {
      await transport.mcpStop(appId);
    } catch {
      // 忽略已停错误
    }
    iframeRefs.current.delete(appId);
    preserveSecondaryByAppRef.current.delete(appId);
    setFrames((prev) => {
      const next = { ...prev };
      delete next[appId];
      return next;
    });
    setLruOrder((prev) => prev.filter((id) => id !== appId));
    if (logDrawerAppId === appId) setLogDrawerAppId(null);
    onRefreshRuntime?.();
    onNotify(`已停止「${name}」内嵌 MCP 服务并释放内存`, 'info');
  };

  const handleOpenStandalone = async (app: AppEntry) => {
    try {
      const inst = await transport.launchApp(app.id, null);
      onNotify(`已另开独立桌面窗「${app.name}」(PID ${inst.pid})`, 'ok');
      onRefreshRuntime?.();
    } catch (e) {
      onNotify(`另开独立窗失败：${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  if (mountedIds.length === 0) {
    return null;
  }

  return (
    <div
      className="ap-embed-stage"
      style={{ display: visible ? 'flex' : 'none' }}
      aria-label="右侧 MCP 原生内嵌画布"
    >
      {mountedIds.map((id) => {
        const frame = frames[id];
        const isCurrent = visible && activeApp?.id === id;
        const targetApp = activeApp?.id === id ? activeApp : null;

        return (
          <div
            key={id}
            className="ap-embed-pane"
            style={{ display: isCurrent ? 'flex' : 'none' }}
          >
            {/* 顶沿极简可收起控制条 */}
            {!stripCollapsed ? (
              <div className="ap-embed-strip">
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
                  <span className={`ap-dot ${frame.session?.alive ? 'is-accent' : 'is-warn'}`} />
                  <strong style={{ fontSize: 12 }}>{frame.appName}</strong>
                  <span className="ap-pill">SEP-1865 右侧直显</span>
                  {frame.session?.pid && (
                    <span className="ap-mono" style={{ fontSize: 11, color: 'var(--fg-muted)' }}>
                      PID {frame.session.pid}
                    </span>
                  )}
                </div>
                <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                  <button
                    type="button"
                    className="ap-btn ap-btn-subtle ap-btn-sm"
                    onClick={() => {
                      setFrames((prev) => ({
                        ...prev,
                        [id]: { ...prev[id], reloadNonce: (prev[id]?.reloadNonce ?? 0) + 1 },
                      }));
                    }}
                    title="重载右侧界面画布（不重启后端服务）"
                  >
                    <IconRefresh size={11} />
                    <span>刷新画布</span>
                  </button>
                  {targetApp && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-subtle ap-btn-sm"
                      onClick={() => void startOrAttach(targetApp, true)}
                      title="重启该应用的本地 MCP 后端进程"
                    >
                      重启服务
                    </button>
                  )}
                  <button
                    type="button"
                    className="ap-btn ap-btn-subtle ap-btn-sm"
                    onClick={() =>
                      setLogDrawerAppId((cur) => (cur === id ? null : id))
                    }
                  >
                    服务日志
                  </button>
                  {targetApp && frame.standaloneExe && (
                    <button
                      type="button"
                      className="ap-btn ap-btn-subtle ap-btn-sm"
                      onClick={() => void handleOpenStandalone(targetApp)}
                      title={`另开原生独立窗口：${frame.standaloneExe}`}
                    >
                      <IconPlay size={10} />
                      <span>另开独立窗</span>
                    </button>
                  )}
                  <button
                    type="button"
                    className="ap-btn ap-btn-subtle ap-btn-sm"
                    onClick={() => void handleStopAndFree(id, frame.appName)}
                    title="停止 MCP 后台服务并释放此画布内存"
                  >
                    <IconStop size={10} />
                    <span>停止释内存</span>
                  </button>
                  <button
                    type="button"
                    className="ap-btn ap-btn-subtle ap-btn-sm"
                    onClick={() => setStripCollapsed(true)}
                    title="收起顶沿控制条，获得 100% 铺满画布"
                  >
                    收起
                  </button>
                </div>
              </div>
            ) : (
              <button
                type="button"
                className="ap-embed-expand-pill"
                onClick={() => setStripCollapsed(false)}
                title="展开 MCP 内嵌控制条"
              >
                MCP 控制条 ▾
              </button>
            )}

            {/* 主体画布：加载态 / 崩溃恢复态 / 隔离 iframe */}
            <div className="ap-embed-canvas-wrap">
              {frame.loading && (
                <div className="ap-embed-overlay">
                  <div className="ap-card" style={{ textAlign: 'center', maxWidth: 400 }}>
                    <strong>正在拉起「{frame.appName}」本地 MCP 服务...</strong>
                    <p style={{ fontSize: 12, color: 'var(--fg-secondary)', margin: '6px 0 0' }}>
                      正在执行 SEP-1865 握手并读取单文件应用界面，后续切换将毫秒级保活秒显。
                    </p>
                  </div>
                </div>
              )}

              {!frame.loading && frame.error && (
                <div className="ap-embed-overlay">
                  <div className="ap-card" style={{ maxWidth: 460, display: 'flex', flexDirection: 'column', gap: 10 }}>
                    <strong style={{ color: 'var(--st-danger)' }}>
                      内嵌应用「{frame.appName}」连接失败或后端已退出
                    </strong>
                    <div className="ap-mono" style={{ fontSize: 11.5, color: 'var(--fg-secondary)', wordBreak: 'break-all' }}>
                      {frame.error}
                    </div>
                    <div style={{ display: 'flex', gap: 8 }}>
                      {targetApp && (
                        <button
                          type="button"
                          className="ap-btn ap-btn-primary ap-btn-sm"
                          onClick={() => void startOrAttach(targetApp, true)}
                        >
                          重新启动并重连
                        </button>
                      )}
                      <button
                        type="button"
                        className="ap-btn ap-btn-sm"
                        onClick={() => setLogDrawerAppId(id)}
                      >
                        查看 MCP 日志
                      </button>
                    </div>
                  </div>
                </div>
              )}

              {frame.session && !frame.loading && (() => {
                const embedUrl = transport.getMcpEmbedUrl?.(id, frame.reloadNonce) ?? null;
                return (
                  <iframe
                    key={`${id}-${frame.reloadNonce}`}
                    ref={(el) => {
                      if (el) iframeRefs.current.set(id, el);
                      else iframeRefs.current.delete(id);
                    }}
                    className="ap-embed-iframe"
                    title={`${frame.appName} (SEP-1865 MCP App)`}
                    src={embedUrl ?? undefined}
                    srcDoc={embedUrl ? undefined : frame.session.html}
                    sandbox="allow-scripts allow-same-origin allow-forms allow-modals allow-popups allow-downloads"
                  />
                );
              })()}
            </div>
          </div>
        );
      })}

      {/* 服务日志侧滑抽屉 */}
      {logDrawerAppId && visible && (
        <div className="ap-drawer-overlay" onClick={() => setLogDrawerAppId(null)}>
          <div className="ap-drawer-panel" onClick={(e) => e.stopPropagation()}>
            <div className="ap-modal-head">
              <h3>MCP 服务运行日志 · {frames[logDrawerAppId]?.appName ?? logDrawerAppId}</h3>
              <button
                type="button"
                className="ap-icon-btn"
                onClick={() => setLogDrawerAppId(null)}
                aria-label="关闭日志抽屉"
              >
                <IconX size={13} />
              </button>
            </div>
            <div style={{ padding: 12, flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column' }}>
              <LogConsolePanel
                lines={drawerLogs}
                totalBuffered={drawerBuffered}
                onClear={async () => {
                  await transport.clearAppLogs(logDrawerAppId);
                  setDrawerLogs([]);
                  setDrawerBuffered(0);
                }}
                onCopySuccess={() => onNotify('已复制 MCP 服务日志', 'ok')}
              />
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
