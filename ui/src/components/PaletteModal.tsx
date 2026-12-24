import React, { useEffect, useMemo, useState } from 'react';
import { buildPaletteItems, type PaletteItem } from '../paletteSearch';
import type { AppEntry, AppRuntimeSnapshot, WorkSet } from '../types';
import { IconSearch } from './Icons';

interface PaletteModalProps {
  apps: AppEntry[];
  workSets: WorkSet[];
  runtimeByApp: Record<string, AppRuntimeSnapshot>;
  embeddedAppIds: Set<string>;
  onExecute: (item: PaletteItem) => void;
  onClose: () => void;
}

export const PaletteModal: React.FC<PaletteModalProps> = ({
  apps,
  workSets,
  runtimeByApp,
  embeddedAppIds,
  onExecute,
  onClose,
}) => {
  const [query, setQuery] = useState('');
  const [activeIdx, setActiveIdx] = useState(0);

  const items = useMemo(
    () => buildPaletteItems(query, apps, workSets, runtimeByApp, embeddedAppIds),
    [query, apps, workSets, runtimeByApp, embeddedAppIds],
  );

  useEffect(() => {
    setActiveIdx(0);
  }, [query]);

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
      return;
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setActiveIdx((i) => (items.length > 0 ? (i + 1) % items.length : 0));
      return;
    }
    if (e.key === 'ArrowUp') {
      e.preventDefault();
      setActiveIdx((i) => (items.length > 0 ? (i - 1 + items.length) % items.length : 0));
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      const chosen = items[activeIdx];
      if (chosen) {
        onExecute(chosen);
        onClose();
      }
    }
  };

  return (
    <div className="ap-modal-overlay" onClick={onClose}>
      <div
        className="ap-palette-box"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={handleKeyDown}
        role="dialog"
        aria-modal="true"
        aria-label="全局秒搜与快捷命令面板"
      >
        <div className="ap-palette-input-row">
          <IconSearch size={15} />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="输入应用名、路径、分组、工作集或快捷动作（如：深色 / 进程 / bevy）..."
            aria-label="全局检索输入框"
            autoFocus
          />
          <span className="ap-kbd">ESC</span>
        </div>

        <div className="ap-palette-list" role="listbox" aria-label="匹配结果">
          {items.length === 0 ? (
            <div style={{ padding: '24px 12px', textAlign: 'center', fontSize: 12.5, color: 'var(--fg-muted)' }}>
              没有找到匹配的应用或命令
            </div>
          ) : (
            items.map((item, idx) => (
              <button
                key={item.id}
                type="button"
                role="option"
                aria-selected={idx === activeIdx}
                className={`ap-palette-item ${idx === activeIdx ? 'is-selected' : ''}`}
                onMouseEnter={() => setActiveIdx(idx)}
                onClick={() => {
                  onExecute(item);
                  onClose();
                }}
              >
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
                    <strong style={{ fontSize: 13 }}>{item.title}</strong>
                    <span
                      className={`ap-badge ${
                        item.badge === '运行中'
                          ? 'is-ok'
                          : item.badge === '右侧内嵌' || item.kind === 'workset'
                            ? 'is-accent'
                            : ''
                      }`}
                    >
                      {item.badge}
                    </span>
                  </div>
                  <div
                    className="ap-mono"
                    style={{
                      fontSize: 11,
                      color: 'var(--fg-muted)',
                      whiteSpace: 'nowrap',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      marginTop: 2,
                    }}
                  >
                    {item.subtitle}
                  </div>
                </div>
                <span style={{ fontSize: 11, color: 'var(--fg-secondary)', flexShrink: 0 }}>
                  {item.actionHint}
                </span>
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
};
