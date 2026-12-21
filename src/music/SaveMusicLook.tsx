import { useState } from 'react';
import { Save } from 'lucide-react';
import { invoke } from '../invoke';
import { NameForm, plainButtonClassName } from '../components/NameForm';
import { ViewLogsLink } from '../components/ViewLogsLink';
import type { MusicSettings } from './musicChoices';

/** Saves the style, colors and sliders under a name, also while the music plays. */
export function SaveMusicLook({ settings }: { settings: MusicSettings }) {
  const [isNaming, setIsNaming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [savedName, setSavedName] = useState('');

  const save = async (name: string) => {
    setError('');
    setBusy(true);
    try {
      await invoke('save_music_look', { name, settings });
      setSavedName(name.trim());
      setIsNaming(false);
    } catch (saveError) {
      setError(String(saveError));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-2">
      {isNaming ? (
        // The app knows the other names, and says so when one is taken
        <NameForm kind="music look" label="Name of the music look" initialName="" savedItems={[]} busy={busy} onSave={save}
          onCancel={() => { setIsNaming(false); setError(''); }} />
      ) : (
        <button type="button" onClick={() => { setSavedName(''); setIsNaming(true); }} className={`${plainButtonClassName} w-full`}>
          <Save size={14} /> Save as a music look
        </button>
      )}
      <p role="status" className="text-xs text-emerald-400">{savedName && `Saved as "${savedName}" in the Gallery.`}</p>
      {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
    </div>
  );
}
