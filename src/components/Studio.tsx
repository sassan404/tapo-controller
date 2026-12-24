import { RefObject } from 'react';
import { MusicTab } from '../music/MusicTab';
import { ShowPlayer } from '../music/ShowPlayer';
import { PlayTab } from '../play/PlayTab';
import type { StripReading } from '../stripReading';
import type { ColorChoices } from '../useColorChoices';
import type { SceneLibrary } from '../useSceneLibrary';
import { ColorTab } from './ColorTab';
import { PaintTab } from './PaintTab';

const TOOL_LABELS = { color: 'Color', paint: 'Paint', play: 'Play', music: 'Music', show: 'Show' };
export type StudioTool = keyof typeof TOOL_LABELS;
/** The tools that listen and react to sound. A show plays a song that was studied before. */
export const LISTENING_TOOLS: StudioTool[] = ['music'];

/** Everything that makes or tunes a look, one tool at a time. */
export function Studio({ ip, reading, library, tool, openToolButton, colorChoices, onOpenTool }: {
  ip: string;
  reading: StripReading;
  library: SceneLibrary;
  tool: StudioTool;
  openToolButton: RefObject<HTMLButtonElement | null>;
  colorChoices: ColorChoices;
  onOpenTool: (tool: StudioTool) => void;
}) {
  return (
    <>
      <nav aria-label="Studio" className="flex gap-1 p-1 bg-zinc-900/50 rounded-lg">
        {(Object.entries(TOOL_LABELS) as [StudioTool, string][]).map(([listed, label]) => (
          <button key={listed} ref={tool === listed ? openToolButton : undefined} type="button"
            aria-current={tool === listed ? 'page' : undefined} onClick={() => onOpenTool(listed)}
            className={`flex-1 py-2 rounded-md text-sm font-medium transition-colors ${tool === listed ? 'bg-violet-600 text-white' : 'text-zinc-400 hover:text-zinc-200'}`}>
            {label}
          </button>
        ))}
      </nav>
      {tool === 'color' && <ColorTab choices={colorChoices} />}
      {tool === 'paint' && <PaintTab reading={reading} choices={colorChoices} />}
      {tool === 'play' && <PlayTab ip={ip} />}
      {tool === 'music' && <MusicTab ip={ip} savedScenes={library.savedScenes} savedScenesKnown={!library.savedLoadError} scenes={library.scenes} />}
      {tool === 'show' && <ShowPlayer ip={ip} />}
    </>
  );
}
