import { useState } from 'react';
import type { Scene } from '../useSceneLibrary';

const LONGEST_NAME = 40;

export const buttonClassName = 'flex items-center justify-center gap-1.5 px-3 py-2 text-sm rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed';
export const plainButtonClassName = `${buttonClassName} bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700`;

/** Says why the name cannot be used, or returns null. An empty name only disables saving. */
function duplicateNameProblem(name: string, savedScenes: Scene[], renamedKey?: string) {
  const trimmed = name.trim().toLowerCase();
  const isTaken = savedScenes.some(scene => scene.key !== renamedKey && scene.name.toLowerCase() === trimmed);
  return trimmed && isTaken ? `You already have a scene called "${name.trim()}".` : null;
}

/** A name field for a saved scene, with Save and Cancel. Escape cancels. */
export function NameForm({ label, initialName, savedScenes, renamedKey, busy, onSave, onCancel }: {
  label: string;
  initialName: string;
  savedScenes: Scene[];
  renamedKey?: string;
  busy: boolean;
  onSave: (name: string) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(initialName);
  const problem = duplicateNameProblem(name, savedScenes, renamedKey);
  return (
    <form className="space-y-2" onSubmit={event => { event.preventDefault(); if (name.trim() && !problem && !busy) onSave(name); }}
      onKeyDown={event => { if (event.key === 'Escape') onCancel(); }}>
      <label className="block text-xs text-zinc-400">
        {label}
        <input autoFocus value={name} maxLength={LONGEST_NAME} onChange={event => setName(event.target.value)}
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
