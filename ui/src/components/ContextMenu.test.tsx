import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import {
  ContextMenuProvider,
  normalizeMenuItems,
  useContextMenu,
  type ContextMenuEntry,
} from './ContextMenu';

const DemoSurface: React.FC<{ onAction: (id: string) => void }> = ({ onAction }) => {
  const { openContextMenu } = useContextMenu();
  return (
    <div>
      <div
        data-testid="entity-card"
        onContextMenu={(e) => {
          openContextMenu(
            e,
            [
              { kind: 'header', id: 'h', label: '示例应用', subtitle: 'F:\\demo' },
              { kind: 'separator', id: 's-leading' },
              {
                kind: 'item',
                id: 'open-dir',
                label: '在资源管理器中打开',
                onSelect: () => onAction('open-dir'),
              },
              { kind: 'separator', id: 's-1' },
              { kind: 'separator', id: 's-2' },
              {
                kind: 'item',
                id: 'open-term',
                label: '在终端中打开',
                onSelect: () => onAction('open-term'),
              },
              { kind: 'separator', id: 's-trailing' },
            ],
            { ariaLabel: '示例菜单' },
          );
        }}
      >
        卡片
      </div>
      <div data-testid="blank-area">空白画布</div>
      <input data-testid="text-input" type="text" defaultValue="hello" />
      <textarea data-testid="text-area" defaultValue="world" />
    </div>
  );
};

describe('ContextMenuProvider', () => {
  it('collapses consecutive, leading, post-header, and trailing separators', () => {
    const raw: ContextMenuEntry[] = [
      { kind: 'separator', id: 's0' },
      { kind: 'header', id: 'h1', label: 'Head' },
      { kind: 'separator', id: 's1' },
      { kind: 'item', id: 'i1', label: 'A', onSelect: () => {} },
      { kind: 'separator', id: 's2' },
      { kind: 'separator', id: 's3' },
      { kind: 'item', id: 'i2', label: 'B', onSelect: () => {} },
      { kind: 'separator', id: 's4' },
    ];
    expect(normalizeMenuItems(raw).map((e) => e.id)).toEqual(['h1', 'i1', 's2', 'i2']);
  });

  it('opens entity menu, supports keyboard navigation, and closes on Escape', () => {
    const onAction = vi.fn();
    render(
      <div className="ap-root">
        <ContextMenuProvider>
          <DemoSurface onAction={onAction} />
        </ContextMenuProvider>
      </div>,
    );

    fireEvent.contextMenu(screen.getByTestId('entity-card'), { clientX: 120, clientY: 160 });
    const menu = screen.getByRole('menu', { name: '示例菜单' });
    expect(menu).toBeInTheDocument();
    expect(screen.getAllByRole('separator')).toHaveLength(1);

    // 键盘向下移动两项并回车触发第二项
    fireEvent.keyDown(window, { key: 'ArrowDown' });
    fireEvent.keyDown(window, { key: 'ArrowDown' });
    fireEvent.keyDown(window, { key: 'Enter' });
    expect(onAction).toHaveBeenCalledWith('open-term');
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();

    // 重新打开并按 Escape 关闭
    fireEvent.contextMenu(screen.getByTestId('entity-card'), { clientX: 120, clientY: 160 });
    expect(screen.getByRole('menu', { name: '示例菜单' })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();
  });

  it('blocks default browser menu on blank canvas with fallback menu, while allowing native input controls', () => {
    const onFallback = vi.fn();
    render(
      <div className="ap-root">
        <ContextMenuProvider
          onFallbackContextMenu={() => [
            { kind: 'item', id: 'fb-refresh', label: '刷新状态', onSelect: onFallback },
          ]}
        >
          <DemoSurface onAction={() => {}} />
        </ContextMenuProvider>
      </div>,
    );

    // 空白画布右键：阻止默认菜单并展示自定义兜底菜单
    const blankEv = new MouseEvent('contextmenu', {
      bubbles: true,
      cancelable: true,
      clientX: 200,
      clientY: 200,
    });
    fireEvent(screen.getByTestId('blank-area'), blankEv);
    expect(blankEv.defaultPrevented).toBe(true);
    expect(screen.getByRole('menu', { name: '工作台上下文菜单' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('menuitem', { name: '刷新状态' }));
    expect(onFallback).toHaveBeenCalledTimes(1);

    // 原生文本输入框与多行文本框右键：必须放行原生菜单且关闭自定义菜单
    const inputEv = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    fireEvent(screen.getByTestId('text-input'), inputEv);
    expect(inputEv.defaultPrevented).toBe(false);
    expect(screen.queryByRole('menu')).not.toBeInTheDocument();

    const taEv = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    fireEvent(screen.getByTestId('text-area'), taEv);
    expect(taEv.defaultPrevented).toBe(false);
  });
});
