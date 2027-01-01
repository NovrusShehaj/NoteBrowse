#!/usr/bin/env node
/**
 * Write a GNU coreutils-style SHA256SUMS file for every regular file in a
 * directory (non-recursive). Names are sorted so the file is stable.
 *
 * Usage:
 *   node scripts/sha256sums.mjs <dir> --output SHA256SUMS
 */
import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { readdir, stat, writeFile } from 'node:fs/promises';
import { basename, join } from 'node:path';
import { pipeline } from 'node:stream/promises';
import { pathToFileURL } from 'node:url';

const SKIP_NAMES = new Set(['SHA256SUMS', 'SHA256SUMS.txt']);

export function sha256(buffer) {
  return createHash('sha256').update(buffer).digest('hex');
}

export async function sha256File(path) {
  const hash = createHash('sha256');
  await pipeline(createReadStream(path), hash);
  return hash.digest('hex');
}

function compareNames(a, b) {
  if (a < b) return -1;
  if (a > b) return 1;
  return 0;
}

export function formatSha256Sums(entries) {
  const lines = [...entries]
    .sort((a, b) => compareNames(a.name, b.name))
    .map(({ hash, name }) => `${hash}  ${name}`);
  if (lines.length === 0) {
    throw new Error('no files to hash');
  }
  return `${lines.join('\n')}\n`;
}

export async function collectFiles(dir) {
  const names = await readdir(dir);
  const files = [];
  for (const name of names) {
    if (SKIP_NAMES.has(name) || name.startsWith('.')) continue;
    const full = join(dir, name);
    const info = await stat(full);
    if (!info.isFile()) continue;
    files.push({ name: basename(name), path: full });
  }
  return files;
}

export async function writeSha256Sums(dir, outputPath) {
  const files = await collectFiles(dir);
  const entries = [];
  for (const file of files) {
    entries.push({ name: file.name, hash: await sha256File(file.path) });
  }
  const text = formatSha256Sums(entries);
  if (outputPath) await writeFile(outputPath, text);
  return text;
}

function fail(message) {
  console.error(`sha256sums failed: ${message}`);
  process.exit(1);
}

async function main(argv = process.argv.slice(2)) {
  const dir = argv.find(
    (arg, i) => arg !== '--output' && argv[i - 1] !== '--output' && !arg.startsWith('-'),
  );
  const outputIndex = argv.indexOf('--output');
  const outputPath = outputIndex === -1 ? undefined : argv[outputIndex + 1];
  if (!dir) fail('pass a directory of files to hash');
  if (outputIndex !== -1 && !outputPath) fail('--output needs a path');
  try {
    const text = await writeSha256Sums(dir, outputPath);
    if (!outputPath) process.stdout.write(text);
  } catch (error) {
    fail(error instanceof Error ? error.message : String(error));
  }
}

const invokedDirectly =
  process.argv[1] !== undefined && import.meta.url === pathToFileURL(process.argv[1]).href;

if (invokedDirectly) {
  await main();
}
