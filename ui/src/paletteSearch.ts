import { appKindLabel, type AppEntry, type AppRuntimeSnapshot, type WorkSet } from './types';

export type PaletteItemKind = 'app' | 'workset' | 'command';

export interface PaletteItem {
  id: string;
  kind: PaletteItemKind;
  title: string;
  subtitle: string;
  badge: string;
  actionHint: string;
  score: number;
  app?: AppEntry;
  workSet?: WorkSet;
  commandId?:
    | 'view:manage'
    | 'view:workbench'
    | 'view:processes'
    | 'view:overview'
    | 'theme:light'
    | 'theme:dark'
    | 'theme:clean_white'
    | 'action:add'
    | 'action:settings'
    | 'action:update-settings'
    | 'action:check-update'
    | 'action:whats-new'
    | 'action:shortcuts'
    | 'action:refresh';
}

/** 轻量中英文子串 + 子序列模糊打分，支持应用名、原始名、分组、标签与路径片段。 */
export function fuzzyScore(query: string, text: string): number {
  const q = query.trim().toLowerCase();
  if (!q) return 1;
  const t = text.toLowerCase();
  if (t === q) return 120;
  if (t.startsWith(q)) return 95;
  const idx = t.indexOf(q);
  if (idx >= 0) return 75 - Math.min(25, idx);

  // 子序列匹配（如输入 "pm" 命中 "Projects Mgr"、"ash" 命中 "ash_renderer"）
  let qi = 0;
  let streak = 0;
  let bonus = 0;
  for (let ti = 0; ti < t.length && qi < q.length; ti++) {
    if (t[ti] === q[qi]) {
      qi++;
      streak++;
      bonus += streak * 2;
    } else {
      streak = 0;
    }
  }
  if (qi === q.length) {
    return 25 + Math.min(40, bonus);
  }
  return 0;
}

const STATIC_COMMANDS: Array<{
  commandId: NonNullable<PaletteItem['commandId']>;
  title: string;
  subtitle: string;
  keywords: string;
  badge: string;
}> = [
  {
    commandId: 'view:manage',
    title: '打开「应用管理」中心',
    subtitle: '不选择任何应用，统一检索、分组、重检与移除已聚合应用',
    keywords: 'manage apps 应用管理 清册 分组 维护',
    badge: '视图',
  },
  {
    commandId: 'view:workbench',
    title: '切换到「应用工作台」',
    subtitle: '查看当前应用指挥卡或右侧 MCP 内嵌画布',
    keywords: 'workbench 工作台 首页',
    badge: '视图',
  },
  {
    commandId: 'view:processes',
    title: '打开「运行与进程」总控台',
    subtitle: '查看跨启动源进程树、CPU/内存占用与批量关闭',
    keywords: 'process monitor 进程 监控 内存',
    badge: '视图',
  },
  {
    commandId: 'view:overview',
    title: '打开「应用总览与工作集」',
    subtitle: '按分组浏览全部应用与场景工作集',
    keywords: 'overview workset 总览 工作集 卡片',
    badge: '视图',
  },
  {
    commandId: 'theme:light',
    title: '切换主题：暖纸浅色（默认）',
    subtitle: '柔和米白画布，自动同步全部右侧 MCP 内嵌应用',
    keywords: 'theme light warm paper 主题 暖纸 浅色',
    badge: '主题',
  },
  {
    commandId: 'theme:dark',
    title: '切换主题：深色石墨',
    subtitle: '低眩光深色模式，自动同步全部右侧 MCP 内嵌应用',
    keywords: 'theme dark 主题 深色 暗黑',
    badge: '主题',
  },
  {
    commandId: 'theme:clean_white',
    title: '切换主题：浅白模式',
    subtitle: '素净冷白画布与纯白浮卡，自动同步全部右侧 MCP 内嵌应用',
    keywords: 'theme white clean light 主题 浅白 白色 纯白',
    badge: '主题',
  },
  {
    commandId: 'action:add',
    title: '添加本地应用 / 批量扫描目录',
    subtitle: '导入源码 EXE、MCP/Tauri 工程或普通软件目录',
    keywords: 'add import scan 添加 导入 扫描',
    badge: '动作',
  },
  {
    commandId: 'action:refresh',
    title: '立即刷新清册与进程运行态',
    subtitle: '重新拉取清册并强制触发全系统进程快照',
    keywords: 'refresh reload 刷新 重载',
    badge: '动作',
  },
  {
    commandId: 'action:settings',
    title: '打开设置面板（主题、缩放与平台偏好）',
    subtitle: '集中调整暖纸/深色/浅白主题、80%–150% 原生缩放、托盘、轮询与 MCP 保活',
    keywords: 'settings prefs tray theme zoom 设置 面板 主题 缩放 托盘 偏好',
    badge: '动作',
  },
  {
    commandId: 'action:check-update',
    title: '检查应用更新（GitHub Releases）',
    subtitle: '立即向 GitHub 检查新版本并同步拉取更新说明',
    keywords: 'update upgrade release version github 检查 更新 升级 新版本',
    badge: '更新',
  },
  {
    commandId: 'action:update-settings',
    title: '打开「应用更新」设置与下载线路',
    subtitle: '配置自动检查、稳定/测试通道、GitHub 加速代理与私有仓库令牌',
    keywords: 'update settings proxy channel 更新 设置 代理 通道 线路',
    badge: '更新',
  },
  {
    commandId: 'action:whats-new',
    title: '查看当前版本更新内容',
    subtitle: '打开更新日志弹窗浏览本版本新增功能与优化记录',
    keywords: 'changelog whats new release notes 更新日志 更新内容 版本',
    badge: '更新',
  },
  {
    commandId: 'action:shortcuts',
    title: '查看快捷键速查表 (Ctrl+/)',
    subtitle: '查看全局检索、视图切换、缩放与导航全部快捷键',
    keywords: 'shortcuts keys help 快捷键 帮助',
    badge: '动作',
  },
];

export function buildPaletteItems(
  query: string,
  apps: AppEntry[],
  workSets: WorkSet[],
  runtimeByApp: Record<string, AppRuntimeSnapshot>,
  embeddedAppIds: Set<string>,
): PaletteItem[] {
  const results: PaletteItem[] = [];

  for (const app of apps) {
    const rt = runtimeByApp[app.id];
    const isRunning = Boolean(rt && rt.instanceCount > 0);
    const isEmbedded = Boolean(rt?.mcpEmbeddedActive || embeddedAppIds.has(app.id));
    const haystack = [
      app.name,
      app.originalName,
      app.group,
      app.rootPath,
      app.entryPath,
      app.tags.join(' '),
      app.note,
    ].join(' ');
    const score = Math.max(
      fuzzyScore(query, app.name) + (app.pinned ? 8 : 0) + (isRunning || isEmbedded ? 6 : 0),
      fuzzyScore(query, haystack),
    );
    if (query.trim() && score <= 0) continue;

    let actionHint = '回车：一键启动';
    if (isEmbedded && app.kind === 'tauri_mcp') {
      actionHint = '回车：进入右侧直显';
    } else if (isRunning) {
      actionHint = '回车：置顶唤出窗口';
    } else if (app.kind === 'tauri_mcp') {
      actionHint = '回车：查看应用介绍';
    }

    results.push({
      id: `app:${app.id}`,
      kind: 'app',
      title: app.name,
      subtitle: `${app.group} · ${app.rootPath}`,
      badge: isRunning ? '运行中' : isEmbedded ? '右侧内嵌' : appKindLabel(app.kind),
      actionHint,
      score: score + 20,
      app,
    });
  }

  for (const ws of workSets) {
    const score = Math.max(
      fuzzyScore(query, ws.name),
      fuzzyScore(query, `${ws.name} ${ws.description} 工作集`),
    );
    if (query.trim() && score <= 0) continue;
    results.push({
      id: `ws:${ws.id}`,
      kind: 'workset',
      title: `工作集：${ws.name}`,
      subtitle: `${ws.appIds.length} 个应用${ws.description ? ` · ${ws.description}` : ''}`,
      badge: '工作集',
      actionHint: '回车：批量错峰启动',
      score: score + 10,
      workSet: ws,
    });
  }

  for (const cmd of STATIC_COMMANDS) {
    const score = Math.max(
      fuzzyScore(query, cmd.title),
      fuzzyScore(query, `${cmd.title} ${cmd.subtitle} ${cmd.keywords}`),
    );
    if (query.trim() && score <= 0) continue;
    results.push({
      id: `cmd:${cmd.commandId}`,
      kind: 'command',
      title: cmd.title,
      subtitle: cmd.subtitle,
      badge: cmd.badge,
      actionHint: '回车执行',
      score,
      commandId: cmd.commandId,
    });
  }

  results.sort((a, b) => b.score - a.score || a.title.localeCompare(b.title, 'zh-CN'));
  return results.slice(0, 30);
}
