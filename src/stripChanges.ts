import { invoke } from '@tauri-apps/api/core';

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

interface StripChangesState {
  /** Painted colors by position, counting from 0, that no read has confirmed yet. */
  unconfirmed: ReadonlyMap<number, Brush>;
  /** The newest choice that no read has confirmed yet. It blocks painting. */
  unconfirmedMotion: MotionChoice | null;
  /** Whether changes are being sent or waiting. A read from this time can be outdated. */
  busy: boolean;
  changeError: string;
  /** Blocks painting after a failure, until the strip has been read again. */
  readNeeded: boolean;
}

/** Sends the changes to one strip. Lives outside the components, so that leaving a view loses nothing. */
class StripChanges {
  private sentStrokes = new Map<number, Brush>();
  private waitingStrokes = new Map<number, Brush>();
  private sentMotion: MotionChoice | null = null;
  private waitingMotion: MotionChoice | null = null;
  private sendingChanges = false;
  private waitingBrightness: number | null = null;
  private brightnessRequests: Promise<void> | null = null;
  private wholeStripRequestCount = 0;
  private changeError = '';
  private readNeeded = false;
  /** For the next motion after a still design. */
  lastSpeed = 5;
  private listeners = new Set<(state: StripChangesState) => void>();

  constructor(private ip: string | null) {}

  getState(): StripChangesState {
    return {
      unconfirmed: new Map([...this.sentStrokes, ...this.waitingStrokes]),
      unconfirmedMotion: this.waitingMotion ?? this.sentMotion,
      busy: this.sendingChanges || this.brightnessRequests !== null || this.wholeStripRequestCount > 0,
      changeError: this.changeError,
      readNeeded: this.readNeeded,
    };
  }

  subscribe(listener: (state: StripChangesState) => void) {
    this.listeners.add(listener);
    listener(this.getState());
    return () => { this.listeners.delete(listener); };
  }

  paint(positions: number[], brush: Brush) {
    if (this.readNeeded || this.waitingMotion || this.sentMotion) return;
    this.changeError = '';
    for (const position of positions) this.waitingStrokes.set(position, brush);
    if (!this.sendingChanges) this.sendChanges();
    this.publish();
  }

  /** Waits for the strokes painted before it and replaces a choice that is still waiting. */
  chooseMotion(choice: MotionChoice) {
    this.changeError = '';
    this.lastSpeed = choice.speed;
    this.waitingMotion = choice;
    if (!this.sendingChanges) this.sendChanges();
    this.publish();
  }

  setBrightness(brightness: number) {
    this.waitingBrightness = brightness;
    this.brightnessRequests ??= this.sendBrightness();
    this.publish();
  }

  /** For changes that replace every painted segment. */
  async sendWholeStripChange(command: string, request: Record<string, unknown>) {
    this.wholeStripRequestCount += 1;
    this.dropWaitingChanges();
    try {
      // Setting the brightness turns the strip on, so it must not follow a power off
      if (command === 'device_power') await this.brightnessRequests;
      await invoke(command, { req: { ...request, ip: this.ip } });
    } finally {
      this.wholeStripRequestCount -= 1;
      this.publish();
    }
  }

  dropWaitingChanges() {
    this.waitingStrokes = new Map();
    this.waitingMotion = null;
    this.changeError = '';
    this.publish();
  }

  /** Call it after a read that did not overlap with any change. */
  confirmRead() {
    this.sentStrokes = new Map();
    this.sentMotion = null;
    this.readNeeded = false;
    this.publish();
  }

  private async sendChanges() {
    this.sendingChanges = true;
    let action = '';
    try {
      while (this.waitingStrokes.size > 0 || this.waitingMotion) {
        // A waiting motion blocks painting, so every waiting stroke is older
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
      this.changeError = `${action} failed: ${error}`;
      this.readNeeded = true;
    }
    this.sendingChanges = false;
    this.publish();
  }

  private async sendBrightness() {
    while (this.waitingBrightness !== null) {
      const value = this.waitingBrightness;
      this.waitingBrightness = null;
      try {
        await invoke('device_brightness', { req: { value, ip: this.ip } });
      } catch (error) {
        console.error('Failed to set the brightness:', error);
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
