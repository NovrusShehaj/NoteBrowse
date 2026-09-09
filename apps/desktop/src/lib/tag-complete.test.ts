import { describe, expect, it } from 'vitest';

import { tagContext } from './tag-complete';

describe('tagContext', () => {
  it('finds the query after a #', () => {
    expect(tagContext('see #pla')).toEqual({ from: 5, query: 'pla' });
    expect(tagContext('#')).toEqual({ from: 1, query: '' });
  });

  it('does not fire in the middle of a word or a wikilink', () => {
    expect(tagContext('foo#bar')).toBeNull();
    expect(tagContext('[[Note#Hea')).toBeNull();
    expect(tagContext('#tag more')).toBeNull();
  });
});
