import { ReactNode, useEffect, useRef, useState } from 'react';
import { EllipsisVertical, Pencil, Trash2 } from 'lucide-react';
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
      <span className="flex items-start justify-between gap-1 pr-7">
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

export interface MenuAction {
  label: string;
  onSelect: () => void;
  disabled?: boolean;
  danger?: boolean;
}

/** The menu of one card. Opens from the keyboard, moves with the arrow keys and closes with Escape. */
export function CardMenu({ name, actions, note, onRename, onDelete }: {
  name: string;
  actions: MenuAction[];
  /** Explains a limitation of an action. */
  note?: string;
  onRename?: () => void;
  onDelete?: () => void;
}) {
  const [isOpen, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!isOpen) return;
    const first = menu.current?.querySelector<HTMLButtonElement>('[role="menuitem"]:not(:disabled)');
    first?.focus();
    const closeOutside = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!menu.current?.contains(target) && !trigger.current?.contains(target)) setOpen(false);
    };
    document.addEventListener('pointerdown', closeOutside);
    return () => document.removeEventListener('pointerdown', closeOutside);
  }, [isOpen]);

  const close = () => {
    setOpen(false);
    trigger.current?.focus();
  };
  const choose = (action: () => void) => {
    setOpen(false);
    action();
  };
  const moveFocus = (direction: 1 | -1) => {
    const items = [...(menu.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)') ?? [])];
    if (items.length === 0) return;
    const current = items.indexOf(document.activeElement as HTMLButtonElement);
    const next = (current + direction + items.length) % items.length;
    items[next].focus();
  };

  const menuItemClassName = 'flex w-full items-center gap-2 px-2 py-1.5 text-left text-xs rounded-md text-zinc-200 hover:bg-zinc-700 disabled:opacity-50';
  return (
    <>
      <button ref={trigger} type="button" aria-haspopup="menu" aria-expanded={isOpen} aria-label={`Menu for ${name}`}
        title="Menu" onClick={() => setOpen(open => !open)}
        className="absolute right-1.5 top-1.5 p-1.5 rounded-md text-zinc-400 hover:bg-zinc-700 hover:text-zinc-100">
        <EllipsisVertical size={14} />
      </button>
      {isOpen && (
        <div ref={menu} role="menu" aria-label={`Menu for ${name}`}
          onBlur={event => { if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget) && event.relatedTarget !== trigger.current) setOpen(false); }}
          onKeyDown={event => {
            if (event.key === 'Escape') { event.preventDefault(); close(); }
            else if (event.key === 'ArrowDown') { event.preventDefault(); moveFocus(1); }
            else if (event.key === 'ArrowUp') { event.preventDefault(); moveFocus(-1); }
          }}
          className="absolute right-0 top-9 z-30 w-40 sm:w-48 p-1 space-y-0.5 rounded-lg border border-zinc-700 bg-zinc-800 shadow-xl">
          {actions.map(action => (
            <button key={action.label} type="button" role="menuitem" disabled={action.disabled}
              onClick={() => choose(action.onSelect)}
              className={`${menuItemClassName} ${action.danger ? 'text-red-300' : ''}`}>
              {action.label}
            </button>
          ))}
          {onRename && (
            <button type="button" role="menuitem" onClick={() => choose(onRename)} className={menuItemClassName}>
              <Pencil size={13} /> Rename
            </button>
          )}
          {onDelete && (
            <button type="button" role="menuitem" onClick={() => choose(onDelete)} className={`${menuItemClassName} text-red-300`}>
              <Trash2 size={13} /> Delete
            </button>
          )}
          {note && <p className="px-2 pt-1 text-[11px] leading-4 text-zinc-400">{note}</p>}
        </div>
      )}
    </>
  );
}

/** A card with a menu that is not saved, such as a built-in scene or a built-in music look. */
export function MenuCard({ name, actions, note, children }: {
  name: string;
  actions: MenuAction[];
  note?: string;
  children: ReactNode;
}) {
  return (
    <div className="relative">
      {children}
      <CardMenu name={name} actions={actions} note={note} />
    </div>
  );
}

/** The button of something saved, with its menu for editing, renaming and deleting. Both tell whether they worked. */
export function SavedCard({ kind, id, name, savedItems, busy, deletingNote, onRename, onDelete, actions = [], menuNote, children }: {
  kind: SavedKind;
  id: string;
  name: string;
  savedItems: { id: string; name: string }[];
  busy: boolean;
  /** Says what deleting leaves alone. */
  deletingNote: string;
  onRename: (name: string) => Promise<boolean>;
  onDelete: () => Promise<boolean>;
  actions?: MenuAction[];
  menuNote?: string;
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
    <div className="relative">
      {children}
      <CardMenu name={name} actions={actions} note={menuNote}
        onRename={() => setStep('renaming')} onDelete={() => setStep('deleting')} />
    </div>
  );
}
