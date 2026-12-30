import { useEffect, useRef, useState } from 'react';

/**
 * 双态弹层进出场挂载 Hook（先播完退场动画再卸载 DOM，天然可中断且尊重减弱动画偏好）。
 */
export function usePresence(open: boolean, exitMs = 160, animateOnMount = true) {
  const [mounted, setMounted] = useState(open);
  const [dataState, setDataState] = useState<'enter' | 'open' | 'exit'>(() => {
    if (!open) return 'exit';
    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    return !animateOnMount || reduced ? 'open' : 'enter';
  });
  const mountedRef = useRef(open);
  const firstEffectRef = useRef(true);

  useEffect(() => {
    const isFirst = firstEffectRef.current;
    firstEffectRef.current = false;
    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;

    if (open) {
      mountedRef.current = true;
      setMounted(true);
      if (reduced || (isFirst && !animateOnMount)) {
        setDataState('open');
        return;
      }
      setDataState('enter');
      let raf2 = 0;
      const raf1 = requestAnimationFrame(() => {
        raf2 = requestAnimationFrame(() => setDataState('open'));
      });
      return () => {
        cancelAnimationFrame(raf1);
        cancelAnimationFrame(raf2);
      };
    }

    if (!mountedRef.current) return;
    if (reduced) {
      mountedRef.current = false;
      setDataState('exit');
      setMounted(false);
      return;
    }
    setDataState('exit');
    const timer = window.setTimeout(() => {
      mountedRef.current = false;
      setMounted(false);
    }, exitMs);
    return () => window.clearTimeout(timer);
  }, [open, exitMs, animateOnMount]);

  return { mounted, dataState };
}

/** 退场期间保留最后一份有效数据快照，防止弹窗/抽屉关闭瞬间先变白板再滑出。 */
export function useRetainedValue<T>(value: T | null | undefined): T | null {
  const ref = useRef<T | null>(value ?? null);
  if (value !== null && value !== undefined) {
    ref.current = value;
  }
  return value ?? ref.current;
}
