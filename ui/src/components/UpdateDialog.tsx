import React, { useEffect, useMemo, useState } from 'react';
import { usePresence, useRetainedValue } from '../hooks/usePresence';
import { renderMarkdownSafe } from '../markdown';
import {
  formatBytes,
  type ReleaseEntry,
  type UpdateChannel,
  type UpdateStatus,
} from '../types';
import {
  IconCheck,
  IconChevronDown,
  IconDownload,
  IconExternal,
  IconFolder,
  IconShieldCheck,
  IconSparkles,
  IconX,
} from './Icons';

export type UpdateDialogMode = 'update' | 'whatsnew';

interface UpdateDialogProps {
  open: boolean;
  mode: UpdateDialogMode;
  status: UpdateStatus;
  currentVersion: string;
  channel: UpdateChannel;
  currentChangelog: ReleaseEntry[];
  installing: boolean;
  onDownload: () => void;
  onCancelDownload: () => void;
  onInstall: () => void;
  onOpenReleasePage: () => void;
  onRevealInstaller: () => void;
  onDismissVersion?: (version: string) => void;
  onClose: () => void;
}

const ReleaseNotesCard: React.FC<{
  entry: ReleaseEntry;
  expanded: boolean;
  onToggle: () => void;
}> = ({ entry, expanded, onToggle }) => {
  const rendered = useMemo(() => renderMarkdownSafe(entry.notes || '暂无详细说明。'), [entry.notes]);

  return (
    <article className="ap-release-entry">
      <button
        type="button"
        className="ap-release-entry-head"
        onClick={onToggle}
        aria-expanded={expanded}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <strong className="ap-mono" style={{ fontSize: 13 }}>
            v{entry.version}
          </strong>
          {entry.date && (
            <span className="ap-mono" style={{ fontSize: 11, color: 'var(--fg-muted)' }}>
              {entry.date}
            </span>
          )}
        </div>
        <span className={`ap-release-entry-chevron ${expanded ? 'is-open' : ''}`}>
          <IconChevronDown size={13} />
        </span>
      </button>
      <div className={`ap-release-entry-collapse ${expanded ? 'is-open' : ''}`}>
        <div className="ap-release-entry-inner">
          <div
            className="ap-release-entry-content ap-md"
            dangerouslySetInnerHTML={{ __html: rendered.html }}
          />
        </div>
      </div>
    </article>
  );
};

/**
 * Argus 风格更新详情与更新日志对话框（支持双态弹入弹出、多版本折叠日志、SHA-256 校验态与一键升级）。
 */
export const UpdateDialog: React.FC<UpdateDialogProps> = ({
  open,
  mode,
  status,
  currentVersion,
  channel,
  currentChangelog,
  installing,
  onDownload,
  onCancelDownload,
  onInstall,
  onOpenReleasePage,
  onRevealInstaller,
  onDismissVersion,
  onClose,
}) => {
  const { mounted, dataState } = usePresence(open, 150);
  const retainedMode = useRetainedValue(open ? mode : null) ?? mode;
  const retainedStatus = useRetainedValue(open ? status : null) ?? status;

  const entries = useMemo(() => {
    if (retainedMode === 'whatsnew') {
      return currentChangelog.length > 0 ? currentChangelog : retainedStatus.releases;
    }
    return retainedStatus.releases.length > 0 ? retainedStatus.releases : currentChangelog;
  }, [retainedMode, retainedStatus.releases, currentChangelog]);

  const [expandedMap, setExpandedMap] = useState<Record<string, boolean>>({});

  useEffect(() => {
    if (!open) return;
    const next: Record<string, boolean> = {};
    entries.forEach((entry, idx) => {
      // 更新后首次查看展开全部；待安装更新默认展开最新版本，其余折叠
      next[entry.version] = retainedMode === 'whatsnew' ? true : idx === 0;
    });
    setExpandedMap(next);
  }, [open, retainedMode, entries]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [open, onClose]);

  if (!mounted) return null;

  const targetVer = retainedStatus.version || currentVersion;
  const pct =
    retainedStatus.total && retainedStatus.total > 0
      ? Math.min(100, Math.floor((retainedStatus.received / retainedStatus.total) * 100))
      : null;

  const heading = (() => {
    if (retainedMode === 'whatsnew') {
      return `app-platform v${currentVersion} 的更新内容`;
    }
    switch (retainedStatus.state) {
      case 'ready':
        return `app-platform v${targetVer} 已准备就绪`;
      case 'downloading':
        return `正在下载 app-platform v${targetVer}`;
      case 'installing':
        return '正在启动安装程序…';
      case 'available':
        return `发现新版本 v${targetVer}`;
      default:
        return `app-platform v${currentVersion} 版本信息`;
    }
  })();

  const allExpanded = entries.length > 0 && entries.every((e) => expandedMap[e.version]);

  return (
    <div
      className="ap-presence-backdrop"
      data-state={dataState}
      aria-hidden={dataState === 'exit' || undefined}
      onClick={onClose}
    >
      <div
        className="ap-update-dialog"
        data-state={dataState}
        role="dialog"
        aria-modal="true"
        aria-label={heading}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="ap-update-dialog-head">
          <div>
            <h3>{heading}</h3>
            <div className="ap-update-ver-flow">
              {retainedMode === 'update' && retainedStatus.version ? (
                <>
                  <span className="ap-pill ap-mono">当前 v{currentVersion}</span>
                  <span style={{ color: 'var(--fg-muted)', fontSize: 12 }}>→</span>
                  <span className="ap-badge is-accent ap-mono">新版本 v{retainedStatus.version}</span>
                </>
              ) : (
                <span className="ap-badge is-accent ap-mono">当前版本 v{currentVersion}</span>
              )}
              <span className="ap-pill">{channel === 'beta' ? '测试版通道' : '稳定版通道'}</span>
              {retainedStatus.source && retainedMode === 'update' && (
                <span className="ap-pill">来自 {retainedStatus.source}</span>
              )}
            </div>
          </div>
          <button
            type="button"
            className="ap-icon-btn"
            onClick={onClose}
            aria-label="关闭更新对话框"
            title="关闭 (Esc)"
          >
            <IconX size={13} />
          </button>
        </div>

        <div className="ap-update-dialog-body">
          {retainedMode === 'update' && (
            <div className="ap-update-meta-strip">
              {retainedStatus.installerName && (
                <span className="ap-mono" style={{ color: 'var(--fg-primary)' }}>
                  {retainedStatus.installerName}
                </span>
              )}
              {retainedStatus.total ? (
                <span className="ap-mono">{formatBytes(retainedStatus.total)}</span>
              ) : null}
              {retainedStatus.verified ? (
                <span className="ap-badge is-ok">
                  <IconShieldCheck size={11} />
                  <span>SHA-256 校验通过</span>
                </span>
              ) : retainedStatus.sha256 ? (
                <span className="ap-pill">下载后将校验 SHA-256</span>
              ) : null}
              <span className="ap-pill">
                {retainedStatus.portable ? '便携运行态（交互安装向导）' : 'NSIS 安装版（支持原地静默升级）'}
              </span>
            </div>
          )}

          {retainedMode === 'update' && retainedStatus.state === 'downloading' && (
            <div className="ap-settings-card" style={{ gap: 6 }}>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  fontSize: 12,
                }}
              >
                <span>
                  {pct !== null ? `下载进度 ${pct}%` : '正在下载安装包…'}
                </span>
                <span className="ap-mono" style={{ color: 'var(--fg-secondary)' }}>
                  {retainedStatus.total
                    ? `${formatBytes(retainedStatus.received)} / ${formatBytes(retainedStatus.total)}`
                    : formatBytes(retainedStatus.received)}
                </span>
              </div>
              <div className="ap-update-progress-track">
                <div
                  className={`ap-update-progress-fill ${pct === null ? 'is-indeterminate' : ''}`}
                  style={{ width: pct !== null ? `${pct}%` : '42%' }}
                />
              </div>
            </div>
          )}

          {retainedMode === 'update' && retainedStatus.error && (
            <div className="ap-update-error-box" role="alert">
              {retainedStatus.error}
            </div>
          )}

          <div className="ap-update-notes-toolbar">
            <span
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 6,
                fontSize: 12,
                fontWeight: 600,
                color: 'var(--fg-secondary)',
              }}
            >
              <IconSparkles size={13} />
              <span>更新内容{entries.length > 1 ? `（共 ${entries.length} 个版本）` : ''}</span>
            </span>
            {entries.length > 1 && (
              <button
                type="button"
                className="ap-btn ap-btn-sm ap-btn-subtle"
                onClick={() => {
                  const next: Record<string, boolean> = {};
                  for (const e of entries) next[e.version] = !allExpanded;
                  setExpandedMap(next);
                }}
              >
                {allExpanded ? '折叠所有' : '展开所有'}
              </button>
            )}
          </div>

          {entries.length === 0 ? (
            <div
              className="ap-settings-card"
              style={{ alignItems: 'center', padding: '20px 14px', color: 'var(--fg-muted)' }}
            >
              暂无可显示的更新说明，可前往 GitHub Release 页面查看完整变更记录。
            </div>
          ) : (
            entries.map((entry) => (
              <ReleaseNotesCard
                key={entry.version}
                entry={entry}
                expanded={Boolean(expandedMap[entry.version])}
                onToggle={() =>
                  setExpandedMap((prev) => ({
                    ...prev,
                    [entry.version]: !prev[entry.version],
                  }))
                }
              />
            ))
          )}

          {retainedMode === 'update' && retainedStatus.state === 'ready' && (
            <div className="ap-settings-hint" style={{ padding: '2px 2px 0' }}>
              {retainedStatus.portable
                ? '点击「运行安装包」将启动简体中文 NSIS 安装向导（可自由选择仅当前用户或所有用户系统目录）；若取消 UAC 授权则安全返回，不会重复弹窗。'
                : '安装可能需要管理员授权；应用将短暂退出并在升级完成后自动重新打开。若主动取消 UAC 授权则保留当前版本，不会重复弹窗。'}
            </div>
          )}
        </div>

        <div className="ap-update-dialog-foot">
          <div className="ap-update-dialog-foot-left">
            <button
              type="button"
              className="ap-btn ap-btn-sm ap-btn-subtle"
              onClick={onOpenReleasePage}
            >
              <IconExternal size={11} />
              <span>在 GitHub 上查看</span>
            </button>
            {retainedMode === 'update' &&
              retainedStatus.state === 'ready' &&
              retainedStatus.installerPath && (
                <button
                  type="button"
                  className="ap-btn ap-btn-sm ap-btn-subtle"
                  onClick={onRevealInstaller}
                >
                  <IconFolder size={12} />
                  <span>打开下载目录</span>
                </button>
              )}
          </div>

          <div className="ap-update-dialog-foot-right">
            {retainedMode === 'update' &&
              retainedStatus.version &&
              onDismissVersion &&
              (retainedStatus.state === 'available' || retainedStatus.state === 'ready') && (
                <button
                  type="button"
                  className="ap-btn ap-btn-sm ap-btn-subtle"
                  onClick={() => {
                    onDismissVersion(retainedStatus.version!);
                    onClose();
                  }}
                >
                  此版本不再提醒
                </button>
              )}

            <button type="button" className="ap-btn ap-btn-sm" onClick={onClose}>
              {retainedMode === 'whatsnew' ? '知道了' : '稍后'}
            </button>

            {retainedMode === 'update' && retainedStatus.state === 'available' && (
              <button
                type="button"
                className="ap-btn ap-btn-sm ap-btn-primary"
                onClick={onDownload}
              >
                <IconDownload size={12} />
                <span>立即下载</span>
              </button>
            )}

            {retainedMode === 'update' && retainedStatus.state === 'downloading' && (
              <button type="button" className="ap-btn ap-btn-sm" onClick={onCancelDownload}>
                暂停下载
              </button>
            )}

            {retainedMode === 'update' && retainedStatus.state === 'ready' && (
              <button
                type="button"
                className="ap-btn ap-btn-sm ap-btn-primary"
                disabled={installing}
                onClick={onInstall}
              >
                <IconCheck size={12} />
                <span>
                  {installing
                    ? '正在启动…'
                    : retainedStatus.portable
                      ? '运行安装包'
                      : '重启并更新'}
                </span>
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
