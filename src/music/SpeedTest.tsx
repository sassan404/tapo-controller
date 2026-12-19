import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

// shortcut: temporary screen for measuring the strip, removed in part 2 of the music work

interface SpeedTestResult {
  change_count: number;
  changes_per_second: number;
  typical_milliseconds: number;
  slowest_milliseconds: number;
  failure_count: number;
}

const TESTS = { pulses: 'Pulses', moving_colors: 'Moving colors', motion_speed: 'Motion speed' };

export function SpeedTest({ ip, running }: { ip: string; running: boolean }) {
  const [result, setResult] = useState<SpeedTestResult | null>(null);
  const [error, setError] = useState('');

  useEffect(() => {
    const listening = listen<{ ip: string; result: SpeedTestResult }>('speed-test-result', event => {
      if (event.payload.ip === ip) setResult(event.payload.result);
    });
    return () => { listening.then(stop => stop()); };
  }, [ip]);

  const start = async (test: string) => {
    setResult(null);
    setError('');
    try {
      await invoke('start_speed_test', { req: { ip, test } });
    } catch (startError) {
      setError(String(startError));
    }
  };

  return (
    <div className="space-y-2">
      <p className="text-xs text-zinc-400">Each test takes 30 seconds. Watch which one looks smooth.</p>
      <div className="flex flex-wrap gap-1">
        {Object.entries(TESTS).map(([test, label]) => (
          <button key={test} type="button" disabled={running} onClick={() => start(test)}
            className="px-3 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50">
            {label}
          </button>
        ))}
      </div>
      {result && (
        <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-xs">
          <dt className="text-zinc-500">Changes</dt><dd>{result.change_count}</dd>
          <dt className="text-zinc-500">Per second</dt><dd>{result.changes_per_second.toFixed(1)}</dd>
          <dt className="text-zinc-500">Typical delay</dt><dd>{result.typical_milliseconds} ms</dd>
          <dt className="text-zinc-500">Slowest delay</dt><dd>{result.slowest_milliseconds} ms</dd>
          <dt className="text-zinc-500">Failures</dt><dd>{result.failure_count}</dd>
        </dl>
      )}
      {error && <p role="alert" className="text-xs text-red-400 break-words">{error}</p>}
    </div>
  );
}
