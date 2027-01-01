import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { describe, it } from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  extractChangelogSection,
  formatReleaseNotes,
  notesForChangelog,
  parseTag,
  stripLinkDefinitions,
  UNSIGNED_NOTICE,
  writeGitHubOutput,
} from './changelog-release-notes.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');

const SAMPLE = `# Changelog

## [Unreleased]

- not this

## [0.1.0] - 2026-12-31

### Added

- Vaults as plain folders.

### Security

- One path validator.

## [0.0.1] - 2026-01-01

- Historic.

[Unreleased]: https://github.com/NovrusShehaj/NoteBrowse/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/NovrusShehaj/NoteBrowse/releases/tag/v0.1.0
`;

describe('parseTag', () => {
  it('accepts v-prefixed and bare versions', () => {
    assert.deepEqual(parseTag('v0.1.0'), { tag: 'v0.1.0', version: '0.1.0' });
    assert.deepEqual(parseTag('0.1.0'), { tag: 'v0.1.0', version: '0.1.0' });
    assert.deepEqual(parseTag('refs/tags/v0.1.0'), { tag: 'v0.1.0', version: '0.1.0' });
  });

  it('rejects non-semver tags', () => {
    assert.throws(() => parseTag('main'), /not a vX\.Y\.Z version tag/);
    assert.throws(() => parseTag(''), /a release tag is required/);
  });
});

describe('extractChangelogSection', () => {
  it('returns the body for the requested version and skips Unreleased', () => {
    const body = extractChangelogSection(SAMPLE, '0.1.0');
    assert.match(body, /Vaults as plain folders/);
    assert.match(body, /One path validator/);
    assert.doesNotMatch(body, /not this/);
    assert.doesNotMatch(body, /Historic/);
    assert.doesNotMatch(body, /github\.com/);
  });

  it('fails when the section is missing or empty', () => {
    assert.throws(
      () => extractChangelogSection(SAMPLE, '9.9.9'),
      /Expected a heading `## \[9\.9\.9\]`/,
    );
    assert.throws(
      () => extractChangelogSection('## [0.1.0] - 2026-12-31\n\n', '0.1.0'),
      /is empty/,
    );
    assert.throws(
      () => extractChangelogSection('## [0.1.0] — 2026-12-31\n\n- notes\n', '0.1.0'),
      /Expected a heading `## \[0\.1\.0\]`/,
    );
  });

  it('strips trailing Keep-a-Changelog link definitions from the last section', () => {
    const last = `# Changelog

## [0.1.0] - 2026-12-31

- First tagged release.

[Unreleased]: https://example.test/compare/v0.1.0...HEAD
[0.1.0]: https://example.test/releases/tag/v0.1.0
`;
    assert.equal(extractChangelogSection(last, '0.1.0'), '- First tagged release.');
    assert.equal(stripLinkDefinitions('body\n\n[0.1.0]: https://x\n'), 'body');
  });
});

describe('formatReleaseNotes', () => {
  it('prefixes unsigned-build guidance and points at CHANGELOG.md', () => {
    const notes = formatReleaseNotes({
      version: '0.1.0',
      section: '- Vaults as plain folders.',
    });
    assert.ok(notes.startsWith(UNSIGNED_NOTICE));
    assert.match(notes, /## 0\.1\.0/);
    assert.match(notes, /Vaults as plain folders/);
    assert.match(notes, /SHA256SUMS/);
    assert.match(notes, /CHANGELOG\.md/);
  });
});

describe('notesForChangelog', () => {
  it('combines tag parsing, extraction, and formatting', () => {
    const notes = notesForChangelog(SAMPLE, 'v0.1.0');
    assert.equal(notes.tag, 'v0.1.0');
    assert.equal(notes.version, '0.1.0');
    assert.match(notes.body, /Vaults as plain folders/);
  });
});

describe('committed CHANGELOG.md', () => {
  it('has a non-empty 0.1.0 section matching the workspace version', async () => {
    const changelog = await readFile(join(root, 'CHANGELOG.md'), 'utf8');
    const manifest = JSON.parse(await readFile(join(root, 'package.json'), 'utf8'));
    const notes = notesForChangelog(changelog, `v${manifest.version}`);
    assert.equal(notes.version, manifest.version);
    assert.match(notes.section, /### Added/);
  });
});

describe('writeGitHubOutput', () => {
  it('writes a heredoc that cannot collide with the body', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'nb-changelog-'));
    const out = join(dir, 'github_output');
    await writeFile(out, '');
    writeGitHubOutput('body', 'line one\nline two', out);
    const text = await readFile(out, 'utf8');
    assert.match(
      text,
      /^body<<EOF_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\nline one\nline two\nEOF_[0-9a-f-]{36}\n$/,
    );
  });
});

describe('CLI flags', () => {
  const script = join(root, 'scripts/changelog-release-notes.mjs');

  it('rejects --tag together with --from-manifests', () => {
    const result = spawnSync(process.execPath, [script, '--tag', 'v0.1.0', '--from-manifests'], {
      encoding: 'utf8',
    });
    assert.notEqual(result.status, 0);
    assert.match(result.stderr, /cannot be used together/);
  });
});
