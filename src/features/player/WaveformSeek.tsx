import { useEffect, useMemo, useRef, useState } from 'react';
import type { CSSProperties, ReactNode } from 'react';
import { api, isDesktop } from '../../lib/backend';
import type { Waveform, WaveformShape } from '../../lib/backend/types';
import { barCount, barsPath, waveformBars, waveformPath, waveformShapes } from '../../lib/waveform';

/** A song is read once by FFmpeg; keep the most recent ones. */
const cache = new Map<string, Promise<Waveform>>();
function loadWaveform(trackId: string): Promise<Waveform> {
  let pending = cache.get(trackId);
  if (!pending) {
    pending = api.getAudioWaveform(trackId);
    pending.catch(() => cache.delete(trackId));
    cache.set(trackId, pending);
    if (cache.size > 24) cache.delete(cache.keys().next().value!);
  }
  return pending;
}

/** So many pixels are between two points of the outline. */
const STEP = 3;

/** Waveform drawn behind the seek slider. The slider stays on top (transparent)
 * so keyboard, pointer and screen-reader behaviour is unchanged. Returns null
 * while unavailable so the caller can fall back to the plain line. */
export function WaveformSeek({ shape, trackId, progress, children, onUnavailable }: {
  shape: WaveformShape; trackId: string | null; progress: number; children: ReactNode; onUnavailable: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [{ width, height }, setSize] = useState({ width: 0, height: 0 });
  const [loaded, setLoaded] = useState<{ id: string; waveform: Waveform } | null>(null);
  const unavailable = useRef(onUnavailable); unavailable.current = onUnavailable;

  useEffect(() => {
    const element = box.current;
    if (!element) return;
    const observer = new ResizeObserver(([entry]) => setSize({ width: entry.contentRect.width, height: entry.contentRect.height }));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (!trackId) return;
    if (!isDesktop) { unavailable.current(); return; }
    let live = true;
    void loadWaveform(trackId).then(waveform => { if (live) setLoaded({ id: trackId, waveform }); }).catch(() => { if (live) unavailable.current(); });
    return () => { live = false; };
  }, [trackId]);

  const waveform = trackId && loaded?.id === trackId ? loaded.waveform : null;
  const outlines = useMemo(() => {
    if (shape === 'bars') {
      const count = barCount(width);
      return [barsPath(waveform ? waveformBars(waveform, count) : Array.from({ length: count }, () => 0), width, height)];
    }
    const count = Math.max(12, Math.round(width / STEP));
    return (waveform ? waveformShapes(waveform, count) : [[0, 0]]).map(heights => waveformPath(heights, width, height));
  }, [shape, waveform, width, height]);
  const layer = (className: string) => <svg key={`${className}-${shape}-${waveform ? trackId : ''}`} className={`waveform-layer ${className}`} aria-hidden="true">
    {outlines.map((outline, index) => <path key={index} d={outline} />)}
  </svg>;
  return <div ref={box} className={`waveform-seek is-${shape}${waveform ? '' : ' is-loading'}`}
    style={{ '--progress': `${Math.min(100, Math.max(0, progress * 100))}%` } as CSSProperties}>
    {layer('waveform-rest')}
    {layer('waveform-played')}
    <span className="waveform-playhead" aria-hidden="true" />
    {children}
  </div>;
}
