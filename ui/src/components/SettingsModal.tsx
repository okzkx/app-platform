import React from 'react';
import type { AppPreferences, ExitProcessPolicy } from '../types';
import { IconX } from './Icons';

interface SettingsModalProps {
  prefs: AppPreferences;
  dataDir: string;
  onUpdatePrefs: (patch: Partial<AppPreferences>) => void;
  onClose: () => void;
}

export const SettingsModal: React.FC<SettingsModalProps> = ({
  prefs,
  dataDir,
  onUpdatePrefs,
  onClose,
}) => {
  return (
    <div className="ap-modal-backdrop" onClick={onClose}>
      <div
        className="ap-modal"
        role="dialog"
        aria-modal="true"
        aria-label="平台设置"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="ap-modal-head">
          <h3>平台设置</h3>
          <button type="button" className="ap-icon-btn" onClick={onClose} aria-label="关闭设置">
            <IconX size={13} />
          </button>
        </div>

        <div className="ap-modal-body">
          <div className="ap-field">
            <label>平台退出时的进程回收策略</label>
            <select
              className="ap-select"
              value={prefs.exitProcessPolicy}
              onChange={(e) =>
                onUpdatePrefs({ exitProcessPolicy: e.target.value as ExitProcessPolicy })
              }
            >
              <option value="keep_external_stop_managed">
                保留独立运行应用，仅清理平台托管后台服务（推荐默认）
              </option>
              <option value="graceful_close_platform_launched">
                退出时向平台启动的外部应用发送温和关闭（WM_CLOSE）
              </option>
            </select>
            <span style={{ fontSize: 11.5, color: 'var(--fg-muted)' }}>
              任何策略都不会误杀用户从平台外部打开的软件，也绝不默认强杀丢数据。
            </span>
          </div>

          <div className="ap-field">
            <label>关闭按钮行为</label>
            <label style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 12.5, cursor: 'pointer' }}>
              <input
                type="checkbox"
                checked={prefs.minimizeToTray}
                onChange={(e) => onUpdatePrefs({ minimizeToTray: e.target.checked })}
              />
              <span>点击右上角关闭按钮时最小化到系统托盘常驻（在托盘右键可彻底退出）</span>
            </label>
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <div className="ap-field">
              <label>进程监控轮询间隔（ms）</label>
              <input
                type="number"
                className="ap-input ap-mono"
                min={800}
                max={5000}
                step={250}
                value={prefs.pollIntervalMs}
                onChange={(e) =>
                  onUpdatePrefs({
                    pollIntervalMs: Math.max(800, Math.min(5000, Number(e.target.value) || 1500)),
                  })
                }
              />
            </div>
            <div className="ap-field">
              <label>右侧 MCP 内嵌保活上限（LRU）</label>
              <input
                type="number"
                className="ap-input ap-mono"
                min={1}
                max={12}
                value={prefs.mcpKeepaliveLimit}
                onChange={(e) =>
                  onUpdatePrefs({
                    mcpKeepaliveLimit: Math.max(1, Math.min(12, Number(e.target.value) || 5)),
                  })
                }
              />
            </div>
          </div>

          <div className="ap-field">
            <label>私有状态隔离目录（绝不向被聚合源码或软件目录写私有文件）</label>
            <div
              className="ap-mono"
              style={{
                padding: '7px 10px',
                borderRadius: 'var(--radius-sm)',
                border: '1px solid var(--border)',
                background: 'var(--bg-canvas)',
                fontSize: 11.5,
                wordBreak: 'break-all',
                userSelect: 'text',
              }}
            >
              {dataDir || '%LOCALAPPDATA%\\app-platform'}
            </div>
          </div>
        </div>

        <div className="ap-modal-foot">
          <button type="button" className="ap-btn ap-btn-primary" onClick={onClose}>
            完成
          </button>
        </div>
      </div>
    </div>
  );
};
