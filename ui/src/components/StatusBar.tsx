import React from 'react';
import { formatMemoryMb } from '../types';

interface StatusBarProps {
  totalApps: number;
  runningApps: number;
  embeddedApps: number;
  totalProcesses: number;
  totalMemoryBytes: number;
  uiZoom: number;
  dataDir: string;
}

export const StatusBar: React.FC<StatusBarProps> = ({
  totalApps,
  runningApps,
  embeddedApps,
  totalProcesses,
  totalMemoryBytes,
  uiZoom,
  dataDir,
}) => {
  return (
    <footer className="ap-statusbar">
      <div className="ap-status-group">
        <span>
          <span className="ap-dot" />
          已聚合 <strong className="ap-mono">{totalApps}</strong>
        </span>
        <span>
          <span className={`ap-dot ${runningApps > 0 ? 'is-ok' : ''}`} />
          运行中 <strong className="ap-mono">{runningApps}</strong>
        </span>
        <span>
          <span className={`ap-dot ${embeddedApps > 0 ? 'is-accent' : ''}`} />
          内嵌活跃 <strong className="ap-mono">{embeddedApps}</strong>
        </span>
        {totalProcesses > 0 && (
          <span className="ap-mono">
            {totalProcesses} 进程 · {formatMemoryMb(totalMemoryBytes)}
          </span>
        )}
      </div>
      <div className="ap-status-group ap-mono" style={{ fontSize: 11, color: 'var(--fg-muted)' }}>
        <span title={dataDir}>私有目录隔离</span>
        <span>缩放 {Math.round(uiZoom * 100)}%</span>
      </div>
    </footer>
  );
};
