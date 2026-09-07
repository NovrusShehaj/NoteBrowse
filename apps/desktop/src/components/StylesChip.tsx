import * as Popover from '@radix-ui/react-popover';
import { Loader2, Palette, TriangleAlert } from 'lucide-react';
import type { StyleRequest, StyleDiagnostic } from '@notebrowse/shared-types';

interface Props {
  request: StyleRequest | null;
  compiling: boolean;
  error: string | null;
  diagnostics: StyleDiagnostic[];
  onOpenFile: (path: string) => void;
}

/**
 * What styling this note is getting, and from where.
 *
 * Folder styles are invisible by nature — a note in a subfolder inherits from
 * files it never mentions — so the chip names every file that contributed, in
 * the order they apply.
 */
export function StylesChip({
  request,
  compiling,
  error,
  diagnostics,
  onOpenFile,
}: Props): React.JSX.Element | null {
  if (!request) return null;

  const files = [...request.cssFiles, ...(request.tailwindEntry ? [request.tailwindEntry] : [])];
  const problems = diagnostics.filter((d) => d.severity === 'error');
  const label = request.optedOut
    ? 'Styles off'
    : files.length === 0
      ? 'No folder styles'
      : `${files.length} style file${files.length === 1 ? '' : 's'}`;

  return (
    <Popover.Root>
      <Popover.Trigger asChild>
        <button
          type="button"
          className="hover:bg-hover text-muted flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] nb-motion"
          title="Folder styles applied to this note"
        >
          {compiling ? (
            <Loader2 size={12} aria-hidden className="animate-spin" />
          ) : problems.length > 0 || error ? (
            <TriangleAlert size={12} aria-hidden className="text-warning" />
          ) : (
            <Palette size={12} aria-hidden />
          )}
          {label}
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          align="end"
          sideOffset={4}
          className="border-line bg-raised z-50 w-80 rounded-nb border p-3 shadow-lg"
        >
          <h3 className="mb-2 text-[12px] font-medium">Folder styles</h3>
          {request.optedOut ? (
            <p className="text-muted text-[11px]">
              This note opted out with <code>notebrowse-styles: off</code>.
            </p>
          ) : files.length === 0 ? (
            <p className="text-muted text-[11px]">
              Add a <code>_note.css</code> next to this note to style it and everything in the
              folders below.
            </p>
          ) : (
            <ol className="mb-2 flex flex-col gap-0.5">
              {files.map((file) => (
                <li key={file}>
                  <button
                    type="button"
                    className="hover:bg-hover w-full truncate rounded px-1 py-0.5 text-left font-mono text-[11px] nb-motion"
                    onClick={() => onOpenFile(file)}
                  >
                    {file}
                  </button>
                </li>
              ))}
            </ol>
          )}
          {request.tailwindEntry ? (
            <p className="text-subtle text-[11px]">
              Tailwind utilities are generated from the {request.candidates.length} class
              {request.candidates.length === 1 ? '' : 'es'} this note uses.
            </p>
          ) : null}
          {error ? <p className="text-danger mt-2 text-[11px]">{error}</p> : null}
          {diagnostics.length > 0 ? (
            <ul className="mt-2 flex flex-col gap-1">
              {diagnostics.map((d, i) => (
                <li
                  key={`${d.file}:${d.line ?? i}`}
                  className={
                    d.severity === 'error' ? 'text-danger text-[11px]' : 'text-warning text-[11px]'
                  }
                >
                  <span className="font-mono">{d.file}</span>
                  {d.line !== null && d.line !== undefined ? `:${d.line}` : ''} — {d.message}
                </li>
              ))}
            </ul>
          ) : null}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
