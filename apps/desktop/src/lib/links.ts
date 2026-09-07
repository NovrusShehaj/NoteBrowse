/**
 * Turning a link that points at nothing into the note it was reaching for.
 *
 * The host's resolver tries, in order, the target joined to the linking note's
 * folder, that same path with `.md` appended, the bare target, and the target
 * with `.md`. Creating the note at the *first* of those is what makes the link
 * resolve, so that is what this plans: a new note beside the note that linked
 * to it, which is also where an author would have put it.
 */
import type { NewNoteKind } from '@notebrowse/shared-types';

import { dirname, resolveVaultHref, stemOf } from './paths';

export interface PlannedNote {
  /** Vault-relative folder to create the note in; `''` is the vault root. */
  dir: string;
  /** Filename without extension. */
  stem: string;
  kind: NewNoteKind;
}

/**
 * Where the note for `targetRaw`, written in `fromPath`, should be created —
 * or null when the target names no file that could be created (an external
 * link, a bare fragment, a path climbing out of the vault).
 */
export function plannedNoteFor(fromPath: string, targetRaw: string): PlannedNote | null {
  // A wikilink may carry an alias or a heading; neither is part of the target.
  const target = targetRaw.split('|')[0]?.split('#')[0]?.trim() ?? '';
  if (target === '') return null;

  const resolved = resolveVaultHref(fromPath, target);
  if (resolved === null) return null;

  const dir = dirname(resolved);
  const stem = stemOf(resolved);
  if (stem === '' || stem === '.' || stem === '..') return null;

  // An explicit extension is the author's choice; anything else becomes
  // Markdown, which is the extension the resolver implies.
  const explicit = resolved.slice(stem.length + dir.length + (dir === '' ? 0 : 1)).toLowerCase();
  const kind: NewNoteKind = explicit === '.html' || explicit === '.htm' ? 'html' : 'markdown';
  return { dir, stem, kind };
}
