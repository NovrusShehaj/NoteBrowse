import { useEffect, useRef } from 'react';
import { syntaxHighlighting } from '@codemirror/language';
import { MergeView } from '@codemirror/merge';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

import { nbEditorTheme, nbHighlightStyle } from '@/lib/editor-setup';

/**
 * Side-by-side view of two texts. Used for conflict Compare and agent hunks.
 *
 * Read-only: choosing a side is a separate action (Keep mine / Load theirs /
 * Apply), so this view cannot silently write either buffer.
 */
export function TextMergeView({
  a,
  b,
  aLabel = 'Theirs',
  bLabel = 'Mine',
}: {
  a: string;
  b: string;
  aLabel?: string;
  bLabel?: string;
}): React.JSX.Element {
  const host = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!host.current) return undefined;
    const view = new MergeView({
      a: {
        doc: a,
        extensions: [
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          nbEditorTheme,
          syntaxHighlighting(nbHighlightStyle),
        ],
      },
      b: {
        doc: b,
        extensions: [
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          nbEditorTheme,
          syntaxHighlighting(nbHighlightStyle),
        ],
      },
      parent: host.current,
      gutter: true,
      highlightChanges: true,
    });
    return () => view.destroy();
  }, [a, b]);

  return (
    <div className="flex min-h-0 flex-col">
      <div className="text-muted flex justify-between px-2 py-1 text-[10px] uppercase tracking-wide">
        <span>{aLabel}</span>
        <span>{bLabel}</span>
      </div>
      <div
        ref={host}
        className="border-line max-h-72 min-h-[8rem] overflow-auto border-t"
        data-testid="merge-view"
      />
    </div>
  );
}
