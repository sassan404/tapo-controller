import { changeWord } from '../sceneDescriptions';
import type { StripReading } from '../stripReading';
import type { Scene } from '../useSceneLibrary';
import type { SceneGroup } from './galleryFilter';
import { LookButton } from './LookCard';

export const SURPRISE_KEY = 'surprise';
export const SURPRISE_ID = 'TapoController_Surprise';

export function SceneButton({ scene, isMarked, onStart }: { scene: Scene; isMarked: boolean; onStart: () => void }) {
  return (
    <LookButton name={scene.name} word={scene.description.kind === 'strip' ? null : changeWord(scene.description)} colors={scene.colors}
      isMarked={isMarked} onStart={onStart} />
  );
}

/** Tells whether the scene with this key and strip id is on the strip or starting. */
export function sceneMarker({ live, changesState: { unconfirmedScene, runningEffectId } }: StripReading) {
  // A running live or evolving scene stops the reads, so it is known from the live output instead
  const shownKey = unconfirmedScene ?? (live.running ? live.scene?.key : null) ?? null;
  return (key: string, id: string) => (shownKey ? key === shownKey : !live.running && id === runningEffectId);
}

const GROUP_BY_CHANGE_WORD: Record<string, SceneGroup> = {
  Still: 'still',
  Moving: 'moving',
  'Ever-changing': 'ever_changing',
  'Over time': 'over_time',
};

/** The Gallery group of a listed scene, from how its colors change. */
export function sceneChangeGroup(scene: Scene) {
  return GROUP_BY_CHANGE_WORD[changeWord(scene.description)];
}

export type PaintCopyKind = 'copy' | 'approximate' | null;

/** How a scene can be painted, or null when the panel's Adjust covers it instead. */
export function paintCopyKind(scene: Scene): PaintCopyKind {
  if (scene.description.kind !== 'strip') return null;
  if (scene.group === 'extra' || scene.group === 'mine') return 'copy';
  return 'approximate';
}
