import { useLayoutEffect } from 'react';
import type { RefObject } from 'react';

/** Buttons that share out the width between them often start between two pixels, and their icons get blurred on a screen without
 * extra sharpness. This moves every child of the row to the nearest whole pixel. */
export function usePixelSnap(row: RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    const element = row.current;
    const around = element?.parentElement;
    if (!element || !around) return;
    const off = (value: number) => (Math.round(value * devicePixelRatio) - value * devicePixelRatio) / devicePixelRatio;
    const snap = () => {
      for (const child of element.children as HTMLCollectionOf<HTMLElement>) {
        child.style.translate = '';
        const { x, y } = child.getBoundingClientRect();
        child.style.translate = `${off(x)}px ${off(y)}px`;
      }
    };
    snap();
    const observer = new ResizeObserver(snap);
    observer.observe(around);
    window.addEventListener('resize', snap);
    return () => { observer.disconnect(); window.removeEventListener('resize', snap); };
  }, [row]);
}
