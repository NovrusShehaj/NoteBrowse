/// <reference lib="webworker" />
/**
 * The Tailwind compiler, in a Web Worker.
 *
 * Tailwind v4's core is a JavaScript library, so it has to run somewhere in the
 * app process. A worker is the right place: compiling a stylesheet is
 * CPU-bound and would otherwise stall the editor, and a worker has no DOM to
 * touch even if a stylesheet found a way to influence it.
 *
 * The worker never reads a file. Everything it needs arrives as a string, and
 * an `@import` it cannot satisfy from its own bundle is sent back to the main
 * thread, which asks the Rust host — where the path is validated like any
 * other. `@plugin` and `@config` are refused: they load JavaScript, and vault
 * JavaScript must never execute in the application's context.
 */
import { compile } from 'tailwindcss';
import tailwindIndexCss from 'tailwindcss/index.css?raw';
import tailwindPreflightCss from 'tailwindcss/preflight.css?raw';
import tailwindThemeCss from 'tailwindcss/theme.css?raw';
import tailwindUtilitiesCss from 'tailwindcss/utilities.css?raw';

export interface CompileRequest {
  type: 'compile';
  id: string;
  entryCss: string;
  candidates: string[];
}

export interface ImportResponse {
  type: 'import-result';
  id: string;
  requestId: string;
  ok: boolean;
  content: string;
  error?: string;
}

export type WorkerInbound = CompileRequest | ImportResponse;

export interface ImportRequest {
  type: 'import-request';
  id: string;
  requestId: string;
  specifier: string;
}

export interface CompileResult {
  type: 'result';
  id: string;
  css: string;
  ms: number;
  diagnostics: { severity: 'error' | 'warning'; message: string }[];
}

export interface CompileFailure {
  type: 'failure';
  id: string;
  message: string;
}

export type WorkerOutbound = ImportRequest | CompileResult | CompileFailure;

/** Tailwind's own stylesheets, bundled so the common case needs no round trip. */
const BUILTIN: Record<string, string> = {
  tailwindcss: tailwindIndexCss,
  'tailwindcss/index.css': tailwindIndexCss,
  'tailwindcss/preflight': tailwindPreflightCss,
  'tailwindcss/preflight.css': tailwindPreflightCss,
  'tailwindcss/theme': tailwindThemeCss,
  'tailwindcss/theme.css': tailwindThemeCss,
  'tailwindcss/utilities': tailwindUtilitiesCss,
  'tailwindcss/utilities.css': tailwindUtilitiesCss,
};

const pendingImports = new Map<string, (result: ImportResponse) => void>();
let nextRequest = 1;

function post(message: WorkerOutbound): void {
  self.postMessage(message);
}

self.addEventListener('message', (event: MessageEvent<WorkerInbound>) => {
  const message = event.data;
  if (message.type === 'import-result') {
    pendingImports.get(message.requestId)?.(message);
    pendingImports.delete(message.requestId);
    return;
  }
  if (message.type === 'compile') {
    void run(message);
  }
});

async function run(request: CompileRequest): Promise<void> {
  const started = Date.now();
  const diagnostics: CompileResult['diagnostics'] = [];
  try {
    const compiler = await compile(request.entryCss, {
      base: '/',
      // A stylesheet in a vault cannot load JavaScript into the app. Refusing
      // here is the last line; `nb_core::styles::diagnostics` already tells the
      // user why their `@plugin` line will not work.
      loadModule: () =>
        Promise.reject(
          new Error(
            '@plugin and @config are not supported: they would run JavaScript from the vault inside NoteBrowse.',
          ),
        ),
      loadStylesheet: async (id: string, base: string) => {
        const builtin = BUILTIN[id] ?? BUILTIN[id.replace(/^\.\//, '')];
        if (builtin !== undefined) {
          return { path: id, base, content: builtin };
        }
        const content = await askForStylesheet(request.id, id);
        return { path: id, base, content };
      },
    });

    post({
      type: 'result',
      id: request.id,
      css: compiler.build(request.candidates),
      ms: Date.now() - started,
      diagnostics,
    });
  } catch (error) {
    post({
      type: 'failure',
      id: request.id,
      message: error instanceof Error ? error.message : String(error),
    });
  }
}

function askForStylesheet(id: string, specifier: string): Promise<string> {
  const requestId = `r${nextRequest++}`;
  return new Promise<string>((resolve, reject) => {
    pendingImports.set(requestId, (result) => {
      if (result.ok) resolve(result.content);
      else reject(new Error(result.error ?? `could not import ${specifier}`));
    });
    post({ type: 'import-request', id, requestId, specifier });
  });
}
