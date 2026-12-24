import React, { useState } from 'react';
import type { HostBridge } from '../host/types';
import type { AppPlatformTransport } from '../transport';
import { appKindLabel, type DetectedAppCandidate } from '../types';
import { IconFolder, IconX } from './Icons';

interface AddAppModalProps {
  transport: AppPlatformTransport;
  hostBridge: HostBridge;
  groups: string[];
  onClose: () => void;
  onAddedSingle: (path: string, customName: string | null, group: string | null) => Promise<void>;
  onAddedBatch: (paths: string[], group: string | null) => Promise<void>;
}

type AddMode = 'single' | 'scan_parent';

export const AddAppModal: React.FC<AddAppModalProps> = ({
  transport,
  hostBridge,
  groups,
  onClose,
  onAddedSingle,
  onAddedBatch,
}) => {
  const [mode, setMode] = useState<AddMode>('single');
  const [pathInput, setPathInput] = useState('');
  const [customName, setCustomName] = useState('');
  const [group, setGroup] = useState('');
  const [detecting, setDetecting] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<DetectedAppCandidate | null>(null);
  const [batchCandidates, setBatchCandidates] = useState<DetectedAppCandidate[]>([]);
  const [selectedBatch, setSelectedBatch] = useState<Set<string>>(new Set());

  const runDetect = async (targetPath: string) => {
    const trimmed = targetPath.trim();
    if (!trimmed) {
      setError('请先输入或选择目录 / .exe 路径');
      return;
    }
    setError(null);
    setDetecting(true);
    try {
      if (mode === 'single') {
        const cand = await transport.detectPath(trimmed);
        setPreview(cand);
        setCustomName(cand.suggestedName);
      } else {
        const list = await transport.scanParentDir(trimmed);
        setBatchCandidates(list);
        setSelectedBatch(
          new Set(list.filter((c) => !c.alreadyAdded).map((c) => c.rootPath)),
        );
        if (list.length === 0) {
          setError('该父目录下未发现可聚合的应用子目录');
        }
      }
    } catch (e) {
      setPreview(null);
      setBatchCandidates([]);
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setDetecting(false);
    }
  };

  const handlePickFolder = async () => {
    const picked = await hostBridge.pickDirectory(
      mode === 'single' ? '选择应用源码目录或安装文件夹' : '选择包含多个应用的父目录',
    );
    if (picked) {
      setPathInput(picked);
      await runDetect(picked);
    }
  };

  const handlePickExe = async () => {
    const picked = await hostBridge.pickExecutable('选择 .exe 或 .lnk 快捷方式');
    if (picked) {
      setPathInput(picked);
      await runDetect(picked);
    }
  };

  const handleSubmit = async () => {
    setError(null);
    setSubmitting(true);
    try {
      if (mode === 'single') {
        const target = pathInput.trim();
        if (!target) {
          setError('路径不能为空');
          return;
        }
        await onAddedSingle(target, customName.trim() || null, group.trim() || null);
        onClose();
      } else {
        const chosen = Array.from(selectedBatch);
        if (chosen.length === 0) {
          setError('请至少勾选一个要导入的应用');
          return;
        }
        await onAddedBatch(chosen, group.trim() || null);
        onClose();
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="ap-modal-backdrop" onClick={onClose}>
      <div
        className="ap-modal"
        role="dialog"
        aria-modal="true"
        aria-label="添加本地应用"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="ap-modal-head">
          <h3>添加本地应用</h3>
          <button type="button" className="ap-icon-btn" onClick={onClose} aria-label="关闭弹窗">
            <IconX size={13} />
          </button>
        </div>

        <div className="ap-modal-body">
          <div className="ap-topic-tabs" role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={mode === 'single'}
              className={`ap-topic-tab ${mode === 'single' ? 'is-active' : ''}`}
              onClick={() => {
                setMode('single');
                setError(null);
              }}
            >
              单个目录 / EXE 自动探测
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={mode === 'scan_parent'}
              className={`ap-topic-tab ${mode === 'scan_parent' ? 'is-active' : ''}`}
              onClick={() => {
                setMode('scan_parent');
                setError(null);
              }}
            >
              批量扫描父目录
            </button>
          </div>

          <div className="ap-field">
            <label>
              {mode === 'single'
                ? '应用目录（源码工程 / Tauri 应用 / 软件安装目录）或 .exe / .lnk 路径'
                : '父级文件夹路径（如 F:\\okzkx）'}
            </label>
            <div style={{ display: 'flex', gap: 6 }}>
              <input
                className="ap-input ap-mono"
                value={pathInput}
                onChange={(e) => setPathInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') void runDetect(pathInput);
                }}
                placeholder={
                  mode === 'single'
                    ? '例如 F:\\okzkx\\bevy 或 C:\\Program Files\\Everything'
                    : '例如 F:\\okzkx'
                }
              />
              {hostBridge.canPickFiles && (
                <button type="button" className="ap-btn" onClick={() => void handlePickFolder()}>
                  <IconFolder size={13} />
                  <span>选文件夹</span>
                </button>
              )}
              {hostBridge.canPickFiles && mode === 'single' && (
                <button type="button" className="ap-btn" onClick={() => void handlePickExe()}>
                  <span>选 EXE</span>
                </button>
              )}
              <button
                type="button"
                className="ap-btn"
                disabled={detecting || !pathInput.trim()}
                onClick={() => void runDetect(pathInput)}
              >
                {detecting ? '探测中...' : '智能探测'}
              </button>
            </div>
          </div>

          {error && (
            <div
              style={{
                padding: '8px 10px',
                borderRadius: 'var(--radius-sm)',
                background: 'var(--st-danger-bg)',
                color: 'var(--st-danger)',
                fontSize: 12,
              }}
            >
              {error}
            </div>
          )}

          {mode === 'single' && preview && (
            <div
              style={{
                padding: '12px 13px',
                borderRadius: 'var(--radius-md)',
                border: '1px solid var(--border)',
                background: 'var(--bg-canvas)',
                display: 'flex',
                flexDirection: 'column',
                gap: 8,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <div className="ap-app-icon" style={{ width: 34, height: 34 }}>
                  {preview.peMeta.iconDataUrl ? (
                    <img src={preview.peMeta.iconDataUrl} alt="" />
                  ) : (
                    <span>{(preview.suggestedName[0] || 'A').toUpperCase()}</span>
                  )}
                </div>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                    <strong>{preview.suggestedName}</strong>
                    <span className="ap-badge is-accent">{appKindLabel(preview.kind)}</span>
                    {preview.alreadyAdded && (
                      <span className="ap-badge is-warn">清册中已存在（导入将更新）</span>
                    )}
                  </div>
                  <div style={{ fontSize: 11.5, color: 'var(--fg-secondary)', marginTop: 2 }}>
                    {preview.reason}
                  </div>
                </div>
              </div>

              <div className="ap-mono" style={{ fontSize: 11, color: 'var(--fg-muted)', wordBreak: 'break-all' }}>
                主入口：{preview.entryPath}
              </div>

              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                <div className="ap-field">
                  <label>显示名称（别名）</label>
                  <input
                    className="ap-input"
                    value={customName}
                    onChange={(e) => setCustomName(e.target.value)}
                    placeholder={preview.suggestedName}
                  />
                </div>
                <div className="ap-field">
                  <label>所属分组（留空按类型自动归组）</label>
                  <select
                    className="ap-select"
                    value={group}
                    onChange={(e) => setGroup(e.target.value)}
                  >
                    <option value="">自动归组</option>
                    {groups.map((g) => (
                      <option key={g} value={g}>
                        {g}
                      </option>
                    ))}
                  </select>
                </div>
              </div>
            </div>
          )}

          {mode === 'scan_parent' && batchCandidates.length > 0 && (
            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                gap: 6,
                maxHeight: 280,
                overflowY: 'auto',
                paddingRight: 2,
              }}
            >
              <div style={{ fontSize: 12, color: 'var(--fg-secondary)' }}>
                发现 {batchCandidates.length} 个应用，已选 {selectedBatch.size} 个：
              </div>
              {batchCandidates.map((cand) => {
                const checked = selectedBatch.has(cand.rootPath);
                return (
                  <label
                    key={cand.rootPath}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: 8,
                      padding: '8px 10px',
                      borderRadius: 'var(--radius-sm)',
                      border: '1px solid var(--border)',
                      background: 'var(--bg-canvas)',
                      cursor: 'pointer',
                    }}
                  >
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={() => {
                        setSelectedBatch((prev) => {
                          const next = new Set(prev);
                          if (next.has(cand.rootPath)) next.delete(cand.rootPath);
                          else next.add(cand.rootPath);
                          return next;
                        });
                      }}
                    />
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                        <strong style={{ fontSize: 12.5 }}>{cand.suggestedName}</strong>
                        <span className="ap-badge is-accent">{appKindLabel(cand.kind)}</span>
                        {cand.alreadyAdded && <span className="ap-badge">已入册</span>}
                      </div>
                      <div className="ap-mono" style={{ fontSize: 11, color: 'var(--fg-muted)' }}>
                        {cand.entryPath}
                      </div>
                    </div>
                  </label>
                );
              })}
            </div>
          )}
        </div>

        <div className="ap-modal-foot">
          <button type="button" className="ap-btn" onClick={onClose}>
            取消
          </button>
          <button
            type="button"
            className="ap-btn ap-btn-primary"
            disabled={
              submitting ||
              (mode === 'single' ? !pathInput.trim() : selectedBatch.size === 0)
            }
            onClick={() => void handleSubmit()}
          >
            {submitting
              ? '正在添加...'
              : mode === 'single'
                ? '确认添加到清册'
                : `批量导入 (${selectedBatch.size})`}
          </button>
        </div>
      </div>
    </div>
  );
};
