import { beforeEach, describe, expect, it, vi } from 'vitest';

import { formatBinding, normalizeBinding, useCommands } from './commands';

describe('the command registry', () => {
  beforeEach(() => {
    useCommands.setState({ commands: {}, overrides: {} });
  });

  it('normalises bindings so the same keystroke is one binding', () => {
    expect(normalizeBinding('Mod+Shift+P')).toBe('mod+shift+p');
    expect(normalizeBinding('shift+mod+P')).toBe('mod+shift+p');
    expect(normalizeBinding('  MOD + p ')).toBe('mod+p');
  });

  it('reports conflicting bindings instead of silently shadowing one', () => {
    useCommands.getState().register([
      { id: 'a', title: 'A', category: 'Test', keys: 'Mod+K', run: () => {} },
      { id: 'b', title: 'B', category: 'Test', keys: 'mod+k', run: () => {} },
      { id: 'c', title: 'C', category: 'Test', keys: 'Mod+J', run: () => {} },
    ]);
    expect(useCommands.getState().conflicts()).toEqual([{ keys: 'mod+k', ids: ['a', 'b'] }]);
  });

  it('lets a user binding override the default', () => {
    useCommands
      .getState()
      .register([{ id: 'a', title: 'A', category: 'Test', keys: 'Mod+K', run: () => {} }]);
    useCommands.getState().setBinding('a', 'Mod+Shift+K');
    expect(useCommands.getState().bindingFor('a')).toBe('Mod+Shift+K');
    expect(useCommands.getState().conflicts()).toEqual([]);
  });

  it('does not run a command that is disabled', () => {
    const run = vi.fn();
    useCommands
      .getState()
      .register([{ id: 'a', title: 'A', category: 'Test', run, enabled: () => false }]);
    useCommands.getState().run('a');
    expect(run).not.toHaveBeenCalled();
  });

  it('unregisters cleanly, so a closed panel leaves no commands behind', () => {
    const dispose = useCommands
      .getState()
      .register([{ id: 'a', title: 'A', category: 'Test', run: () => {} }]);
    expect(Object.keys(useCommands.getState().commands)).toEqual(['a']);
    dispose();
    expect(Object.keys(useCommands.getState().commands)).toEqual([]);
  });

  it('formats bindings for the platform', () => {
    const formatted = formatBinding('Mod+Shift+P');
    expect(formatted === '⌘⇧P' || formatted === 'Ctrl+Shift+P').toBe(true);
  });
});
