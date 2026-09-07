import { useEffect, useRef } from 'react';
import type { CompletionSource } from '@codemirror/autocomplete';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

import { editorExtensions } from '@/lib/editor-setup';

interface Props {
  path: string;
  value: string;
  readOnly: boolean;
  wordWrap: boolean;
  showLineNumbers: boolean;
  onChange: (value: string) => void;
  onSelection?: (selection: { startLine: number; endLine: number; text: string } | null) => void;
  /** Extra Markdown completion sources for this buffer, e.g. `[[` wikilinks. */
  completions?: CompletionSource[];
}

/**
 * A CodeMirror instance bound to one buffer.
 *
 * The view is rebuilt when the *file* changes, and patched when the content
 * changes underneath (a reload, or a conflict resolved in favour of disk).
 * Typing never triggers a rebuild, so the cursor and undo history survive.
 */
export function CodeEditor({
  path,
  value,
  readOnly,
  wordWrap,
  showLineNumbers,
  onChange,
  onSelection,
  completions,
}: Props): React.JSX.Element {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const onChangeRef = useRef(onChange);
  const onSelectionRef = useRef(onSelection);
  const completionsRef = useRef(completions);
  // One stable source that reads the current list when it is asked. Putting the
  // list itself into the extensions would either freeze it at mount or make an
  // unmemoised prop rebuild the editor on every keystroke.
  const completionDelegate = useRef<CompletionSource>(async (context) => {
    for (const source of completionsRef.current ?? []) {
      const result = await source(context);
      if (result) return result;
    }
    return null;
  });

  // Kept in a ref so a new callback identity does not rebuild the editor and
  // throw away the cursor and undo history.
  useEffect(() => {
    onChangeRef.current = onChange;
    onSelectionRef.current = onSelection;
    completionsRef.current = completions;
  }, [onChange, onSelection, completions]);

  useEffect(() => {
    if (!host.current) return undefined;
    const instance = new EditorView({
      state: EditorState.create({
        doc: value,
        extensions: editorExtensions({
          path,
          wordWrap,
          lineNumbers: showLineNumbers,
          readOnly,
          onChange: (next) => onChangeRef.current(next),
          onSelection: (selection) => onSelectionRef.current?.(selection),
          markdownCompletions: [completionDelegate.current],
        }),
      }),
      parent: host.current,
    });
    view.current = instance;
    return () => {
      instance.destroy();
      view.current = null;
    };
    // Rebuilt only when the identity or configuration of the editor changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [path, readOnly, wordWrap, showLineNumbers]);

  useEffect(() => {
    const instance = view.current;
    if (!instance) return;
    const current = instance.state.doc.toString();
    if (current === value) return;
    instance.dispatch({
      changes: { from: 0, to: current.length, insert: value },
    });
  }, [value]);

  return <div ref={host} className="h-full overflow-auto" data-testid="code-editor" />;
}
