import { describe, expect, it } from 'vitest';

import { NbError, describeError, toNbError } from './error';

describe('host errors', () => {
  it('keeps the code and detail the host sent', () => {
    const error = toNbError({
      code: 'conflict',
      message: 'a.md changed on disk since it was loaded.',
      detail: { expectedHash: 'aaa', actualHash: 'bbb' },
    });
    expect(error).toBeInstanceOf(NbError);
    expect(error.code).toBe('conflict');
    expect(error.isConflict).toBe(true);
    expect(error.detail).toEqual({ expectedHash: 'aaa', actualHash: 'bbb' });
  });

  it('does not dress up a UI bug as a host refusal', () => {
    const error = toNbError(new TypeError('x is not a function'));
    expect(error.code).toBe('unexpected');
    expect(error.isConflict).toBe(false);
    expect(describeError(error)).toBe('x is not a function');
  });

  it('survives being handed something that is not an error at all', () => {
    expect(toNbError('boom').message).toBe('boom');
    expect(toNbError(undefined).code).toBe('unexpected');
  });
});
