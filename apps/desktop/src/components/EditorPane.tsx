import { useCallback, useMemo, useState } from 'react';
import { Group, Panel, Separator } from 'react-resizable-panels';
import { Columns2, Eye, FileCode2 } from 'lucide-react';

import { Button } from '@/components/ui/Button';
import { EmptyState } from '@/components/ui/EmptyState';
import { Kbd } from '@/components/ui/Kbd';
import { CodeEditor } from '@/components/CodeEditor';
import { ConflictBanner } from '@/components/ConflictBanner';
import { PreviewPane } from '@/components/PreviewPane';
import * as ipc from '@/ipc/commands';
import { describeError } from '@/ipc/error';
import { isHtml, isMarkdown } from '@/lib/paths';
import { tagCompletionSource } from '@/lib/tag-complete';
import { wikilinkCompletionSource } from '@/lib/wikilink-complete';
import { toast } from '@/lib/toast';
import { useSettings } from '@/stores/settings';
import { useTabs, type ViewMode } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

const MODES: { mode: ViewMode; label: string; icon: React.ReactNode }[] = [
  { mode: 'source', label: 'Source', icon: <FileCode2 size={14} aria-hidden /> },
  { mode: 'preview', label: 'Preview', icon: <Eye size={14} aria-hidden /> },
  { mode: 'split', label: 'Split', icon: <Columns2 size={14} aria-hidden /> },
];

export function EditorPane(): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const activePath = useTabs((s) => s.activePath);
  const buffer = useTabs((s) => (s.activePath ? s.buffers[s.activePath] : undefined));
  const viewModes = useTabs((s) => s.viewModes);
  const settings = useSettings((s) => s.settings);

  // `[[` offers the notes the index already knows about, so a link is far more
  // likely to resolve than one typed from memory.
  const vaultId = vault?.id ?? null;
  const [previewScroll, setPreviewScroll] = useState<number | null>(null);
  const [editorScroll, setEditorScroll] = useState<number | null>(null);
  const completions = useMemo(
    () =>
      vaultId === null
        ? []
        : [
            wikilinkCompletionSource((query) => ipc.suggestNotes(vaultId, query, 20)),
            tagCompletionSource(() => ipc.tags(vaultId)),
          ],
    [vaultId],
  );

  const insertAttachment = useCallback(
    async (files: File[]) => {
      if (!vault || !activePath) return;
      const images = files.filter((f) => f.type.startsWith('image/'));
      if (images.length === 0) return;
      const buffer = useTabs.getState().buffers[activePath];
      if (!buffer) return;
      let next = buffer.content;
      for (const file of images) {
        try {
          const bytes = new Uint8Array(await file.arrayBuffer());
          const rel = await ipc.importAttachment(vault.id, file.name, Array.from(bytes));
          const snippet = isMarkdown(activePath)
            ? `![${file.name}](${rel})`
            : `<img src="${rel}" alt="${file.name}" />`;
          next = `${next}${next.endsWith('\n') || next === '' ? '' : '\n'}${snippet}\n`;
        } catch (error) {
          toast.error(describeError(error));
        }
      }
      useTabs.getState().setContent(vault.id, activePath, next);
    },
    [vault, activePath],
  );

  if (!activePath || !buffer || !vault) {
    return (
      <EmptyState className="flex-1" title="Select a note to start editing.">
        <p>
          <Kbd>Mod+P</Kbd> to find a note.
        </p>
        <p className="mt-2 text-micro">Double-click a file to keep it open.</p>
      </EmptyState>
    );
  }

  if (buffer.loading) {
    return (
      <div className="text-subtle flex flex-1 items-center justify-center text-ui" role="status">
        Opening {activePath}…
      </div>
    );
  }

  if (buffer.error && buffer.version === null) {
    return (
      <div className="flex flex-1 items-center justify-center p-6" role="alert">
        <p className="text-danger text-ui">{buffer.error}</p>
      </div>
    );
  }

  const previewable = isMarkdown(activePath) || isHtml(activePath);
  const mode: ViewMode = previewable
    ? (viewModes[activePath] ?? defaultMode(activePath))
    : 'source';

  const editor = (
    <div className="h-full min-h-0" style={{ userSelect: 'text' }}>
      <CodeEditor
        path={activePath}
        value={buffer.content}
        readOnly={buffer.readOnly}
        wordWrap={settings.wordWrap}
        showLineNumbers={settings.showLineNumbers}
        onChange={(next) => useTabs.getState().setContent(vault.id, activePath, next)}
        onSelection={(selection) =>
          useTabs.getState().setSelection(selection ? { path: activePath, ...selection } : null)
        }
        completions={completions}
        onScrollRatio={setPreviewScroll}
        scrollToRatio={editorScroll}
        onDropFiles={(files) => void insertAttachment(files)}
      />
    </div>
  );

  // Keyed on the note so opening a different one starts the preview fresh: its
  // back/forward history belongs to the note being previewed, not to the tab
  // strip.
  const preview = (
    <PreviewPane
      key={activePath}
      vaultId={vault.id}
      path={activePath}
      contentKey={buffer.content}
      scrollRatio={previewScroll}
      onPreviewScroll={setEditorScroll}
    />
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <ConflictBanner path={activePath} />
      {buffer.recoveredDraft ? (
        <div
          role="status"
          className="border-line bg-warning-soft text-ink border-b px-3 py-1.5 text-ui"
        >
          Recovered unsaved text from before NoteBrowse quit. Save to keep it, or reload the file to
          discard it.
        </div>
      ) : null}
      {buffer.readOnly ? (
        <div className="border-line bg-warning-soft text-ink border-b px-3 py-1.5 text-ui">
          This file is not UTF-8 text. It is shown as closely as possible and cannot be saved.
        </div>
      ) : null}

      {previewable ? (
        <div
          className="bg-sunken flex h-8 shrink-0 items-center justify-end gap-0.5 px-2"
          role="group"
          aria-label="View mode"
        >
          {MODES.map((option) => (
            <Button
              variant="ghost"
              key={option.mode}
              type="button"
              aria-pressed={mode === option.mode}
              title={option.label}
              className={`min-h-7 border-b-2 border-transparent px-2 text-micro ${
                mode === option.mode
                  ? 'bg-selected border-accent text-ink'
                  : 'text-muted hover:bg-hover'
              }`}
              onClick={() => useTabs.getState().setViewMode(activePath, option.mode)}
            >
              {option.icon}
              {option.label}
            </Button>
          ))}
        </div>
      ) : null}

      <div className="min-h-0 flex-1">
        {mode === 'source' ? editor : null}
        {mode === 'preview' ? preview : null}
        {mode === 'split' ? (
          <Group orientation="horizontal" className="h-full">
            <Panel defaultSize="50" minSize="20">
              {editor}
            </Panel>
            <Separator className="bg-line hover:bg-accent w-px nb-motion" />
            <Panel defaultSize="50" minSize="20">
              {preview}
            </Panel>
          </Group>
        ) : null}
      </div>
    </div>
  );
}

function defaultMode(path: string): ViewMode {
  return useTabs.getState().viewModeFor(path);
}
