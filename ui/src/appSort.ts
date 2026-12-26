import type { AppEntry, SidebarSort } from './types';

export interface SidebarSortOption {
  id: SidebarSort;
  label: string;
  shortLabel: string;
  desc: string;
}

export const SIDEBAR_SORT_OPTIONS: SidebarSortOption[] = [
  {
    id: 'recent',
    label: '最近使用',
    shortLabel: '最近使用',
    desc: '仅按真实启动、唤出或右侧直显倒序（查看介绍不计入）',
  },
  {
    id: 'running_first',
    label: '运行优先',
    shortLabel: '运行优先',
    desc: '运行中与右侧直显活跃应用排最前',
  },
  {
    id: 'default',
    label: '默认顺序',
    shortLabel: '默认',
    desc: '按加入清册的先后顺序排列',
  },
  {
    id: 'name_asc',
    label: '名称 A-Z',
    shortLabel: '名称',
    desc: '按应用名称升序排列',
  },
  {
    id: 'group',
    label: '按分组归类',
    shortLabel: '分组',
    desc: '按所属分组顺序整理列表',
  },
];

export function getSidebarSortOption(sort: SidebarSort): SidebarSortOption {
  return (
    SIDEBAR_SORT_OPTIONS.find((opt) => opt.id === sort) ?? {
      id: 'default',
      label: '默认顺序',
      shortLabel: '默认',
      desc: '按加入清册的先后顺序排列',
    }
  );
}

/** 提取应用最近一次真实使用时间戳（秒）：仅综合真实启动、唤出与右侧直显，不含纯查看介绍 */
export function getAppRecentTimestamp(app: AppEntry): number {
  const opened =
    typeof app.lastOpenedAt === 'number' && Number.isFinite(app.lastOpenedAt)
      ? app.lastOpenedAt
      : 0;
  const launched =
    typeof app.lastLaunchedAt === 'number' && Number.isFinite(app.lastLaunchedAt)
      ? app.lastLaunchedAt
      : 0;
  return Math.max(opened, launched);
}

/** 将秒级使用时间戳格式化为紧凑中文相对时间，供「最近使用」排序直观辨识 */
export function formatRelativeUsed(tsSec: number, nowSec = Math.floor(Date.now() / 1000)): string {
  if (!Number.isFinite(tsSec) || tsSec <= 0) return '未使用';
  const diff = Math.max(0, nowSec - tsSec);
  if (diff < 60) return '刚刚';
  if (diff < 3600) return `${Math.floor(diff / 60)}分钟前`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}小时前`;
  if (diff < 86400 * 30) return `${Math.floor(diff / 86400)}天前`;
  const d = new Date(tsSec * 1000);
  return `${d.getMonth() + 1}/${d.getDate()}`;
}

/**
 * 监控应用统一排序比较器：
 * 1. 收藏置顶（`pinned`）始终排在未收藏项之前；
 * 2. 收藏组内与普通组内各自严格按所选排序策略排列。
 */
export function sortMonitoredApps(
  apps: readonly AppEntry[],
  sort: SidebarSort,
  isRunningOrActive: (appId: string) => boolean,
): AppEntry[] {
  const sorted = [...apps];
  sorted.sort((a, b) => {
    if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;

    if (sort === 'running_first') {
      const ra = isRunningOrActive(a.id) ? 0 : 1;
      const rb = isRunningOrActive(b.id) ? 0 : 1;
      if (ra !== rb) return ra - rb;
      const recDiff = getAppRecentTimestamp(b) - getAppRecentTimestamp(a);
      if (recDiff !== 0) return recDiff;
      return a.name.localeCompare(b.name, 'zh-CN');
    }

    if (sort === 'recent') {
      const ra = getAppRecentTimestamp(a);
      const rb = getAppRecentTimestamp(b);
      if (ra !== rb) return rb - ra;
      if (a.addedAt !== b.addedAt) return b.addedAt - a.addedAt;
      return a.name.localeCompare(b.name, 'zh-CN');
    }

    if (sort === 'name_asc') {
      return a.name.localeCompare(b.name, 'zh-CN');
    }

    if (sort === 'group') {
      const ga = (a.group || '默认分组').trim();
      const gb = (b.group || '默认分组').trim();
      const gDiff = ga.localeCompare(gb, 'zh-CN');
      if (gDiff !== 0) return gDiff;
      return a.name.localeCompare(b.name, 'zh-CN');
    }

    if (a.addedAt !== b.addedAt) return a.addedAt - b.addedAt;
    return a.name.localeCompare(b.name, 'zh-CN');
  });
  return sorted;
}
