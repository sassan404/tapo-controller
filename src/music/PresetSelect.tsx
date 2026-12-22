import { useEffect, useRef, useState } from 'react';
import { ChevronDown } from 'lucide-react';
import type { SegmentColor } from '../segmentAnimation';
import { segmentStyle } from '../segmentStyle';

export interface PresetColorSet {
  key: string;
  name: string;
  colors: SegmentColor[];
}

function Swatches({ colors }: { colors: SegmentColor[] }) {
  if (colors.length === 0) {
    return <span aria-hidden="true" className="h-3 w-10 shrink-0 rounded border border-zinc-700" />;
  }
  return (
    <span aria-hidden="true" className="flex h-3 w-10 shrink-0 overflow-hidden rounded ring-1 ring-black/30">
      {colors.map((color, index) => <span key={index} className="flex-1" style={segmentStyle(color, 1)} />)}
    </span>
  );
}

/** A dropdown of color presets, with the preset's colors shown beside each name. */
export function PresetSelect({ sets, value, onChange }: {
  sets: PresetColorSet[];
  value: string;
  onChange: (key: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const selected = sets.find(set => set.key === value);

  useEffect(() => {
    if (!open) return;
    const closeOnOutside = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setOpen(false);
    };
    document.addEventListener('pointerdown', closeOnOutside);
    document.addEventListener('keydown', closeOnEscape);
    return () => {
      document.removeEventListener('pointerdown', closeOnOutside);
      document.removeEventListener('keydown', closeOnEscape);
    };
  }, [open]);

  return (
    <div ref={root} className="relative mt-1 max-w-xs">
      <button type="button" aria-haspopup="listbox" aria-expanded={open} onClick={() => setOpen(current => !current)}
        className="flex w-full items-center justify-between gap-2 rounded-lg border border-zinc-800 bg-zinc-900 px-2 py-1.5 text-sm text-zinc-200 hover:border-zinc-700">
        <span className="flex min-w-0 items-center gap-2">
          {selected && <Swatches colors={selected.colors} />}
          <span className="truncate">{selected ? selected.name : 'Choose a preset'}</span>
        </span>
        <ChevronDown size={14} aria-hidden="true" className={`shrink-0 text-zinc-500 transition-transform ${open ? 'rotate-180' : ''}`} />
      </button>
      {open && (
        <ul role="listbox" aria-label="Presets"
          className="absolute z-20 mt-1 max-h-64 w-full overflow-y-auto rounded-lg border border-zinc-700 bg-zinc-900 py-1 shadow-xl">
          {sets.map(set => (
            <li key={set.key} role="option" aria-selected={set.key === value}>
              <button type="button" onClick={() => { onChange(set.key); setOpen(false); }}
                className={`flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-sm transition-colors ${set.key === value ? 'bg-violet-600 text-white' : 'text-zinc-300 hover:bg-zinc-800'}`}>
                <Swatches colors={set.colors} />
                <span className="truncate">{set.name}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
