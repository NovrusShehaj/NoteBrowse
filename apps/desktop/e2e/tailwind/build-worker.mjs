/**
 * Bundle the Tailwind worker for the browser check (NB-030).
 *
 * The worker that ships is bundled by Vite; this produces the same module with
 * esbuild so the check can run against a plain static server rather than
 * needing the whole application. If Tailwind's core needed `fs` or `path`, this
 * build would fail here rather than at runtime in a user's preview.
 */
import { build } from 'esbuild';
import { readFileSync, mkdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
/** pnpm keeps packages out of the workspace root, so resolve rather than guess. */
const tailwindDir = dirname(dirname(require.resolve('tailwindcss')));

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../..');
const out = resolve(here, 'dist/tailwind.worker.js');
mkdirSync(dirname(out), { recursive: true });

/** Vite's `?raw` suffix, reimplemented for esbuild. */
const rawLoader = {
  name: 'raw',
  setup(build) {
    build.onResolve({ filter: /\?raw$/ }, (args) => ({
      path: resolve(args.resolveDir, args.path.replace(/\?raw$/, '')),
      namespace: 'raw',
      pluginData: { specifier: args.path },
    }));
    build.onLoad({ filter: /.*/, namespace: 'raw' }, (args) => {
      const specifier = args.pluginData.specifier.replace(/\?raw$/, '');
      // Bare specifiers such as `tailwindcss/index.css` live in the package,
      // not next to the importer.
      const file = specifier.startsWith('tailwindcss/')
        ? resolve(tailwindDir, specifier.slice('tailwindcss/'.length))
        : args.path;
      return {
        contents: `export default ${JSON.stringify(readFileSync(file, 'utf8'))};`,
        loader: 'js',
      };
    });
  },
};

await build({
  entryPoints: [resolve(root, 'src/workers/tailwind.worker.ts')],
  outfile: out,
  bundle: true,
  format: 'esm',
  target: ['chrome110'],
  platform: 'browser',
  // If the compiler reached for a Node builtin, this would surface as an
  // unresolved import instead of a mysterious runtime failure.
  external: [],
  plugins: [rawLoader],
  logLevel: 'warning',
});

console.log(`wrote ${out}`);
