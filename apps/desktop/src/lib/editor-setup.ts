/**
 * CodeMirror configuration.
 *
 * Assembled by hand rather than pulled from `basic-setup` so that every
 * behaviour in the editor is something this file chose: no clipboard hooks, no
 * network features, no surprises from a bundle default.
 */
import {
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  type CompletionSource,
} from '@codemirror/autocomplete';
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
import { css } from '@codemirror/lang-css';
import { html } from '@codemirror/lang-html';
import { javascript } from '@codemirror/lang-javascript';
import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
import {
  HighlightStyle,
  bracketMatching,
  foldGutter,
  foldKeymap,
  indentOnInput,
  syntaxHighlighting,
} from '@codemirror/language';
import { highlightSelectionMatches, searchKeymap } from '@codemirror/search';
import { EditorState, type Extension } from '@codemirror/state';
import {
  EditorView,
  drawSelection,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
  rectangularSelection,
} from '@codemirror/view';
import { tags as t } from '@lezer/highlight';

import { extOf } from './paths';

/** Colours come from the theme's CSS variables, so the editor follows the app. */
export const nbHighlightStyle = HighlightStyle.define([
  { tag: [t.heading, t.strong], fontWeight: '600', color: 'var(--nb-text)' },
  { tag: t.emphasis, fontStyle: 'italic' },
  { tag: t.strikethrough, textDecoration: 'line-through' },
  { tag: [t.link, t.url], color: 'var(--nb-accent)', textDecoration: 'underline' },
  { tag: [t.keyword, t.modifier], color: 'var(--nb-accent-text)' },
  { tag: [t.string, t.special(t.string)], color: 'var(--nb-success)' },
  { tag: [t.comment, t.blockComment], color: 'var(--nb-text-subtle)', fontStyle: 'italic' },
  { tag: [t.number, t.bool, t.null], color: 'var(--nb-warning)' },
  { tag: [t.tagName, t.propertyName], color: 'var(--nb-info)' },
  { tag: [t.attributeName], color: 'var(--nb-accent-text)' },
  { tag: t.monospace, fontFamily: 'var(--font-mono)' },
  { tag: t.invalid, color: 'var(--nb-danger)' },
]);

export const nbEditorTheme = EditorView.theme({
  '&': { height: '100%', fontSize: 'var(--nb-editor-font-size, 14px)' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': {
    fontFamily: 'var(--nb-editor-font-family, var(--font-mono))',
    lineHeight: '1.65',
  },
  '.cm-content': { padding: '12px 0', caretColor: 'var(--nb-accent)' },
  '.cm-gutters': {
    backgroundColor: 'transparent',
    color: 'var(--nb-text-subtle)',
    border: 'none',
  },
  '.cm-activeLine': {
    backgroundColor: 'color-mix(in srgb, var(--nb-surface-hover) 55%, transparent)',
  },
  '.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--nb-text-muted)' },
  '.cm-selectionBackground, &.cm-focused .cm-selectionBackground, ::selection': {
    backgroundColor: 'var(--nb-surface-selected)',
  },
  '.cm-cursor': { borderLeftColor: 'var(--nb-accent)' },
  '.cm-searchMatch': { backgroundColor: 'var(--nb-warning-soft)' },
  '.cm-selectionMatch': { backgroundColor: 'var(--nb-accent-soft)' },
});

export function languageFor(path: string): Extension {
  switch (extOf(path)) {
    case 'md':
    case 'markdown':
      return markdown({ base: markdownLanguage, codeLanguages: [] });
    case 'html':
    case 'htm':
    case 'svg':
      return html();
    case 'css':
      return css();
    case 'js':
    case 'ts':
    case 'json':
      return javascript();
    default:
      return [];
  }
}

export interface SetupOptions {
  path: string;
  wordWrap: boolean;
  lineNumbers: boolean;
  readOnly: boolean;
  onChange: (value: string) => void;
  /**
   * The current selection, or null when the cursor is just sitting somewhere.
   * Used by the agent's `get_open_note_context` tool so "explain this" means
   * what the user has highlighted rather than the whole file.
   */
  onSelection?: (selection: { startLine: number; endLine: number; text: string } | null) => void;
  /**
   * Extra completion sources for Markdown, e.g. `[[` wikilinks backed by the
   * vault index. Passed in rather than imported so this module stays
   * independent of IPC. They are registered as Markdown language data rather
   * than as an `override`, so the language's own completions still work.
   */
  markdownCompletions?: CompletionSource[];
  onScrollRatio?: (ratio: number) => void;
}

export function editorExtensions(options: SetupOptions): Extension[] {
  return [
    ...(options.lineNumbers ? [lineNumbers(), highlightActiveLineGutter()] : []),
    history(),
    foldGutter(),
    drawSelection(),
    indentOnInput(),
    bracketMatching(),
    closeBrackets(),
    autocompletion(),
    rectangularSelection(),
    highlightActiveLine(),
    highlightSelectionMatches(),
    keymap.of([
      ...closeBracketsKeymap,
      ...defaultKeymap,
      ...searchKeymap,
      ...historyKeymap,
      ...foldKeymap,
      indentWithTab,
    ]),
    ...(options.markdownCompletions ?? []).map((autocomplete) =>
      markdownLanguage.data.of({ autocomplete }),
    ),
    syntaxHighlighting(nbHighlightStyle),
    nbEditorTheme,
    languageFor(options.path),
    ...(options.wordWrap ? [EditorView.lineWrapping] : []),
    EditorState.readOnly.of(options.readOnly),
    EditorView.updateListener.of((update) => {
      if (update.docChanged) options.onChange(update.state.doc.toString());
      if ((update.selectionSet || update.docChanged) && options.onSelection) {
        const range = update.state.selection.main;
        if (range.empty) {
          options.onSelection(null);
        } else {
          const doc = update.state.doc;
          options.onSelection({
            startLine: doc.lineAt(range.from).number,
            endLine: doc.lineAt(range.to).number,
            text: doc.sliceString(range.from, range.to),
          });
        }
      }
    }),
    EditorView.domEventHandlers({
      scroll(_event, view) {
        const el = view.scrollDOM;
        const max = Math.max(1, el.scrollHeight - el.clientHeight);
        options.onScrollRatio?.(el.scrollTop / max);
        return false;
      },
    }),
  ];
}
