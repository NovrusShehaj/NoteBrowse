import { describe, expect, it } from 'vitest';

import {
  ancestors,
  basename,
  dirname,
  extOf,
  isEditable,
  joinRel,
  resolveVaultHref,
  stemOf,
} from './paths';

describe('vault path helpers', () => {
  it('splits paths without inventing a leading slash', () => {
    expect(basename('a/b/c.md')).toBe('c.md');
    expect(basename('c.md')).toBe('c.md');
    expect(dirname('a/b/c.md')).toBe('a/b');
    expect(dirname('c.md')).toBe('');
  });

  it('joins relative to the vault root', () => {
    expect(joinRel('', 'a.md')).toBe('a.md');
    expect(joinRel('notes', 'a.md')).toBe('notes/a.md');
  });

  it('reads extensions case-insensitively and ignores dotfiles', () => {
    expect(extOf('A.MD')).toBe('md');
    expect(extOf('notes/.gitignore')).toBe('');
    expect(extOf('notes/archive.tar.gz')).toBe('gz');
    expect(stemOf('notes/plan.md')).toBe('plan');
    expect(stemOf('.gitignore')).toBe('.gitignore');
  });

  it('lists ancestors root first and excludes the path itself', () => {
    expect(ancestors('a/b/c.md')).toEqual(['a', 'a/b']);
    expect(ancestors('c.md')).toEqual([]);
  });

  it('resolves an in-vault link against the note that contains it', () => {
    expect(resolveVaultHref('notes/plan.md', './next.md')).toBe('notes/next.md');
    expect(resolveVaultHref('notes/plan.md', 'next.md')).toBe('notes/next.md');
    expect(resolveVaultHref('notes/deep/plan.md', '../next.md')).toBe('notes/next.md');
    expect(resolveVaultHref('plan.md', 'sub/next.md')).toBe('sub/next.md');
    // A leading slash means the vault root, not the note's folder.
    expect(resolveVaultHref('notes/deep/plan.md', '/index.md')).toBe('index.md');
    // Query strings and fragments are addressing within a note, not a new one.
    expect(resolveVaultHref('notes/plan.md', './next.md#section')).toBe('notes/next.md');
    expect(resolveVaultHref('notes/plan.md', './next.md?r=2')).toBe('notes/next.md');
  });

  it('refuses anything that is not a link to a file inside the vault', () => {
    for (const href of [
      'https://example.com/x',
      'HTTP://example.com/x',
      'javascript:alert(1)',
      'data:text/html,<script>',
      'mailto:a@b.c',
      '//example.com/x',
      '',
      '#section',
      '../../../etc/passwd',
      '/../escape.md',
    ]) {
      expect(resolveVaultHref('notes/plan.md', href), href).toBeNull();
    }
  });

  it('knows which files the editor can open', () => {
    expect(isEditable('a.md')).toBe(true);
    expect(isEditable('a.html')).toBe(true);
    expect(isEditable('_note.css')).toBe(true);
    expect(isEditable('image.png')).toBe(false);
  });
});
