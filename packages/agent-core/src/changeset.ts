/**
 * Change sets, as seen from TypeScript.
 *
 * The types themselves are generated from the Rust definitions in
 * `nb-core::changeset`, so there is exactly one shape and it is the one the
 * privileged code validates against. What lives here is the small amount of
 * reasoning the UI and the runner need to do *before* handing a proposal to
 * Rust: which paths does it touch, is it empty, how do we describe it.
 *
 * Nothing here writes anything. `validate` and `apply` are host commands.
 */
import type { ChangeOp, ChangeSet, Edit, FileVersion, Hunk } from '@notebrowse/shared-types';

export type { ChangeOp, ChangeSet, Edit, FileVersion, Hunk };

/** Mirrors `nb_core::changeset::MAX_OPS`; kept in sync by a test. */
export const MAX_OPS = 200;

/**
 * Every vault-relative path an operation touches.
 *
 * A rename touches both ends: the source disappears and the destination
 * appears, and the policy engine must see both or a rename could move a file
 * *into* a protected folder without asking.
 */
export function pathsOfOp(op: ChangeOp): string[] {
  switch (op.op) {
    case 'create':
      return [op.path];
    case 'edit':
      return [op.path];
    case 'rename':
      return [op.from, op.to];
    case 'mkdir':
      return [op.path];
    default:
      return exhaustive(op);
  }
}

/** Every path a change set touches, de-duplicated, in first-seen order. */
export function pathsOf(changeSet: ChangeSet): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const op of changeSet.ops) {
    for (const path of pathsOfOp(op)) {
      if (!seen.has(path)) {
        seen.add(path);
        out.push(path);
      }
    }
  }
  return out;
}

/** A short label for a tool card or a review header. */
export function describeOp(op: ChangeOp): string {
  switch (op.op) {
    case 'create':
      return `Create ${op.path}`;
    case 'edit':
      return op.edit.mode === 'full'
        ? `Rewrite ${op.path}`
        : `Edit ${op.path} (${op.edit.hunks.length} ${plural(op.edit.hunks.length, 'hunk')})`;
    case 'rename':
      return `Rename ${op.from} → ${op.to}`;
    case 'mkdir':
      return `Create folder ${op.path}`;
    default:
      return exhaustive(op);
  }
}

/** A one-line summary of a whole proposal, for the transcript. */
export function describeChangeSet(changeSet: ChangeSet): string {
  const { ops } = changeSet;
  const first = ops[0];
  if (!first) return 'No changes';
  if (ops.length === 1) return describeOp(first);
  return `${describeOp(first)} and ${ops.length - 1} more ${plural(ops.length - 1, 'change')}`;
}

/**
 * Client-side sanity checks, run before a proposal is shown.
 *
 * This is not the validation that matters — Rust re-reads every file and
 * re-checks every path and version, and would reject anything that slipped
 * past here. Its job is to turn a malformed proposal into a clear message in
 * the transcript instead of a round trip that fails with a path error.
 */
export function preflight(changeSet: ChangeSet): string[] {
  const problems: string[] = [];
  if (changeSet.ops.length === 0) problems.push('The change set is empty.');
  if (changeSet.ops.length > MAX_OPS) {
    problems.push(`A change set may contain at most ${MAX_OPS} operations.`);
  }
  changeSet.ops.forEach((op, index) => {
    for (const path of pathsOfOp(op)) {
      if (path === '') problems.push(`Operation ${index + 1} has an empty path.`);
      // Reported, not repaired. The authoritative rejection happens in Rust,
      // via VaultPath, for every one of these and more besides.
      else if (path.startsWith('/') || /^[A-Za-z]:/.test(path)) {
        problems.push(`Operation ${index + 1} uses an absolute path: ${path}`);
      } else if (path.split('/').includes('..')) {
        problems.push(`Operation ${index + 1} tries to leave the vault: ${path}`);
      }
    }
  });
  return problems;
}

function plural(n: number, word: string): string {
  return n === 1 ? word : `${word}s`;
}

function exhaustive(value: never): never {
  throw new Error(`Unhandled change operation: ${JSON.stringify(value)}`);
}
