import { describe, expect, it } from 'vitest';

import {
  backNav,
  canBack,
  canForward,
  currentNav,
  forwardNav,
  MAX_NAV_ENTRIES,
  navStack,
  pushNav,
} from './nav-stack';

describe('preview navigation stack', () => {
  it('starts at the note it was opened with, going nowhere', () => {
    const stack = navStack('a.md');
    expect(currentNav(stack)).toBe('a.md');
    expect(canBack(stack)).toBe(false);
    expect(canForward(stack)).toBe(false);
  });

  it('walks back and forward over what was visited', () => {
    let stack = pushNav(pushNav(navStack('a.md'), 'b.md'), 'c.md');
    expect(currentNav(stack)).toBe('c.md');

    stack = backNav(stack);
    expect(currentNav(stack)).toBe('b.md');
    expect(canForward(stack)).toBe(true);

    stack = forwardNav(stack);
    expect(currentNav(stack)).toBe('c.md');
    expect(canForward(stack)).toBe(false);
  });

  it('discards the forward entries when a new destination is chosen', () => {
    let stack = pushNav(pushNav(navStack('a.md'), 'b.md'), 'c.md');
    stack = backNav(stack);
    stack = pushNav(stack, 'd.md');
    expect(stack.entries).toEqual(['a.md', 'b.md', 'd.md']);
    expect(canForward(stack)).toBe(false);
  });

  it('does not record following a link back to the note already shown', () => {
    const stack = pushNav(navStack('a.md'), 'a.md');
    expect(stack.entries).toEqual(['a.md']);
  });

  it('refuses to move past either end', () => {
    const stack = navStack('a.md');
    expect(backNav(stack)).toBe(stack);
    expect(forwardNav(stack)).toBe(stack);
  });

  it('stays bounded when notes link to each other in a loop', () => {
    let stack = navStack('a.md');
    for (let i = 0; i < MAX_NAV_ENTRIES * 3; i++) {
      stack = pushNav(stack, i % 2 === 0 ? 'b.md' : 'a.md');
    }
    expect(stack.entries.length).toBe(MAX_NAV_ENTRIES);
    expect(stack.cursor).toBe(MAX_NAV_ENTRIES - 1);
  });
});
