/**
 * Telling a busy note from a wedged one.
 *
 * The preview shim posts a heartbeat on a timer. A note whose script is in a
 * tight loop never yields, so the beats stop — and because the frame is
 * cross-origin and sandboxed, that silence is the only signal the host gets.
 * Nothing here can reach into the frame; the host's only remedy is to destroy
 * it, which is what the Stop control does.
 */
import type { TrustLevel } from '@notebrowse/shared-types';

/** The shim's own interval. Kept here so the timeout below is readable. */
export const HEARTBEAT_INTERVAL_MS = 2000;

/** Three missed beats. Long enough that a slow first paint is not "wedged". */
export const HEARTBEAT_TIMEOUT_MS = 6000;

export function scriptsCanRun(trust: TrustLevel): boolean {
  return trust === 'scripts' || trust === 'scripts_and_network';
}

export interface WatchdogInput {
  trust: TrustLevel;
  /** When the current frame began loading. */
  startedAt: number;
  /** The last `nb:ready` or `nb:heartbeat`, or null if none has arrived. */
  lastSignalAt: number | null;
  now: number;
}

/**
 * True when a script-capable frame has gone quiet for longer than the timeout.
 *
 * A frame that has never reported is measured from when it started loading: a
 * note that wedges before the shim runs would otherwise look like one that is
 * merely still loading, forever.
 */
export function isUnresponsive(input: WatchdogInput): boolean {
  if (!scriptsCanRun(input.trust)) return false;
  const since = input.lastSignalAt ?? input.startedAt;
  return input.now - since >= HEARTBEAT_TIMEOUT_MS;
}
