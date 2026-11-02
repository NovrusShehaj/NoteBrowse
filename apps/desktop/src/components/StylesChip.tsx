import { Button } from '@/components/ui/Button';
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
        <Button
          variant="ghost"
          type="button"
          className="text-micro"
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
        </Button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          align="end"
          sideOffset={4}
          className="border-line bg-raised z-dialog w-80 rounded-nb border p-3 shadow-nb-lg"
        >
          <h3 className="mb-2 text-ui font-medium">Folder styles</h3>
          {request.optedOut ? (
            <p className="text-muted text-micro">
              This note opted out with <code>notebrowse-styles: off</code>.
            </p>
          ) : files.length === 0 ? (
            <p className="text-muted text-micro">
              Add a <code>_note.css</code> next to this note to style it and everything in the
              folders below.
            </p>
          ) : (
            <ol className="mb-2 flex flex-col gap-0.5">
              {files.map((file) => (
                <li key={file}>
                  <Button
                    variant="ghost"
                    type="button"
                    className="hover:bg-hover w-full truncate rounded-nb px-1 py-0.5 text-left font-mono text-micro nb-motion"
                    onClick={() => onOpenFile(file)}
                  >
                    {file}
                  </Button>
                </li>
              ))}
            </ol>
          )}
          {request.tailwindEntry ? (
            <p className="text-subtle text-micro">
              Tailwind utilities are generated from the {request.candidates.length} class
              {request.candidates.length === 1 ? '' : 'es'} this note uses.
            </p>
          ) : null}
          {error ? <p className="text-danger mt-2 text-micro">{error}</p> : null}
          {diagnostics.length > 0 ? (
            <ul className="mt-2 flex flex-col gap-1">
              {diagnostics.map((d, i) => (
                <li
                  key={`${d.file}:${d.line ?? i}`}
                  className={
                    d.severity === 'error' ? 'text-danger text-micro' : 'text-warning text-micro'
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
