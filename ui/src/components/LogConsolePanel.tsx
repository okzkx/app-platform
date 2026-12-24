import React, { useEffect, useMemo, useRef, useState } from 'react';
import type { LogLine } from '../types';

interface LogConsolePanelProps {
  lines: LogLine[];
  totalBuffered: number;
  onClear: () => void;
  onCopySuccess?: () => void;
}

function formatTime(ms: number): string {
  const d = new Date(ms);
  const hh = String(d.getHours()).padStart(2, '0');
  const mm = String(d.getMinutes()).padStart(2, '0');
  const ss = String(d.getSeconds()).padStart(2, '0');
  return `${hh}:${mm}:${ss}`;
}

export const LogConsolePanel: React.FC<LogConsolePanelProps> = ({
  lines,
  totalBuffered,
  onClear,
  onCopySuccess,
}) => {
  const [keyword, setKeyword] = useState('');
  const [onlyErrors, setOnlyErrors] = useState(false);
  const [autoScroll, setAutoScroll] = useState(true);
  const bodyRef = useRef<HTMLDivElement | null>(null);

  const visibleLines = useMemo(() => {
    const q = keyword.trim().toLowerCase();
    return lines.filter((line) => {
      if (onlyErrors && line.stream !== 'stderr') return false;
      if (q && !line.text.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [lines, keyword, onlyErrors]);

  useEffect(() => {
    if (!autoScroll || !bodyRef.current) return;
    bodyRef.current.scrollTop = bodyRef.current.scrollHeight;
  }, [visibleLines.length, autoScroll]);

  const handleCopy = async () => {
    const text = visibleLines
      .map((l) => `[${formatTime(l.timestamp)}][${l.stream}] ${l.text}`)
      .join('\n');
    try {
      await navigator.clipboard.writeText(text);
      onCopySuccess?.();
    } catch {
      // 忽略无剪贴板权限环境
    }
  };

  return (
    <section className="ap-log-box" aria-label="实时运行与构建日志">
      <div className="ap-log-toolbar">
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: 1, minWidth: 160 }}>
          <input
            className="ap-input"
            style={{ height: 26, fontSize: 12, maxWidth: 260 }}
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            placeholder="过滤日志关键词..."
            aria-label="过滤日志关键词"
          />
          <label
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 4,
              fontSize: 11.5,
              color: 'var(--fg-secondary)',
              cursor: 'pointer',
              whiteSpace: 'nowrap',
            }}
          >
            <input
              type="checkbox"
              checked={onlyErrors}
              onChange={(e) => setOnlyErrors(e.target.checked)}
            />
            <span>仅看 stderr</span>
          </label>
          <label
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 4,
              fontSize: 11.5,
              color: 'var(--fg-secondary)',
              cursor: 'pointer',
              whiteSpace: 'nowrap',
            }}
          >
            <input
              type="checkbox"
              checked={autoScroll}
              onChange={(e) => setAutoScroll(e.target.checked)}
            />
            <span>自动滚底</span>
          </label>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <span className="ap-mono" style={{ fontSize: 11, color: 'var(--fg-muted)' }}>
            显示 {visibleLines.length} / 缓冲 {totalBuffered} 行
          </span>
          <button
            type="button"
            className="ap-btn ap-btn-sm"
            disabled={visibleLines.length === 0}
            onClick={() => void handleCopy()}
          >
            复制日志
          </button>
          <button
            type="button"
            className="ap-btn ap-btn-sm"
            disabled={lines.length === 0}
            onClick={onClear}
          >
            清空
          </button>
        </div>
      </div>

      <div className="ap-log-body ap-mono" ref={bodyRef}>
        {visibleLines.length === 0 ? (
          <div style={{ color: 'var(--fg-muted)', padding: '18px 8px', textAlign: 'center' }}>
            {lines.length === 0
              ? '尚无输出日志：点击上方「一键启动」或「按需构建」后，stdout / stderr 将实时流入此处。'
              : '没有匹配当前过滤条件的日志行。'}
          </div>
        ) : (
          visibleLines.map((line) => (
            <div key={line.seq} className={`ap-log-line is-${line.stream}`}>
              <span className="ap-log-ts">{formatTime(line.timestamp)}</span>
              <span className="ap-log-tag">{line.stream}</span>
              <span className="ap-log-text">{line.text}</span>
            </div>
          ))
        )}
      </div>
    </section>
  );
};
