/** A link that opens the Logs screen, wherever an error message is shown. */
export function ViewLogsLink() {
  const open = () => window.dispatchEvent(new CustomEvent('open-logs'));
  return (
    <button type="button" onClick={open} className="text-xs text-violet-400 hover:text-violet-300 underline">
      View logs
    </button>
  );
}
