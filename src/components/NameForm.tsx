import { useState } from 'react';

const LONGEST_NAMES = { scene: 40, 'music look': 40, show: 100 };

export type SavedKind = keyof typeof LONGEST_NAMES;
interface SavedItem {
  id: string;
  name: string;
}

export const buttonClassName = 'flex items-center justify-center gap-1.5 px-3 py-2 text-sm rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed';
export const plainButtonClassName = `${buttonClassName} bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700`;

/** Says why the name cannot be used, or returns null. An empty name only disables saving. */
function duplicateNameProblem(kind: SavedKind, name: string, savedItems: SavedItem[], renamedId?: string) {
  const trimmed = name.trim().toLowerCase();
  const isTaken = savedItems.some(item => item.id !== renamedId && item.name.toLowerCase() === trimmed);
  return trimmed && isTaken ? `There is already a ${kind} called "${name.trim()}".` : null;
}

/** A name field for something saved, with Save and Cancel. Escape cancels. */
export function NameForm({ kind, label, initialName, savedItems, renamedId, busy, onSave, onCancel }: {
  kind: SavedKind;
  label: string;
  initialName: string;
  /** Whose names are taken. */
  savedItems: SavedItem[];
  renamedId?: string;
  busy: boolean;
  onSave: (name: string) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(initialName);
  const problem = duplicateNameProblem(kind, name, savedItems, renamedId);
  return (
    <form className="space-y-2" onSubmit={event => { event.preventDefault(); if (name.trim() && !problem && !busy) onSave(name); }}
      onKeyDown={event => { if (event.key === 'Escape') onCancel(); }}>
      <label className="block text-xs text-zinc-400">
        {label}
        <input autoFocus value={name} maxLength={LONGEST_NAMES[kind]} onChange={event => setName(event.target.value)}
          className="mt-1 w-full min-w-0 px-2 py-1.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm text-zinc-200" />
      </label>
      {problem && <p className="text-xs text-amber-400">{problem}</p>}
      <div className="flex gap-2">
        <button type="submit" disabled={!name.trim() || problem !== null || busy}
          className={`${buttonClassName} flex-1 bg-violet-600 text-white enabled:hover:bg-violet-500`}>
          Save
        </button>
        <button type="button" onClick={onCancel} className={`${plainButtonClassName} flex-1`}>Cancel</button>
      </div>
    </form>
  );
}
