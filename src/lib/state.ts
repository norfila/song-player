import type { AppSnapshot, Playback } from './backend/types';

/** Where the picked rows of a list stand in the playlist itself. The list can be sorted or searched, and a song can be in it more than once. */
export function playlistPositions(playlistIds: readonly string[], shownIds: readonly string[], rows: Iterable<number>): number[] {
  const picked = new Set(rows);
  const places = new Map<string, number[]>();
  playlistIds.forEach((id, position) => { const known = places.get(id); if (known) known.push(position); else places.set(id, [position]); });
  const positions: number[] = [];
  shownIds.forEach((id, row) => {
    const position = places.get(id)?.shift();
    if (position !== undefined && picked.has(row)) positions.push(position);
  });
  return positions;
}

/** Structural state and playback events have independent monotonic clocks. */
export function mergeSnapshot(previous: AppSnapshot | null, incoming: AppSnapshot): AppSnapshot {
  if (!previous) return incoming;
  if (incoming.revision < previous.revision) return previous;
  return incoming.playback.sequence < previous.playback.sequence
    ? { ...incoming, playback: previous.playback }
    : incoming;
}

export function mergePlayback(previous: AppSnapshot | null, incoming: Playback): AppSnapshot | null {
  if (!previous || incoming.sequence < previous.playback.sequence) return previous;
  return { ...previous, playback: incoming };
}

/** Hands playback events on. While nobody can see the page, an event that only moves the time in the song waits: drawing it would be work for nothing. The rest arrives at once, because the menu bar of a Mac shows it without a window too. */
export function followPlayback(page: Pick<Document, 'visibilityState' | 'addEventListener' | 'removeEventListener'>, show: (playback: Playback) => void) {
  let last: Playback | null = null;
  let waiting: Playback | null = null;
  const catchUp = () => {
    if (!waiting || page.visibilityState !== 'visible') return;
    show(waiting);
    waiting = null;
  };
  page.addEventListener('visibilitychange', catchUp);
  return {
    receive(playback: Playback) {
      const known = last && { ...last, sequence: playback.sequence, position: playback.position };
      const onlyTime = !!known && (Object.keys(playback) as (keyof Playback)[]).every(key => playback[key] === known[key]);
      last = playback;
      waiting = onlyTime && page.visibilityState === 'hidden' ? playback : null;
      if (!waiting) show(playback);
    },
    stop() { page.removeEventListener('visibilitychange', catchUp); },
  };
}
