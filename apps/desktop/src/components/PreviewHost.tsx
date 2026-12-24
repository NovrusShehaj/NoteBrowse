import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { z } from 'zod';
import type { PreviewFrameConfig } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { describeError } from '@/ipc/error';
import { toast } from '@/lib/toast';
import { useSettings } from '@/stores/settings';
import { useTabs } from '@/stores/tabs';

/**
 * The messages a preview frame is allowed to send.
 *
 * Everything arriving from the frame is untrusted input written by whoever
 * wrote the note, so it is parsed rather than trusted: an unknown shape is
 * dropped without comment. Nothing here can make the host do anything the user
 * has not already permitted — the worst a malformed message can do is nothing.
 */
const shimMessage = z.discriminatedUnion('type', [
  z.object({ type: z.literal('nb:ready'), path: z.string(), trust: z.string(), title: z.string() }),
  z.object({
    type: z.literal('nb:link-click'),
    path: z.string(),
    href: z.string().max(4096),
    external: z.boolean(),
  }),
  z.object({
    type: z.literal('nb:scroll'),
    path: z.string(),
    heading: z.string().nullable(),
    ratio: z.number(),
  }),
  z.object({
    type: z.literal('nb:checkbox-toggle'),
    path: z.string(),
    line: z.number().int().nonnegative().max(1_000_000),
    checked: z.boolean(),
  }),
  z.object({
    type: z.literal('nb:console'),
    path: z.string(),
    level: z.string().max(16),
    message: z.string().max(4096),
  }),
  z.object({
    type: z.literal('nb:error'),
    path: z.string(),
    message: z.string().max(4096),
    source: z.string().nullable(),
  }),
  z.object({
    type: z.literal('nb:blocked'),
    path: z.string(),
    directive: z.string().max(256),
    blockedUri: z.string().max(4096),
  }),
  z.object({ type: z.literal('nb:heartbeat'), path: z.string() }),
]);

export type ShimMessage = z.infer<typeof shimMessage>;

export interface ConsoleEntry {
  id: number;
  level: string;
  message: string;
}

interface Props {
  vaultId: string;
  path: string;
  /** Bumped by the caller to force a reload, e.g. after a save. */
  reloadKey?: number;
  onConsole?: (entry: ConsoleEntry) => void;
  onTitle?: (title: string) => void;
  /** An in-vault link was followed; the href is exactly as the note wrote it. */
  onNavigate?: (href: string) => void;
  /** The frame reported it is alive: `nb:ready` or a heartbeat. */
  onHeartbeat?: () => void;
  /**
   * Take the frame down. There is no way to pause a cross-origin sandboxed
   * document from outside it, so stopping means not rendering it: unmounting
   * the iframe is what ends whatever it was running.
   */
  stopped?: boolean;
  /** Drive the preview's scroll from the editor. */
  scrollRatio?: number | null;
  onScroll?: (ratio: number) => void;
}

let consoleId = 1;

/**
 * The preview frame.
 *
 * Isolation here is defence in depth, and every layer is deliberate:
 *
 * - `src` points at the `nbpreview` scheme, a different origin from the app.
 * - `sandbox` comes from Rust and never contains `allow-same-origin`, so the
 *   document's origin is opaque: it cannot touch `parent.document`, cookies, or
 *   storage, and Tauri does not inject its IPC into it.
 * - `allow` denies every powerful browser feature.
 * - `referrerPolicy="no-referrer"` keeps vault paths out of any request the
 *   note manages to make.
 * - `srcdoc` is never used: that would run note content in *this* document's
 *   origin, which is the one thing the whole design exists to prevent.
 */
export function PreviewHost({
  vaultId,
  path,
  reloadKey = 0,
  onConsole,
  onTitle,
  onNavigate,
  onHeartbeat,
  stopped = false,
  scrollRatio,
  onScroll,
}: Props): React.JSX.Element {
  const frame = useRef<HTMLIFrameElement>(null);
  const scheme = useSettings((s) => s.resolvedTheme);
  const fontSize = useSettings((s) => s.settings.editorFontSize);
  const sendAppearance = useCallback(() => {
    frame.current?.contentWindow?.postMessage({ type: 'nb:theme', scheme, fontSize }, '*');
  }, [scheme, fontSize]);
  useEffect(sendAppearance, [sendAppearance]);
  const [config, setConfig] = useState<PreviewFrameConfig | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    ipc
      .previewConfig(vaultId, path)
      .then((next) => {
        if (!cancelled) {
          setConfig(next);
          setError(null);
        }
      })
      .catch((e: unknown) => {
        if (!cancelled) setError(describeError(e));
      });
    return () => {
      cancelled = true;
    };
  }, [vaultId, path, reloadKey]);

  const handleMessage = useCallback(
    (event: MessageEvent) => {
      // The identity check that matters: only this frame's own window is
      // listened to. Any other sender — another frame, the opener, an extension
      // — is ignored before the payload is even parsed.
      if (!frame.current || event.source !== frame.current.contentWindow) return;
      const parsed = shimMessage.safeParse(event.data);
      if (!parsed.success) return;
      const message = parsed.data;
      // The frame reports the path it believes it is showing. The host uses the
      // path *it* opened, never the one in the message.
      switch (message.type) {
        case 'nb:ready':
          sendAppearance();
          onTitle?.(message.title);
          onHeartbeat?.();
          break;
        case 'nb:link-click':
          if (message.external) {
            const url = externalUrlOf(message.href);
            if (url) {
              toast.action('info', `Open ${hostOf(url)} in your browser?`, 'Open', () => {
                void ipc.openExternal(url).catch((e: unknown) => toast.error(describeError(e)));
              });
            }
          } else {
            // The href is note-authored text. It is resolved and re-validated
            // by the host before anything is read, so it is a request to
            // navigate, never a path this component trusts.
            onNavigate?.(message.href);
          }
          break;
        case 'nb:checkbox-toggle':
          // Go through the tabs store so an open buffer (and its unsaved
          // edits) is updated instead of writing stale on-disk content.
          void useTabs
            .getState()
            .toggleTask(vaultId, path, message.line, message.checked)
            .catch((e: unknown) => toast.error(describeError(e)));
          break;
        case 'nb:console':
          onConsole?.({ id: consoleId++, level: message.level, message: message.message });
          break;
        case 'nb:error':
          onConsole?.({ id: consoleId++, level: 'error', message: message.message });
          break;
        case 'nb:blocked':
          onConsole?.({
            id: consoleId++,
            level: 'blocked',
            message: `Blocked by ${message.directive}: ${message.blockedUri}`,
          });
          break;
        case 'nb:heartbeat':
          onHeartbeat?.();
          break;
        case 'nb:scroll':
          onScroll?.(message.ratio);
          break;
      }
    },
    [onConsole, onTitle, onNavigate, onHeartbeat, onScroll, path, vaultId, sendAppearance],
  );

  useEffect(() => {
    window.addEventListener('message', handleMessage);
    return () => window.removeEventListener('message', handleMessage);
  }, [handleMessage]);

  useEffect(() => {
    const win = frame.current?.contentWindow;
    if (!win || scrollRatio === null || scrollRatio === undefined) return;
    try {
      win.postMessage({ type: 'nb:scroll-to', ratio: scrollRatio }, '*');
    } catch {
      /* Opaque origin: a throw here just means the frame is not ready. */
    }
  }, [scrollRatio]);

  const src = useMemo(() => {
    if (!config) return undefined;
    // A cache-busting parameter rather than a reload() call: the frame is
    // cross-origin, so the host cannot reach into it to refresh it.
    return `${config.url}${config.url.includes('?') ? '&' : '?'}r=${reloadKey}`;
  }, [config, reloadKey]);

  if (error) {
    return (
      <div className="flex h-full items-center justify-center p-6" role="alert">
        <p className="text-danger text-ui">{error}</p>
      </div>
    );
  }

  if (stopped) {
    return (
      <div
        className="text-subtle flex h-full items-center justify-center p-6 text-ui"
        role="status"
        data-testid="preview-stopped"
      >
        Preview stopped. Reload to run it again.
      </div>
    );
  }

  if (!config || !src) {
    return (
      <div className="text-subtle flex h-full items-center justify-center text-ui" role="status">
        Preparing preview…
      </div>
    );
  }

  return (
    <iframe
      ref={frame}
      key={`${vaultId}:${path}`}
      src={src}
      title={`Preview of ${path}`}
      sandbox={config.sandbox}
      allow={config.allow}
      referrerPolicy="no-referrer"
      className="h-full w-full border-0 bg-bg"
      data-testid="preview-frame"
      data-nb-trust={config.trust}
    />
  );
}

/** Pull the real URL back out of the handler's `/__nb/external?u=` link. */
function externalUrlOf(href: string): string | null {
  try {
    const marker = '/__nb/external?u=';
    const at = href.indexOf(marker);
    const raw = at === -1 ? href : decodeURIComponent(href.slice(at + marker.length));
    return /^(https?|mailto):/i.test(raw) ? raw : null;
  } catch {
    return null;
  }
}

function hostOf(url: string): string {
  try {
    return new URL(url).host || url;
  } catch {
    return url;
  }
}
