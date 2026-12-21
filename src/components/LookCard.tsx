import { ReactNode, useState } from 'react';
import { Pencil, Trash2 } from 'lucide-react';
import type { SegmentColor } from '../segmentAnimation';
import { segmentStyle } from '../segmentStyle';
import { buttonClassName, NameForm, plainButtonClassName, SavedKind } from './NameForm';

/** Starts a scene or a music look. */
export function LookButton({ name, word, colors, isMarked, onStart }: {
  name: string;
  /** Shown next to the name, if there is one. */
  word: string | null;
  colors: SegmentColor[];
  isMarked: boolean;
  onStart: () => void;
}) {
  return (
    <button type="button" aria-pressed={isMarked} onClick={onStart}
      className={`w-full flex flex-col justify-between gap-2 p-3 text-left text-sm rounded-lg transition-colors break-words ${isMarked ? 'bg-violet-600 text-white' : 'bg-zinc-900/50 text-zinc-300 hover:bg-zinc-800'}`}>
      <span className="flex items-start justify-between gap-1">
        {name}
        {word && (
          <span className={`shrink-0 px-1.5 py-0.5 rounded text-xs ${isMarked ? 'bg-white/20' : 'bg-violet-600/20 text-violet-300'}`}>{word}</span>
        )}
      </span>
      <span className="flex w-full h-2 rounded overflow-hidden bg-zinc-700">
        {colors.map((color, index) => <span key={index} className="flex-1" style={segmentStyle(color, 1)} />)}
      </span>
    </button>
  );
}

/** The button of something saved, with renaming and deleting. Both tell whether they worked. */
export function SavedCard({ kind, id, name, savedItems, busy, deletingNote, onRename, onDelete, children }: {
  kind: SavedKind;
  id: string;
  name: string;
  savedItems: { id: string; name: string }[];
  busy: boolean;
  /** Says what deleting leaves alone. */
  deletingNote: string;
  onRename: (name: string) => Promise<boolean>;
  onDelete: () => Promise<boolean>;
  children: ReactNode;
}) {
  const [step, setStep] = useState<'renaming' | 'deleting' | null>(null);
  const finish = async (change: Promise<boolean>) => { if (await change) setStep(null); };

  if (step === 'renaming') {
    return (
      <NameForm kind={kind} label={`New name for ${name}`} initialName={name} savedItems={savedItems} renamedId={id} busy={busy}
        onSave={newName => finish(onRename(newName))} onCancel={() => setStep(null)} />
    );
  }
  if (step === 'deleting') {
    return (
      <div className="p-3 space-y-2 rounded-lg bg-zinc-900/50" onKeyDown={event => { if (event.key === 'Escape') setStep(null); }}>
        <p className="text-sm text-zinc-300 break-words">Delete "{name}"? {deletingNote}</p>
        <div className="flex gap-2">
          <button type="button" disabled={busy} onClick={() => finish(onDelete())}
            className={`${buttonClassName} flex-1 bg-red-600 text-white enabled:hover:bg-red-500`}>
            Delete
          </button>
          <button type="button" autoFocus onClick={() => setStep(null)} className={`${plainButtonClassName} flex-1`}>Cancel</button>
        </div>
      </div>
    );
  }
  return (
    <div className="flex flex-col gap-1">
      {children}
      <div className="flex gap-1">
        <button type="button" aria-label={`Rename ${name}`} title="Rename" onClick={() => setStep('renaming')} className={`${plainButtonClassName} flex-1 py-1`}>
          <Pencil size={14} />
        </button>
        <button type="button" aria-label={`Delete ${name}`} title="Delete" onClick={() => setStep('deleting')} className={`${plainButtonClassName} flex-1 py-1`}>
          <Trash2 size={14} />
        </button>
      </div>
    </div>
  );
}
