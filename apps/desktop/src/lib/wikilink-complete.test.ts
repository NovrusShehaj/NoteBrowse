import { CompletionContext } from '@codemirror/autocomplete';
import { EditorState } from '@codemirror/state';
import type { QuickOpenHit } from '@notebrowse/shared-types';
import { describe, expect, it, vi } from 'vitest';

import { wikilinkCompletionSource, wikilinkContext, wikilinkInsertion } from './wikilink-complete';

function hit(path: string, title = ''): QuickOpenHit {
  return { path, title, kind: 'markdown', score: 1, positions: [] };
}

/** Run the source at the end of `doc`, which is where the cursor would be. */
async function complete(doc: string, hits: QuickOpenHit[] = [hit('notes/plan.md', 'Plan')]) {
  const suggest = vi.fn(async () => hits);
  const source = wikilinkCompletionSource(suggest);
  const state = EditorState.create({ doc });
  const result = await source(new CompletionContext(state, doc.length, false));
  return { result, suggest };
}

describe('wikilinkContext', () => {
  it('finds the query inside an open [[', () => {
    expect(wikilinkContext('see [[pla')).toEqual({ from: 6, query: 'pla' });
    expect(wikilinkContext('[[')).toEqual({ from: 2, query: '' });
  });

  it('offsets by the position the text started at', () => {
    expect(wikilinkContext('[[pl', 100)).toEqual({ from: 102, query: 'pl' });
  });

  it('does not fire where a wikilink cannot be', () => {
    expect(wikilinkContext('no brackets here')).toBeNull();
    // Already closed.
    expect(wikilinkContext('[[plan]] and then ')).toBeNull();
    // A wikilink does not span lines.
    expect(wikilinkContext('[[plan\nnext')).toBeNull();
    // Past the alias or heading separator the target is settled.
    expect(wikilinkContext('[[plan|Al')).toBeNull();
    expect(wikilinkContext('[[plan#Hea')).toBeNull();
  });
});

describe('wikilinkInsertion', () => {
  it('inserts the path as an author writes it, without the extension', () => {
    expect(wikilinkInsertion(hit('notes/plan.md'))).toBe('notes/plan');
    expect(wikilinkInsertion(hit('page.HTML'))).toBe('page');
    expect(wikilinkInsertion(hit('data.json'))).toBe('data.json');
  });
});

describe('wikilinkCompletionSource', () => {
  it('completes from just after the brackets to the cursor', async () => {
    const { result, suggest } = await complete('see [[pla');
    expect(suggest).toHaveBeenCalledWith('pla');
    expect(result?.from).toBe(6);
    expect(result?.to).toBe(9);
    expect(result?.options.map((o) => o.label)).toEqual(['notes/plan']);
    expect(result?.options[0]?.detail).toBe('Plan');
  });

  it('offers the whole vault the moment [[ is typed', async () => {
    const { result, suggest } = await complete('[[');
    expect(suggest).toHaveBeenCalledWith('');
    expect(result?.from).toBe(2);
  });

  it('stays out of the way when there is no wikilink to complete', async () => {
    const { result, suggest } = await complete('just prose');
    expect(result).toBeNull();
    expect(suggest).not.toHaveBeenCalled();
  });

  it('returns nothing rather than throwing when the index is unavailable', async () => {
    const source = wikilinkCompletionSource(() => Promise.reject(new Error('no index')));
    const state = EditorState.create({ doc: '[[pl' });
    await expect(source(new CompletionContext(state, 4, false))).resolves.toBeNull();
  });

  it('offers nothing when the vault has no matching note', async () => {
    const { result } = await complete('[[zzz', []);
    expect(result).toBeNull();
  });
});
