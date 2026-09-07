/**
 * Back and forward for the preview.
 *
 * Following a link inside the preview does not change which note is open in the
 * editor, so the preview needs its own history — otherwise a link is either
 * dead or it silently retargets the editor, and neither is what a reader means
 * by clicking a link.
 *
 * Plain values rather than a hook so the rules (a new destination discards the
 * forward entries, revisiting the same note is not a new entry) are testable on
 * their own.
 */
export interface NavStack {
  entries: string[];
  cursor: number;
}

/** Deep enough to be useful, bounded so a link loop cannot grow it forever. */
export const MAX_NAV_ENTRIES = 50;

export function navStack(path: string): NavStack {
  return { entries: [path], cursor: 0 };
}

export function currentNav(stack: NavStack): string {
  return stack.entries[stack.cursor] ?? stack.entries[0] ?? '';
}

export function canBack(stack: NavStack): boolean {
  return stack.cursor > 0;
}

export function canForward(stack: NavStack): boolean {
  return stack.cursor < stack.entries.length - 1;
}

export function backNav(stack: NavStack): NavStack {
  return canBack(stack) ? { ...stack, cursor: stack.cursor - 1 } : stack;
}

export function forwardNav(stack: NavStack): NavStack {
  return canForward(stack) ? { ...stack, cursor: stack.cursor + 1 } : stack;
}

/** Go to `path`, discarding anything that was ahead of the cursor. */
export function pushNav(stack: NavStack, path: string): NavStack {
  if (currentNav(stack) === path) return stack;
  const kept = stack.entries.slice(0, stack.cursor + 1);
  const entries = [...kept, path].slice(-MAX_NAV_ENTRIES);
  return { entries, cursor: entries.length - 1 };
}
