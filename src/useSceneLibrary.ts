import { useEffect, useState } from 'react';
import { invoke } from './invoke';
import type { SceneOptions } from './music/liveOutput';
import type { LiveColorOption, SceneDescription } from './sceneDescriptions';
import { SegmentColor } from './segmentAnimation';
import { getStripChanges } from './stripChanges';

export interface Scene {
  key: string;
  /** The strip reports this id while the scene runs. */
  id: string;
  name: string;
  group: 'mine' | 'live' | 'evolving' | 'extra' | 'animated' | 'single_color' | 'classic';
  colors: SegmentColor[];
  description: SceneDescription;
  /** Only for a live scene. The first is the default. */
  color_options: LiveColorOption[];
  /** Only for Sunrise and Sunset. */
  minute_choices: number[];
  can_turn_off_at_end: boolean;
}

/** The options chosen last for each scene of the app, by its key. */
const SCENE_OPTIONS_KEY = 'scene-options';

function loadSceneOptions(): Record<string, SceneOptions> {
  try {
    return JSON.parse(localStorage.getItem(SCENE_OPTIONS_KEY) ?? '{}');
  } catch {
    return {};
  }
}

/** The scenes to choose from and the saved ones, shared by the panel and the tabs. */
export function useSceneLibrary(ip: string) {
  const [scenes, setScenes] = useState<Scene[]>([]);
  /** Null until they have been listed. */
  const [savedScenes, setSavedScenes] = useState<Scene[] | null>(null);
  const [loadError, setLoadError] = useState('');
  const [savedLoadError, setSavedLoadError] = useState('');
  const [busy, setBusy] = useState(false);
  const [sceneOptions, setSceneOptions] = useState(loadSceneOptions);

  const loadSavedScenes = () => invoke<Scene[]>('list_saved_scenes')
    .then(saved => { setSavedScenes(saved); setSavedLoadError(''); })
    .catch(error => { setSavedScenes(current => current ?? []); setSavedLoadError(String(error)); });

  useEffect(() => {
    invoke<Scene[]>('list_scenes').then(setScenes).catch(error => setLoadError(String(error)));
    loadSavedScenes();
  }, []);

  return {
    scenes,
    savedScenes,
    loadError,
    savedLoadError,
    /** Whether a change of the saved scenes runs. */
    busy,
    /** Starts a scene, a scene of the app with its options, which are remembered when they are new. */
    startScene: (scene: Scene, options?: SceneOptions) => {
      if (options) {
        const newSceneOptions = { ...sceneOptions, [scene.key]: options };
        setSceneOptions(newSceneOptions);
        localStorage.setItem(SCENE_OPTIONS_KEY, JSON.stringify(newSceneOptions));
      }
      getStripChanges(ip).startScene(scene.key, { options: options ?? sceneOptions[scene.key] ?? {} });
    },
    /** Runs a change of the saved scenes, then lists them again. Returns why it failed, or null. */
    change: async (change: () => Promise<unknown>) => {
      setBusy(true);
      try {
        await change();
        return null;
      } catch (error) {
        return String(error);
      } finally {
        await loadSavedScenes();
        setBusy(false);
      }
    },
  };
}

export type SceneLibrary = ReturnType<typeof useSceneLibrary>;
