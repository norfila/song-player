import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { CSSProperties, KeyboardEvent, PointerEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { ArrowDownToLine, AudioLines, Ellipsis, GripVertical, Headphones, ListMusic, ListPlus, Play, Plus, SlidersHorizontal, Trash2, X } from 'lucide-react';
import { api } from '../../lib/backend';
import type { AppSnapshot, PlayerCommand, PlayOrder } from '../../lib/backend/types';
import { Cover } from '../../components/Cover';
import { Select } from '../../components/Select';
import { SleepTimerControl } from '../tools';
import { time } from '../../lib/format';
import { dropIndex, edgeScroll, rowBefore, rowShift } from '../../lib/queue-drag';
import { isLinux, isMac } from '../../lib/platform';

const queueSortOptions: { value: PlayOrder; key: string }[] = [
  { value: 'manual', key: 'queue.manual' },
  { value: 'title', key: 'library.sortOptions.titleAZ' },
  { value: 'artist', key: 'library.sortOptions.artistAZ' },
  { value: 'album', key: 'library.sortOptions.albumAZ' },
  { value: 'filename', key: 'library.sortOptions.filenameAZ' },
  { value: 'year', key: 'library.sortOptions.yearOldest' },
  { value: 'duration', key: 'library.sortOptions.durationShortest' },
  { value: 'added', key: 'library.sortOptions.addedOldest' },
];
const ROW_HEIGHT = 56;

interface Props {
  snapshot: AppSnapshot;
  onTimerCommand?: (value: PlayerCommand) => Promise<void>;
  onCommand: (value: PlayerCommand) => Promise<void>;
  onRun: (operation: () => Promise<AppSnapshot | null | void>) => Promise<void>;
  onNewPlaylist: () => void;
  onNewSession: () => void;
  onClose: () => void;
}

export function QueuePanel({ snapshot, onTimerCommand, onCommand: command, onRun: run, onNewPlaylist, onNewSession, onClose }: Props) {
  const { t } = useTranslation();
  const [queueMenu, setQueueMenu] = useState(false);
  // `to` is where the gap is. A dropped row waits there until the queue has its new order.
  const [drag, setDrag] = useState<{ id: string; to: number; top: number; height: number; dropped: boolean } | null>(null);
  const [viewport, setViewport] = useState({ start: 0, end: 40 });
  const scrollRef = useRef<HTMLDivElement>(null);
  const pointer = useRef<{ id: string; pointerId: number; row: HTMLElement; x: number; y: number; scroll: number; active: boolean; to: number; frame: number } | null>(null);
  const suppressClick = useRef(false);
  const session = snapshot.sessions.find(item => item.id === snapshot.activeSessionId);
  const entries = session?.entries || [];
  const playback = snapshot.playback;
  const playing = playback.status === 'playing';
  const virtual = entries.length > 100;
  const visibleRows = virtual ? entries.slice(viewport.start, viewport.end).map((entry, index) => ({ entry, index: index + viewport.start })) : entries.map((entry, index) => ({ entry, index }));
  // Keep the captured pointer's element mounted while scrolling a long queue, and the rows in
  // their order: an element that is moved in the document loses the pointer.
  const draggedIndex = drag ? entries.findIndex(entry => entry.id === drag.id) : -1;
  if (virtual && draggedIndex >= 0 && draggedIndex < viewport.start) visibleRows.unshift({ entry: entries[draggedIndex], index: draggedIndex });
  if (virtual && draggedIndex >= viewport.end) visibleRows.push({ entry: entries[draggedIndex], index: draggedIndex });
  const moving = drag && draggedIndex >= 0 && !(drag.dropped && draggedIndex === drag.to) ? drag : null;
  const latest = useRef(entries); latest.current = entries;
  useEffect(() => {
    const close = (event: globalThis.KeyboardEvent) => { if (event.key === 'Escape') setQueueMenu(false); };
    window.addEventListener('keydown', close);
    return () => window.removeEventListener('keydown', close);
  }, []);

  useLayoutEffect(() => {
    const pane = scrollRef.current;
    if (!pane || !virtual) return;
    let frame = 0;
    const measure = () => {
      const start = Math.max(0, Math.floor(pane.scrollTop / ROW_HEIGHT) - 6);
      const end = Math.min(entries.length, Math.ceil((pane.scrollTop + pane.clientHeight) / ROW_HEIGHT) + 6);
      setViewport(current => current.start === start && current.end === end ? current : { start, end });
    };
    const scroll = () => { cancelAnimationFrame(frame); frame = requestAnimationFrame(measure); };
    const observer = new ResizeObserver(measure);
    observer.observe(pane);
    pane.addEventListener('scroll', scroll, { passive: true });
    measure();
    return () => { cancelAnimationFrame(frame); observer.disconnect(); pane.removeEventListener('scroll', scroll); };
  }, [virtual, entries.length, session?.id]);

  const endDrag = () => {
    const current = pointer.current;
    if (!current) return;
    pointer.current = null;
    cancelAnimationFrame(current.frame);
    // The click that follows belongs to the drag and must not start the song.
    if (current.active) suppressClick.current = true;
    if (current.row.hasPointerCapture(current.pointerId)) current.row.releasePointerCapture(current.pointerId);
  };
  const cancelDrag = () => { endDrag(); setDrag(null); };
  const dragging = !!drag && !drag.dropped;
  useEffect(() => {
    if (!dragging) return;
    const cancel = (event: globalThis.KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      event.stopPropagation();
      cancelDrag();
    };
    window.addEventListener('keydown', cancel, true);
    return () => window.removeEventListener('keydown', cancel, true);
  }, [dragging]);
  useEffect(() => endDrag, []);
  // A song that leaves the queue while it is held cannot be dropped any more.
  useEffect(() => { if (drag && draggedIndex < 0) cancelDrag(); }, [drag, draggedIndex]);

  /** Puts the held row under the pointer and the gap where it would land. */
  const placeRow = () => {
    const current = pointer.current;
    const pane = scrollRef.current;
    const from = latest.current.findIndex(entry => entry.id === current?.id);
    if (!current?.active || !pane || from < 0) return;
    const height = current.row.offsetHeight;
    const offset = Math.max(-from * height, Math.min((latest.current.length - 1 - from) * height, current.y - current.scroll + pane.scrollTop));
    current.row.style.setProperty('--drag-offset', `${offset}px`);
    const to = dropIndex(from, offset, height, latest.current.length);
    if (to !== current.to) {
      current.to = to;
      setDrag(value => value && { ...value, to });
    }
  };
  const scrollAtEdge = (now: number, last = now) => {
    const current = pointer.current;
    const pane = scrollRef.current;
    if (!current?.active || !pane) return;
    const rect = pane.getBoundingClientRect();
    // The same speed on every monitor: the step is meant for 60 pictures a second.
    const step = edgeScroll(current.y, rect.top, rect.bottom) * Math.min(50, now - last) * 0.06;
    const before = pane.scrollTop;
    if (step) pane.scrollTop += step;
    if (pane.scrollTop !== before) placeRow();
    current.frame = requestAnimationFrame(next => scrollAtEdge(next, now));
  };
  const startDrag = (event: PointerEvent<HTMLDivElement>, id: string) => {
    suppressClick.current = false;
    if (event.button !== 0 || !event.isPrimary || entries.length < 2) return;
    const target = event.target as Element;
    const handle = target.closest<HTMLElement>('.queue-drag-handle');
    // A finger on the row scrolls the list; it moves a song by the handle.
    if (target.closest('.queue-remove') || (event.pointerType !== 'mouse' && !handle)) return;
    if (handle) {
      event.preventDefault();
      // WebKit then gives the handle no focus either, and the arrow keys would not move the song.
      if (isMac || isLinux) handle.focus({ preventScroll: true });
    }
    endDrag();
    pointer.current = { id, pointerId: event.pointerId, row: event.currentTarget, x: event.clientX, y: event.clientY, scroll: event.clientY + (scrollRef.current?.scrollTop ?? 0), active: false, to: -1, frame: 0 };
  };
  const moveDrag = (event: PointerEvent<HTMLDivElement>) => {
    const current = pointer.current;
    if (!current || current.pointerId !== event.pointerId) return;
    if (!current.active) {
      if (!(event.buttons & 1)) { endDrag(); return; }
      if (Math.hypot(event.clientX - current.x, event.clientY - current.y) < 5) return;
      const from = entries.findIndex(entry => entry.id === current.id);
      if (from < 0) { endDrag(); return; }
      current.active = true;
      current.to = from;
      current.row.setPointerCapture(event.pointerId);
      setDrag({ id: current.id, to: from, top: current.row.offsetTop - from * current.row.offsetHeight, height: current.row.offsetHeight, dropped: false });
      current.frame = requestAnimationFrame(now => scrollAtEdge(now));
    }
    current.y = event.clientY;
    placeRow();
  };
  const finishDrag = (event: PointerEvent<HTMLDivElement>) => {
    const current = pointer.current;
    if (!current || current.pointerId !== event.pointerId) return;
    endDrag();
    if (!current.active) return;
    const from = entries.findIndex(entry => entry.id === current.id);
    if (from < 0 || from === current.to) { setDrag(null); return; }
    current.row.style.setProperty('--drag-offset', `${(current.to - from) * current.row.offsetHeight}px`);
    setDrag(value => value && { ...value, to: current.to, dropped: true });
    const done = () => setDrag(value => value?.id === current.id && value.dropped ? null : value);
    void command({ type: 'move_entry', entryId: current.id, beforeEntryId: rowBefore(entries.map(entry => entry.id), from, current.to) }).then(done, done);
  };
  const moveWithKeyboard = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
    event.preventDefault();
    if (event.key === 'ArrowUp' && index > 0) void command({ type: 'move_entry', entryId: entries[index].id, beforeEntryId: entries[index - 1].id });
    if (event.key === 'ArrowDown' && index < entries.length - 1) void command({ type: 'move_entry', entryId: entries[index].id, beforeEntryId: entries[index + 2]?.id || null });
  };

  return <aside className="queue-pane" id="active-queue">
    <div className="queue-header">
      <h2>{t('queue.title')}</h2>
      <span className="queue-count">{t('library.tracks', { count: entries.length })}</span>
      <div className="menu-wrap">
        <button className="icon-button" title={t('app.more')} aria-label={t('app.more')} aria-expanded={queueMenu} onClick={() => setQueueMenu(!queueMenu)}><Ellipsis size={20} /></button>
        {queueMenu && <>
          <button className="menu-dismiss" aria-label={t('app.close')} onClick={() => setQueueMenu(false)} />
          <div className="context-menu queue-context">
            <SleepTimerControl snapshot={snapshot} onCommand={onTimerCommand || command} />
            <button onClick={() => { setQueueMenu(false); onNewPlaylist(); }}><ListPlus size={16} />{t('queue.save')}</button>
            <button onClick={() => { setQueueMenu(false); void run(() => api.exportPlaylist()); }}><ArrowDownToLine size={16} />{t('queue.export')}</button>
            <button onClick={() => { setQueueMenu(false); onNewSession(); }}><Plus size={16} />{t('session.new')}</button>
            <div className="queue-sort-action"><Select leadingIcon={<SlidersHorizontal size={16} />} label={t('queue.sort')} disabled={!entries.length} value={session?.orderMode || 'manual'} options={queueSortOptions.map(option => ({ value: option.value, label: t(option.key) }))} onChange={value => { setQueueMenu(false); void command({ type: 'set_order', mode: value as PlayOrder }); }} /></div>
            <div className="menu-divider" />
            <button className="danger" disabled={!entries.length} onClick={() => { setQueueMenu(false); void command({ type: 'clear_queue' }); }}><Trash2 size={16} />{t('queue.clear')}</button>
          </div>
        </>}
      </div>
      <button className="icon-button small queue-close" title={t('app.hideQueue')} onClick={onClose}><X size={16} /></button>
    </div>
    <Select className="session-selector" leadingIcon={<Headphones size={16} />} label={t('queue.session')} value={snapshot.activeSessionId} onChange={value => void command({ type: 'activate_session', sessionId: value })} options={snapshot.sessions.map(item => ({ value: item.id, label: item.name || t('session.defaultName') }))} />
    {snapshot.sleepTimer && <SleepTimerControl snapshot={snapshot} onCommand={onTimerCommand || command} compact />}
    <div className="queue-scroll" ref={scrollRef}>
      {entries.length > 0 ? <div className={`queue-tracks${moving ? ' is-moving' : ''}`} style={virtual ? { height: entries.length * ROW_HEIGHT + 46, flexShrink: 0 } : undefined}>
        {visibleRows.map(({ entry, index }) => {
          const held = moving?.id === entry.id;
          const shift = moving && !held ? rowShift(index, draggedIndex, moving.to) : 0;
          const style: CSSProperties = { ...(virtual && { position: 'absolute', top: index * ROW_HEIGHT + 11, left: 0, right: 0, height: ROW_HEIGHT }), ...(shift && { transform: `translateY(${shift * moving!.height}px)` }) };
          return <div className={`queue-track${entry.id === playback.currentEntryId ? ' current' : ''}${held ? ' dragging' : ''}${held && moving.dropped ? ' dropped' : ''}`} key={entry.id} style={style}
            onPointerDown={event => startDrag(event, entry.id)} onPointerMove={moveDrag} onPointerUp={finishDrag} onPointerCancel={cancelDrag} onLostPointerCapture={() => { if (pointer.current?.active) cancelDrag(); }}
            onClickCapture={event => { if (suppressClick.current && event.detail) { suppressClick.current = false; event.preventDefault(); event.stopPropagation(); } }} onDragStart={event => event.preventDefault()} onDoubleClick={() => void command({ type: 'play_entry', entryId: entry.id })}>
            <span className="queue-track-index">{entry.id === playback.currentEntryId && playing ? <AudioLines size={14} /> : (held ? moving.to : index + shift) + 1}</span>
            <button className="icon-button small queue-drag-handle" title={t('queue.drag')} aria-label={`${t('queue.drag')}: ${entry.track.title}`} onKeyDown={event => moveWithKeyboard(event, index)}><GripVertical size={14} /></button>
            <button className="queue-cover-button" title={t('player.play')} onClick={() => void command({ type: 'play_entry', entryId: entry.id })}><Cover track={entry.track} /><span className="cover-play"><Play size={14} fill="currentColor" /></span></button>
            <div className="queue-track-info truncate"><strong className="truncate">{entry.track.title}</strong><span className="truncate">{entry.track.artist || t('library.unknownArtist')}</span></div>
            <span className="queue-track-time">{time(entry.track.duration)}</span>
            <button className="icon-button small queue-remove" title={t('queue.remove')} onClick={() => void command({ type: 'remove_entry', entryId: entry.id })}><X size={14} /></button>
          </div>;
        })}
        {moving && <div className="queue-gap" style={{ top: moving.top + moving.to * moving.height, height: moving.height }} aria-hidden="true" />}
        <div className="queue-end-drop" style={virtual ? { position: 'absolute', top: entries.length * ROW_HEIGHT + 11, left: 0, right: 0 } : undefined} />
      </div> : <div className="queue-empty"><div className="queue-empty-art"><ListMusic size={30} strokeWidth={1.3} /><span className="queue-art-dot" /></div><h3>{t('queue.emptyTitle')}</h3><p>{t('queue.emptyDescription')}</p></div>}
    </div>
    <div className="queue-footer"><button className="button secondary" disabled={!entries.length} onClick={onNewPlaylist}><Plus size={16} />{t('queue.save')}</button></div>
  </aside>;
}
