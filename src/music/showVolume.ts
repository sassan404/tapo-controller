import { invoke } from '../invoke';

const VOLUME_KEY = 'show-volume';

/** The volume of shows from 0 to 100, as it was last chosen. */
export function rememberedVolume() {
  return Number(localStorage.getItem(VOLUME_KEY) ?? 100);
}

export function rememberVolume(volume: number) {
  localStorage.setItem(VOLUME_KEY, String(volume));
}

export function sendVolume(volume: number) {
  return invoke('set_show_volume', { volume: volume / 100 }).catch(() => {});
}
