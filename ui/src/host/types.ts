export interface HostCapabilities {
  readonly hostKind: 'tauri' | 'browser';
  readonly canPickFiles: boolean;
  readonly canControlWindow: boolean;
  readonly canToggleTheme: boolean;
  readonly canZoomUi: boolean;
}

export interface HostBridge extends HostCapabilities {
  pickDirectory(title?: string, defaultPath?: string): Promise<string | null>;
  pickExecutable(title?: string, defaultPath?: string): Promise<string | null>;
  setWindowTitle(title: string): Promise<void>;
  setUiZoom(zoom: number): Promise<number>;
  minimizeWindow(): Promise<void>;
  toggleMaximizeWindow(): Promise<boolean>;
  closeWindow(): Promise<void>;
  forceCloseWindow(): Promise<void>;
  isWindowMaximized(): Promise<boolean>;
  subscribeWindowMaximized(cb: (maximized: boolean) => void): () => void;
  subscribeWindowCloseRequested(onClose: () => Promise<boolean> | boolean): () => void;
  subscribeFileDrop?(cb: (paths: string[]) => void): () => void;
}
