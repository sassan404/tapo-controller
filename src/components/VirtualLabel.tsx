/** Marks the strip that only exists in the app, so that nobody takes it for the real one. */
export function VirtualLabel() {
  return <span className="shrink-0 px-1.5 py-0.5 bg-sky-500/20 text-sky-300 rounded text-xs">Virtual</span>;
}
