/**
 * `#tag` completion for the Markdown editor.
 *
 * Tags already in the vault are offered after `#`, so authors reuse the ones
 * the index knows rather than inventing near-duplicates.
 */
import type { Completion, CompletionContext, CompletionResult } from '@codemirror/autocomplete';
import type { TagCount } from '@notebrowse/shared-types';

export interface TagContext {
  from: number;
  query: string;
}

/**
 * Find an open `#tag` the cursor sits inside.
 *
 * A tag is `#` plus word characters. It does not start in the middle of a
 * word (`foo#bar`) and it does not fire inside a wikilink (`[[Note#Heading]]`).
 */
export function tagContext(textBefore: string, offset = 0): TagContext | null {
  const hash = textBefore.lastIndexOf('#');
  if (hash === -1) return null;
  if (hash > 0) {
    const prev = textBefore[hash - 1];
    if (prev && /[\w/[]/.test(prev)) return null;
  }
  const inner = textBefore.slice(hash + 1);
  if (inner.includes('\n') || inner.includes(' ') || inner.includes(']')) return null;
  if (!/^[\w/-]*$/.test(inner)) return null;
  return { from: offset + hash + 1, query: inner };
}

export function tagCompletionSource(
  list: () => Promise<TagCount[]>,
): (context: CompletionContext) => Promise<CompletionResult | null> {
  return async (context: CompletionContext): Promise<CompletionResult | null> => {
    const line = context.state.doc.lineAt(context.pos);
    const found = tagContext(context.state.sliceDoc(line.from, context.pos), line.from);
    if (!found) return null;

    let tags: TagCount[];
    try {
      tags = await list();
    } catch {
      return null;
    }
    const q = found.query.toLowerCase();
    const options: Completion[] = tags
      .filter((t) => q === '' || t.tag.toLowerCase().includes(q))
      .slice(0, 20)
      .map((t) => ({
        label: t.tag,
        detail: `${t.count}`,
        type: 'keyword',
      }));
    if (options.length === 0) return null;
    return { from: found.from, to: context.pos, options, validFor: /^[\w/-]*$/ };
  };
}
