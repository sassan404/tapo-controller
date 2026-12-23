import { PointerEvent as ReactPointerEvent, useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';

export interface HintText {
  text: string;
  /** What each option or value does, by its name on the screen. */
  options?: Record<string, string>;
}

const OPEN_DELAY_MILLISECONDS = 150;
/** Long enough to move the mouse from the question mark into the explanation. */
const CLOSE_DELAY_MILLISECONDS = 150;
const WIDTH = 300;
const GAP = 6;
const WINDOW_MARGIN = 8;

/**
 * A question mark that explains a setting: with the mouse over it, with the keyboard, or with a click, which
 * keeps it open. Put it beside a label and not inside one, as its name would become part of the setting's name.
 */
export function Hint({ about, hint }: { about: string; hint: HintText }) {
  const [state, setState] = useState<'closed' | 'shown' | 'kept'>('closed');
  const [place, setPlace] = useState({ left: 0, top: 0 });
  const button = useRef<HTMLButtonElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const delay = useRef<ReturnType<typeof setTimeout>>(undefined);
  const popupId = useId();
  const isOpen = state !== 'closed';

  const change = (newState: typeof state) => {
    clearTimeout(delay.current);
    setState(newState);
  };
  const enter = (event: ReactPointerEvent) => {
    if (event.pointerType !== 'mouse') return;
    clearTimeout(delay.current);
    delay.current = setTimeout(() => setState(current => current === 'closed' ? 'shown' : current), OPEN_DELAY_MILLISECONDS);
  };
  const leave = (event: ReactPointerEvent) => {
    if (event.pointerType !== 'mouse') return;
    clearTimeout(delay.current);
    delay.current = setTimeout(() => setState(current => current === 'shown' ? 'closed' : current), CLOSE_DELAY_MILLISECONDS);
  };

  useEffect(() => () => clearTimeout(delay.current), []);

  // Below the question mark, or above it without enough room, and never outside the window
  useLayoutEffect(() => {
    if (!isOpen || !button.current || !popup.current) return;
    const mark = button.current.getBoundingClientRect();
    const { width, height } = popup.current.getBoundingClientRect();
    const fitsBelow = mark.bottom + GAP + height <= window.innerHeight - WINDOW_MARGIN;
    const top = fitsBelow ? mark.bottom + GAP : mark.top - GAP - height;
    setPlace({
      left: Math.max(WINDOW_MARGIN, Math.min(mark.left - 12, window.innerWidth - WINDOW_MARGIN - width)),
      top: Math.max(WINDOW_MARGIN, top),
    });
  }, [isOpen, hint]);

  useEffect(() => {
    if (!isOpen) return;
    const isInside = (target: EventTarget | null) =>
      target instanceof Node && (popup.current?.contains(target) || button.current?.contains(target));
    const closeOutside = (event: Event) => { if (!isInside(event.target)) change('closed'); };
    const closeOnEscape = (event: KeyboardEvent) => { if (event.key === 'Escape') change('closed'); };
    const close = () => change('closed');
    document.addEventListener('pointerdown', closeOutside, true);
    // The question mark moves away while the page scrolls
    document.addEventListener('scroll', closeOutside, true);
    window.addEventListener('keydown', closeOnEscape);
    window.addEventListener('resize', close);
    return () => {
      document.removeEventListener('pointerdown', closeOutside, true);
      document.removeEventListener('scroll', closeOutside, true);
      window.removeEventListener('keydown', closeOnEscape);
      window.removeEventListener('resize', close);
    };
  }, [isOpen]);

  return (
    <>
      <button ref={button} type="button" aria-label={`About ${about}`} aria-expanded={isOpen} aria-describedby={isOpen ? popupId : undefined}
        onPointerEnter={enter} onPointerLeave={leave}
        onFocus={event => { if (event.currentTarget.matches(':focus-visible')) change('shown'); }}
        onBlur={() => change('closed')}
        onClick={() => {
          // Safari's engine does not focus a clicked button, and leaving it with the keyboard has to close this
          button.current?.focus({ preventScroll: true });
          change(state === 'kept' ? 'closed' : 'kept');
        }}
        // The larger area around it makes it easier to hit
        className={`relative inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full border text-[10px] font-medium leading-none transition-colors before:absolute before:-inset-1.5 before:content-[''] ${isOpen ? 'border-violet-400 text-violet-300' : 'border-zinc-600 text-zinc-500 hover:border-violet-400 hover:text-violet-300'}`}>
        ?
      </button>
      {/* On the body, as the panel and the tab would cut it off */}
      {isOpen && createPortal(
        <div ref={popup} id={popupId} role="tooltip" onPointerEnter={enter} onPointerLeave={leave}
          style={{ ...place, width: `min(${WIDTH}px, calc(100vw - ${2 * WINDOW_MARGIN}px))`, maxHeight: `calc(100vh - ${2 * WINDOW_MARGIN}px)` }}
          className="fixed z-50 overflow-y-auto rounded-lg border border-zinc-700 bg-zinc-900 p-3 text-xs leading-relaxed text-zinc-300 shadow-xl shadow-black/50">
          <p>{hint.text}</p>
          {hint.options && (
            <ul className="mt-2 space-y-1.5">
              {Object.entries(hint.options).map(([name, meaning]) => (
                <li key={name}><span className="font-medium text-zinc-100">{name}:</span> {meaning}</li>
              ))}
            </ul>
          )}
        </div>,
        document.body,
      )}
    </>
  );
}
