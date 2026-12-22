/** Echo and vibration, which Music and Play share. As light_touch.rs reads it. */
export interface LightTouch {
  /** How long an earlier color stays: 0 is no echo, 100 the longest. */
  echo: number;
  /** How far the colors tremble, from 0 to 100. */
  tremble: number;
  /** In tenths of a round per second, from 5 to 25. */
  tremble_speed: number;
  /** 0 pale, 50 as picked, 100 as strong as possible. */
  vividness: number;
}

export const DEFAULT_TOUCH: LightTouch = { echo: 0, tremble: 0, tremble_speed: 12, vividness: 50 };

function limited(value: unknown, lowest: number, highest: number, fallback: number) {
  return typeof value === 'number' && Number.isFinite(value) ? Math.min(highest, Math.max(lowest, Math.round(value))) : fallback;
}

export function correctedTouch(value: unknown): LightTouch {
  const fields = (typeof value === 'object' && value !== null ? value : {}) as Record<string, unknown>;
  return {
    echo: limited(fields.echo, 0, 100, DEFAULT_TOUCH.echo),
    tremble: limited(fields.tremble, 0, 100, DEFAULT_TOUCH.tremble),
    tremble_speed: limited(fields.tremble_speed, 5, 25, DEFAULT_TOUCH.tremble_speed),
    vividness: limited(fields.vividness, 0, 100, DEFAULT_TOUCH.vividness),
  };
}
