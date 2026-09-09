/**
 * The NoteBrowse preview shim.
 *
 * This is the only script NoteBrowse itself puts into a preview document. It
 * runs inside a sandboxed frame with an opaque origin: there is no Tauri IPC
 * here, no access to the application's DOM, and no way to reach the vault. Its
 * entire channel to the app is `postMessage` to `parent`.
 *
 * It exists to report — links clicked, headings scrolled past, a task box
 * ticked, a script error — never to do. Every message is a request the host is
 * free to ignore, and the host validates each one before acting.
 */

interface ShimConfig {
  path: string;
  trust: string;
}

type OutboundMessage =
  | { type: 'nb:ready'; path: string; trust: string; title: string }
  | { type: 'nb:link-click'; path: string; href: string; external: boolean }
  | { type: 'nb:scroll'; path: string; heading: string | null; ratio: number }
  | { type: 'nb:checkbox-toggle'; path: string; line: number; checked: boolean }
  | { type: 'nb:console'; path: string; level: string; message: string }
  | { type: 'nb:error'; path: string; message: string; source: string | null }
  | { type: 'nb:blocked'; path: string; directive: string; blockedUri: string }
  | { type: 'nb:heartbeat'; path: string };

const script = document.currentScript as HTMLScriptElement | null;
const config: ShimConfig = {
  path: script?.dataset['nbPath'] ?? '',
  trust: script?.dataset['nbTrust'] ?? 'Static',
};

/**
 * Messages go to `parent` with a wildcard target origin because this document's
 * own origin is opaque and the app's origin differs per platform. That is safe
 * in this direction: the payload is public information about a note the app
 * already has open, and the *host* verifies `event.source` before believing
 * anything. Nothing secret is ever posted from here.
 */
function post(message: OutboundMessage): void {
  try {
    window.parent.postMessage(message, '*');
  } catch {
    /* A frame with no parent is a preview opened directly; nothing to report. */
  }
}

function isExternal(href: string): boolean {
  return /^(https?|mailto|tel):/i.test(href);
}

document.addEventListener(
  'click',
  (event) => {
    const anchor = (event.target as Element | null)?.closest?.('a');
    if (!anchor) return;
    const href = anchor.getAttribute('href') ?? '';
    if (href === '' || href.startsWith('#')) return;

    // External links were already rewritten by the host to an endpoint that
    // navigates nowhere; reporting the click lets the app offer to open it.
    const external = isExternal(href) || href.startsWith('/__nb/external');
    if (external) event.preventDefault();
    post({ type: 'nb:link-click', path: config.path, href, external });
  },
  true,
);

document.addEventListener(
  'change',
  (event) => {
    const input = event.target as HTMLInputElement | null;
    if (!input || input.type !== 'checkbox') return;
    const line = Number(input.dataset['nbLine'] ?? NaN);
    if (!Number.isFinite(line)) return;
    post({ type: 'nb:checkbox-toggle', path: config.path, line, checked: input.checked });
  },
  true,
);

let scrollTimer: number | undefined;
window.addEventListener(
  'scroll',
  () => {
    window.clearTimeout(scrollTimer);
    scrollTimer = window.setTimeout(() => {
      const headings = Array.from(document.querySelectorAll('h1[id], h2[id], h3[id]'));
      const current = headings.filter((h) => h.getBoundingClientRect().top <= 8).pop();
      const scrollable = Math.max(1, document.body.scrollHeight - window.innerHeight);
      post({
        type: 'nb:scroll',
        path: config.path,
        heading: current?.id ?? null,
        ratio: Math.min(1, window.scrollY / scrollable),
      });
    }, 100);
  },
  { passive: true },
);

window.addEventListener('error', (event) => {
  post({
    type: 'nb:error',
    path: config.path,
    message: String(event.message ?? 'Script error'),
    source: event.filename || null,
  });
});

window.addEventListener('unhandledrejection', (event) => {
  post({
    type: 'nb:error',
    path: config.path,
    message: `Unhandled promise rejection: ${String(event.reason)}`,
    source: null,
  });
});

// A blocked request is the sandbox doing its job. Surfacing it in the preview
// console is what stops that from looking like a mysterious blank area.
window.addEventListener('securitypolicyviolation', (event) => {
  post({
    type: 'nb:blocked',
    path: config.path,
    directive: event.violatedDirective,
    blockedUri: event.blockedURI,
  });
});

for (const level of ['log', 'info', 'warn', 'error'] as const) {
  const original = console[level].bind(console);
  console[level] = (...args: unknown[]): void => {
    original(...args);
    post({
      type: 'nb:console',
      path: config.path,
      level,
      message: args.map((a) => (typeof a === 'string' ? a : safeStringify(a))).join(' '),
    });
  };
}

function safeStringify(value: unknown): string {
  try {
    return JSON.stringify(value) ?? String(value);
  } catch {
    return String(value);
  }
}

// A heartbeat so the host can tell "busy script" from "wedged script" and offer
// to stop it.
window.addEventListener('message', (event) => {
  if (event.source !== window.parent) return;
  const data = event.data as {
    type?: string;
    ratio?: number;
    heading?: string;
    scheme?: unknown;
    fontSize?: unknown;
  } | null;
  if (data?.type === 'nb:theme') {
    if (
      !['light', 'dark', 'hc'].includes(String(data.scheme)) ||
      typeof data.scheme !== 'string' ||
      typeof data.fontSize !== 'number' ||
      !Number.isFinite(data.fontSize)
    )
      return;
    document.documentElement.dataset['theme'] = data.scheme;
    document.documentElement.style.colorScheme = data.scheme === 'hc' ? 'dark' : data.scheme;
    document.documentElement.style.setProperty(
      '--nb-preview-font-size',
      `${Math.min(32, Math.max(9, data.fontSize))}px`,
    );
    return;
  }
  if (!data || data.type !== 'nb:scroll-to') return;
  if (typeof data.heading === 'string' && data.heading !== '') {
    document.getElementById(data.heading)?.scrollIntoView({ block: 'start' });
    return;
  }
  if (typeof data.ratio === 'number' && Number.isFinite(data.ratio)) {
    const scrollable = Math.max(1, document.body.scrollHeight - window.innerHeight);
    window.scrollTo(0, Math.min(1, Math.max(0, data.ratio)) * scrollable);
  }
});

window.setInterval(() => post({ type: 'nb:heartbeat', path: config.path }), 2000);

post({
  type: 'nb:ready',
  path: config.path,
  trust: config.trust,
  title: document.title,
});

export {};
