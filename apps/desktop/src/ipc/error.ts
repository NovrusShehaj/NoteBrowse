import type { CommandError } from '@notebrowse/shared-types';

/**
 * A refusal from the Rust host.
 *
 * Every command rejects with `{ code, message, detail }`. `code` is stable and
 * safe to branch on; `message` is written for the user. Anything else that
 * reaches the catch block is a bug in the UI, and is reported as such rather
 * than dressed up as a host error.
 */
export class NbError extends Error {
  readonly code: string;
  readonly detail: unknown;

  constructor(error: CommandError) {
    super(error.message);
    this.name = 'NbError';
    this.code = error.code;
    this.detail = error.detail;
  }

  /** True when the file changed on disk since the editor last read it. */
  get isConflict(): boolean {
    return this.code === 'conflict';
  }
}

function isCommandError(value: unknown): value is CommandError {
  return (
    typeof value === 'object' &&
    value !== null &&
    typeof (value as { code?: unknown }).code === 'string' &&
    typeof (value as { message?: unknown }).message === 'string'
  );
}

export function toNbError(value: unknown): NbError {
  if (value instanceof NbError) return value;
  if (isCommandError(value)) return new NbError(value);
  if (value instanceof Error) {
    return new NbError({ code: 'unexpected', message: value.message });
  }
  return new NbError({ code: 'unexpected', message: String(value) });
}

/** A short sentence for a toast, without the code. */
export function describeError(value: unknown): string {
  return toNbError(value).message;
}
