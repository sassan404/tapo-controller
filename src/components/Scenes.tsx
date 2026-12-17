import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { SegmentColor } from '../segmentAnimation';
import { getStripChanges } from '../stripChanges';
import { segmentStyle } from './SegmentStrip';

interface Scene {
  key: string;
  /** The strip reports this id while the scene runs. */
  id: string;
  name: string;
  group: keyof typeof GROUP_LABELS;
  colors: SegmentColor[];
}

const GROUP_LABELS = {
  animated: 'Animated',
  single_color: 'Single color',
  classic: 'Classic',
};

export function Scenes({ ip }: { ip: string }) {
  const [scenes, setScenes] = useState<Scene[]>([]);
  const [loadError, setLoadError] = useState('');
  const changes = getStripChanges(ip);
  const [{ unconfirmedScene, runningEffectId, hasSegments }, setChangesState] = useState(() => changes.getState());

  useEffect(() => changes.subscribe(setChangesState), [changes]);

  useEffect(() => {
    invoke<Scene[]>('list_scenes').then(setScenes).catch(error => setLoadError(String(error)));
  }, []);

  if (hasSegments === false) {
    return <p className="text-sm text-zinc-400">This strip has no segment support, so it cannot show scenes.</p>;
  }

  return (
    <>
      {loadError && <p role="alert" className="text-xs text-red-400 break-words">Loading the scenes failed: {loadError}</p>}
      {Object.entries(GROUP_LABELS).map(([group, label]) => (
        <section key={group} aria-label={label}>
          <h2 className="mb-2 text-sm text-zinc-400">{label}</h2>
          <div className="grid grid-cols-2 md:grid-cols-4 gap-2">
            {scenes.filter(scene => scene.group === group).map(({ key, id, name, colors }) => {
              const isMarked = unconfirmedScene ? key === unconfirmedScene : id === runningEffectId;
              return (
                <button key={key} type="button" aria-pressed={isMarked} onClick={() => changes.startScene(key)}
                  className={`flex flex-col justify-between gap-2 p-3 text-left text-sm rounded-lg transition-colors ${isMarked ? 'bg-violet-600 text-white' : 'bg-zinc-900/50 text-zinc-300 hover:bg-zinc-800'}`}>
                  {name}
                  <span className="flex w-full h-2 rounded overflow-hidden">
                    {colors.map((color, index) => <span key={index} className="flex-1" style={segmentStyle(color, 1)} />)}
                  </span>
                </button>
              );
            })}
          </div>
        </section>
      ))}
    </>
  );
}
