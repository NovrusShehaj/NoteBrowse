/**
 * The harness for the preview sandbox suite (NB-024).
 *
 * Two servers on two ports, because the isolation being tested is an *origin*
 * boundary:
 *
 * - 1426 stands in for the application origin and serves only the host page.
 * - 1427 stands in for the `nbpreview` origin and serves the generated
 *   fixtures with the exact CSP headers the Rust handler produces.
 *
 * It also records "beacon" hits. A hostile fixture asks for a same-origin image
 * URL from a script; `img-src 'self'` allows that request, so a beacon arriving
 * means script execution was *not* blocked. That is how the suite proves a
 * negative without being able to look inside a script-less frame.
 *
 * The record only ever grows. The suite runs fully parallel against this single
 * process, so anything that cleared the record would let one test erase a hit
 * another test was still waiting for; tests take a baseline instead and assert
 * on the change.
 */
import { createServer } from 'node:http';
import { readFileSync, existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const fixtures = join(here, 'fixtures');
const manifest = JSON.parse(readFileSync(join(fixtures, 'manifest.json'), 'utf8'));

const APP_PORT = 1426;
const PREVIEW_PORT = 1427;

/** case name -> list of `via` values seen. */
const beacons = new Map();

const preview = createServer((req, res) => {
  const url = new URL(req.url ?? '/', `http://localhost:${PREVIEW_PORT}`);

  if (url.pathname === '/beacon') {
    const name = url.searchParams.get('case') ?? 'unknown';
    const via = url.searchParams.get('via') ?? 'unknown';
    beacons.set(name, [...(beacons.get(name) ?? []), via]);
    res.writeHead(200, { 'content-type': 'image/gif' });
    res.end();
    return;
  }

  if (url.pathname === '/__nb/shim.js') {
    const shim = join(here, '../../../../packages/preview-shim/dist/shim.js');
    res.writeHead(200, {
      'content-type': 'text/javascript; charset=utf-8',
      'x-content-type-options': 'nosniff',
    });
    res.end(existsSync(shim) ? readFileSync(shim) : '');
    return;
  }

  if (url.pathname.startsWith('/__nb/external')) {
    // The real handler answers 204 and tells the app; nothing navigates.
    res.writeHead(204).end();
    return;
  }

  // `/<vaultId>/<path>` — the fixture for that note.
  const wanted = url.pathname.split('/').filter(Boolean).slice(1).join('/');
  const found = manifest.cases.find((c) => c.path === wanted);
  if (!found) {
    res.writeHead(404, { 'content-type': 'text/html' }).end('<h1>404</h1>');
    return;
  }
  res.writeHead(200, {
    'content-type': 'text/html; charset=utf-8',
    'content-security-policy': found.csp,
    'x-content-type-options': 'nosniff',
    'referrer-policy': 'no-referrer',
    'cache-control': 'no-store',
  });
  res.end(readFileSync(join(fixtures, found.file)));
});

const app = createServer((req, res) => {
  const url = new URL(req.url ?? '/', `http://localhost:${APP_PORT}`);

  if (url.pathname === '/beacons') {
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify(Object.fromEntries(beacons)));
    return;
  }
  if (url.pathname === '/manifest.json') {
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify(manifest));
    return;
  }

  // The Tailwind worker check (NB-030): the same worker the app ships, running
  // in a real browser Worker rather than in a Node test harness.
  if (url.pathname === '/tailwind/worker.js') {
    const bundle = join(here, '../tailwind/dist/tailwind.worker.js');
    res.writeHead(200, { 'content-type': 'text/javascript; charset=utf-8' });
    res.end(existsSync(bundle) ? readFileSync(bundle) : 'throw new Error("worker not built")');
    return;
  }
  if (url.pathname === '/tailwind') {
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    res.end(`<!doctype html>
<html><head><meta charset="utf-8"><title>Tailwind worker check</title></head>
<body>
<pre id="out">pending</pre>
<script type="module">
  const worker = new Worker('/tailwind/worker.js', { type: 'module' });
  window.__nbCompile = (entryCss, candidates) =>
    new Promise((resolve) => {
      const id = 'c' + Math.random().toString(36).slice(2);
      const onMessage = (event) => {
        const m = event.data;
        if (m.id !== id) return;
        if (m.type === 'import-request') {
          // Nothing outside Tailwind's own bundle is available here.
          worker.postMessage({
            type: 'import-result',
            id,
            requestId: m.requestId,
            ok: false,
            content: '',
            error: 'no vault in this harness',
          });
          return;
        }
        worker.removeEventListener('message', onMessage);
        resolve(m);
      };
      worker.addEventListener('message', onMessage);
      worker.postMessage({ type: 'compile', id, entryCss, candidates });
    });
  document.getElementById('out').textContent = 'ready';
</script>
</body></html>`);
    return;
  }

  const name = url.searchParams.get('case');
  const found = manifest.cases.find((c) => c.name === name);
  if (!found) {
    res.writeHead(404, { 'content-type': 'text/html' }).end('<h1>pick a case</h1>');
    return;
  }

  // The host page mirrors the application's own CSP: `frame-src` limited to the
  // preview origin, so the frame cannot navigate itself anywhere else.
  res.writeHead(200, {
    'content-type': 'text/html; charset=utf-8',
    'content-security-policy': [
      "default-src 'self'",
      `frame-src http://localhost:${PREVIEW_PORT}`,
      "script-src 'self' 'unsafe-inline'",
      "style-src 'self' 'unsafe-inline'",
      "object-src 'none'",
      "base-uri 'self'",
      "form-action 'none'",
    ].join('; '),
  });
  res.end(`<!doctype html>
<html><head><meta charset="utf-8"><title>NoteBrowse sandbox harness</title></head>
<body style="margin:0">
<div id="app-secret" data-secret="the-app-dom-must-be-unreachable">application chrome</div>
<iframe
  id="preview"
  data-testid="preview-frame"
  src="http://localhost:${PREVIEW_PORT}/${manifest.vaultId}/${found.path}"
  sandbox="${found.sandbox}"
  allow="${found.allow}"
  referrerpolicy="no-referrer"
  style="width:100%;height:90vh;border:0"></iframe>
</body></html>`);
});

preview.listen(PREVIEW_PORT, () => console.log(`preview origin on ${PREVIEW_PORT}`));
app.listen(APP_PORT, () => console.log(`app origin on ${APP_PORT}`));
