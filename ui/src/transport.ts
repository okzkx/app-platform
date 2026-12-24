import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  DEFAULT_PREFERENCES,
  type AddAppResult,
  type AppEntry,
  type AppPreferences,
  type AppRegistryData,
  type BatchAddResult,
  type BootstrapPayload,
  type DetectedAppCandidate,
} from './types';

function isTauriRuntime(): boolean {
  return (
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
  );
}

/**
 * 统一跨端通信收口层（前端唯一允许调用 `@tauri-apps/api/core` 与 `event` 的业务入口）。
 */
export interface AppPlatformTransport {
  bootstrap(): Promise<BootstrapPayload>;
  listRegistry(): Promise<AppRegistryData>;
  detectPath(path: string): Promise<DetectedAppCandidate>;
  scanParentDir(parentDir: string): Promise<DetectedAppCandidate[]>;
  addAppFromPath(
    path: string,
    customName?: string | null,
    group?: string | null,
  ): Promise<AddAppResult>;
  addAppsBatch(paths: string[], group?: string | null): Promise<BatchAddResult>;
  updateApp(entry: AppEntry): Promise<AppRegistryData>;
  removeApp(appId: string): Promise<AppRegistryData>;
  togglePin(appId: string): Promise<AppRegistryData>;
  redetectApp(appId: string): Promise<AddAppResult>;
  getPreferences(): Promise<AppPreferences>;
  savePreferences(prefs: AppPreferences): Promise<AppPreferences>;
  openInExplorer(path: string): Promise<void>;
  subscribeEvent<T>(eventName: string, handler: (payload: T) => void): () => void;
}

class TauriAppTransport implements AppPlatformTransport {
  bootstrap(): Promise<BootstrapPayload> {
    return invoke<BootstrapPayload>('app_bootstrap');
  }

  listRegistry(): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_list_registry');
  }

  detectPath(path: string): Promise<DetectedAppCandidate> {
    return invoke<DetectedAppCandidate>('app_detect_path', { path });
  }

  scanParentDir(parentDir: string): Promise<DetectedAppCandidate[]> {
    return invoke<DetectedAppCandidate[]>('app_scan_parent_dir', { parentDir });
  }

  addAppFromPath(
    path: string,
    customName?: string | null,
    group?: string | null,
  ): Promise<AddAppResult> {
    return invoke<AddAppResult>('app_add_from_path', {
      path,
      customName: customName ?? null,
      group: group ?? null,
    });
  }

  addAppsBatch(paths: string[], group?: string | null): Promise<BatchAddResult> {
    return invoke<BatchAddResult>('app_add_batch', {
      paths,
      group: group ?? null,
    });
  }

  updateApp(entry: AppEntry): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_update', { entry });
  }

  removeApp(appId: string): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_remove', { appId });
  }

  togglePin(appId: string): Promise<AppRegistryData> {
    return invoke<AppRegistryData>('app_toggle_pin', { appId });
  }

  redetectApp(appId: string): Promise<AddAppResult> {
    return invoke<AddAppResult>('app_redetect', { appId });
  }

  getPreferences(): Promise<AppPreferences> {
    return invoke<AppPreferences>('app_get_preferences');
  }

  savePreferences(prefs: AppPreferences): Promise<AppPreferences> {
    return invoke<AppPreferences>('app_save_preferences', { prefs });
  }

  openInExplorer(path: string): Promise<void> {
    return invoke<void>('app_open_in_explorer', { path });
  }

  subscribeEvent<T>(eventName: string, handler: (payload: T) => void): () => void {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listen<T>(eventName, (ev) => {
      if (!disposed) handler(ev.payload);
    })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }
}

/** 仅用于纯浏览器预览 / Vitest 兜底的轻量内存传输层 */
class MemoryPreviewTransport implements AppPlatformTransport {
  private registry: AppRegistryData = {
    schemaVersion: 1,
    apps: [],
    groups: ['默认分组', '源码工程', '桌面工具', '效率插件'],
    workSets: [],
  };
  private prefs: AppPreferences = { ...DEFAULT_PREFERENCES };

  async bootstrap(): Promise<BootstrapPayload> {
    return {
      registry: structuredClone(this.registry),
      preferences: structuredClone(this.prefs),
      dataDir: 'memory://preview',
      version: '0.1.0',
    };
  }

  async listRegistry(): Promise<AppRegistryData> {
    return structuredClone(this.registry);
  }

  async detectPath(path: string): Promise<DetectedAppCandidate> {
    const clean = path.trim();
    const parts = clean.split(/[\\/]+/).filter(Boolean);
    const name = parts[parts.length - 1]?.replace(/\.exe$/i, '') || 'DemoApp';
    return {
      suggestedName: name,
      kind: 'desktop_exe',
      rootPath: clean,
      entryPath: clean,
      candidateExes: [clean],
      peMeta: {},
      reason: '浏览器预览模式模拟探测结果',
      alreadyAdded: false,
    };
  }

  async scanParentDir(): Promise<DetectedAppCandidate[]> {
    return [];
  }

  async addAppFromPath(
    path: string,
    customName?: string | null,
    group?: string | null,
  ): Promise<AddAppResult> {
    const cand = await this.detectPath(path);
    const entry: AppEntry = {
      id: `mem_${Date.now()}`,
      name: customName?.trim() || cand.suggestedName,
      originalName: cand.suggestedName,
      kind: cand.kind,
      rootPath: cand.rootPath,
      entryPath: cand.entryPath,
      candidateExes: cand.candidateExes,
      profiles: [],
      peMeta: {},
      group: group?.trim() || '默认分组',
      tags: [],
      note: '',
      pinned: false,
      addedAt: Math.floor(Date.now() / 1000),
    };
    this.registry.apps.push(entry);
    return {
      app: structuredClone(entry),
      updatedExisting: false,
      registry: structuredClone(this.registry),
    };
  }

  async addAppsBatch(paths: string[], group?: string | null): Promise<BatchAddResult> {
    const added: AppEntry[] = [];
    for (const p of paths) {
      const res = await this.addAppFromPath(p, null, group);
      added.push(res.app);
    }
    return { added, updated: [], errors: [], registry: structuredClone(this.registry) };
  }

  async updateApp(entry: AppEntry): Promise<AppRegistryData> {
    const idx = this.registry.apps.findIndex((a) => a.id === entry.id);
    if (idx >= 0) this.registry.apps[idx] = structuredClone(entry);
    return structuredClone(this.registry);
  }

  async removeApp(appId: string): Promise<AppRegistryData> {
    this.registry.apps = this.registry.apps.filter((a) => a.id !== appId);
    return structuredClone(this.registry);
  }

  async togglePin(appId: string): Promise<AppRegistryData> {
    const found = this.registry.apps.find((a) => a.id === appId);
    if (found) found.pinned = !found.pinned;
    return structuredClone(this.registry);
  }

  async redetectApp(appId: string): Promise<AddAppResult> {
    const found = this.registry.apps.find((a) => a.id === appId);
    if (!found) throw new Error(`未找到应用：${appId}`);
    return {
      app: structuredClone(found),
      updatedExisting: true,
      registry: structuredClone(this.registry),
    };
  }

  async getPreferences(): Promise<AppPreferences> {
    return structuredClone(this.prefs);
  }

  async savePreferences(prefs: AppPreferences): Promise<AppPreferences> {
    this.prefs = structuredClone(prefs);
    return structuredClone(this.prefs);
  }

  async openInExplorer(): Promise<void> {}

  subscribeEvent(): () => void {
    return () => {};
  }
}

export const defaultTransport: AppPlatformTransport = isTauriRuntime()
  ? new TauriAppTransport()
  : new MemoryPreviewTransport();
