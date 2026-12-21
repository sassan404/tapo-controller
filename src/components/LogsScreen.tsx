import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { ChevronLeft, Copy, Download, RefreshCw, Trash2 } from 'lucide-react';
import { invoke } from '../invoke';
import { TitleBar } from './TitleBar';

interface LogsView {
  text: string;
  folder: string;
  total_size_bytes: number;
  detailed: boolean;
  turns_off_at: string | null;
}

type LevelFilter = 'everything' | 'info' | 'warn' | 'error';

const FILTERS: { key: LevelFilter; label: string }[] = [
  { key: 'everything', label: 'Everything' },
  { key: 'info', label: 'Info' },
  { key: 'warn', label: 'Warnings' },
  { key: 'error', label: 'Errors' },
];

const REFRESH_MILLISECONDS = 2000;
const CLEAR_CONFIRM_MILLISECONDS = 5000;

/** The level is the third word: the line starts with a date and a time. */
function levelOf(line: string): string {
  const match = /^\S+\s+\S+\s+(TRACE|DEBUG|INFO|WARN|ERROR)\b/.exec(line);
  return match?.[1] ?? 'INFO';
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function LogsScreen({ onBack }: { onBack: () => void }) {
  const [view, setView] = useState<LogsView | null>(null);
  const [filter, setFilter] = useState<LevelFilter>('everything');
  const [search, setSearch] = useState('');
  const [copied, setCopied] = useState(false);
  const [confirmingClear, setConfirmingClear] = useState(false);
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState('');

  const preRef = useRef<HTMLPreElement>(null);
  const scrollRef = useRef({ top: 0, height: 0 });

  useEffect(() => {
    let stopped = false;
    let confirmTimer: ReturnType<typeof setTimeout> | undefined;

    const load = () => {
      invoke<LogsView>('read_logs')
        .then(next => {
          if (stopped) return;
          setView(current => {
            // Skip the re-render when nothing changed, so the scroll position stays.
            if (current
              && current.text === next.text
              && current.total_size_bytes === next.total_size_bytes
              && current.detailed === next.detailed
              && current.turns_off_at === next.turns_off_at) {
              return current;
            }
            return next;
          });
        })
        .catch(() => {});
    };

    load();
    const timer = setInterval(load, REFRESH_MILLISECONDS);
    return () => { stopped = true; clearInterval(timer); if (confirmTimer) clearTimeout(confirmTimer); };
  }, []);

  const lines = useMemo(() => {
    const query = search.trim().toLowerCase();
    const passes = (level: string) => {
      if (filter === 'error') return level === 'ERROR';
      if (filter === 'warn') return level === 'ERROR' || level === 'WARN';
      if (filter === 'info') return level === 'ERROR' || level === 'WARN' || level === 'INFO';
      return true;
    };
    return (view?.text ?? '').split('\n').filter(line => {
      if (!line) return false;
      if (!passes(levelOf(line))) return false;
      return !query || line.toLowerCase().includes(query);
    });
  }, [view, filter, search]);

  // New lines are prepended, so keep the same content in view after a refresh.
  useLayoutEffect(() => {
    const pre = preRef.current;
    if (!pre) return;
    const previous = scrollRef.current;
    const added = Math.max(0, pre.scrollHeight - previous.height);
    pre.scrollTop = previous.top <= 0 ? 0 : previous.top + added;
    scrollRef.current = { top: pre.scrollTop, height: pre.scrollHeight };
  }, [lines]);

  const onScroll = () => {
    const pre = preRef.current;
    if (pre) scrollRef.current = { top: pre.scrollTop, height: pre.scrollHeight };
  };

  const refresh = () => {
    invoke<LogsView>('read_logs')
      .then(setView)
      .catch(error => setActionError(String(error)));
  };

  const copy = async () => {
    if (!view) return;
    setActionError('');
    try {
      await navigator.clipboard.writeText(view.text);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch (error) {
      setActionError(`Copying failed: ${String(error)}`);
    }
  };

  const saveCopy = async () => {
    setBusy(true);
    setActionError('');
    try {
      await invoke('save_logs_copy');
    } catch (error) {
      setActionError(`Saving a copy failed: ${String(error)}`);
    } finally {
      setBusy(false);
    }
  };

  const clearHistory = async () => {
    if (!confirmingClear) {
      setConfirmingClear(true);
      setTimeout(() => setConfirmingClear(false), CLEAR_CONFIRM_MILLISECONDS);
      return;
    }
    setBusy(true);
    setActionError('');
    try {
      await invoke('clear_logs');
      setConfirmingClear(false);
      setView(await invoke<LogsView>('read_logs'));
    } catch (error) {
      setActionError(`Clearing failed: ${String(error)}`);
    } finally {
      setBusy(false);
    }
  };

  const toggleDetail = async () => {
    if (!view) return;
    setView({ ...view, detailed: !view.detailed, turns_off_at: null });
    try {
      const status = await invoke<{ detailed: boolean; turns_off_at: string | null }>('set_log_detail', { enabled: !view.detailed });
      setView(current => current ? { ...current, detailed: status.detailed, turns_off_at: status.turns_off_at } : current);
    } catch (error) {
      setActionError(String(error));
    }
  };

  const buttonClassName = 'flex items-center justify-center gap-1.5 px-3 py-2 text-sm rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed';

  return (
    <div className="h-screen flex flex-col bg-[#0a0a12]">
      <TitleBar />
      <div className="flex-1 flex flex-col w-full max-w-3xl mx-auto p-3 md:p-6 overflow-hidden">
        <div className="flex items-center justify-between mb-3">
          <button onClick={onBack} className="flex items-center gap-1 text-zinc-400 hover:text-white">
            <ChevronLeft size={16} /> Back
          </button>
          <h2 className="text-lg font-semibold">Logs</h2>
          <button onClick={refresh} title="Refresh" aria-label="Refresh"
            className="p-2 text-zinc-400 hover:text-violet-400 hover:bg-zinc-800 rounded-lg transition-colors">
            <RefreshCw size={15} />
          </button>
        </div>

        <div className="grid grid-cols-3 gap-2 mb-3">
          <button onClick={copy} disabled={!view} className={`${buttonClassName} bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700`}>
            <Copy size={14} /> {copied ? 'Copied' : 'Copy'}
          </button>
          <button onClick={saveCopy} disabled={busy} className={`${buttonClassName} bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700`}>
            <Download size={14} /> Save
          </button>
          <button onClick={clearHistory} disabled={busy}
            className={`${buttonClassName} ${confirmingClear ? 'bg-red-600 text-white' : 'bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700'}`}>
            <Trash2 size={14} /> {confirmingClear ? 'Sure?' : 'Clear'}
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-2 mb-3">
          <div className="flex gap-1 p-1 bg-zinc-900/50 rounded-lg">
            {FILTERS.map(choice => (
              <button key={choice.key} onClick={() => setFilter(choice.key)} aria-pressed={filter === choice.key}
                className={`px-2 py-1 rounded-md text-xs font-medium transition-colors ${filter === choice.key ? 'bg-violet-600 text-white' : 'text-zinc-400 hover:text-zinc-200'}`}>
                {choice.label}
              </button>
            ))}
          </div>
          <input type="search" value={search} onChange={event => setSearch(event.target.value)} placeholder="Search"
            className="flex-1 min-w-24 px-3 py-1.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm text-zinc-200 focus:outline-none focus:border-violet-500" />
        </div>

        <div className="flex items-center justify-between p-3 bg-zinc-900/50 rounded-xl mb-3">
          <div>
            <p className="text-sm font-medium">Detailed logging</p>
            <p className="text-xs text-zinc-500">
              {view?.detailed && view.turns_off_at ? `On, turns off at ${view.turns_off_at}` : view?.detailed ? 'On' : 'Off'}
            </p>
          </div>
          <button onClick={toggleDetail} role="switch" aria-checked={view?.detailed ?? false}
            className={`w-12 h-6 rounded-full transition-colors ${view?.detailed ? 'bg-violet-600' : 'bg-zinc-700'}`}>
            <div className={`w-5 h-5 rounded-full bg-white shadow transition-transform ${view?.detailed ? 'translate-x-6' : 'translate-x-0.5'}`} />
          </button>
        </div>

        {actionError && <p role="alert" className="mb-2 text-xs text-red-400 break-words">{actionError}</p>}

        {view && (
          <p className="mb-2 text-xs text-zinc-500 break-all">
            {view.folder} · {formatBytes(view.total_size_bytes)}
          </p>
        )}

        <pre ref={preRef} onScroll={onScroll}
          className="flex-1 min-h-0 overflow-auto bg-zinc-900/50 rounded-xl p-3 text-xs text-zinc-300 whitespace-pre-wrap break-words">
          {lines.length === 0 ? 'No log entries.' : lines.join('\n')}
        </pre>
      </div>
    </div>
  );
}
