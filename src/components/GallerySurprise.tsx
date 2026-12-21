import { useState } from 'react';
import { RefreshCw, Sparkles } from 'lucide-react';
import type { StripReading } from '../stripReading';
import type { SceneLibrary } from '../useSceneLibrary';
import type { useMusicLooks } from '../music/MusicLooks';
import type { GalleryFilter, SceneGroup } from './galleryFilter';
import { buttonClassName, plainButtonClassName } from './NameForm';
import { sceneMarker, SURPRISE_ID, SURPRISE_KEY } from './Scenes';
import { loadSurpriseOptions, SurpriseOptionsPanel } from './SurpriseOptionsPanel';

/** As surprise_generator.rs names them. */
const SURPRISE_KINDS: Record<SceneGroup | 'all', string> = {
  all: 'any', still: 'still', moving: 'moving', ever_changing: 'live', over_time: 'evolving',
};

/** Surprises with what the filter shows: an invented scene, one of the saved ones, or a style and colors for music. */
export function GallerySurprise({ filter, reading, library, musicLooks }: {
  filter: GalleryFilter;
  reading: StripReading;
  library: SceneLibrary;
  musicLooks: ReturnType<typeof useMusicLooks>;
}) {
  const [options, setOptions] = useState(loadSurpriseOptions);
  const isMarked = sceneMarker(reading);
  const savedScenes = library.savedScenes ?? [];

  if (filter === 'mine') {
    // Another one than the strip shows, if there is one
    const others = savedScenes.filter(scene => !isMarked(scene.key, scene.id));
    const choices = others.length > 0 ? others : savedScenes;
    return (
      <SurpriseSection note="Starts one of your scenes." disabled={choices.length === 0}
        onSurprise={() => library.startScene(choices[Math.floor(Math.random() * choices.length)])} />
    );
  }
  if (filter === 'with_music') {
    return (
      <SurpriseSection note="Picks another style and other colors. What the app listens to stays the same." disabled={library.scenes.length === 0}
        onSurprise={() => musicLooks.surprise([...library.scenes, ...savedScenes].map(scene => scene.key))} />
    );
  }
  const isSurprise = isMarked(SURPRISE_KEY, SURPRISE_ID);
  const startSurprise = () => reading.changes.startScene(SURPRISE_KEY, { surprise: options, kind: SURPRISE_KINDS[filter] });
  return (
    <SurpriseSection isMarked={isSurprise} onSurprise={startSurprise}>
      <SurpriseOptionsPanel options={options} onChange={setOptions} />
    </SurpriseSection>
  );
}

function SurpriseSection({ note, isMarked = false, disabled = false, onSurprise, children }: {
  note?: string;
  /** Whether the strip shows a surprise. */
  isMarked?: boolean;
  disabled?: boolean;
  onSurprise: () => void;
  children?: React.ReactNode;
}) {
  return (
    <section aria-label="Surprise" className="space-y-2">
      <div className="flex gap-2">
        <button type="button" aria-pressed={isMarked} disabled={disabled} onClick={onSurprise}
          className={`${buttonClassName} flex-1 ${isMarked ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700'}`}>
          <Sparkles size={14} /> Surprise me
        </button>
        {isMarked && (
          <button type="button" onClick={onSurprise} className={`${plainButtonClassName} flex-1`}>
            <RefreshCw size={14} /> Another
          </button>
        )}
      </div>
      {note && <p className="text-xs text-zinc-500">{note}</p>}
      {children}
    </section>
  );
}
