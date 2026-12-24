import { ReactNode, useId, useState } from 'react';
import { ChevronRight } from 'lucide-react';

/** One line that says what a group of settings is set to, and opens them. */
export function FineTuneGroup({ title, summary, isChanged, isUsed, unusedNote, isOpen, onToggle, canReset, onReset, children }: {
  title: string;
  summary: string;
  isChanged: boolean;
  /** Whether it changes the lights now. Left out where every group does. */
  isUsed?: boolean;
  unusedNote?: string;
  isOpen: boolean;
  onToggle: () => void;
  canReset: boolean;
  onReset: () => void;
  children: ReactNode;
}) {
  const contentId = useId();
  return (
    <div className="rounded-lg bg-zinc-900">
      <h4>
        <button type="button" aria-expanded={isOpen} aria-controls={isOpen ? contentId : undefined} onClick={onToggle}
          className="flex w-full flex-wrap items-center gap-x-2 gap-y-0.5 rounded-lg px-3 py-2.5 text-left text-sm hover:bg-zinc-800/60 transition-colors">
          <ChevronRight size={14} aria-hidden="true" className={`shrink-0 text-zinc-500 transition-transform ${isOpen ? 'rotate-90' : ''}`} />
          <span className={isUsed === false ? 'text-zinc-400' : 'text-zinc-200'}>{title}</span>
          {isChanged && (
            <span title="Changed by you" className="h-1.5 w-1.5 shrink-0 rounded-full bg-violet-400"><span className="sr-only">Changed by you</span></span>
          )}
          {isUsed && <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-medium text-emerald-400">Used now</span>}
          <span className="ml-auto text-xs text-zinc-500">{summary}</span>
        </button>
      </h4>
      {isOpen && (
        <div id={contentId} className="space-y-4 px-3 pb-3 pt-1">
          {isUsed === false && unusedNote && <p className="text-xs text-zinc-500">{unusedNote}</p>}
          {children}
          <div className="flex justify-end">
            <ResetButton label={`Reset ${title}`} disabled={!canReset} onClick={onReset} />
          </div>
        </div>
      )}
    </div>
  );
}

export function ResetButton({ label, disabled, onClick }: { label: string; disabled: boolean; onClick: () => void }) {
  return (
    <button type="button" disabled={disabled} onClick={onClick}
      className="px-3 py-1.5 text-xs rounded-lg text-zinc-300 hover:bg-zinc-800 transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
      {label}
    </button>
  );
}

/** Which one group is open, remembered under this key. */
export function useOpenGroup<Group extends string>(storageKey: string, groups: readonly Group[]) {
  const [openGroup, setOpenGroup] = useState<Group | null>(() => {
    const saved = localStorage.getItem(storageKey);
    return groups.find(group => group === saved) ?? null;
  });
  const toggleGroup = (group: Group) => {
    const opened = openGroup === group ? null : group;
    setOpenGroup(opened);
    localStorage.setItem(storageKey, opened ?? '');
  };
  return { openGroup, toggleGroup };
}
