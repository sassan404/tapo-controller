/** The filters of the Gallery. Each item belongs to one of them. */
export type GalleryFilter = 'all' | 'mine' | 'still' | 'moving' | 'ever_changing' | 'over_time' | 'with_music';
/** How the colors of a scene change. */
export type SceneGroup = Exclude<GalleryFilter, 'all' | 'mine' | 'with_music'>;

export const GALLERY_FILTERS: { key: GalleryFilter; label: string }[] = [
  { key: 'all', label: 'All' },
  { key: 'mine', label: 'Mine' },
  { key: 'still', label: 'Still' },
  { key: 'moving', label: 'Moving' },
  { key: 'ever_changing', label: 'Ever-changing' },
  { key: 'over_time', label: 'Over time' },
  { key: 'with_music', label: 'With music' },
];

export const GROUP_DESCRIPTIONS: Record<Exclude<GalleryFilter, 'all'>, string> = {
  mine: 'Scenes you saved. Start one, or open its menu to paint a copy or use its colors with music.',
  still: 'Colors that stay where they are.',
  moving: 'The strip moves the colors by itself.',
  ever_changing: 'The app draws new colors several times a second. Adjust their colors in the panel.',
  over_time: 'The app changes the look every few seconds or minutes. Adjust it in the panel.',
  with_music: 'Lights that follow music, and your saved shows.',
};

export const GROUP_LABELS: Record<Exclude<GalleryFilter, 'all'>, string> = {
  mine: 'Mine',
  still: 'Still',
  moving: 'Moving',
  ever_changing: 'Ever-changing',
  over_time: 'Over time',
  with_music: 'With music',
};

const FILTER_KEY = 'gallery-filter';

export function loadGalleryFilter(): GalleryFilter {
  try {
    const saved = localStorage.getItem(FILTER_KEY);
    return GALLERY_FILTERS.some(filter => filter.key === saved) ? saved as GalleryFilter : 'all';
  } catch {
    return 'all';
  }
}

export function rememberGalleryFilter(filter: GalleryFilter) {
  try {
    localStorage.setItem(FILTER_KEY, filter);
  } catch {
    // The filter still applies until the app closes
  }
}

/** Searches names and color names, ignoring case. An empty query matches everything. */
export function matchesSearch(query: string, texts: (string | null | undefined)[]) {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  return texts.some(text => text?.toLowerCase().includes(needle));
}
