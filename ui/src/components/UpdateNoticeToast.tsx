import React from 'react';
import { usePresence, useRetainedValue } from '../hooks/usePresence';
import { formatBytes, type UpdateStatus } from '../types';
import { IconDownload, IconShieldCheck, IconSparkles, IconX } from './Icons';

interface UpdateNoticeToastProps {
  open: boolean;
  status: UpdateStatus;
  installing: boolean;
  onViewDetails: () => void;
  onPrimaryAction: () => void;
  onDismissVersion: (version: string) => void;
  onClose: () => void;
}

/**
 * 右下角 Argus 风格新版本轻量提醒卡片（每个版本仅弹一次，双态弹入弹出）。
 */
export const UpdateNoticeToast: React.FC<UpdateNoticeToastProps> = ({
  open,
  status,
  installing,
  onViewDetails,
  onPrimaryAction,
  onDismissVersion,
  onClose,
}) => {
  const { mounted, dataState } = usePresence(open, 150);
  const retained = useRetainedValue(open ? status : null) ?? status;

  if (!mounted || !retained.version) return null;

  const isReady = retained.state === 'ready';

  return (
    <aside
      className="ap-update-notice"
      data-state={dataState}
      aria-hidden={dataState === 'exit' || undefined}
      role="status"
      aria-live="polite"
      aria-label="新版本提醒"
    >
      <div className="ap-update-notice-head">
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span className={`ap-update-status-icon ${isReady ? 'is-ok' : 'is-accent'}`}>
            {isReady ? <IconShieldCheck size={14} /> : <IconSparkles size={14} />}
          </span>
          <div>
            <strong style={{ fontSize: 12.5, display: 'block' }}>
              {isReady
                ? `app-platform v${retained.version} 已准备就绪`
                : `发现新版本 v${retained.version}`}
            </strong>
            <span style={{ fontSize: 11, color: 'var(--fg-secondary)' }}>
              {isReady
                ? `安装包已通过 SHA-256 校验${retained.total ? `（${formatBytes(retained.total)}）` : ''}`
                : '可点击查看更新内容并一键下载安装包'}
            </span>
          </div>
        </div>
        <button
          type="button"
          className="ap-icon-btn"
          onClick={onClose}
          title="暂时关闭本次提醒"
          aria-label="关闭更新提醒"
        >
          <IconX size={12} />
        </button>
      </div>

      <div className="ap-update-notice-actions">
        <button
          type="button"
          className="ap-btn ap-btn-sm ap-btn-primary"
          disabled={installing}
          onClick={onPrimaryAction}
        >
          {isReady ? (
            <span>{retained.portable ? '运行安装包' : '重启并更新'}</span>
          ) : (
            <>
              <IconDownload size={12} />
              <span>下载更新</span>
            </>
          )}
        </button>
        <button type="button" className="ap-btn ap-btn-sm" onClick={onViewDetails}>
          查看更新内容
        </button>
        <button
          type="button"
          className="ap-btn ap-btn-sm ap-btn-subtle"
          style={{ marginLeft: 'auto' }}
          onClick={() => onDismissVersion(retained.version!)}
        >
          不再提醒
        </button>
      </div>
    </aside>
  );
};
