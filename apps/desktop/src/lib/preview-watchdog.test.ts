import { describe, expect, it } from 'vitest';

import { HEARTBEAT_TIMEOUT_MS, isUnresponsive, scriptsCanRun } from './preview-watchdog';

describe('scriptsCanRun', () => {
  it('is false for the default trust level', () => {
    expect(scriptsCanRun('static')).toBe(false);
    expect(scriptsCanRun('scripts')).toBe(true);
    expect(scriptsCanRun('scripts_and_network')).toBe(true);
  });
});

describe('isUnresponsive', () => {
  const base = { trust: 'scripts' as const, startedAt: 0, lastSignalAt: 1000, now: 1000 };

  it('stays quiet while the beats keep arriving', () => {
    expect(isUnresponsive({ ...base, now: 1000 + HEARTBEAT_TIMEOUT_MS - 1 })).toBe(false);
  });

  it('fires once the beats stop for longer than the timeout', () => {
    expect(isUnresponsive({ ...base, now: 1000 + HEARTBEAT_TIMEOUT_MS })).toBe(true);
  });

  it('measures a frame that never reported from when it started loading', () => {
    expect(isUnresponsive({ ...base, lastSignalAt: null, startedAt: 500, now: 500 + 1 })).toBe(
      false,
    );
    expect(
      isUnresponsive({
        ...base,
        lastSignalAt: null,
        startedAt: 500,
        now: 500 + HEARTBEAT_TIMEOUT_MS,
      }),
    ).toBe(true);
  });

  it('never fires for a note that cannot run scripts in the first place', () => {
    expect(isUnresponsive({ ...base, trust: 'static', lastSignalAt: null, now: 10_000_000 })).toBe(
      false,
    );
  });
});
