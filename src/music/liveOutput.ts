import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export interface LiveOutputStatus {
  running: boolean;
  /** Why the last output stopped, if the user should know. */
  message: string;
  /** Of the running output, or else of the last one. Music also stands for a show or the click,
   * and a scene for a live or evolving scene. */
  kind: 'music' | 'scene' | null;
  /** Only while a live or evolving scene runs: its key and what was chosen for it. */
  scene: { key: string; options: SceneOptions } | null;
}

/** What the user chose for a scene of the app, as scene_settings.rs reads it. */
export interface SceneOptions {
  /** For a live scene: the key of the scene whose colors it uses. */
  colors?: string | null;
  /** For Sunrise and Sunset. */
  minutes?: number | null;
  turn_off_at_end?: boolean | null;
}

/** Whether the music, a show, a test or a live scene plays on this strip, and the last frame that it sent. */
export function useLiveOutput<View>(ip: string) {
  const [status, setStatus] = useState<LiveOutputStatus>({ running: false, message: '', kind: null, scene: null });
  const [frame, setFrame] = useState<View | null>(null);

  useEffect(() => {
    let stopped = false;
    const statusListening = listen<{ ip: string; status: LiveOutputStatus }>('live-output-changed', event => {
      if (event.payload.ip === ip) setStatus(event.payload.status);
    });
    const frameListening = listen<{ ip: string; view: View }>('live-frame', event => {
      if (event.payload.ip === ip) setFrame(event.payload.view);
    });
    invoke<LiveOutputStatus>('music_status', { req: { ip } })
      .then(current => { if (!stopped) setStatus(current); })
      .catch(() => {});
    return () => {
      stopped = true;
      statusListening.then(stopListening => stopListening());
      frameListening.then(stopListening => stopListening());
    };
  }, [ip]);

  return {
    ...status,
    frame: status.running ? frame : null,
    /** Music, a show or the click, which a scene of the app does not count as. */
    musicRunning: status.running && status.kind === 'music',
    /** The last message of music, a show or the click. */
    musicMessage: status.kind === 'music' ? status.message : '',
  };
}

export function stopMusic(ip: string) {
  return invoke('stop_music', { req: { ip } });
}
