import { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { invoke } from '../invoke';
import { MusicChoices, musicSettings, soundSource } from './musicChoices';

/**
 * Hears the music without lighting the strip while the Music page is open, so that the detection
 * can be set before Start. This computer is heard at once, and a microphone only after the user
 * chose Listen, for as long as the window is visible.
 */
export function useListening(choices: MusicChoices, musicPlays: boolean, onError: (error: string) => void) {
  const [usesMicrophone, setUsesMicrophone] = useState(false);
  const latest = useRef({ choices, onError });
  latest.current = { choices, onError };
  const listensToComputer = choices.sourceKind === 'this_computer';
  const isListening = !musicPlays && (listensToComputer || usesMicrophone);

  // The microphone must not come back by itself after the music or in another room
  useEffect(() => { setUsesMicrophone(false); }, [musicPlays, choices.sourceKind]);

  const start = () => {
    if (document.hidden) return;
    const { choices: now, onError: report } = latest.current;
    invoke('start_listening', { source: soundSource(now), settings: musicSettings(now) }).catch(error => report(String(error)));
  };

  useEffect(() => {
    if (!isListening) return;
    // An event can still arrive after this ended, and must not turn a microphone on
    let isActive = true;
    const stop = () => { invoke('stop_listening').catch(() => {}); };
    const comeBack = () => {
      if (!isActive) return;
      if (listensToComputer) start();
      else setUsesMicrophone(false);
    };
    const followWindow = () => {
      if (!document.hidden) comeBack();
      else stop();
    };
    start();
    document.addEventListener('visibilitychange', followWindow);
    // The window can be hidden and shown without the page being told
    if (listensToComputer) window.addEventListener('focus', comeBack);
    // Also when the music has just stopped, as it holds on to the sound for a moment
    const stopListening = listen('sound-stopped', comeBack);
    return () => {
      isActive = false;
      document.removeEventListener('visibilitychange', followWindow);
      window.removeEventListener('focus', comeBack);
      stopListening.then(end => end());
      stop();
    };
  }, [isListening, listensToComputer]);

  // Another microphone takes over without a pause
  const heardMicrophone = useRef(choices.microphoneId);
  useEffect(() => {
    if (heardMicrophone.current === choices.microphoneId) return;
    heardMicrophone.current = choices.microphoneId;
    if (isListening) start();
  }, [choices.microphoneId]);

  return { isListening, setUsesMicrophone };
}
