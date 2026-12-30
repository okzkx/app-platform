import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { EMPTY_UPDATE_STATUS, type ReleaseEntry, type UpdateStatus } from '../types';
import { UpdateDialog } from './UpdateDialog';

const SAMPLE_RELEASES: ReleaseEntry[] = [
  {
    version: '0.2.0',
    date: '2026-12-30',
    notes: '### 新功能\n- 简体中文双模式 NSIS 安装包\n- 自动发现与断点续传下载',
  },
  {
    version: '0.1.0',
    date: '2026-12-27',
    notes: '### 初始发布\n- 三类本地应用聚合与实时进程监控',
  },
];

describe('UpdateDialog', () => {
  it('renders ready update with SHA-256 badge, collapsible multi-version notes, and install action', () => {
    const status: UpdateStatus = {
      ...EMPTY_UPDATE_STATUS,
      state: 'ready',
      currentVersion: '0.1.0',
      version: '0.2.0',
      releases: SAMPLE_RELEASES,
      received: 12_800_000,
      total: 12_800_000,
      source: 'GitHub',
      portable: false,
      sha256: 'a'.repeat(64),
      verified: true,
      installerName: 'app-platform_0.2.0_x64-setup.exe',
      installerPath: 'C:\\Temp\\app-platform_0.2.0_x64-setup.exe',
      releaseUrl: 'https://github.com/okzkx/app-platform/releases/tag/v0.2.0',
    };

    const onInstall = vi.fn();
    const onOpenReleasePage = vi.fn();
    const onRevealInstaller = vi.fn();
    const onDismissVersion = vi.fn();
    const onClose = vi.fn();

    render(
      <div className="ap-root">
        <UpdateDialog
          open={true}
          mode="update"
          status={status}
          currentVersion="0.1.0"
          channel="stable"
          currentChangelog={SAMPLE_RELEASES}
          installing={false}
          onDownload={vi.fn()}
          onCancelDownload={vi.fn()}
          onInstall={onInstall}
          onOpenReleasePage={onOpenReleasePage}
          onRevealInstaller={onRevealInstaller}
          onDismissVersion={onDismissVersion}
          onClose={onClose}
        />
      </div>,
    );

    expect(screen.getByText('app-platform v0.2.0 已准备就绪')).toBeInTheDocument();
    expect(screen.getByText('SHA-256 校验通过')).toBeInTheDocument();
    expect(screen.getByText('app-platform_0.2.0_x64-setup.exe')).toBeInTheDocument();

    // 默认最新条目展开、更早条目折叠，点击「展开所有」全部展开
    const toggleAllBtn = screen.getByRole('button', { name: '展开所有' });
    fireEvent.click(toggleAllBtn);
    expect(screen.getByRole('button', { name: '折叠所有' })).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /打开下载目录/ }));
    expect(onRevealInstaller).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: /在 GitHub 上查看/ }));
    expect(onOpenReleasePage).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: /重启并更新/ }));
    expect(onInstall).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: '此版本不再提醒' }));
    expect(onDismissVersion).toHaveBeenCalledWith('0.2.0');
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('renders downloading progress and cancel button in downloading state', () => {
    const status: UpdateStatus = {
      ...EMPTY_UPDATE_STATUS,
      state: 'downloading',
      currentVersion: '0.1.0',
      version: '0.2.0',
      releases: SAMPLE_RELEASES,
      received: 6_400_000,
      total: 12_800_000,
      source: 'gh-proxy.com',
      portable: true,
    };

    const onCancel = vi.fn();
    render(
      <div className="ap-root">
        <UpdateDialog
          open={true}
          mode="update"
          status={status}
          currentVersion="0.1.0"
          channel="beta"
          currentChangelog={SAMPLE_RELEASES}
          installing={false}
          onDownload={vi.fn()}
          onCancelDownload={onCancel}
          onInstall={vi.fn()}
          onOpenReleasePage={vi.fn()}
          onRevealInstaller={vi.fn()}
          onClose={vi.fn()}
        />
      </div>,
    );

    expect(screen.getByText('正在下载 app-platform v0.2.0')).toBeInTheDocument();
    expect(screen.getByText('下载进度 50%')).toBeInTheDocument();
    expect(screen.getByText('测试版通道')).toBeInTheDocument();
    expect(screen.getByText('来自 gh-proxy.com')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: '暂停下载' }));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it('renders whatsnew mode with all release entries expanded', () => {
    render(
      <div className="ap-root">
        <UpdateDialog
          open={true}
          mode="whatsnew"
          status={EMPTY_UPDATE_STATUS}
          currentVersion="0.2.0"
          channel="stable"
          currentChangelog={SAMPLE_RELEASES}
          installing={false}
          onDownload={vi.fn()}
          onCancelDownload={vi.fn()}
          onInstall={vi.fn()}
          onOpenReleasePage={vi.fn()}
          onRevealInstaller={vi.fn()}
          onClose={vi.fn()}
        />
      </div>,
    );

    expect(screen.getByText('app-platform v0.2.0 的更新内容')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '折叠所有' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '知道了' })).toBeInTheDocument();
  });
});
