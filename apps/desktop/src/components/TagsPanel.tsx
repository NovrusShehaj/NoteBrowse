import { useEffect, useState } from 'react';
import { Hash } from 'lucide-react';
import type { FileRow, TagCount } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { basename } from '@/lib/paths';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

export function TagsPanel(): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const [tags, setTags] = useState<TagCount[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [files, setFiles] = useState<FileRow[]>([]);

  useEffect(() => {
    if (!vault) return;
    ipc
      .tags(vault.id)
      .then(setTags)
      .catch(() => setTags([]));
  }, [vault]);

  useEffect(() => {
    if (!vault || !selected) return;
    ipc
      .filesWithTag(vault.id, selected)
      .then(setFiles)
      .catch(() => setFiles([]));
  }, [vault, selected]);

  // Files belong to the tag that is open; collapsing shows none without
  // needing to clear the list first.
  const shown = selected ? files : [];

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-line flex h-8 shrink-0 items-center border-b px-2">
        <span className="text-subtle text-[11px] font-medium uppercase tracking-wide">Tags</span>
      </div>
      <div className="flex-1 overflow-auto py-1">
        {tags.length === 0 ? (
          <p className="text-subtle px-3 py-2 text-[12px]">
            No tags yet. Add <code>#a-tag</code> to a note, or list tags in its front matter.
          </p>
        ) : null}
        {tags.map((tag) => (
          <div key={tag.tag}>
            <button
              type="button"
              aria-expanded={selected === tag.tag}
              className={`hover:bg-hover flex w-full items-center gap-1.5 px-3 py-1 text-left text-[12.5px] nb-motion ${
                selected === tag.tag ? 'bg-selected' : ''
              }`}
              onClick={() => setSelected(selected === tag.tag ? null : tag.tag)}
            >
              <Hash size={12} className="text-subtle" aria-hidden />
              <span className="flex-1 truncate">{tag.tag}</span>
              <span className="text-subtle text-[11px]">{tag.count}</span>
            </button>
            {selected === tag.tag
              ? shown.map((file) => (
                  <button
                    key={file.path}
                    type="button"
                    className="hover:bg-hover block w-full truncate py-1 pl-8 pr-3 text-left text-[12px] nb-motion"
                    onClick={() => {
                      if (!vault) return;
                      void useTabs.getState().openFile(vault.id, file.path, { pinned: true });
                    }}
                  >
                    {file.title || basename(file.path)}
                  </button>
                ))
              : null}
          </div>
        ))}
      </div>
    </div>
  );
}
