#!/usr/bin/env node
/**
 * Check that every manifest agrees on the NoteBrowse version, and optionally
 * that a release tag matches it.
 *
 * Usage:
 *   node scripts/check-versions.mjs
 *   node scripts/check-versions.mjs --tag v0.1.0
 */
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

function fail(message) {
  console.error(`version check failed: ${message}`);
  process.exit(1);
}

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const readJson = (rel) => {
  try {
    return JSON.parse(readFileSync(join(root, rel), 'utf8'));
  } catch (error) {
    fail(
      `could not read manifest ${rel}: ${error instanceof Error ? error.message : String(error)}`,
    );
  }
};

const sources = new Map();
const jsonManifests = [
  'package.json',
  'apps/desktop/package.json',
  'packages/agent-core/package.json',
  'packages/preview-shim/package.json',
  'packages/shared-types/package.json',
  'apps/desktop/src-tauri/tauri.conf.json',
];
for (const manifest of jsonManifests) {
  sources.set(manifest, readJson(manifest).version);
}

const cargoToml = readFileSync(join(root, 'Cargo.toml'), 'utf8');
const workspaceVersion = /^\[workspace\.package\][\s\S]*?^version\s*=\s*"([^"]+)"/m.exec(
  cargoToml,
)?.[1];
if (!workspaceVersion) fail('could not read [workspace.package].version from Cargo.toml');
sources.set('Cargo.toml [workspace.package]', workspaceVersion);

for (const manifest of [
  'crates/nb-core/Cargo.toml',
  'crates/nb-mcp/Cargo.toml',
  'apps/desktop/src-tauri/Cargo.toml',
]) {
  const text = readFileSync(join(root, manifest), 'utf8');
  if (!/^version\.workspace\s*=\s*true/m.test(text)) {
    fail(`${manifest} must inherit version.workspace = true`);
  }
}

const expected = sources.get('package.json');
const mismatches = [...sources].filter(([, version]) => version !== expected);
if (mismatches.length > 0) {
  for (const [manifest, version] of mismatches) {
    console.error(`  ${manifest}: ${version} (expected ${expected})`);
  }
  fail('manifests disagree on the version');
}
console.log(`All manifests agree on version ${expected}.`);

const tagIndex = process.argv.indexOf('--tag');
if (tagIndex !== -1) {
  const raw = process.argv[tagIndex + 1];
  if (!raw) fail('--tag needs a value');
  const tag = raw.replace(/^v/, '');
  if (tag !== expected) fail(`tag ${raw} does not match manifest version ${expected}`);
  console.log(`Tag ${raw} matches.`);
}
