/**
 * 全平台唯一快捷键真源注册表：
 * 供主窗键盘事件、顶栏 Tooltip、`Ctrl+/` 速查弹窗以及零冲突单元测试统一消费。
 */
export interface ShortcutDef {
  id: string;
  combo: string;
  keyLabel: string;
  category: '导航与检索' | '视图与布局' | '原生界面缩放';
  description: string;
}

export const PLATFORM_SHORTCUTS: readonly ShortcutDef[] = [
  {
    id: 'palette.open',
    combo: 'Ctrl+K',
    keyLabel: 'Ctrl + K',
    category: '导航与检索',
    description: '打开全局秒搜与快捷命令面板（检索应用、工作集与动作）',
  },
  {
    id: 'shortcuts.help',
    combo: 'Ctrl+/',
    keyLabel: 'Ctrl + /',
    category: '导航与检索',
    description: '打开或关闭快捷键速查表',
  },
  {
    id: 'nav.back',
    combo: 'Alt+ArrowLeft',
    keyLabel: 'Alt + ←',
    category: '导航与检索',
    description: '返回上一个访问的应用或视图',
  },
  {
    id: 'nav.forward',
    combo: 'Alt+ArrowRight',
    keyLabel: 'Alt + →',
    category: '导航与检索',
    description: '前进到下一个访问的应用或视图',
  },
  {
    id: 'view.workbench',
    combo: 'Ctrl+1',
    keyLabel: 'Ctrl + 1',
    category: '视图与布局',
    description: '切换到「应用工作台」',
  },
  {
    id: 'view.processes',
    combo: 'Ctrl+2',
    keyLabel: 'Ctrl + 2',
    category: '视图与布局',
    description: '切换到「运行与进程」总控台',
  },
  {
    id: 'view.overview',
    combo: 'Ctrl+3',
    keyLabel: 'Ctrl + 3',
    category: '视图与布局',
    description: '切换到「应用总览与工作集」',
  },
  {
    id: 'sidebar.toggle',
    combo: 'Ctrl+B',
    keyLabel: 'Ctrl + B',
    category: '视图与布局',
    description: '展开或收起左侧应用监控栏',
  },
  {
    id: 'settings.open',
    combo: 'Ctrl+,',
    keyLabel: 'Ctrl + ,',
    category: '视图与布局',
    description: '打开或关闭设置面板（主题、缩放与平台偏好）',
  },
  {
    id: 'zoom.in',
    combo: 'Ctrl+=',
    keyLabel: 'Ctrl + =',
    category: '原生界面缩放',
    description: '放大原生界面缩放比例（每次 +10%，最高 150%）',
  },
  {
    id: 'zoom.out',
    combo: 'Ctrl+-',
    keyLabel: 'Ctrl + -',
    category: '原生界面缩放',
    description: '缩小原生界面缩放比例（每次 -10%，最低 80%）',
  },
  {
    id: 'zoom.reset',
    combo: 'Ctrl+0',
    keyLabel: 'Ctrl + 0',
    category: '原生界面缩放',
    description: '还原默认 100% 原生缩放比例',
  },
] as const;

export interface NavEntry {
  view: 'workbench' | 'manage' | 'processes' | 'overview';
  appId: string | null;
  embedded?: boolean;
}

export function navEntryEquals(a: NavEntry | undefined, b: NavEntry): boolean {
  return Boolean(
    a &&
      a.view === b.view &&
      a.appId === b.appId &&
      Boolean(a.embedded) === Boolean(b.embedded),
  );
}
