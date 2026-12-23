import { invoke } from './invoke';

/** Stands in for the IP address, and is the label of the window with the large strip. As in virtual_strip.rs. */
export const VIRTUAL_STRIP = 'virtual-strip';

export function openVirtualStripWindow() {
  return invoke<void>('open_virtual_strip_window');
}
