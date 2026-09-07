import { describe, expect, it } from 'vitest';

import { plannedNoteFor } from './links';

describe('plannedNoteFor', () => {
  it('puts the new note beside the note that linked to it', () => {
    expect(plannedNoteFor('notes/plan.md', 'Roadmap')).toEqual({
      dir: 'notes',
      stem: 'Roadmap',
      kind: 'markdown',
    });
    expect(plannedNoteFor('plan.md', 'Roadmap')).toEqual({
      dir: '',
      stem: 'Roadmap',
      kind: 'markdown',
    });
  });

  it('follows a target that names a folder of its own', () => {
    expect(plannedNoteFor('notes/plan.md', 'archive/Old')).toEqual({
      dir: 'notes/archive',
      stem: 'Old',
      kind: 'markdown',
    });
    expect(plannedNoteFor('notes/deep/plan.md', '../Sibling')).toEqual({
      dir: 'notes',
      stem: 'Sibling',
      kind: 'markdown',
    });
  });

  it('ignores the alias and heading parts of a wikilink', () => {
    expect(plannedNoteFor('plan.md', 'Roadmap|the roadmap')).toEqual({
      dir: '',
      stem: 'Roadmap',
      kind: 'markdown',
    });
    expect(plannedNoteFor('plan.md', 'Roadmap#Q3')).toEqual({
      dir: '',
      stem: 'Roadmap',
      kind: 'markdown',
    });
  });

  it('keeps an extension the author chose', () => {
    expect(plannedNoteFor('plan.md', './page.html')?.kind).toBe('html');
    expect(plannedNoteFor('plan.md', './page.HTM')?.kind).toBe('html');
    expect(plannedNoteFor('plan.md', './notes.md')).toEqual({
      dir: '',
      stem: 'notes',
      kind: 'markdown',
    });
  });

  it('refuses targets that name nothing creatable', () => {
    for (const target of [
      'https://example.com',
      'mailto:a@b.c',
      '#heading',
      '',
      '   ',
      '|alias-only',
      '../../../outside',
    ]) {
      expect(plannedNoteFor('notes/plan.md', target), target).toBeNull();
    }
  });
});
