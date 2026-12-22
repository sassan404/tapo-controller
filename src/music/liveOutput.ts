import { useEffect, useRef, useState } from 'react';
import { invoke } from '../invoke';
import { listen } from '@tauri-apps/api/event';
import type { StripCondition, StripLook } from '../stripReading';

export interface LiveOutputStatus {
  running: boolean;
  /** Why the last output stopped, if the user should know. */
  message: string;
  /** Of the running output, or else of the last one. Music also stands for a show, Play or the click,
   * and a scene for a live or evolving scene. */
  kind: 'music' | 'scene' | null;
  /** Only while a live or evolving scene runs: its key and what was chosen for it. */
  scene: { key: string; options: SceneOptions } | null;
  /** What runs exactly, or null when nothing does. */
  activity: 'scene' | 'music' | 'show' | 'play' | 'light_delay_test' | null;
  uses_microphone: boolean;
  /** What it looks like, or null when nothing runs. */
  look: StripLook | null;
  /** Set while the strip does not take the frames. */
  condition: StripCondition | null;
  /** The share of the last five seconds of frames that the flash limiter changed. */
  held_back_share: number;
}

/** What the user chose for a scene of the app, as scene_settings.rs reads it. */
export interface SceneOptions {
  /** For a live scene: the key of the scene whose colors it uses. */
  colors?: string | null;
  /** For Sunrise and Sunset. */
  minutes?: number | null;
  turn_off_at_end?: boolean | null;
}

const NOTHING_RUNS: LiveOutputStatus = {
  running: false, message: '', kind: null, scene: null, activity: null, uses_microphone: false, look: null, condition: null,
  held_back_share: 0,
};

/** Whether the music, a show, a test or a live scene plays on this strip. */
export function useLiveOutput(ip: string) {
  const [status, setStatus] = useState(NOTHING_RUNS);

  useEffect(() => {
    let stopped = false;
    const statusListening = listen<{ ip: string; status: LiveOutputStatus }>('live-output-changed', event => {
      if (event.payload.ip === ip) setStatus(event.payload.status);
    });
    invoke<LiveOutputStatus>('music_status', { req: { ip } })
      .then(current => { if (!stopped) setStatus(current); })
      .catch(() => {});
    return () => {
      stopped = true;
      statusListening.then(stopListening => stopListening());
    };
  }, [ip]);

  return {
    ...status,
    /** Music, a show or the click, which a scene of the app does not count as. */
    musicRunning: status.running && status.kind === 'music',
    /** The last message of music, a show or the click. */
    musicMessage: status.kind === 'music' ? status.message : '',
  };
}

/** Calls back with every frame that the app sends to this strip. */
export function useLiveFrames<View>(ip: string, onFrame: (view: View) => void) {
  const newestOnFrame = useRef(onFrame);
  newestOnFrame.current = onFrame;

  useEffect(() => {
    const frameListening = listen<{ ip: string; view: View }>('live-frame', event => {
      if (event.payload.ip === ip) newestOnFrame.current(event.payload.view);
    });
    return () => { frameListening.then(stopListening => stopListening()); };
  }, [ip]);
}

export function stopMusic(ip: string) {
  return invoke('stop_music', { req: { ip } });
}
