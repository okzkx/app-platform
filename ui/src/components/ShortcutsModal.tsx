import React from 'react';
import { PLATFORM_SHORTCUTS } from '../shortcuts';
import { IconX } from './Icons';

interface ShortcutsModalProps {
  onClose: () => void;
}

const CATEGORIES = ['导航与检索', '视图与布局', '原生界面缩放'] as const;

export const ShortcutsModal: React.FC<ShortcutsModalProps> = ({ onClose }) => {
  return (
    <div className="ap-modal-overlay" onClick={onClose}>
      <div
        className="ap-modal"
        style={{ width: 'min(540px, 94vw)' }}
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label="快捷键速查表"
      >
        <div className="ap-modal-head">
          <h3>快捷键速查表</h3>
          <button type="button" className="ap-icon-btn" onClick={onClose} aria-label="关闭速查表">
            <IconX size={13} />
          </button>
        </div>

        <div className="ap-modal-body" style={{ gap: 14 }}>
          {CATEGORIES.map((cat) => {
            const list = PLATFORM_SHORTCUTS.filter((s) => s.category === cat);
            return (
              <div key={cat} style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                <div style={{ fontSize: 11.5, fontWeight: 700, color: 'var(--fg-muted)' }}>
                  {cat}
                </div>
                <div
                  className="ap-card"
                  style={{ padding: '6px 10px', display: 'flex', flexDirection: 'column', gap: 6 }}
                >
                  {list.map((s) => (
                    <div
                      key={s.id}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 12,
                        fontSize: 12.5,
                      }}
                    >
                      <span>{s.description}</span>
                      <span className="ap-kbd">{s.keyLabel}</span>
                    </div>
                  ))}
                </div>
              </div>
            );
          })}
        </div>

        <div className="ap-modal-foot">
          <span style={{ fontSize: 11.5, color: 'var(--fg-muted)', marginRight: 'auto' }}>
            按 Ctrl + / 或 ESC 可随时关闭此窗
          </span>
          <button type="button" className="ap-btn ap-btn-primary" onClick={onClose}>
            知道了
          </button>
        </div>
      </div>
    </div>
  );
};
