import React, { useState } from 'react';
import type { HostBridge } from '../host/types';
import type { AppEntry, LaunchProfile } from '../types';
import { IconFolder, IconX } from './Icons';

interface EditAppModalProps {
  app: AppEntry;
  groups: string[];
  hostBridge: HostBridge;
  onClose: () => void;
  onSaveApp: (updated: AppEntry) => Promise<void>;
  onRemoveApp: (appId: string, name: string) => Promise<void>;
}

function parseEnvLines(raw: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const line of raw.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const eq = trimmed.indexOf('=');
    if (eq > 0) {
      out[trimmed.slice(0, eq).trim()] = trimmed.slice(eq + 1);
    }
  }
  return out;
}

function formatEnvLines(env: Record<string, string>): string {
  return Object.entries(env)
    .map(([k, v]) => `${k}=${v}`)
    .join('\n');
}

function parseArgsText(raw: string): string[] {
  const result: string[] = [];
  let cur = '';
  let quote: '"' | "'" | null = null;
  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i];
    if (quote) {
      if (ch === quote) quote = null;
      else cur += ch;
    } else if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (/\s/.test(ch)) {
      if (cur.length > 0) {
        result.push(cur);
        cur = '';
      }
    } else {
      cur += ch;
    }
  }
  if (cur.length > 0) result.push(cur);
  return result;
}

export const EditAppModal: React.FC<EditAppModalProps> = ({
  app,
  groups,
  hostBridge,
  onClose,
  onSaveApp,
  onRemoveApp,
}) => {
  const initialProfile: LaunchProfile =
    app.profiles.find((p) => p.id === app.activeProfileId) ??
    app.profiles[0] ?? {
      id: 'default',
      name: '默认启动',
      exePath: app.entryPath,
      args: [],
      workingDir: app.rootPath,
      env: {},
      hideConsole: false,
    };

  const [name, setName] = useState(app.name);
  const [group, setGroup] = useState(app.group);
  const [customGroup, setCustomGroup] = useState('');
  const [tagsText, setTagsText] = useState(app.tags.join(', '));
  const [note, setNote] = useState(app.note);
  const [pinned, setPinned] = useState(app.pinned);
  const [entryPath, setEntryPath] = useState(initialProfile.exePath || app.entryPath);
  const [argsText, setArgsText] = useState(initialProfile.args.join(' '));
  const [workingDir, setWorkingDir] = useState(initialProfile.workingDir || app.rootPath);
  const [envText, setEnvText] = useState(formatEnvLines(initialProfile.env));
  const [hideConsole, setHideConsole] = useState(initialProfile.hideConsole);
  const [buildCmd, setBuildCmd] = useState(
    app.buildConfig
      ? [app.buildConfig.command, ...app.buildConfig.args].join(' ')
      : '',
  );
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSave = async () => {
    const cleanName = name.trim();
    if (!cleanName) {
      setError('应用显示名称不能为空');
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const finalGroup = customGroup.trim() || group.trim() || '默认分组';
      const tags = tagsText
        .split(/[,，]/)
        .map((t) => t.trim())
        .filter(Boolean);

      const updatedProfile: LaunchProfile = {
        ...initialProfile,
        exePath: entryPath.trim(),
        args: parseArgsText(argsText),
        workingDir: workingDir.trim() || null,
        env: parseEnvLines(envText),
        hideConsole,
      };
      const existingIdx = app.profiles.findIndex((p) => p.id === updatedProfile.id);
      const nextProfiles =
        existingIdx >= 0
          ? app.profiles.map((p, i) => (i === existingIdx ? updatedProfile : p))
          : [...app.profiles, updatedProfile];

      const parsedBuildParts = parseArgsText(buildCmd.trim());
      const nextBuildConfig =
        parsedBuildParts.length > 0
          ? {
              command: parsedBuildParts[0],
              args: parsedBuildParts.slice(1),
              workingDir: app.buildConfig?.workingDir ?? app.rootPath,
            }
          : null;

      await onSaveApp({
        ...app,
        name: cleanName,
        group: finalGroup,
        tags,
        note: note.trim(),
        pinned,
        entryPath: app.kind === 'tauri_mcp' ? app.entryPath : entryPath.trim() || app.entryPath,
        profiles: nextProfiles,
        activeProfileId: updatedProfile.id,
        buildConfig: nextBuildConfig,
      });
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="ap-modal-backdrop" onClick={onClose}>
      <div
        className="ap-modal"
        role="dialog"
        aria-modal="true"
        aria-label="编辑应用档案与启动配置"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="ap-modal-head">
          <h3>编辑应用档案 · {app.name}</h3>
          <button type="button" className="ap-icon-btn" onClick={onClose} aria-label="关闭弹窗">
            <IconX size={13} />
          </button>
        </div>

        <div className="ap-modal-body">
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

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <div className="ap-field">
              <label>显示别名</label>
              <input
                className="ap-input"
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
            </div>
            <div className="ap-field">
              <label>所属分组</label>
              <select
                className="ap-select"
                value={group}
                onChange={(e) => setGroup(e.target.value)}
              >
                {groups.map((g) => (
                  <option key={g} value={g}>
                    {g}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <div className="ap-field">
              <label>新建分组（可选，填写则覆盖上方分组）</label>
              <input
                className="ap-input"
                value={customGroup}
                onChange={(e) => setCustomGroup(e.target.value)}
                placeholder="例如：渲染工具"
              />
            </div>
            <div className="ap-field">
              <label>标签（逗号分隔）</label>
              <input
                className="ap-input"
                value={tagsText}
                onChange={(e) => setTagsText(e.target.value)}
                placeholder="例如：Rust, 常用"
              />
            </div>
          </div>

          <div className="ap-field">
            <label>可执行入口（.exe）</label>
            <div style={{ display: 'flex', gap: 6 }}>
              <input
                className="ap-input ap-mono"
                value={entryPath}
                onChange={(e) => setEntryPath(e.target.value)}
              />
              {hostBridge.canPickFiles && (
                <button
                  type="button"
                  className="ap-btn"
                  onClick={async () => {
                    const picked = await hostBridge.pickExecutable('选择主程序 .exe', app.rootPath);
                    if (picked) setEntryPath(picked);
                  }}
                >
                  <IconFolder size={13} />
                  <span>浏览</span>
                </button>
              )}
            </div>
            {app.candidateExes.length > 1 && (
              <select
                className="ap-select ap-mono"
                style={{ fontSize: 11.5 }}
                value={entryPath}
                onChange={(e) => setEntryPath(e.target.value)}
              >
                {app.candidateExes.map((exe) => (
                  <option key={exe} value={exe}>
                    {exe}
                  </option>
                ))}
              </select>
            )}
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <div className="ap-field">
              <label>启动参数（空格分隔，支持引号）</label>
              <input
                className="ap-input ap-mono"
                value={argsText}
                onChange={(e) => setArgsText(e.target.value)}
                placeholder="例如：--scene demo --fps 60"
              />
            </div>
            <div className="ap-field">
              <label>工作目录</label>
              <input
                className="ap-input ap-mono"
                value={workingDir}
                onChange={(e) => setWorkingDir(e.target.value)}
              />
            </div>
          </div>

          <div className="ap-field">
            <label>附加环境变量（每行 KEY=VALUE）</label>
            <textarea
              className="ap-textarea ap-mono"
              value={envText}
              onChange={(e) => setEnvText(e.target.value)}
              placeholder="RUST_LOG=info"
            />
          </div>

          {(app.kind === 'source_exe' || app.kind === 'tauri_source') && (
            <div className="ap-field">
              <label>按需构建命令（仅在你手动点击构建时触发）</label>
              <input
                className="ap-input ap-mono"
                value={buildCmd}
                onChange={(e) => setBuildCmd(e.target.value)}
                placeholder="cargo build --release"
              />
            </div>
          )}

          <div className="ap-field">
            <label>备注说明</label>
            <input
              className="ap-input"
              value={note}
              onChange={(e) => setNote(e.target.value)}
              placeholder="记录用途或使用心得..."
            />
          </div>

          <div style={{ display: 'flex', gap: 18, flexWrap: 'wrap', fontSize: 12.5 }}>
            <label style={{ display: 'inline-flex', alignItems: 'center', gap: 6, cursor: 'pointer' }}>
              <input
                type="checkbox"
                checked={pinned}
                onChange={(e) => setPinned(e.target.checked)}
              />
              <span>置顶在左侧栏顶部</span>
            </label>
            <label style={{ display: 'inline-flex', alignItems: 'center', gap: 6, cursor: 'pointer' }}>
              <input
                type="checkbox"
                checked={hideConsole}
                onChange={(e) => setHideConsole(e.target.checked)}
              />
              <span>隐藏控制台黑窗（CREATE_NO_WINDOW）</span>
            </label>
          </div>
        </div>

        <div className="ap-modal-foot" style={{ justifyContent: 'space-between' }}>
          <div>
            {!confirmRemove ? (
              <button
                type="button"
                className="ap-btn ap-btn-danger"
                onClick={() => setConfirmRemove(true)}
              >
                从清册移除
              </button>
            ) : (
              <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                <span style={{ fontSize: 11.5, color: 'var(--st-danger)' }}>
                  仅移出清册，绝不删除原软件文件：
                </span>
                <button
                  type="button"
                  className="ap-btn ap-btn-danger ap-btn-sm"
                  onClick={async () => {
                    await onRemoveApp(app.id, app.name);
                    onClose();
                  }}
                >
                  确认移除
                </button>
                <button
                  type="button"
                  className="ap-btn ap-btn-sm"
                  onClick={() => setConfirmRemove(false)}
                >
                  取消
                </button>
              </div>
            )}
          </div>
          <div style={{ display: 'flex', gap: 8 }}>
            <button type="button" className="ap-btn" onClick={onClose}>
              取消
            </button>
            <button
              type="button"
              className="ap-btn ap-btn-primary"
              disabled={saving}
              onClick={() => void handleSave()}
            >
              {saving ? '保存中...' : '保存修改'}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
