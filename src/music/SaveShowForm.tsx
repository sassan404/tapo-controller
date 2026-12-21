import { useEffect, useState } from 'react';
import { invoke } from '../invoke';
import { ViewLogsLink } from '../components/ViewLogsLink';

/** Saves the open show, with all its changes, under a name. */
export function SaveShowForm({ title, sendEdits }: {
  title: string;
  /** Passes on the changes that the editor has not sent yet. */
  sendEdits: () => Promise<void>;
}) {
  const [name, setName] = useState(title);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [saved, setSaved] = useState('');

  useEffect(() => setName(title), [title]);

  const save = async () => {
    setError('');
    setSaved('');
    setBusy(true);
    try {
      await sendEdits();
      await invoke('save_show', { name });
      setSaved(`Saved as "${name.trim()}" in the Gallery.`);
    } catch (saveError) {
      setError(String(saveError));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section aria-label="Save the show" className="bg-zinc-900/50 rounded-xl p-4 space-y-3">
      <form onSubmit={event => { event.preventDefault(); save(); }} className="flex flex-wrap gap-2">
        <label className="flex-1 min-w-[160px]">
          <span className="sr-only">Name of the show</span>
          <input value={name} onChange={event => setName(event.target.value)} maxLength={100} placeholder="Name of the show"
            className="w-full px-2 py-1.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm text-zinc-200 focus:outline-none focus:border-violet-500" />
        </label>
        <button type="submit" disabled={busy || !name.trim()}
          className="px-2.5 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50">
          Save as a new show
        </button>
      </form>
      {saved && <p role="status" className="text-xs text-emerald-400">{saved}</p>}
      {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
    </section>
  );
}
