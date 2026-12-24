import React, { useState } from 'react';
import { appKindLabel, type AppEntry, type WorkSet } from '../types';
import { IconX } from './Icons';

interface WorkSetModalProps {
  initial: WorkSet | null;
  apps: AppEntry[];
  onSave: (ws: WorkSet) => Promise<void>;
  onDelete?: (id: string) => Promise<void>;
  onClose: () => void;
}

export const WorkSetModal: React.FC<WorkSetModalProps> = ({
  initial,
  apps,
  onSave,
  onDelete,
  onClose,
}) => {
  const [name, setName] = useState(initial?.name ?? '');
  const [description, setDescription] = useState(initial?.description ?? '');
  const [staggerMs, setStaggerMs] = useState(initial?.staggerMs ?? 450);
  const [selectedIds, setSelectedIds] = useState<string[]>(initial?.appIds ?? []);
  const [saving, setSaving] = useState(false);

  const toggleApp = (id: string) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const cleanName = name.trim();
    if (!cleanName || selectedIds.length === 0) return;
    setSaving(true);
    try {
      await onSave({
        id: initial?.id ?? `ws_${Date.now()}`,
        name: cleanName,
        description: description.trim(),
        appIds: selectedIds,
        staggerMs: Math.max(0, Math.min(5000, Number(staggerMs) || 0)),
      });
      onClose();
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="ap-modal-overlay" onClick={onClose}>
      <div
        className="ap-modal"
        style={{ width: 'min(540px, 94vw)' }}
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label={initial ? '编辑场景工作集' : '新建场景工作集'}
      >
        <div className="ap-modal-head">
          <h3>{initial ? `编辑工作集 · ${initial.name}` : '新建场景工作集'}</h3>
          <button type="button" className="ap-icon-btn" onClick={onClose} aria-label="关闭弹窗">
            <IconX size={13} />
          </button>
        </div>

        <form onSubmit={(e) => void handleSubmit(e)}>
          <div className="ap-modal-body" style={{ gap: 11 }}>
            <div className="ap-field">
              <label>工作集名称</label>
              <input
                className="ap-input"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="例如：渲染开发联调 / 日常效率组合"
                autoFocus
              />
            </div>
            <div className="ap-field">
              <label>说明（可选）</label>
              <input
                className="ap-input"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="一句话记录该组合的用途"
              />
            </div>
            <div className="ap-field">
              <label>错峰启动间隔（毫秒，避免瞬间磁盘/CPU 尖峰）</label>
              <input
                className="ap-input ap-mono"
                type="number"
                min={0}
                max={5000}
                step={50}
                value={staggerMs}
                onChange={(e) => setStaggerMs(Number(e.target.value))}
              />
            </div>

            <div className="ap-field">
              <label>勾选纳入本工作集的应用（已选 {selectedIds.length} 项）</label>
              <div
                style={{
                  maxHeight: 220,
                  overflowY: 'auto',
                  border: '1px solid var(--border)',
                  borderRadius: 'var(--radius-sm)',
                  background: 'var(--bg-canvas)',
                  padding: 6,
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 4,
                }}
              >
                {apps.map((app) => {
                  const checked = selectedIds.includes(app.id);
                  return (
                    <label
                      key={app.id}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: 8,
                        padding: '5px 8px',
                        borderRadius: 'var(--radius-sm)',
                        cursor: 'pointer',
                        background: checked ? 'var(--bg-surface)' : 'transparent',
                      }}
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() => toggleApp(app.id)}
                      />
                      <span style={{ fontSize: 12.5, fontWeight: 500, flex: 1 }}>{app.name}</span>
                      <span className="ap-badge">{appKindLabel(app.kind)}</span>
                    </label>
                  );
                })}
              </div>
            </div>
          </div>

          <div className="ap-modal-foot">
            {initial && onDelete && (
              <button
                type="button"
                className="ap-btn ap-btn-danger"
                style={{ marginRight: 'auto' }}
                onClick={async () => {
                  await onDelete(initial.id);
                  onClose();
                }}
              >
                删除工作集
              </button>
            )}
            <button type="button" className="ap-btn" onClick={onClose}>
              取消
            </button>
            <button
              type="submit"
              className="ap-btn ap-btn-primary"
              disabled={saving || !name.trim() || selectedIds.length === 0}
            >
              {saving ? '保存中...' : '保存工作集'}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
