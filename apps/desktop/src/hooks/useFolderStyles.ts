import { useCallback, useEffect, useState } from 'react';
import type { StyleDiagnostic, StyleRequest } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { tailwind } from '@/lib/tailwind';

export interface FolderStyleState {
  request: StyleRequest | null;
  /** True while a Tailwind compile is in flight. */
  compiling: boolean;
  error: string | null;
  diagnostics: StyleDiagnostic[];
  /** Changes when compiled CSS becomes available, so the preview can reload. */
  revision: number;
  refresh: () => void;
}

/**
 * Prepare the folder stylesheet for a note.
 *
 * Plain `_note.css` files are concatenated by the host and are ready
 * immediately. A `_note.tailwind.css` needs the worker: it compiles, hands the
 * CSS back to the host to cache under the cascade's hash, and only then is the
 * preview worth reloading. The hash covers every input, so an unchanged note in
 * an unchanged folder never compiles twice.
 */
export function useFolderStyles(
  vaultId: string | null,
  path: string | null,
  contentKey: string,
): FolderStyleState {
  const [request, setRequest] = useState<StyleRequest | null>(null);
  const [compiling, setCompiling] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const [nudge, setNudge] = useState(0);

  const refresh = useCallback(() => setNudge((n) => n + 1), []);

  useEffect(() => {
    if (!vaultId || !path) return undefined;
    let cancelled = false;

    void (async () => {
      try {
        const next = await ipc.styleRequest(vaultId, path);
        if (cancelled) return;
        setRequest(next);
        setError(null);

        if (next.cached || next.optedOut || !next.tailwindEntry || !next.entryCss) return;

        setCompiling(true);
        const outcome = await tailwind.compile({
          vaultId,
          entryDir: next.entryDir ?? '',
          entryCss: next.entryCss,
          candidates: next.candidates,
        });
        if (cancelled) return;
        await ipc.putCompiledStyle(next.hash, outcome.css);
        if (cancelled) return;
        setRevision((r) => r + 1);
      } catch (e: unknown) {
        if (!cancelled) setError(e instanceof Error ? e.message : String(e));
      } finally {
        if (!cancelled) setCompiling(false);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [vaultId, path, contentKey, nudge]);

  return {
    request,
    compiling,
    error,
    diagnostics: request?.diagnostics ?? [],
    revision,
    refresh,
  };
}
