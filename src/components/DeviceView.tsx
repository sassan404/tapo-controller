import { ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { ChevronLeft, ExternalLink } from 'lucide-react';
import { withSource } from '../music/colorCombinations';
import { loadChoices, MusicChoices, rememberChoices, withLook } from '../music/musicChoices';
import { useStripReading } from '../stripReading';
import type { ColorChoices } from '../useColorChoices';
import { usePanelLayout } from '../usePanelLayout';
import { Scene, useSceneLibrary } from '../useSceneLibrary';
import { openVirtualStripWindow } from '../virtualStrip';
import { Gallery } from './Gallery';
import { NowPanel } from './NowPanel';
import { paintCopyKind } from './Scenes';
import { LISTENING_TOOLS, Studio, StudioTool } from './Studio';
import { TitleBar } from './TitleBar';
import { ViewLogsLink } from './ViewLogsLink';
import { VirtualLabel } from './VirtualLabel';

const TABS = ['gallery', 'studio'] as const;
export type DeviceTab = typeof TABS[number];

/**
 * The open strip: the panel, and one tab under or beside it. The elements are the same in every
 * layout and only their classes change, so that resizing the window restarts nothing.
 * Render it with the strip's ip as key.
 */
export function DeviceView({ ip, nickname, isVirtual, isOn, initialBrightness, tab, studioTool, colorChoices, connectionProblem, reconnectButton,
  onOpenTab, onOpenTool, onShowDevices, onPower, onPowerRead, onLoginRefused }: {
  ip: string;
  nickname: string;
  /** Whether it only exists in the app. */
  isVirtual: boolean;
  isOn: boolean;
  initialBrightness: number;
  tab: DeviceTab;
  /** The open tool of the Studio, also while the Gallery is shown. */
  studioTool: StudioTool;
  colorChoices: ColorChoices;
  connectionProblem: ReactNode;
  reconnectButton: ReactNode;
  onOpenTab: (tab: DeviceTab) => void;
  /** Opens the Studio with this tool. */
  onOpenTool: (tool: StudioTool) => void;
  onShowDevices: () => void;
  onPower: () => void;
  onPowerRead: (isOn: boolean) => void;
  onLoginRefused: () => void;
}) {
  const reading = useStripReading(ip, { initialBrightness, onPowerRead, onLoginRefused });
  const library = useSceneLibrary(ip);
  const layout = usePanelLayout();
  const openToolButton = useRef<HTMLButtonElement>(null);
  const scrolledPage = useRef<HTMLDivElement>(null);
  const shownTab = useRef<DeviceTab | null>(tab);
  const [windowError, setWindowError] = useState('');
  const isSide = layout === 'side';
  const isLost = reading.condition !== null && reading.condition.kind !== 'off';

  const { own_color: ownColor } = reading;
  useEffect(() => {
    if (ownColor) colorChoices.startFromStrip(ownColor[0], ownColor[1]);
  }, [ownColor === null]);

  // The Gallery is long, and the next page must not open in its middle
  useLayoutEffect(() => { scrolledPage.current?.scrollTo(0, 0); }, [tab, studioTool]);

  useEffect(() => {
    shownTab.current = tab;
    return () => { shownTab.current = null; };
  }, [tab]);

  /** From a button that the new page replaces. The focus shows which tool it opened. */
  const openToolWithFocus = (tool: StudioTool) => {
    flushSync(() => onOpenTool(tool));
    openToolButton.current?.focus();
  };

  const editMusic = (choices: MusicChoices) => {
    rememberChoices(choices);
    openToolWithFocus('music');
  };
  /** A scene that cannot be copied exactly is turned into a design of its colors first. */
  const paintScene = async (scene: Scene) => {
    const isReady = await reading.changes.sendWholeStripChange('start_scene', { key: scene.key })
      && (paintCopyKind(scene) !== 'approximate' || await reading.changes.sendWholeStripChange('start_painting', {}));
    // Another page may be open by now
    if (isReady && shownTab.current === 'gallery') openToolWithFocus('paint');
  };

  return (
    <div className="h-screen flex flex-col bg-[#0a0a12]">
      <TitleBar />
      <div className={`flex-1 min-h-0 flex ${isSide ? 'flex-row' : 'flex-col'}`}>
        <div className={`overflow-y-auto shrink-0 ${isSide ? 'w-[380px] p-4 pr-0' : 'max-h-[65%] px-4 pt-3 md:px-6'}`}>
          <div className={isSide ? 'space-y-3' : 'max-w-3xl mx-auto space-y-3'}>
            <div className="flex items-center gap-3 min-w-0">
              <button type="button" onClick={onShowDevices} className="flex shrink-0 items-center gap-1 text-zinc-400 hover:text-white">
                <ChevronLeft size={16} /> Devices
              </button>
              <div className={`w-2 h-2 shrink-0 rounded-full ${isLost ? 'bg-red-400' : isOn ? 'bg-emerald-400' : 'bg-zinc-600'}`} />
              <span className={`truncate font-medium ${isVirtual ? '' : 'flex-1'}`}>{nickname}</span>
              {isVirtual && (
                <>
                  <VirtualLabel />
                  <button type="button" onClick={() => { setWindowError(''); openVirtualStripWindow().catch(error => setWindowError(String(error))); }}
                    className="ml-auto flex shrink-0 items-center gap-1 text-xs text-violet-400 hover:text-violet-300">
                    <ExternalLink aria-hidden="true" size={12} /> Large view
                  </button>
                </>
              )}
              {reconnectButton}
            </div>
            {connectionProblem}
            {windowError && <p role="alert" className="text-xs text-red-400 break-words">{windowError} <ViewLogsLink /></p>}
            <NowPanel ip={ip} reading={reading} library={library} layout={layout} isOn={isOn}
              isOnListeningTool={tab === 'studio' && LISTENING_TOOLS.includes(studioTool)}
              onPower={onPower} onOpenTool={openToolWithFocus} />
          </div>
        </div>

        <div className={`flex-1 min-w-0 min-h-0 flex flex-col px-4 md:px-6 ${isSide ? 'pt-4' : 'pt-3'}`}>
          <nav aria-label="Tabs" className="w-full max-w-3xl mx-auto shrink-0 flex gap-6 overflow-x-auto border-b border-zinc-800">
            {TABS.map(listed => (
              <button key={listed} type="button"
                aria-current={tab === listed ? 'page' : undefined} onClick={() => onOpenTab(listed)}
                className={`pb-2 border-b-2 text-sm font-medium capitalize transition-colors ${tab === listed ? 'border-violet-500 text-white' : 'border-transparent text-zinc-400 hover:text-zinc-200'}`}>
                {listed}
              </button>
            ))}
          </nav>
          <div ref={scrolledPage} className="flex-1 min-h-0 overflow-y-auto -mx-4 px-4 md:-mx-6 md:px-6">
            <div className="max-w-3xl mx-auto py-4 space-y-4">
              {tab === 'gallery' && (
                <Gallery ip={ip} reading={reading} library={library}
                  onEditShow={() => openToolWithFocus('show')}
                  onEditLook={look => editMusic(withLook(loadChoices(), look))}
                  onUseWithMusic={scene => {
                    const choices = loadChoices();
                    editMusic({ ...choices, ...withSource(choices, scene.name, scene.key) });
                  }}
                  onPaint={paintScene} />
              )}
              {tab === 'studio' && (
                <Studio ip={ip} reading={reading} library={library} tool={studioTool} openToolButton={openToolButton}
                  colorChoices={colorChoices} onOpenTool={onOpenTool} />
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
