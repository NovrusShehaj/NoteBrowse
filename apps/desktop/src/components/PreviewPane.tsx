import { useCallback, useEffect, useRef, useState } from 'react';
import { ArrowLeft, ArrowRight, OctagonX, RotateCw, SquareTerminal, X } from 'lucide-react';
import type { PreviewFrameConfig } from '@notebrowse/shared-types';

import { PreviewHost, type ConsoleEntry } from '@/components/PreviewHost';
import { StylesChip } from '@/components/StylesChip';
import { TrustShield } from '@/components/TrustShield';
import { useFolderStyles } from '@/hooks/useFolderStyles';
import * as ipc from '@/ipc/commands';
import {
  backNav,
  canBack,
  canForward,
  currentNav,
  forwardNav,
  navStack,
  pushNav,
} from '@/lib/nav-stack';
import { resolveVaultHref } from '@/lib/paths';
import { HEARTBEAT_INTERVAL_MS, isUnresponsive, scriptsCanRun } from '@/lib/preview-watchdog';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

interface Props {
  vaultId: string;
  path: string;
  /** Changes whenever the note's content changed, to refresh the frame. */
  contentKey: string;
  /** Editor scroll ratio (0–1) to apply in the preview. */
  scrollRatio?: number | null;
  /** Preview reported a scroll; used to drive the editor. */
  onPreviewScroll?: (ratio: number) => void;
}

const MAX_CONSOLE_ENTRIES = 200;

/**
 * The preview and its browser-style chrome.
 *
 * The console panel exists because the sandbox blocks things silently by
 * design; without somewhere to show "blocked by connect-src", a note that tries
 * to phone home just looks broken. For the same reason there is a Stop control:
 * a trusted note that wedges itself cannot be interrupted from outside, so the
 * only honest remedy is to take its frame away.
 */
export function PreviewPane({
  vaultId,
  path,
  contentKey,
  scrollRatio,
  onPreviewScroll,
}: Props): React.JSX.Element {
  const [manualReloads, setManualReloads] = useState(0);
  const [contentTick, setContentTick] = useState(0);
  const [entries, setEntries] = useState<ConsoleEntry[]>([]);
  const [consoleOpen, setConsoleOpen] = useState(false);
  const [config, setConfig] = useState<PreviewFrameConfig | null>(null);
  const [nav, setNav] = useState(() => navStack(path));
  const [stopped, setStopped] = useState(false);
  // Which document the watchdog decided was wedged, rather than a bare flag:
  // a verdict about the previous document simply stops applying when the
  // document changes, so nothing has to remember to clear it.
  const [stalledDoc, setStalledDoc] = useState<string | null>(null);
  const lastSignalAt = useRef<number | null>(null);
  const startedAt = useRef<number | null>(null);

  const shown = currentNav(nav);
  const styles = useFolderStyles(vaultId, shown, contentKey);

  // Content changes reload the frame; a debounce keeps typing from thrashing it.
  useEffect(() => {
    const timer = setTimeout(() => setContentTick((c) => c + 1), 300);
    return () => clearTimeout(timer);
  }, [contentKey]);

  // The frame reloads when the user asks, when the note settles after typing,
  // and when a Tailwind compile makes the stylesheet it asked for exist.
  const reloadKey = manualReloads + contentTick + styles.revision;

  useEffect(() => {
    let cancelled = false;
    ipc
      .previewConfig(vaultId, shown)
      .then((next) => {
        if (!cancelled) setConfig(next);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [vaultId, shown, reloadKey]);

  /** The exact document in the frame right now: a note plus which load of it. */
  const documentKey = `${shown}:${reloadKey}`;
  const stalled = stalledDoc === documentKey;

  const onHeartbeat = useCallback(() => {
    lastSignalAt.current = Date.now();
    setStalledDoc(null);
  }, []);

  // The watchdog. It only runs where a note can actually wedge a frame, so a
  // static note never gets accused of being unresponsive.
  const trust = config?.trust ?? 'static';
  useEffect(() => {
    // A fresh document to watch: forget the previous one's heartbeats.
    lastSignalAt.current = null;
    startedAt.current = Date.now();
    if (stopped || !scriptsCanRun(trust)) return undefined;
    const timer = setInterval(() => {
      const now = Date.now();
      const wedged = isUnresponsive({
        trust,
        startedAt: startedAt.current ?? now,
        lastSignalAt: lastSignalAt.current,
        now,
      });
      setStalledDoc(wedged ? documentKey : null);
    }, HEARTBEAT_INTERVAL_MS);
    return () => clearInterval(timer);
  }, [trust, stopped, documentKey]);

  const navigate = useCallback(
    (href: string) => {
      const target = resolveVaultHref(shown, href);
      if (target !== null) setNav((current) => pushNav(current, target));
    },
    [shown],
  );

  const onConsole = useCallback((entry: ConsoleEntry) => {
    setEntries((current) => [...current, entry].slice(-MAX_CONSOLE_ENTRIES));
  }, []);

  const reload = useCallback(() => {
    setEntries([]);
    setStopped(false);
    setManualReloads((k) => k + 1);
  }, []);

  const blocked = entries.filter((e) => e.level === 'blocked').length;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-line bg-raised flex h-8 shrink-0 items-center gap-1 border-b px-2">
        <button
          type="button"
          aria-label="Back"
          title="Back"
          className="hover:bg-hover text-muted rounded p-1 nb-motion disabled:opacity-40"
          disabled={!canBack(nav)}
          onClick={() => setNav(backNav)}
        >
          <ArrowLeft size={13} aria-hidden />
        </button>
        <button
          type="button"
          aria-label="Forward"
          title="Forward"
          className="hover:bg-hover text-muted rounded p-1 nb-motion disabled:opacity-40"
          disabled={!canForward(nav)}
          onClick={() => setNav(forwardNav)}
        >
          <ArrowRight size={13} aria-hidden />
        </button>
        <button
          type="button"
          aria-label="Reload preview"
          title="Reload preview"
          className="hover:bg-hover text-muted rounded p-1 nb-motion"
          onClick={reload}
        >
          <RotateCw size={13} aria-hidden />
        </button>
        {scriptsCanRun(trust) && !stopped ? (
          <button
            type="button"
            aria-label="Stop scripts in this preview"
            title="Stop scripts"
            className="hover:bg-hover text-muted rounded p-1 nb-motion"
            onClick={() => setStopped(true)}
          >
            <OctagonX size={13} aria-hidden />
          </button>
        ) : null}
        <span className="text-subtle flex-1 truncate px-1 text-[11px]">{shown}</span>
        <StylesChip
          request={styles.request}
          compiling={styles.compiling}
          error={styles.error}
          diagnostics={styles.diagnostics}
          onOpenFile={(file) => {
            const vault = useVault.getState().vault;
            if (vault) void useTabs.getState().openFile(vault.id, file, { pinned: true });
          }}
        />
        {config ? (
          <TrustShield
            vaultId={vaultId}
            path={shown}
            hasScripts={config.hasScripts}
            onChanged={reload}
          />
        ) : null}
        <button
          type="button"
          aria-label={consoleOpen ? 'Hide preview console' : 'Show preview console'}
          title="Preview console"
          aria-pressed={consoleOpen}
          className={`hover:bg-hover rounded p-1 nb-motion ${
            blocked > 0 ? 'text-warning' : 'text-muted'
          }`}
          onClick={() => setConsoleOpen((open) => !open)}
        >
          <SquareTerminal size={13} aria-hidden />
        </button>
      </div>

      {stalled && !stopped ? (
        <div
          role="alert"
          className="border-line bg-warning-soft flex shrink-0 items-center gap-2 border-b px-3 py-1.5 text-[12px]"
        >
          <span className="flex-1">This note has stopped responding.</span>
          <button
            type="button"
            className="border-line hover:bg-hover rounded border px-2 py-0.5 nb-motion"
            onClick={() => setStopped(true)}
          >
            Stop it
          </button>
        </div>
      ) : null}

      <div className="min-h-0 flex-1">
        <PreviewHost
          vaultId={vaultId}
          path={shown}
          reloadKey={reloadKey}
          onConsole={onConsole}
          onNavigate={navigate}
          onHeartbeat={onHeartbeat}
          stopped={stopped}
          scrollRatio={scrollRatio}
          onScroll={onPreviewScroll}
        />
      </div>

      {consoleOpen ? (
        <div className="border-line bg-sunken flex h-40 shrink-0 flex-col border-t">
          <div className="border-line flex h-6 items-center justify-between border-b px-2">
            <span className="text-subtle text-[11px] uppercase tracking-wide">Preview console</span>
            <button
              type="button"
              aria-label="Close preview console"
              className="text-subtle hover:text-ink"
              onClick={() => setConsoleOpen(false)}
            >
              <X size={12} aria-hidden />
            </button>
          </div>
          <ul className="nb-selectable flex-1 overflow-auto p-2 font-mono text-[11px]">
            {entries.length === 0 ? (
              <li className="text-subtle">Nothing yet.</li>
            ) : (
              entries.map((entry) => (
                <li
                  key={entry.id}
                  className={
                    entry.level === 'error'
                      ? 'text-danger'
                      : entry.level === 'blocked'
                        ? 'text-warning'
                        : 'text-muted'
                  }
                >
                  <span className="opacity-60">{entry.level}</span> {entry.message}
                </li>
              ))
            )}
          </ul>
        </div>
      ) : null}
    </div>
  );
}
