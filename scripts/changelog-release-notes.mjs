#!/usr/bin/env node
/**
 * Extract Keep-a-Changelog notes for a release tag, and optionally write them
 * in the form GitHub Releases expect.
 *
 * Usage:
 *   node scripts/changelog-release-notes.mjs --tag v0.1.0
 *   node scripts/changelog-release-notes.mjs --tag v0.1.0 --check
 *   node scripts/changelog-release-notes.mjs --from-manifests
 *   node scripts/changelog-release-notes.mjs --tag v0.1.0 --output notes.md
 *   node scripts/changelog-release-notes.mjs --tag v0.1.0 --github-output
 *
 * `--tag` and `--from-manifests` are mutually exclusive. A prerelease tag such
 * as v0.2.0-rc.1 needs its own `## [0.2.0-rc.1]` heading; it does not fall
 * back to Unreleased or to the matching X.Y.Z section.
 */
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import { randomUUID } from 'node:crypto';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const UNSIGNED_NOTICE = `\
**These builds are not code-signed or notarized.**

macOS Gatekeeper and Windows SmartScreen will warn on first launch. See the
[README](https://github.com/NovrusShehaj/NoteBrowse#opening-unsigned-builds)
for how to open them, and verify the files you downloaded against \`SHA256SUMS\`
attached to this release.`;

export function parseTag(raw) {
  if (typeof raw !== 'string' || raw.trim() === '') {
    throw new Error('a release tag is required');
  }
  const tag = raw.trim().replace(/^refs\/tags\//, '');
  const version = tag.replace(/^v/, '');
  if (!/^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/.test(version)) {
    throw new Error(`tag ${raw} is not a vX.Y.Z version tag`);
  }
  return { tag: tag.startsWith('v') ? tag : `v${version}`, version };
}

export function stripLinkDefinitions(body) {
  const lines = body.split('\n');
  let end = lines.length;
  while (end > 0) {
    const line = lines[end - 1].trim();
    if (line === '' || /^\[[^\]]+\]:\s+\S+/.test(line)) {
      end -= 1;
      continue;
    }
    break;
  }
  return lines.slice(0, end).join('\n').trim();
}

export function extractChangelogSection(markdown, version) {
  if (typeof markdown !== 'string' || markdown.trim() === '') {
    throw new Error('CHANGELOG.md is empty');
  }
  const escaped = version.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const heading = new RegExp(`^## \\[${escaped}\\](?:\\s+-\\s+\\d{4}-\\d{2}-\\d{2})?\\s*$`, 'm');
  const match = heading.exec(markdown);
  if (!match) {
    throw new Error(
      `CHANGELOG.md has no section for [${version}]. Expected a heading \`## [${version}]\` or \`## [${version}] - YYYY-MM-DD\` (hyphen-minus, not an em dash). A prerelease tag needs its own heading of that form; it does not fall back to Unreleased.`,
    );
  }
  const rest = markdown.slice(match.index + match[0].length);
  const next = /^## \[/m.exec(rest);
  const raw = next ? rest.slice(0, next.index) : rest;
  const body = stripLinkDefinitions(raw);
  if (!body) {
    throw new Error(`CHANGELOG.md section [${version}] is empty`);
  }
  return body;
}

export function formatReleaseNotes({ version, section }) {
  return [
    UNSIGNED_NOTICE,
    '',
    `## ${version}`,
    '',
    section,
    '',
    'Full history is in [CHANGELOG.md](https://github.com/NovrusShehaj/NoteBrowse/blob/main/CHANGELOG.md).',
    '',
  ].join('\n');
}

export function writeGitHubOutput(name, value, outputPath = process.env.GITHUB_OUTPUT) {
  if (!outputPath) {
    throw new Error('GITHUB_OUTPUT is not set');
  }
  const delim = `EOF_${randomUUID()}`;
  appendFileSync(outputPath, `${name}<<${delim}\n${value}\n${delim}\n`);
}

function fail(message) {
  console.error(`changelog notes failed: ${message}`);
  process.exit(1);
}

function parseArgs(argv) {
  const options = {
    tag: undefined,
    fromManifests: false,
    check: false,
    output: undefined,
    githubOutput: false,
    help: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    switch (arg) {
      case '--tag': {
        const value = argv[i + 1];
        if (!value || value.startsWith('-')) fail('--tag needs a value');
        options.tag = value;
        i += 1;
        break;
      }
      case '--from-manifests':
        options.fromManifests = true;
        break;
      case '--check':
        options.check = true;
        break;
      case '--output': {
        const value = argv[i + 1];
        if (!value || value.startsWith('-')) fail('--output needs a path');
        options.output = value;
        i += 1;
        break;
      }
      case '--github-output':
        options.githubOutput = true;
        break;
      case '--help':
      case '-h':
        options.help = true;
        break;
      default:
        fail(`unknown argument: ${arg}`);
    }
  }
  return options;
}

export function notesForChangelog(markdown, tagOrVersion) {
  const { tag, version } = parseTag(tagOrVersion);
  const section = extractChangelogSection(markdown, version);
  return { tag, version, section, body: formatReleaseNotes({ version, section }) };
}

function main(argv = process.argv.slice(2)) {
  const options = parseArgs(argv);
  if (options.help) {
    console.log(`Usage:
  node scripts/changelog-release-notes.mjs --tag v0.1.0
  node scripts/changelog-release-notes.mjs --tag v0.1.0 --check
  node scripts/changelog-release-notes.mjs --from-manifests
  node scripts/changelog-release-notes.mjs --tag v0.1.0 --output notes.md
  node scripts/changelog-release-notes.mjs --tag v0.1.0 --github-output`);
    return;
  }
  if (options.fromManifests && options.tag) {
    fail('--from-manifests and --tag cannot be used together');
  }

  const root = join(dirname(fileURLToPath(import.meta.url)), '..');
  let tagOrVersion = options.tag;
  if (options.fromManifests) {
    const manifest = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
    tagOrVersion = `v${manifest.version}`;
  }
  if (!tagOrVersion) fail('pass --tag vX.Y.Z or --from-manifests');

  let markdown;
  try {
    markdown = readFileSync(join(root, 'CHANGELOG.md'), 'utf8');
  } catch (error) {
    fail(`could not read CHANGELOG.md: ${error instanceof Error ? error.message : String(error)}`);
  }

  let notes;
  try {
    notes = notesForChangelog(markdown, tagOrVersion);
  } catch (error) {
    fail(error instanceof Error ? error.message : String(error));
  }

  if (options.check || options.fromManifests) {
    console.log(`CHANGELOG.md has notes for ${notes.tag}.`);
    if (options.check && !options.output && !options.githubOutput) return;
  }

  if (options.output) writeFileSync(options.output, notes.body);
  if (options.githubOutput) writeGitHubOutput('body', notes.body);
  if (!options.output && !options.githubOutput && !options.check && !options.fromManifests) {
    process.stdout.write(notes.body);
  }
}

const invokedDirectly =
  process.argv[1] !== undefined && import.meta.url === pathToFileURL(process.argv[1]).href;

if (invokedDirectly) {
  main();
}
