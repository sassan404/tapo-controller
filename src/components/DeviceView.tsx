import { ReactNode, useEffect, useRef } from 'react';
import { ChevronLeft } from 'lucide-react';
import { MusicTab } from '../music/MusicTab';
import { ShowPlayer } from '../music/ShowPlayer';
import { useStripReading } from '../stripReading';
import type { EditChoices } from '../useEditChoices';
import { usePanelLayout } from '../usePanelLayout';
import { useSceneLibrary } from '../useSceneLibrary';
import { EditTab } from './EditTab';
import { NowPanel } from './NowPanel';
import { Scenes } from './Scenes';
import { TitleBar } from './TitleBar';

const TABS = ['edit', 'scenes', 'music', 'show'] as const;
export type DeviceTab = typeof TABS[number];

/**
 * The open strip: the panel, and one tab under or beside it. The elements are the same in every
 * layout and only their classes change, so that resizing the window restarts nothing.
 * Render it with the strip's ip as key.
 */
export function DeviceView({ ip, nickname, isOn, initialBrightness, tab, editChoices, connectionProblem, reconnectButton,
  onOpenTab, onShowDevices, onPower, onPowerRead, onLoginRefused }: {
  ip: string;
  nickname: string;
  isOn: boolean;
  initialBrightness: number;
  tab: DeviceTab;
  editChoices: EditChoices;
  connectionProblem: ReactNode;
  reconnectButton: ReactNode;
  onOpenTab: (tab: DeviceTab) => void;
  onShowDevices: () => void;
  onPower: () => void;
  onPowerRead: (isOn: boolean) => void;
  onLoginRefused: () => void;
}) {
  const reading = useStripReading(ip, { initialBrightness, onPowerRead, onLoginRefused });
  const library = useSceneLibrary(ip);
  const layout = usePanelLayout();
  const tabButtons = useRef<Partial<Record<DeviceTab, HTMLButtonElement | null>>>({});
  const isSide = layout === 'side';
  const isLost = reading.condition !== null && reading.condition.kind !== 'off';

  const { own_color: ownColor } = reading;
  useEffect(() => {
    if (ownColor) editChoices.startFromStrip(ownColor[0], ownColor[1]);
  }, [ownColor === null]);

  /** From the panel. The focus shows which tab it opened. */
  const openTabWithFocus = (opened: DeviceTab) => {
    onOpenTab(opened);
    tabButtons.current[opened]?.focus();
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
              <span className="flex-1 truncate font-medium">{nickname}</span>
              {reconnectButton}
            </div>
            {connectionProblem}
            <NowPanel ip={ip} reading={reading} library={library} layout={layout} isOn={isOn}
              onPower={onPower} onOpenTab={openTabWithFocus} />
          </div>
        </div>

        <div className={`flex-1 min-w-0 min-h-0 flex flex-col px-4 md:px-6 ${isSide ? 'pt-4' : 'pt-3'}`}>
          <nav aria-label="Tabs" className="w-full max-w-3xl mx-auto shrink-0 flex gap-6 overflow-x-auto border-b border-zinc-800">
            {TABS.map(listed => (
              <button key={listed} ref={button => { tabButtons.current[listed] = button; }} type="button"
                aria-current={tab === listed ? 'page' : undefined} onClick={() => onOpenTab(listed)}
                className={`pb-2 border-b-2 text-sm font-medium capitalize transition-colors ${tab === listed ? 'border-violet-500 text-white' : 'border-transparent text-zinc-400 hover:text-zinc-200'}`}>
                {listed}
              </button>
            ))}
          </nav>
          <div className="flex-1 min-h-0 overflow-y-auto -mx-4 px-4 md:-mx-6 md:px-6">
            <div className="max-w-3xl mx-auto py-4 space-y-4">
              {tab === 'edit' && <EditTab reading={reading} choices={editChoices} />}
              {tab === 'scenes' && <Scenes reading={reading} library={library} />}
              {tab === 'music' && <MusicTab ip={ip} savedScenes={library.savedScenes} />}
              {tab === 'show' && <ShowPlayer ip={ip} />}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
