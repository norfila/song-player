import { useCallback, useEffect, useRef, useState } from 'react';
import type { CSSProperties, PointerEvent as ReactPointerEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { Volume1, Volume2, VolumeX } from 'lucide-react';
import type { AppSnapshot, Playback, PlayerCommand } from '../../lib/backend/types';
import { time } from '../../lib/format';
import { usePixelSnap } from '../../lib/usePixelSnap';
import { consumeVolumeWheel } from '../../lib/volume-wheel';
import { RepeatControl, ShuffleControl } from './PlaybackModes';
import { NextIcon, PauseIcon, PlayIcon, PreviousIcon } from './TransportIcons';
import type { SeekbarLook } from '../../lib/waveform';
import { WaveformSeek } from './WaveformSeek';

type Command = (value: PlayerCommand) => Promise<void>;
const SEEK_KEYS = ['ArrowLeft', 'ArrowRight', 'Home', 'End', 'PageUp', 'PageDown'];

export function SeekControl({ playback, hasTrack, onCommand, look }: { playback: Playback; hasTrack: boolean; onCommand: Command; look: SeekbarLook }) {
  const { t } = useTranslation();
  const [preview, setPreview] = useState<number | null>(null);
  // What the mouse does with the slider: `dropped` is a drag that the next song ended, it counts for nothing until the button is up.
  const press = useRef<'none' | 'held' | 'dropped'>('none');
  const keyHeld = useRef(false);
  const release = useRef<AbortController | null>(null);
  useEffect(() => {
    setPreview(null);
    if (press.current === 'held') press.current = 'dropped';
  }, [playback.trackId]);
  useEffect(() => () => release.current?.abort(), []);
  const [waveformFailed, setWaveformFailed] = useState<string | null>(null);
  const duration = Math.max(0, playback.duration);
  const position = Math.min(preview ?? playback.position, Math.max(1, duration));
  // The new place stays visible until the player has taken it over.
  const commit = async (value: number) => {
    setPreview(value);
    try { await onCommand({ type: 'seek', position: value }); }
    finally { setPreview(current => current === value && press.current === 'none' ? null : current); }
  };
  /** The slider follows the mouse by itself. `setPointerCapture` would take the mouse away from it: in the web views of macOS and
   * Linux it then neither follows nor notices the end. So the window is asked when the button goes up, wherever that is. */
  const hold = (event: ReactPointerEvent<HTMLInputElement>) => {
    if (event.button !== 0) return;
    const slider = event.currentTarget;
    release.current?.abort();
    const listeners = release.current = new AbortController();
    const end = (cancelled: boolean) => {
      listeners.abort();
      const held = press.current === 'held';
      press.current = 'none';
      if (held && !cancelled) void commit(Number(slider.value));
      else setPreview(null);
    };
    press.current = 'held';
    const options = { capture: true, signal: listeners.signal };
    window.addEventListener('pointerup', () => end(false), options);
    window.addEventListener('pointercancel', () => end(true), options);
    // The button went up where the window could not see it.
    window.addEventListener('pointermove', move => { if (!(move.buttons & 1)) end(false); }, options);
  };
  const waveform = look !== 'line' && hasTrack && waveformFailed !== playback.trackId;
  const slider = <input type="range" min={0} max={Math.max(1, duration)} step={0.1} value={position}
      aria-label={t('player.seek')} aria-valuetext={`${time(position)} / ${time(duration)}`}
      disabled={!hasTrack || !duration}
      style={{ '--range-progress': `${Math.min(100, position / Math.max(1, duration) * 100)}%` } as CSSProperties}
      onChange={event => {
        const value = Number(event.target.value);
        if (press.current === 'held' || keyHeld.current) setPreview(value);
        // Neither mouse nor key, for example a screen reader: nothing follows that would send it later, and the bar would stay there.
        else if (press.current === 'none') void commit(value);
      }}
      onPointerDown={hold}
      onBlur={() => { keyHeld.current = false; if (press.current === 'none') setPreview(null); }}
      onKeyDown={event => { if (SEEK_KEYS.includes(event.key)) keyHeld.current = true; }}
      onKeyUp={event => {
        if (!SEEK_KEYS.includes(event.key)) return;
        keyHeld.current = false;
        void commit(Number(event.currentTarget.value));
      }} />;
  return <div className={`seek-row${waveform ? ' has-waveform' : ''}`}>
    <span>{time(position)}</span>
    {waveform ? <WaveformSeek shape={look} trackId={playback.trackId} progress={position / Math.max(1, duration)}
      onUnavailable={() => setWaveformFailed(playback.trackId)}>{slider}</WaveformSeek> : slider}
    <span>{time(duration)}</span>
  </div>;
}

export function VolumeControl({ playback, onCommand }: { playback: Playback; onCommand: Command }) {
  const { t } = useTranslation();
  const container = useRef<HTMLDivElement>(null);
  const command = useRef(onCommand);
  const targetVolume = useRef(playback.volume);
  const wheelRemainder = useRef(0);
  const sending = useRef(false);
  const [preview, setPreview] = useState<number | null>(null);
  const volume = preview ?? playback.volume;

  useEffect(() => { command.current = onCommand; }, [onCommand]);
  useEffect(() => {
    if (!sending.current) targetVolume.current = playback.volume;
  }, [playback.volume, preview]);

  const setVolume = useCallback((value: number) => {
    targetVolume.current = value;
    setPreview(value);
    if (sending.current) return;
    sending.current = true;
    // Keep an optimistic target while commands are in flight, and send the latest
    // target after each acknowledgement rather than rebasing on older snapshots.
    void (async () => {
      try {
        let submitted: number;
        do {
          submitted = targetVolume.current;
          await command.current({ type: 'set_volume', volume: submitted });
        } while (submitted !== targetVolume.current);
      } finally {
        sending.current = false;
        setPreview(null);
      }
    })();
  }, []);

  useEffect(() => {
    const element = container.current;
    if (!element) return;
    const onWheel = (event: WheelEvent) => {
      const result = consumeVolumeWheel(targetVolume.current, wheelRemainder.current, event);
      if (!result.handled || !event.cancelable) return;
      event.preventDefault();
      wheelRemainder.current = result.remainder;
      if (result.volume !== targetVolume.current) setVolume(result.volume);
    };
    const resetWheel = () => { wheelRemainder.current = 0; };
    // React's delegated wheel listeners are passive, so register directly to keep
    // the settings/Now Playing page still when volume consumes vertical scrolling.
    element.addEventListener('wheel', onWheel, { passive: false });
    element.addEventListener('mouseleave', resetWheel);
    return () => {
      element.removeEventListener('wheel', onWheel);
      element.removeEventListener('mouseleave', resetWheel);
    };
  }, [setVolume]);

  return <div className="volume-controls" ref={container}>
    <button className="icon-button" title={t(playback.muted ? 'player.unmute' : 'player.mute')} aria-label={t(playback.muted ? 'player.unmute' : 'player.mute')} onClick={() => void onCommand({ type: 'set_muted', muted: !playback.muted })}>
      {playback.muted || !volume ? <VolumeX size={20} /> : volume < 50 ? <Volume1 size={20} /> : <Volume2 size={20} />}
    </button>
    <input type="range" min={0} max={100} value={volume} aria-label={t('player.volume')} aria-valuetext={`${Math.round(volume)}%`}
      style={{ '--range-progress': `${playback.muted ? 0 : volume}%` } as CSSProperties}
      onChange={event => { wheelRemainder.current = 0; setVolume(Number(event.target.value)); }} />
    <span className="volume-value">{Math.round(volume)}%</span>
  </div>;
}

export function TransportControls({ snapshot, onCommand, expanded = false }: { snapshot: AppSnapshot; onCommand: Command; expanded?: boolean }) {
  const { t } = useTranslation();
  const session = snapshot.sessions.find(item => item.id === snapshot.activeSessionId);
  const playing = snapshot.playback.status === 'playing';
  const disabled = !session?.entries.length;
  const repeat = session?.repeat || 'off';
  const shuffle = session?.orderMode.startsWith('shuffle') || false;
  const row = useRef<HTMLDivElement>(null);
  usePixelSnap(row);
  return <div ref={row} className={`transport ${expanded ? 'transport-expanded' : ''}`}>
    <ShuffleControl enabled={shuffle} disabled={disabled} onCommand={onCommand} size={expanded ? 24 : 18} />
    <button className="icon-button transport-skip" title={t('player.previous')} aria-label={t('player.previous')} disabled={disabled} onClick={() => void onCommand({ type: 'previous' })}><PreviousIcon size={expanded ? 26 : 20} /></button>
    <button className="play-button" title={t(playing ? 'player.pause' : 'player.play')} aria-label={t(playing ? 'player.pause' : 'player.play')} disabled={disabled} onClick={() => void onCommand({ type: 'play_pause' })}>{playing ? <PauseIcon size={expanded ? 30 : 20} /> : <PlayIcon size={expanded ? 30 : 20} />}</button>
    <button className="icon-button transport-skip" title={t('player.next')} aria-label={t('player.next')} disabled={disabled} onClick={() => void onCommand({ type: 'next' })}><NextIcon size={expanded ? 26 : 20} /></button>
    <RepeatControl mode={repeat} disabled={disabled} onCommand={onCommand} size={expanded ? 24 : 18} />
  </div>;
}
