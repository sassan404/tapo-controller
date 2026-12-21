import { ReactNode, useState } from 'react';
import { invoke } from '../invoke';
import { MusicLookCard, useMusicLooks } from '../music/MusicLooks';
import type { MusicLook } from '../music/musicChoices';
import { SavedShowCard, useSavedShows } from '../music/SavedShows';
import type { StripReading } from '../stripReading';
import type { Scene, SceneLibrary } from '../useSceneLibrary';
import {
  GALLERY_FILTERS, GalleryFilter, GROUP_DESCRIPTIONS, GROUP_LABELS, loadGalleryFilter, matchesSearch, rememberGalleryFilter,
} from './galleryFilter';
import { GallerySurprise } from './GallerySurprise';
import { MenuCard, SavedCard } from './LookCard';
import { plainButtonClassName } from './NameForm';
import { paintCopyKind, sceneChangeGroup, SceneButton, sceneMarker } from './Scenes';
import { ViewLogsLink } from './ViewLogsLink';

type Group = Exclude<GalleryFilter, 'all'>;
const GROUPS: Group[] = ['mine', 'still', 'moving', 'ever_changing', 'over_time', 'with_music'];
/** How many items of each group but Mine are shown under All, until the group is opened. */
const SHORT_GROUP_LENGTH = 8;

interface GalleryItem {
  key: string;
  group: Group;
  /** What the search looks through: the name and the names of the colors. */
  texts: string[];
  card: ReactNode;
}

function Problem({ text }: { text: string }) {
  return text ? <p role="alert" className="text-xs text-red-400 break-words">{text} <ViewLogsLink /></p> : null;
}

/** Everything that is ready to start: surprises, scenes, music looks and saved shows. */
export function Gallery({ ip, reading, library, onEditShow, onEditLook, onPaint, onUseWithMusic }: {
  ip: string;
  reading: StripReading;
  library: SceneLibrary;
  /** Called once a saved show is open. */
  onEditShow: () => void;
  onEditLook: (look: MusicLook) => void;
  /** Starts the scene and opens a copy of it to paint on. */
  onPaint: (scene: Scene) => void;
  onUseWithMusic: (scene: Scene) => void;
}) {
  const [filter, setFilter] = useState(loadGalleryFilter);
  const [search, setSearch] = useState('');
  const [openGroups, setOpenGroups] = useState<ReadonlySet<Group>>(new Set());
  const [libraryError, setLibraryError] = useState('');
  const musicLooks = useMusicLooks(ip, reading.live.activity === 'music');
  const savedShows = useSavedShows(ip, onEditShow);

  if (reading.changesState.hasSegments === false) {
    return <p className="text-sm text-zinc-400">This strip has no segment support, so it cannot show scenes, music or light shows.</p>;
  }

  const savedScenes = library.savedScenes ?? [];
  const isMarked = sceneMarker(reading);
  const changeSaved = async (change: () => Promise<unknown>) => {
    setLibraryError('');
    const problem = await library.change(change);
    setLibraryError(problem ?? '');
    return problem === null;
  };

  const sceneCard = (scene: Scene) => {
    const paintCopy = paintCopyKind(scene);
    const isApproximate = paintCopy === 'approximate';
    const actions = [
      ...(paintCopy ? [{ label: isApproximate ? 'Start painting' : 'Edit', onSelect: () => onPaint(scene) }] : []),
      { label: 'Use with music', onSelect: () => onUseWithMusic(scene) },
    ];
    const note = isApproximate ? 'Painting starts from an approximation: the colors without the motion.' : undefined;
    const button = <SceneButton scene={scene} isMarked={isMarked(scene.key, scene.id)} onStart={() => library.startScene(scene)} />;
    if (scene.group !== 'mine') return <MenuCard name={scene.name} actions={actions} note={note}>{button}</MenuCard>;
    const id = scene.key.slice(scene.key.indexOf(':') + 1);
    return (
      <SavedCard kind="scene" id={scene.id} name={scene.name} savedItems={savedScenes} busy={library.busy} actions={actions} menuNote={note}
        deletingNote="The lights stay as they are."
        onRename={name => changeSaved(() => invoke('rename_saved_scene', { id, name }))}
        onDelete={() => changeSaved(() => invoke('delete_saved_scene', { id }))}>
        {button}
      </SavedCard>
    );
  };
  const sceneItem = (scene: Scene, group: Group): GalleryItem =>
    ({ key: scene.key, group, texts: [scene.name, ...scene.description.color_names], card: sceneCard(scene) });
  const lookItem = (look: MusicLook): GalleryItem => ({
    key: `look:${look.id}`, group: 'with_music', texts: [look.name, ...look.color_names],
    card: <MusicLookCard look={look} musicLooks={musicLooks} onEdit={() => onEditLook(look)} />,
  });

  const items: GalleryItem[] = [
    ...savedScenes.map(scene => sceneItem(scene, 'mine')),
    ...library.scenes.map(scene => sceneItem(scene, sceneChangeGroup(scene))),
    // What the user made comes first, so that the short list shows it
    ...musicLooks.looks.filter(look => !look.is_built_in).map(lookItem),
    ...savedShows.shows.map((show): GalleryItem => ({
      key: `show:${show.id}`, group: 'with_music', texts: [show.name, show.song_name], card: <SavedShowCard show={show} savedShows={savedShows} />,
    })),
    ...musicLooks.looks.filter(look => look.is_built_in).map(lookItem),
  ];
  const found = items.filter(item => (filter === 'all' || item.group === filter) && matchesSearch(search, item.texts));

  const chooseFilter = (chosen: GalleryFilter) => {
    setFilter(chosen);
    rememberGalleryFilter(chosen);
  };
  const toggleGroup = (group: Group) => setOpenGroups(current => {
    const changed = new Set(current);
    if (!changed.delete(group)) changed.add(group);
    return changed;
  });
  const nothingSaved = filter === 'mine' && !search.trim() && library.savedScenes !== null && !library.savedLoadError;

  return (
    <>
      <div role="group" aria-label="Show" className="flex gap-1 overflow-x-auto pb-1">
        {GALLERY_FILTERS.map(({ key, label }) => (
          <button key={key} type="button" aria-pressed={filter === key} onClick={() => chooseFilter(key)}
            className={`shrink-0 px-3 py-1.5 text-xs rounded-lg transition-colors ${filter === key ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}>
            {label} ({key === 'all' ? items.length : items.filter(item => item.group === key).length})
          </button>
        ))}
      </div>
      <input type="search" aria-label="Search the Gallery" placeholder="Search by name or color" value={search} onChange={event => setSearch(event.target.value)}
        className="w-full px-3 py-2 bg-zinc-900 border border-zinc-800 rounded-lg text-sm text-zinc-200 placeholder:text-zinc-500" />

      <GallerySurprise filter={filter} reading={reading} library={library} musicLooks={musicLooks} />

      <Problem text={library.loadError && `Loading the scenes failed: ${library.loadError}`} />
      <Problem text={library.savedLoadError} />
      <Problem text={libraryError} />
      <Problem text={musicLooks.loadProblem} />
      <Problem text={musicLooks.error} />
      <Problem text={savedShows.error} />
      {savedShows.question}

      {GROUPS.map(group => {
        const groupItems = found.filter(item => item.group === group);
        if (groupItems.length === 0) return null;
        const canShorten = filter === 'all' && !search.trim() && group !== 'mine' && groupItems.length > SHORT_GROUP_LENGTH;
        const isOpen = openGroups.has(group);
        const shown = canShorten && !isOpen ? groupItems.slice(0, SHORT_GROUP_LENGTH) : groupItems;
        return (
          <section key={group} aria-label={GROUP_LABELS[group]}>
            <h2 className="text-sm text-zinc-400">{GROUP_LABELS[group]}</h2>
            <p className="mb-2 text-xs text-zinc-500">
              {GROUP_DESCRIPTIONS[group]}
              {group === 'with_music' && (musicLooks.choices.sourceKind === 'room'
                ? ' The looks listen to the room with the microphone. You can change that under Music in the Studio.'
                : ' The looks follow what this computer plays. You can change that under Music in the Studio.')}
            </p>
            <div className="grid grid-cols-2 md:grid-cols-4 gap-2">
              {shown.map(item => <div key={item.key} className="min-w-0">{item.card}</div>)}
            </div>
            {canShorten && (
              <button type="button" aria-expanded={isOpen} aria-label={`${isOpen ? 'Show fewer' : 'Show all'}: ${GROUP_LABELS[group]}`}
                onClick={() => toggleGroup(group)} className={`${plainButtonClassName} mt-2 w-full`}>
                {isOpen ? 'Show fewer' : `Show all ${groupItems.length}`}
              </button>
            )}
          </section>
        );
      })}

      {found.length === 0 && items.length > 0 && (
        <div role="status" className="py-6 space-y-3 text-center">
          <p className="text-sm text-zinc-400">
            {nothingSaved ? 'Nothing saved yet. Set up the lights, then press Save in the panel.' : 'Nothing matches.'}
          </p>
          <button type="button" onClick={() => { setSearch(''); chooseFilter('all'); }} className={`${plainButtonClassName} mx-auto`}>
            Show everything
          </button>
        </div>
      )}
    </>
  );
}
