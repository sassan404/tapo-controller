import { useSyncExternalStore } from 'react';

/** One line that opens, on top of the tab, or beside it. */
export type PanelLayout = 'line' | 'top' | 'side';

// Also between two whole pixels, which a scaled screen can have
const smallWindow = window.matchMedia('(max-width: 639.98px), (max-height: 649.98px)');
const wideWindow = window.matchMedia('(min-width: 1100px)');

function subscribe(onChange: () => void) {
  smallWindow.addEventListener('change', onChange);
  wideWindow.addEventListener('change', onChange);
  return () => {
    smallWindow.removeEventListener('change', onChange);
    wideWindow.removeEventListener('change', onChange);
  };
}

function currentLayout(): PanelLayout {
  if (smallWindow.matches) return 'line';
  return wideWindow.matches ? 'side' : 'top';
}

/** Follows the size of the window. */
export function usePanelLayout() {
  return useSyncExternalStore(subscribe, currentLayout);
}
