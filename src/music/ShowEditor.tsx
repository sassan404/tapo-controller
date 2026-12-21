import { RefObject, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { invoke } from '../invoke';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { Hand, Minus, Plus, Redo2, Trash2, Undo2 } from 'lucide-react';
import { MidiImport } from './MidiImport';
import {
  ACTION_LABELS, clock, colorStyle, Moment, nearestBeat, neighborBeat, PART_PRESETS, partLabel, Show, ShowAction,
  ShowColor, ShowSummary, WHITE,
} from './showTypes';

const ZOOM_LEVELS = [10, 20, 40, 80, 160, 320, 640];
const DEFAULT_ZOOM_INDEX = 3;
const TRACK_HEIGHT = 120;
const RULER_HEIGHT = 20;
const MOMENT_WIDTH = 8;
const MOST_UNDO_STEPS = 100;
const SEND_DELAY_MILLISECONDS = 150;
/** Keys that add a moment while tapping along, and the part they light. */
const TAP_KEYS: Record<string, number> = { t: 0, '1': 3, '2': 4, '3': 5, '4': 6, '5': 7 };

const smallButton = 'flex items-center gap-1 px-2.5 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50';

interface Drag {
  index: number;
  pointerId: number;
  startX: number;
  startSeconds: number;
  moved: boolean;
}

function isTyping(target: EventTarget | null) {
  return target instanceof HTMLElement && (target.isContentEditable || ['INPUT', 'SELECT', 'TEXTAREA'].includes(target.tagName));
}

/** Edits a copy of the open show. Every change takes effect on the strip at once, also while it plays. */
export function ShowEditor({ version, isPlaying, isDisabled, sendEdits, heardSeconds, onSeek, onSummary }: {
  /** Changes when another show is opened, which the editor then loads. */
  version: number;
  isPlaying: boolean;
  /** While another show is being opened, which would drop the changes made meanwhile. */
  isDisabled: boolean;
  /** Set to a function that sends the changes that still wait. */
  sendEdits: RefObject<() => Promise<void>>;
  /** Where the song is heard now. */
  heardSeconds: () => number;
  onSeek: (seconds: number) => void;
  onSummary: (summary: ShowSummary) => void;
}) {
  const [show, setShow] = useState<Show | null>(null);
  const [moments, setMoments] = useState<Moment[]>([]);
  const [undoSteps, setUndoSteps] = useState<Moment[][]>([]);
  const [redoSteps, setRedoSteps] = useState<Moment[][]>([]);
  const [selected, setSelected] = useState<number | null>(null);
  const [tool, setTool] = useState<Omit<Moment, 'seconds'>>({ part: PART_PRESETS[0].part, action: 'flash', color: [0, 100, 100, 0], strength: 1, priority: 3 });
  const [zoomIndex, setZoomIndex] = useState(DEFAULT_ZOOM_INDEX);
  const [snap, setSnap] = useState(true);
  const [tapping, setTapping] = useState(false);
  const [waveform, setWaveform] = useState<number[] | null>(null);
  const [view, setView] = useState({ scrollLeft: 0, width: 600 });
  const [playhead, setPlayhead] = useState(0);
  const [error, setError] = useState('');
  const scroller = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const drag = useRef<Drag | null>(null);
  const [draggedSeconds, setDraggedSeconds] = useState<number | null>(null);
  const sendTimeout = useRef<ReturnType<typeof setTimeout>>(undefined);
  const waitingMoments = useRef<Moment[] | null>(null);
  const loaded = useRef(false);

  const zoom = ZOOM_LEVELS[zoomIndex];
  const beats = show?.beats ?? [];
  const palette: ShowColor[] = [...(show?.colors ?? []), WHITE];

  useEffect(() => {
    loaded.current = false;
    setSelected(null);
    setUndoSteps([]);
    setRedoSteps([]);
    setWaveform(null);
    invoke<Show | null>('edited_show').then(edited => {
      setShow(edited);
      setMoments(edited?.moments ?? []);
      if (edited?.colors[0]) setTool(current => ({ ...current, color: edited.colors[0] }));
    }).catch(loadError => setError(String(loadError)));
    invoke<number[]>('song_waveform').then(setWaveform).catch(() => setWaveform([]));
  }, [version]);

  const sendWaiting = async () => {
    clearTimeout(sendTimeout.current);
    const waiting = waitingMoments.current;
    waitingMoments.current = null;
    if (!waiting) return;
    try {
      onSummary(await invoke<ShowSummary>('update_show_moments', { moments: waiting }));
    } catch (sendError) {
      setError(String(sendError));
    }
  };

  // Sends the moments to the open copy, so that the strip follows the editor
  useEffect(() => {
    if (!loaded.current) {
      loaded.current = show !== null;
      return;
    }
    clearTimeout(sendTimeout.current);
    waitingMoments.current = moments;
    sendTimeout.current = setTimeout(sendWaiting, SEND_DELAY_MILLISECONDS);
  }, [moments]);

  sendEdits.current = sendWaiting;
  // Leaving the editor must not lose the last change, nor send it to another show later
  useEffect(() => () => { sendWaiting(); }, []);

  const change = (newMoments: Moment[], newSelected: number | null = selected) => {
    setUndoSteps(steps => [...steps, moments].slice(-MOST_UNDO_STEPS));
    setRedoSteps([]);
    setMoments(newMoments);
    setSelected(newSelected);
  };

  const undo = () => {
    const last = undoSteps[undoSteps.length - 1];
    if (!last) return;
    setRedoSteps(steps => [...steps, moments]);
    setUndoSteps(steps => steps.slice(0, -1));
    setMoments(last);
    setSelected(null);
  };

  const redo = () => {
    const next = redoSteps[redoSteps.length - 1];
    if (!next) return;
    setUndoSteps(steps => [...steps, moments]);
    setRedoSteps(steps => steps.slice(0, -1));
    setMoments(next);
    setSelected(null);
  };

  const placed = (seconds: number) => {
    const length = show?.length_seconds ?? 0;
    const clamped = Math.min(Math.max(seconds, 0), length);
    return snap ? nearestBeat(beats, clamped) : clamped;
  };

  const addMoment = (seconds: number, overrides: Partial<Moment> = {}) => {
    const moment = { ...tool, ...overrides, seconds };
    change([...moments, moment], moments.length);
  };

  const updateSelected = (changes: Partial<Moment>) => {
    if (selected === null) {
      setTool(current => ({ ...current, ...changes }));
      return;
    }
    change(moments.map((moment, index) => (index === selected ? { ...moment, ...changes } : moment)));
  };

  const deleteSelected = () => {
    if (selected === null) return;
    change(moments.filter((_, index) => index !== selected), null);
  };

  // The playhead moves smoothly while the song plays
  useEffect(() => {
    setPlayhead(heardSeconds());
    if (!isPlaying) return;
    const frames = setInterval(() => setPlayhead(heardSeconds()), 50);
    return () => clearInterval(frames);
  }, [isPlaying, heardSeconds]);

  // Keys for undo, redo, deleting and tapping along
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (isDisabled || isTyping(event.target)) return;
      const key = event.key.toLowerCase();
      if ((event.ctrlKey || event.metaKey) && key === 'z') {
        event.preventDefault();
        if (event.shiftKey) redo(); else undo();
      } else if ((event.ctrlKey || event.metaKey) && key === 'y') {
        event.preventDefault();
        redo();
      } else if ((key === 'delete' || key === 'backspace') && selected !== null) {
        event.preventDefault();
        deleteSelected();
      } else if (tapping && isPlaying && !event.ctrlKey && !event.altKey && !event.metaKey && key in TAP_KEYS) {
        event.preventDefault();
        // Always on the nearest beat, as a key press comes a little early or late
        addMoment(nearestBeat(beats, heardSeconds()), { part: PART_PRESETS[TAP_KEYS[key]].part });
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  // Follows the scrolling and the size of the timeline
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element) return;
    const update = () => setView({ scrollLeft: element.scrollLeft, width: element.clientWidth });
    update();
    const observer = new ResizeObserver(update);
    observer.observe(element);
    element.addEventListener('scroll', update);
    return () => {
      observer.disconnect();
      element.removeEventListener('scroll', update);
    };
  }, [show]);

  // Keeps the same moment in view when zooming
  const changeZoom = (step: number) => {
    const element = scroller.current;
    const newIndex = Math.min(Math.max(zoomIndex + step, 0), ZOOM_LEVELS.length - 1);
    if (!element || newIndex === zoomIndex) return;
    const centerSeconds = (element.scrollLeft + element.clientWidth / 2) / zoom;
    setZoomIndex(newIndex);
    requestAnimationFrame(() => { element.scrollLeft = centerSeconds * ZOOM_LEVELS[newIndex] - element.clientWidth / 2; });
  };

  // Draws the waveform and the beats of the visible part
  useEffect(() => {
    const element = canvas.current;
    const context = element?.getContext('2d');
    if (!element || !context) return;
    const scale = window.devicePixelRatio || 1;
    element.width = view.width * scale;
    element.height = TRACK_HEIGHT * scale;
    context.scale(scale, scale);
    context.clearRect(0, 0, view.width, TRACK_HEIGHT);
    const firstSeconds = view.scrollLeft / zoom;
    if (waveform && waveform.length > 0) {
      context.fillStyle = 'rgba(161, 161, 170, 0.35)';
      for (let x = 0; x < view.width; x += 1) {
        const from = Math.floor((firstSeconds + x / zoom) * 100);
        const to = Math.max(from + 1, Math.floor((firstSeconds + (x + 1) / zoom) * 100));
        let loudest = 0;
        for (let point = from; point < to && point < waveform.length; point += 1) loudest = Math.max(loudest, waveform[point]);
        const height = loudest * (TRACK_HEIGHT - 8);
        context.fillRect(x, (TRACK_HEIGHT - height) / 2, 1, height);
      }
    }
    const beatSpacing = beats.length > 1 ? (beats[beats.length - 1] - beats[0]) / (beats.length - 1) : 0;
    if (beatSpacing * zoom >= 4) {
      context.strokeStyle = 'rgba(167, 139, 250, 0.25)';
      context.beginPath();
      for (const beat of beats) {
        const x = (beat - firstSeconds) * zoom;
        if (x < 0 || x > view.width) continue;
        context.moveTo(x + 0.5, 0);
        context.lineTo(x + 0.5, TRACK_HEIGHT);
      }
      context.stroke();
    }
  }, [waveform, view, zoom, show]);

  if (!show) return null;

  const width = Math.max(show.length_seconds * zoom, view.width);
  const firstVisible = view.scrollLeft / zoom - 1;
  const lastVisible = (view.scrollLeft + view.width) / zoom + 1;
  const editing = selected !== null ? moments[selected] : null;
  const shownProperties = editing ?? tool;

  const timeAt = (event: React.PointerEvent<HTMLElement>) => {
    const bounds = event.currentTarget.getBoundingClientRect();
    return (event.clientX - bounds.left) / zoom;
  };

  const startDrag = (event: React.PointerEvent<HTMLButtonElement>, index: number) => {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { index, pointerId: event.pointerId, startX: event.clientX, startSeconds: moments[index].seconds, moved: false };
    setSelected(index);
  };

  const continueDrag = (event: React.PointerEvent<HTMLButtonElement>) => {
    const current = drag.current;
    if (!current || current.pointerId !== event.pointerId) return;
    const distance = event.clientX - current.startX;
    if (Math.abs(distance) < 3 && !current.moved) return;
    current.moved = true;
    setDraggedSeconds(placed(current.startSeconds + distance / zoom));
  };

  const endDrag = () => {
    const current = drag.current;
    drag.current = null;
    if (current?.moved && draggedSeconds !== null) {
      change(moments.map((moment, index) => (index === current.index ? { ...moment, seconds: draggedSeconds } : moment)), current.index);
    }
    setDraggedSeconds(null);
  };

  const moveWithKeys = (event: React.KeyboardEvent<HTMLButtonElement>, index: number) => {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    const direction = event.key === 'ArrowRight' ? 1 : -1;
    const seconds = snap ? neighborBeat(beats, moments[index].seconds, direction) : moments[index].seconds + direction * 0.05;
    change(moments.map((moment, position) => (position === index ? { ...moment, seconds: Math.min(Math.max(seconds, 0), show.length_seconds) } : moment)), index);
  };

  return (
    <section aria-label="Show editor" inert={isDisabled} className={`bg-zinc-900/50 rounded-xl p-4 space-y-3 ${isDisabled ? 'opacity-50' : ''}`}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-sm text-zinc-400">Editor <span className="text-zinc-600">· changes apply to a copy until you save it</span></h2>
        <div className="flex flex-wrap items-center gap-1">
          <button type="button" onClick={undo} disabled={undoSteps.length === 0} title="Undo (Ctrl+Z)" className={smallButton}><Undo2 size={12} /> Undo</button>
          <button type="button" onClick={redo} disabled={redoSteps.length === 0} title="Redo (Ctrl+Shift+Z)" className={smallButton}><Redo2 size={12} /> Redo</button>
          <button type="button" onClick={() => changeZoom(-1)} disabled={zoomIndex === 0} aria-label="Zoom out" className={smallButton}><Minus size={12} /></button>
          <button type="button" onClick={() => changeZoom(1)} disabled={zoomIndex === ZOOM_LEVELS.length - 1} aria-label="Zoom in" className={smallButton}><Plus size={12} /></button>
          <label className="flex items-center gap-1 text-xs text-zinc-400 px-1">
            <input type="checkbox" checked={snap} onChange={event => setSnap(event.target.checked)} /> Snap to beats
          </label>
        </div>
      </div>

      <div ref={scroller} className="overflow-x-auto rounded-lg bg-zinc-950 border border-zinc-800">
        <div className="relative" style={{ width, height: RULER_HEIGHT + TRACK_HEIGHT }}>
          {/* The ruler moves the song to where it is clicked */}
          <div className="absolute inset-x-0 top-0 cursor-pointer border-b border-zinc-800" style={{ height: RULER_HEIGHT }}
            onPointerDown={event => onSeek(Math.min(Math.max(timeAt(event), 0), show.length_seconds))} aria-hidden="true">
            {Array.from({ length: Math.ceil(show.length_seconds / 10) + 1 }, (_, index) => index * 10)
              .filter(seconds => seconds >= firstVisible - 10 && seconds <= lastVisible)
              .map(seconds => (
                <span key={seconds} className="absolute top-0.5 text-[10px] text-zinc-500" style={{ left: seconds * zoom + 2 }}>{clock(seconds)}</span>
              ))}
          </div>
          <canvas ref={canvas} aria-hidden="true" className="sticky left-0 block pointer-events-none"
            style={{ top: RULER_HEIGHT, width: view.width, height: TRACK_HEIGHT, marginTop: RULER_HEIGHT }} />
          {/* Clicking the empty track adds a moment there */}
          <div className="absolute inset-x-0 cursor-crosshair" style={{ top: RULER_HEIGHT, height: TRACK_HEIGHT }}
            onPointerDown={event => { if (event.target === event.currentTarget && event.button === 0) addMoment(placed(timeAt(event))); }}>
            {moments.map((moment, index) => {
              if (moment.seconds < firstVisible || moment.seconds > lastVisible) return null;
              const seconds = drag.current?.index === index && draggedSeconds !== null ? draggedSeconds : moment.seconds;
              const isSelected = index === selected;
              return (
                <button key={index} type="button"
                  aria-label={`${ACTION_LABELS[moment.action]} at ${clock(moment.seconds, true)}, ${partLabel(moment.part)}`}
                  aria-pressed={isSelected}
                  onPointerDown={event => startDrag(event, index)} onPointerMove={continueDrag} onPointerUp={endDrag} onPointerCancel={endDrag}
                  onFocus={() => setSelected(index)} onKeyDown={event => moveWithKeys(event, index)}
                  className={`absolute rounded-sm touch-none ${isSelected ? 'ring-2 ring-white z-10' : 'ring-1 ring-black/40'}`}
                  style={{
                    left: seconds * zoom - MOMENT_WIDTH / 2,
                    top: moment.part.start * TRACK_HEIGHT,
                    height: Math.max((moment.part.end - moment.part.start) * TRACK_HEIGHT, 4),
                    width: MOMENT_WIDTH,
                    opacity: moment.action === 'off' ? 0.4 : 0.6 + 0.2 * Math.min(moment.strength, 2),
                    ...(moment.action === 'off' ? { backgroundColor: '#3f3f46' } : colorStyle(moment.color)),
                  }} />
              );
            })}
          </div>
          <div aria-hidden="true" className="absolute top-0 w-px bg-amber-400 pointer-events-none"
            style={{ left: playhead * zoom, height: RULER_HEIGHT + TRACK_HEIGHT }} />
        </div>
      </div>
      {waveform === null && <p className="text-xs text-zinc-500">Drawing the waveform...</p>}
      <p className="text-xs text-zinc-500">
        Click the track to add a moment, drag a moment to move it, or use the arrow keys on it. Click the time line above it to
        play from there. {moments.length} moments.
      </p>

      <div className="rounded-lg bg-zinc-900 p-3 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-xs text-zinc-400">
            {editing ? `Moment at ${clock(editing.seconds, true)}` : 'New moments'}
          </h3>
          {editing && (
            <div className="flex gap-1">
              <button type="button" onClick={deleteSelected} className={smallButton}><Trash2 size={12} /> Delete</button>
              <button type="button" onClick={() => setSelected(null)} className={smallButton}>Done</button>
            </div>
          )}
        </div>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          {editing && (
            <label className="text-xs text-zinc-400">
              Time in seconds
              <input type="number" step="0.01" min="0" max={show.length_seconds} value={Number(editing.seconds.toFixed(3))}
                onChange={event => { const seconds = Number(event.target.value); if (Number.isFinite(seconds)) updateSelected({ seconds: Math.min(Math.max(seconds, 0), show.length_seconds) }); }}
                className="mt-1 block w-full px-2 py-1 bg-zinc-950 border border-zinc-800 rounded-lg text-xs text-zinc-200" />
            </label>
          )}
          <label className="text-xs text-zinc-400">
            Part of the strip
            <select value={PART_PRESETS.findIndex(preset => partLabel(preset.part) === partLabel(shownProperties.part))}
              onChange={event => updateSelected({ part: PART_PRESETS[Number(event.target.value)].part })}
              className="mt-1 block w-full px-2 py-1 bg-zinc-950 border border-zinc-800 rounded-lg text-xs text-zinc-200">
              <option value={-1} disabled>{partLabel(shownProperties.part)}</option>
              {PART_PRESETS.map((preset, index) => <option key={preset.label} value={index}>{preset.label}</option>)}
            </select>
          </label>
          <label className="text-xs text-zinc-400">
            Action
            <select value={shownProperties.action} onChange={event => updateSelected({ action: event.target.value as ShowAction })}
              className="mt-1 block w-full px-2 py-1 bg-zinc-950 border border-zinc-800 rounded-lg text-xs text-zinc-200">
              {Object.entries(ACTION_LABELS).map(([action, label]) => <option key={action} value={action}>{label}</option>)}
            </select>
          </label>
          <label className="text-xs text-zinc-400">
            <span className="flex justify-between">Strength <span className="text-violet-400">{Math.round(shownProperties.strength * 100)}%</span></span>
            <input type="range" min="0" max="200" value={Math.round(shownProperties.strength * 100)}
              onChange={event => updateSelected({ strength: Number(event.target.value) / 100 })} className="w-full" />
          </label>
          <label className="text-xs text-zinc-400">
            Priority
            <input type="number" min="0" max="9" value={shownProperties.priority}
              onChange={event => updateSelected({ priority: Math.min(Math.max(Math.round(Number(event.target.value) || 0), 0), 9) })}
              className="mt-1 block w-20 px-2 py-1 bg-zinc-950 border border-zinc-800 rounded-lg text-xs text-zinc-200" />
          </label>
        </div>
        <div role="group" aria-label="Color" className="flex flex-wrap gap-1">
          {palette.map((color, index) => {
            const isChosen = color.slice(0, 3).join() === shownProperties.color.slice(0, 3).join();
            return (
              <button key={index} type="button" aria-label={`Color ${index + 1}`} aria-pressed={isChosen} onClick={() => updateSelected({ color })}
                className={`w-7 h-7 rounded-md ${isChosen ? 'ring-2 ring-white' : 'ring-1 ring-zinc-700'}`} style={colorStyle(color)} />
            );
          })}
        </div>
      </div>

      <div className="rounded-lg bg-zinc-900 p-3 space-y-2">
        <button type="button" aria-pressed={tapping} onClick={() => setTapping(!tapping)}
          className={`${smallButton} ${tapping ? '!bg-violet-600 !text-white' : ''}`}>
          <Hand size={12} /> Tap along {tapping ? 'on' : 'off'}
        </button>
        <p className="text-xs text-zinc-500">
          While the song plays, press T for the whole strip or 1 to 5 for a fifth of it. Each press adds a moment with the
          settings of new moments, on the nearest beat.
        </p>
      </div>

      <MidiImport colors={show.colors} onAdd={added => change([...moments, ...added], null)} />
      {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
    </section>
  );
}
