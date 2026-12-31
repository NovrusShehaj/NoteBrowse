#!/usr/bin/env node
/**
 * Local quality gates, cross-platform.
 *
 * Runs the same lint, type, unit, Rust, and supply-chain gates as CI's
 * frontend, Rust, and supply-chain jobs. Platform builds and the Playwright
 * suite are separate: `pnpm check:all` is meant to be fast enough to run
 * before every commit or push.
 */
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const shell = process.platform === 'win32';

function run(label, command, args) {
  console.log(`\n==> ${label}`);
  const result = spawnSync(command, args, { cwd: root, stdio: 'inherit', shell });
  if (result.error) {
    console.error(result.error.message);
    process.exit(1);
  }
  if (result.status !== 0) process.exit(result.status ?? 1);
}

run('Prettier', 'pnpm', ['fmt:check']);
run('ESLint', 'pnpm', ['lint']);
run('TypeScript', 'pnpm', ['typecheck']);
run('Versions', 'pnpm', ['check:versions']);
run('Changelog', 'pnpm', ['check:changelog']);
run('Vitest', 'pnpm', ['test']);
run('cargo fmt', 'cargo', ['fmt', '--all', '--', '--check']);
run('cargo clippy', 'cargo', ['clippy', '--workspace', '--all-targets', '--', '-D', 'warnings']);
run('cargo test', 'cargo', ['test', '--workspace']);
run('cargo bench build', 'cargo', ['bench', '-p', 'nb-core', '--no-run']);

const deny = spawnSync('cargo', ['deny', '--version'], { cwd: root, stdio: 'ignore', shell });
if (deny.status === 0) {
  run('cargo deny', 'cargo', ['deny', 'check']);
} else {
  console.log('\nnote: cargo-deny is not installed; skipping the supply-chain check.');
  console.log('      install it with: cargo install cargo-deny');
}

console.log('\nAll local checks passed. Run the Playwright suite separately:');
console.log('  pnpm --filter @notebrowse/desktop exec playwright test');
