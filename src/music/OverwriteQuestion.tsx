import { useState } from 'react';
import { invoke } from '../invoke';

const buttonClassName = 'px-3 py-1.5 text-xs font-medium rounded-lg transition-colors';

/**
 * Asks before something replaces an open show with changes that are not saved. Without such changes
 * it goes on at once. `sendEdits` first passes on what the editor has not sent yet.
 */
export function useOverwriteQuestion(sendEdits?: () => Promise<void>) {
  const [asked, setAsked] = useState<{ title: string; goOn: () => void } | null>(null);

  const askFirst = async (goOn: () => void) => {
    await sendEdits?.();
    // Asks as well when the app cannot tell
    const title = await invoke<string | null>('unsaved_show_title').catch(() => 'The open show');
    if (title === null) {
      setAsked(null);
      goOn();
    } else {
      setAsked({ title, goOn });
    }
  };

  const question = asked && (
    <div role="alertdialog" aria-labelledby="overwrite-title" aria-describedby="overwrite-text"
      onKeyDown={event => { if (event.key === 'Escape') setAsked(null); }}
      className="p-3 space-y-2 rounded-lg border border-amber-500/40 bg-amber-500/10">
      <p id="overwrite-title" className="text-sm text-amber-300 break-words">"{asked.title}" has changes that are not saved.</p>
      <p id="overwrite-text" className="text-xs text-zinc-300">Going on overwrites them. To keep them, save the show under Show in the Studio first.</p>
      <div className="flex flex-wrap gap-2">
        <button type="button" autoFocus onClick={() => setAsked(null)} className={`${buttonClassName} bg-zinc-800 text-zinc-200 hover:bg-zinc-700`}>
          Keep my changes
        </button>
        <button type="button" onClick={() => { setAsked(null); asked.goOn(); }} className={`${buttonClassName} bg-red-600 text-white hover:bg-red-500`}>
          Overwrite
        </button>
      </div>
    </div>
  );
  return { askFirst, question };
}
