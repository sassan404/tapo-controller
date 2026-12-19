import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export interface LiveOutputStatus {
  running: boolean;
  /** Why the last output stopped, if the user should know. */
  message: string;
}

/** Whether the music or a test plays on this strip, and the last frame that it sent. */
export function useLiveOutput<View>(ip: string) {
  const [status, setStatus] = useState<LiveOutputStatus>({ running: false, message: '' });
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

  return { ...status, frame: status.running ? frame : null };
}

export function stopMusic(ip: string) {
  return invoke('stop_music', { req: { ip } });
}
