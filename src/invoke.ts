import { invoke as invokeCommand } from '@tauri-apps/api/core';
import { warn } from '@tauri-apps/plugin-log';

/**
 * Invokes a Tauri command and logs every failure with the command's name.
 * The log keeps the failure in the history, so it can be read after the fact.
 */
export async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invokeCommand<T>(command, args);
  } catch (error) {
    warn(`${command} failed: ${String(error)}`).catch(() => {});
    throw error;
  }
}
