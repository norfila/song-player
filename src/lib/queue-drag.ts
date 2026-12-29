/** The place a dragged row takes when it was moved by `offset` pixels. */
export function dropIndex(from: number, offset: number, rowHeight: number, count: number): number {
  if (!(rowHeight > 0) || count < 1) return from;
  return Math.max(0, Math.min(count - 1, from + Math.round(offset / rowHeight)));
}

/** How many rows another row steps aside (-1, 0 or 1) while one is dragged from `from` to `to`. */
export function rowShift(index: number, from: number, to: number): number {
  if (index > from && index <= to) return -1;
  if (index < from && index >= to) return 1;
  return 0;
}

/** The row the moved one comes before; null at the end. */
export function rowBefore(ids: readonly string[], from: number, to: number): string | null {
  return ids[to < from ? to : to + 1] ?? null;
}

/** Pixels to scroll in a 60th of a second: faster the nearer the pointer is to the edge, at most 14. */
export function edgeScroll(pointer: number, top: number, bottom: number, zone = 44): number {
  const depth = (distance: number) => Math.ceil(Math.min(1, distance / zone) * 14);
  if (pointer < top + zone) return -depth(top + zone - pointer);
  if (pointer > bottom - zone) return depth(pointer - bottom + zone);
  return 0;
}
