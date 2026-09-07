/**
 * `[[` completion for the Markdown editor.
 *
 * The vault index already knows every note, so typing `[[` offers them rather
 * than making the author remember exact filenames — which is what produces the
 * unresolved links the backlinks panel then has to report.
 *
 * The context detection is a plain function over the text before the cursor so
 * it can be tested without an editor, and so the rules it encodes (a wikilink
 * never spans a line, and a closed `]]` ends it) are visible in one place.
 */
import type { Completion, CompletionContext, CompletionResult } from '@codemirror/autocomplete';
import type { QuickOpenHit } from '@notebrowse/shared-types';

import { stemOf } from './paths';

export interface WikilinkContext {
  /** Document offset where the query starts, i.e. just after `[[`. */
  from: number;
  /** What the author has typed so far, before any `|` alias or `#` heading. */
  query: string;
}

/**
 * Find the open `[[` the cursor sits inside, if any.
 *
 * `textBefore` is the document text up to the cursor and `offset` is the
 * document position it starts at, so the returned `from` is a document offset.
 */
export function wikilinkContext(textBefore: string, offset = 0): WikilinkContext | null {
  const open = textBefore.lastIndexOf('[[');
  if (open === -1) return null;

  const inner = textBefore.slice(open + 2);
  // A wikilink is an inline construct: a newline ends it, and so does the `]]`
  // of an earlier, already-finished link.
  if (inner.includes('\n') || inner.includes(']]')) return null;

  // `[[Note|Alias]]` and `[[Note#Heading]]`: only the target part is completed.
  const target = inner.split(/[|#]/)[0] ?? '';
  if (target.length !== inner.length) return null;

  return { from: offset + open + 2, query: target };
}

/** What a hit is inserted as: the path without its extension, as authors write it. */
export function wikilinkInsertion(hit: QuickOpenHit): string {
  const withoutExt = hit.path.replace(/\.(md|markdown|html|htm)$/i, '');
  return withoutExt === '' ? stemOf(hit.path) : withoutExt;
}

/**
 * A CodeMirror completion source backed by the vault index.
 *
 * `suggest` is injected rather than imported so the editor does not depend on
 * the IPC layer, and so this can be exercised against a stub.
 */
export function wikilinkCompletionSource(
  suggest: (query: string) => Promise<QuickOpenHit[]>,
): (context: CompletionContext) => Promise<CompletionResult | null> {
  return async (context: CompletionContext): Promise<CompletionResult | null> => {
    const line = context.state.doc.lineAt(context.pos);
    const found = wikilinkContext(context.state.sliceDoc(line.from, context.pos), line.from);
    if (!found) return null;

    let hits: QuickOpenHit[];
    try {
      hits = await suggest(found.query);
    } catch {
      return null;
    }
    if (hits.length === 0) return null;

    const options: Completion[] = hits.map((hit) => ({
      label: wikilinkInsertion(hit),
      detail: hit.title && hit.title !== hit.path ? hit.title : undefined,
      type: 'text',
    }));
    return { from: found.from, to: context.pos, options, validFor: /^[^\]\n|#]*$/ };
  };
}
