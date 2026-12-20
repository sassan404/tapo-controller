import { invoke } from '@tauri-apps/api/core';
import type { SceneDescription } from './components/SceneExplanation';

/** Not scaled by the strip's overall brightness. */
export interface Brush {
  hue: number;
  saturation: number;
  /** 0 turns segments off. */
  brightness: number;
}

export interface MotionChoice {
  /** 'none' stills the design. */
  motion: string;
  /** 1 (slow) to 10 (fast) */
  speed: number;
}

const MAXIMUM_UNDO_STEPS = 50;
const SURPRISE_KEY = 'surprise';

/** The changes that replace every painted segment, as their error messages name them. */
const WHOLE_STRIP_ACTIONS = {
  device_power: 'Switching the power',
  device_color: 'Changing the color',
  device_temperature: 'Changing the white',
  start_painting: 'Starting to paint',
  start_scene: 'Starting the scene',
};

function isSameColor(first: Brush, second: Brush) {
  if (first.brightness === 0 || second.brightness === 0) return first.brightness === second.brightness;
  return first.hue % 360 === second.hue % 360 && first.saturation === second.saturation
    && first.brightness === second.brightness;
}

/** The parts of a read that matter for the changes. */
interface StripRead {
  design: Brush[] | null;
  effect_id: string | null;
  segment_count: number;
  save_problem: string | null;
}

interface StripChangesState {
  /** Painted colors by position, counting from 0, that no read has confirmed yet. */
  unconfirmed: ReadonlyMap<number, Brush>;
  /** The newest choice that no read has confirmed yet. */
  unconfirmedMotion: MotionChoice | null;
  /** The key of the newest scene that no read has confirmed yet. */
  unconfirmedScene: string | null;
  /** From the last read, as is `hasSegments`. */
  runningEffectId: string | null;
  /** Null before the first read. */
  hasSegments: boolean | null;
  /** Whether changes are being sent or waiting. A read from this time can be outdated. */
  busy: boolean;
  changeError: string;
  /** Blocks painting after a failure, until the strip has been read again. */
  readNeeded: boolean;
  canUndo: boolean;
  /** Whether the last read came after every change, so that it shows what the strip does now. */
  isReadCurrent: boolean;
  /** Why the last read cannot be saved as a scene, or null when it can. */
  saveProblem: string | null;
  /** What the last surprise started from this app looks like. */
  surpriseDescription: SceneDescription | null;
}

/** Sends the changes to one strip. Lives outside the components, so that leaving a view loses nothing. */
class StripChanges {
  private sentStrokes = new Map<number, Brush>();
  private waitingStrokes = new Map<number, Brush>();
  private sentMotion: MotionChoice | null = null;
  private waitingMotion: MotionChoice | null = null;
  private sentScene: string | null = null;
  private waitingScene: string | null = null;
  private waitingSceneChoices: Record<string, unknown> = {};
  private sendingScenes = false;
  private runningEffectId: string | null = null;
  private hasSegments: boolean | null = null;
  private sendingChanges = false;
  private waitingBrightness: number | null = null;
  private brightnessRequests: Promise<void> | null = null;
  private wholeStripRequestCount = 0;
  private changeError = '';
  private readNeeded = false;
  private changedSinceRead = true;
  private saveProblem: string | null = null;
  private surpriseDescription: SceneDescription | null = null;
  /** The design of the last read, or null when it is unknown or no longer applies. */
  private readDesign: Brush[] | null = null;
  /** The colors that each stroke replaced, by position. The newest stroke comes last. */
  private undoSteps: ReadonlyMap<number, Brush>[] = [];
  /** For the next motion after a still design. */
  lastSpeed = 5;
  private listeners = new Set<(state: StripChangesState) => void>();

  constructor(private ip: string | null) {}

  getState(): StripChangesState {
    return {
      unconfirmed: new Map([...this.sentStrokes, ...this.waitingStrokes]),
      unconfirmedMotion: this.waitingMotion ?? this.sentMotion,
      unconfirmedScene: this.waitingScene ?? this.sentScene,
      runningEffectId: this.runningEffectId,
      hasSegments: this.hasSegments,
      busy: this.sendingChanges || this.sendingScenes || this.brightnessRequests !== null || this.wholeStripRequestCount > 0,
      changeError: this.changeError,
      readNeeded: this.readNeeded,
      canUndo: this.undoSteps.length > 0,
      isReadCurrent: !this.changedSinceRead && !this.sendingChanges && !this.sendingScenes && this.wholeStripRequestCount === 0,
      saveProblem: this.saveProblem,
      surpriseDescription: this.surpriseDescription,
    };
  }

  subscribe(listener: (state: StripChangesState) => void) {
    this.listeners.add(listener);
    listener(this.getState());
    return () => { this.listeners.delete(listener); };
  }

  paint(positions: number[], brush: Brush) {
    if (this.readNeeded) return;
    const colorsBefore = this.expectedDesign();
    if (colorsBefore && positions.some(position => !isSameColor(colorsBefore[position], brush))) {
      const undoStep = new Map(positions.map(position => [position, colorsBefore[position]]));
      this.undoSteps = [...this.undoSteps, undoStep].slice(-MAXIMUM_UNDO_STEPS);
    }
    this.queueStrokes(new Map(positions.map(position => [position, brush])));
  }

  /** Paints back the colors from before the last stroke. */
  undo() {
    const undoStep = this.undoSteps.pop();
    if (undoStep) this.queueStrokes(undoStep);
  }

  /** Replaces a choice that is still waiting. */
  chooseMotion(choice: MotionChoice) {
    this.changeError = '';
    this.changedSinceRead = true;
    this.lastSpeed = choice.speed;
    this.waitingMotion = choice;
    if (!this.sendingChanges) this.sendChanges();
    this.publish();
  }

  /** Replaces a scene that is still waiting. `choices` holds the options of a scene of the app, or of a surprise. */
  startScene(key: string, choices: Record<string, unknown> = {}) {
    this.dropWaitingChanges();
    this.changedSinceRead = true;
    this.waitingScene = key;
    this.waitingSceneChoices = choices;
    if (!this.sendingScenes) this.sendScenes();
    this.publish();
  }

  setBrightness(brightness: number) {
    this.changeError = '';
    this.waitingBrightness = brightness;
    this.brightnessRequests ??= this.sendBrightness();
    this.publish();
  }

  /** For changes that replace every painted segment. Returns whether the change worked. */
  async sendWholeStripChange(
    command: keyof typeof WHOLE_STRIP_ACTIONS,
    request: Record<string, unknown>,
    onReply?: (reply: unknown) => void,
  ) {
    this.wholeStripRequestCount += 1;
    this.changedSinceRead = true;
    this.readDesign = null;
    this.dropWaitingChanges();
    try {
      // Setting the brightness turns the strip on, so it must not follow a power off
      if (command === 'device_power') await this.brightnessRequests;
      const reply = await invoke(command, { req: { ...request, ip: this.ip } });
      onReply?.(reply);
      return true;
    } catch (error) {
      this.reportFailure(WHOLE_STRIP_ACTIONS[command], error);
      return false;
    } finally {
      this.wholeStripRequestCount -= 1;
      this.publish();
    }
  }

  dropWaitingChanges() {
    this.waitingStrokes = new Map();
    this.waitingMotion = null;
    this.waitingScene = null;
    this.undoSteps = [];
    this.changeError = '';
    this.publish();
  }

  /** Call it after a read that did not overlap with any change. */
  confirmRead({ design, effect_id: effectId, segment_count: segmentCount, save_problem: saveProblem }: StripRead) {
    const expectedDesign = this.expectedDesign();
    const isExpected = design && expectedDesign && design.length === expectedDesign.length
      && design.every((color, position) => isSameColor(color, expectedDesign[position]));
    if (!isExpected) this.undoSteps = [];
    this.readDesign = design;
    this.sentStrokes = new Map();
    this.sentMotion = null;
    this.sentScene = null;
    this.runningEffectId = effectId;
    this.hasSegments = segmentCount > 1;
    this.readNeeded = false;
    this.changedSinceRead = false;
    this.saveProblem = saveProblem;
    this.publish();
  }

  /** The last read design with the unconfirmed strokes on top. */
  private expectedDesign() {
    const { unconfirmed } = this.getState();
    return this.readDesign?.map((color, position) => unconfirmed.get(position) ?? color);
  }

  private queueStrokes(strokes: ReadonlyMap<number, Brush>) {
    this.changeError = '';
    this.changedSinceRead = true;
    for (const [position, brush] of strokes) this.waitingStrokes.set(position, brush);
    if (!this.sendingChanges) this.sendChanges();
    this.publish();
  }

  private reportFailure(action: string, error: unknown) {
    this.undoSteps = [];
    this.changeError = `${action} failed: ${error}`;
  }

  private async sendChanges() {
    this.sendingChanges = true;
    let action = '';
    try {
      while (this.waitingStrokes.size > 0 || this.waitingMotion) {
        // Painting keeps the motion and a motion change keeps the colors, so their order does not matter
        if (this.waitingStrokes.size > 0) {
          action = 'Painting';
          const strokes = this.waitingStrokes;
          this.waitingStrokes = new Map();
          this.sentStrokes = new Map([...this.sentStrokes, ...strokes]);
          const segments = [...strokes].map(([position, brush]) => ({ position, ...brush }));
          await invoke('paint_segments', { req: { segments, ip: this.ip } });
        } else {
          action = 'Changing the motion';
          this.sentMotion = this.waitingMotion;
          this.waitingMotion = null;
          await invoke('set_motion', { req: { ...this.sentMotion, ip: this.ip } });
        }
      }
    } catch (error) {
      this.sentStrokes = new Map();
      this.waitingStrokes = new Map();
      this.sentMotion = null;
      this.waitingMotion = null;
      this.reportFailure(action, error);
      this.readNeeded = true;
    }
    this.sendingChanges = false;
    this.publish();
  }

  private async sendScenes() {
    this.sendingScenes = true;
    while (this.waitingScene) {
      this.sentScene = this.waitingScene;
      // A new surprise is unknown until the strip has it
      if (this.sentScene === SURPRISE_KEY) this.surpriseDescription = null;
      // Also clears the waiting scene
      const started = await this.sendWholeStripChange('start_scene', { ...this.waitingSceneChoices, key: this.sentScene }, reply => {
        const { description } = reply as { description: SceneDescription | null };
        if (description) this.surpriseDescription = description;
      });
      if (!started) this.sentScene = null;
    }
    this.sendingScenes = false;
    this.publish();
  }

  private async sendBrightness() {
    while (this.waitingBrightness !== null) {
      const value = this.waitingBrightness;
      this.waitingBrightness = null;
      try {
        await invoke('device_brightness', { req: { value, ip: this.ip } });
      } catch (error) {
        this.reportFailure('Changing the brightness', error);
        this.publish();
      }
    }
    this.brightnessRequests = null;
    this.publish();
  }

  private publish() {
    const state = this.getState();
    this.listeners.forEach(listener => listener(state));
  }
}

const changesByIp = new Map<string | null, StripChanges>();

export function getStripChanges(ip: string | null): StripChanges {
  const changes = changesByIp.get(ip) ?? new StripChanges(ip);
  changesByIp.set(ip, changes);
  return changes;
}
