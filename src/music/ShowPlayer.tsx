import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '../invoke';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { listen } from '@tauri-apps/api/event';
import { FolderOpen, Music, Pause, Play, Sparkles, Square, Volume2 } from 'lucide-react';
import type { SegmentColor } from '../segmentAnimation';
import { segmentStyle } from '../segmentStyle';
import { useLiveOutput } from './liveOutput';
import { ColorPaletteEditor } from './ColorPaletteEditor';
import { Choice, labelClassName, rowClassName } from './MusicStyleSettings';
import { useOverwriteQuestion } from './OverwriteQuestion';
import { PresetSelect } from './PresetSelect';
import {
  loadShowDesignChoices, rememberShowDesignChoices, ShowDesignChoices,
} from './showChoices';
import { ShowEditor } from './ShowEditor';
import { SaveShowForm } from './SaveShowForm';
import { ShowSummary } from './showTypes';
import { rememberedVolume, rememberVolume, sendVolume } from './showVolume';

type OpenedFile = { kind: 'show'; summary: ShowSummary } | { kind: 'no_lights'; title: string };

const CANCELLED = 'Cancelled';

interface ShowPosition {
  seconds: number;
  length_seconds: number;
  paused: boolean;
}

interface ColorSet {
  key: string;
  name: string;
  colors: SegmentColor[];
}

const CUSTOM_COLORS = 'custom';
const RANDOM_COLORS = 'random';

function clock(seconds: number) {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
}

const buttonClassName = 'flex items-center justify-center gap-1.5 px-4 py-2 text-sm font-medium rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed';

/** Opens a Beat Saber map and plays it with the lights. */
export function ShowPlayer({ ip }: { ip: string }) {
  const live = useLiveOutput(ip);
  const [show, setShow] = useState<ShowSummary | null>(null);
  const [position, setPosition] = useState<ShowPosition | null>(null);
  /** The position while the slider is held. */
  const [draggedSeconds, setDraggedSeconds] = useState<number | null>(null);
  const [volume, setVolume] = useState(rememberedVolume);
  const [opening, setOpening] = useState(false);
  /** From 0 to 1 while a song is studied. */
  const [analysisProgress, setAnalysisProgress] = useState<number | null>(null);
  /** A map whose lights the strip cannot show, whose song can get an automatic show. */
  const [mapWithoutLights, setMapWithoutLights] = useState('');
  const [error, setError] = useState('');
  const [design, setDesign] = useState(loadShowDesignChoices);
  const [builtInSets, setBuiltInSets] = useState<ColorSet[]>([]);
  const sendEdits = useRef<() => Promise<void>>(async () => {});
  const { askFirst, question } = useOverwriteQuestion(() => sendEdits.current());
  const seekSlider = useRef<HTMLInputElement>(null);
  /** Changes whenever another show or variation opens, so that the editor loads it. */
  const [version, setVersion] = useState(0);
  const lastPosition = useRef<(ShowPosition & { receivedAt: number }) | null>(null);

  /** Where the song is heard now, between the position reports. */
  const heardSeconds = useCallback(() => {
    const last = lastPosition.current;
    if (!last) return 0;
    return last.paused ? last.seconds : last.seconds + (performance.now() - last.receivedAt) / 1000;
  }, []);

  const seekTo = (seconds: number) => {
    const length = lastPosition.current?.length_seconds ?? 0;
    const paused = lastPosition.current?.paused ?? true;
    lastPosition.current = { seconds, length_seconds: length, paused, receivedAt: performance.now() };
    setPosition(current => ({ seconds, length_seconds: current?.length_seconds ?? length, paused: current?.paused ?? true }));
    invoke('seek_show', { seconds }).catch(seekError => setError(String(seekError)));
  };

  const showOpened = (opened: ShowSummary) => {
    setShow(opened);
    setVersion(current => current + 1);
  };

  useEffect(() => {
    invoke<ShowSummary | null>('open_show').then(setShow).catch(() => {});
    invoke<ColorSet[]>('music_color_sets').then(setBuiltInSets).catch(() => {});
    sendVolume(volume);
    const positionListening = listen<ShowPosition>('show-position', event => {
      lastPosition.current = { ...event.payload, receivedAt: performance.now() };
      setPosition(event.payload);
    });
    const stopListening = listen('show-stopped', () => {
      lastPosition.current = null;
      setPosition(null);
    });
    const progressListening = listen<number>('song-analysis-progress', event => setAnalysisProgress(event.payload));
    return () => {
      positionListening.then(stop => stop());
      stopListening.then(stop => stop());
      progressListening.then(stop => stop());
    };
  }, []);

  // Moves in the song on release or per key press, which is the browser's change event
  useEffect(() => {
    const input = seekSlider.current;
    if (!input) return;
    const seek = () => {
      const seconds = Number(input.value);
      setDraggedSeconds(null);
      seekTo(seconds);
    };
    input.addEventListener('change', seek);
    return () => input.removeEventListener('change', seek);
  });

  const run = async (command: string, args: Record<string, unknown> = {}) => {
    setError('');
    try {
      await invoke(command, args);
    } catch (commandError) {
      setError(String(commandError));
    }
  };

  /** Runs a command that opens a show, and shows it. */
  const open = async (opening: () => Promise<ShowSummary | null>) => {
    setError('');
    setOpening(true);
    try {
      const opened = await opening();
      if (opened) {
        showOpened(opened);
        setMapWithoutLights('');
      }
    } catch (openError) {
      if (String(openError) !== CANCELLED) setError(String(openError));
    } finally {
      setOpening(false);
      setAnalysisProgress(null);
    }
  };

  const openMap = () => open(async () => {
    const opened = await invoke<OpenedFile | null>('open_map');
    if (opened?.kind === 'no_lights') {
      setMapWithoutLights(opened.title);
      return null;
    }
    return opened?.summary ?? null;
  });

  const changeDesign = (changed: Partial<ShowDesignChoices>) => {
    const next = { ...design, ...changed };
    setDesign(next);
    rememberShowDesignChoices(next);
  };

  const openSong = () => open(() => invoke<ShowSummary | null>('open_song', { design }));
  const designShowForMap = () => open(() => invoke<ShowSummary>('design_show_for_map', { design }));

  const nextVariation = async () => {
    setError('');
    try {
      showOpened(await invoke<ShowSummary>('next_variation', { design }));
    } catch (variationError) {
      setError(String(variationError));
    }
  };

  const changeVolume = (value: number) => {
    setVolume(value);
    rememberVolume(value);
    sendVolume(value);
  };

  const isPlaying = position !== null && !position.paused;
  const lengthSeconds = show?.length_seconds ?? 0;
  const shownSeconds = draggedSeconds ?? position?.seconds ?? 0;

  return (
    <>
      <section aria-label="Light show" className="bg-zinc-900/50 rounded-xl p-4 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-sm text-zinc-400">Light show</h2>
          <div className="flex flex-wrap gap-2">
            <button type="button" onClick={() => askFirst(openSong)} disabled={opening}
              className={`${buttonClassName} bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700`}>
              <Music size={14} /> Open a song
            </button>
            <button type="button" onClick={() => askFirst(openMap)} disabled={opening}
              className={`${buttonClassName} bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700`}>
              <FolderOpen size={14} /> Open a Beat Saber map
            </button>
          </div>
        </div>
        {question}

        <div className="rounded-lg bg-zinc-950/40 p-3 space-y-3">
          <div className={rowClassName}>
            <span className={labelClassName} id="show-colors">Show colors</span>
            <div className="flex-1 min-w-0 space-y-3">
              <div role="group" aria-labelledby="show-colors" className="flex flex-wrap gap-1">
                <Choice label="My colors" pressed={design.colors === CUSTOM_COLORS}
                  onClick={() => changeDesign({ colors: CUSTOM_COLORS })} />
                <Choice label="Random" pressed={design.colors === RANDOM_COLORS}
                  onClick={() => changeDesign({ colors: RANDOM_COLORS })} />
              </div>
              {design.colors === CUSTOM_COLORS && (
                <ColorPaletteEditor colors={design.custom_colors}
                  onChange={custom_colors => changeDesign({ colors: CUSTOM_COLORS, custom_colors })} />
              )}
              {design.colors === RANDOM_COLORS && (
                <p className="text-xs text-zinc-500">
                  The app picks colors that suit each other for every section of the song, from its mood.
                </p>
              )}
              {builtInSets.length > 0 && (
                <div className="space-y-1">
                  <span className="block text-xs text-zinc-500">Or use a preset</span>
                  <PresetSelect sets={builtInSets} value={builtInSets.some(set => set.key === design.colors) ? design.colors : ''}
                    onChange={key => changeDesign({ colors: key })} />
                </div>
              )}
              <div role="group" aria-label="Show color extras" className="flex flex-wrap gap-1">
                <Choice label="White flash on strong moments" pressed={design.white_flash}
                  onClick={() => changeDesign({ white_flash: !design.white_flash })} />
                <Choice label="Tint beats to the note" pressed={design.note_tint}
                  onClick={() => changeDesign({ note_tint: !design.note_tint })} />
              </div>
              <p className="text-xs text-zinc-500">
                Used when you open a song, create an automatic show, or press Surprise me. Both extras are off by default,
                so the show uses only your colors. A Beat Saber map keeps its own colors; an open show changes when you press
                Surprise me.
              </p>
            </div>
          </div>
        </div>

        {!show && analysisProgress === null && (
          <p className="text-xs text-zinc-500">
            Open a song (MP3, OGG, FLAC or WAV) to get a show designed for it, or a Beat Saber map as a .zip file that you
            downloaded from BeatSaver to play its own lights. Your saved shows are in the Gallery.
          </p>
        )}

        {analysisProgress !== null && (
          <div className="space-y-2">
            <div className="flex items-center justify-between text-xs text-zinc-400">
              <span>Studying the song... {Math.round(analysisProgress * 100)}%</span>
              <button type="button" onClick={() => invoke('cancel_song_analysis')}
                className="px-3 py-1 rounded-lg bg-zinc-800 text-zinc-300 hover:bg-zinc-700">
                Cancel
              </button>
            </div>
            <div role="progressbar" aria-label="Studying the song" aria-valuemin={0} aria-valuemax={100}
              aria-valuenow={Math.round(analysisProgress * 100)} className="h-1.5 bg-zinc-800 rounded-full overflow-hidden">
              <div className="h-full bg-violet-500 transition-all" style={{ width: `${analysisProgress * 100}%` }} />
            </div>
          </div>
        )}

        {mapWithoutLights && analysisProgress === null && (
          <div role="status" className="space-y-2 text-xs text-amber-400">
            <p>{mapWithoutLights} has no light events that the strip can show. Its song can get an automatic show instead.</p>
            <button type="button" onClick={() => askFirst(designShowForMap)} disabled={opening}
              className={`${buttonClassName} bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700`}>
              Create an automatic show
            </button>
          </div>
        )}

        {show && (
          <>
            <div className="min-w-0">
              <p className="text-base font-medium truncate" title={show.title}>{show.title}</p>
              <p className="text-xs text-zinc-500 break-words">
                {show.file_name} · {show.origin} · {show.moment_count} moments
              </p>
              <span aria-hidden="true" className="mt-2 flex w-24 h-2 rounded overflow-hidden">
                {show.colors.map((color, index) => <span key={index} className="flex-1" style={segmentStyle(color, 1)} />)}
              </span>
            </div>

            <label className="block">
              <span className="sr-only">Position in the song</span>
              <input ref={seekSlider} type="range" min="0" max={Math.max(lengthSeconds, 0.1)} step="0.1" value={shownSeconds}
                onChange={event => setDraggedSeconds(Number(event.target.value))} className="w-full" />
              <span className="flex justify-between text-xs text-zinc-500">
                <span>{clock(shownSeconds)}</span>
                <span>{clock(lengthSeconds)}</span>
              </span>
            </label>

            <div className="flex flex-wrap items-center gap-2">
              {isPlaying ? (
                <button type="button" onClick={() => run('pause_show')} className={`${buttonClassName} bg-violet-600 hover:bg-violet-500`}>
                  <Pause size={14} /> Pause
                </button>
              ) : (
                <button type="button" onClick={() => run('play_show', { req: { ip } })} className={`${buttonClassName} bg-violet-600 hover:bg-violet-500`}>
                  <Play size={14} /> Play
                </button>
              )}
              <button type="button" onClick={() => run('stop_show', { req: { ip } })} disabled={!live.musicRunning && position === null}
                className={`${buttonClassName} bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700`}>
                <Square size={14} /> Stop
              </button>
              {show.variation !== null && (
                <button type="button" onClick={() => askFirst(nextVariation)} disabled={opening} title="Design another show for this song"
                  className={`${buttonClassName} bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700`}>
                  <Sparkles size={14} /> Surprise me
                </button>
              )}
              <label className="flex flex-1 min-w-[140px] items-center gap-2 text-sm text-zinc-400">
                <Volume2 size={14} aria-hidden="true" />
                <span className="sr-only">Volume</span>
                <input type="range" min="0" max="100" value={volume} onChange={event => changeVolume(Number(event.target.value))} className="w-full" />
              </label>
            </div>
          </>
        )}

        {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
        {!live.running && live.musicMessage && <p role="status" className="text-xs text-amber-400">{live.musicMessage}</p>}
      </section>
      {show && (
        <ShowEditor version={version} isPlaying={isPlaying} isDisabled={opening} sendEdits={sendEdits} heardSeconds={heardSeconds} onSeek={seekTo}
          onSummary={summary => setShow(current => (current ? { ...current, moment_count: summary.moment_count } : current))} />
      )}
      {show && <SaveShowForm title={show.title} sendEdits={() => sendEdits.current()} />}
    </>
  );
}
