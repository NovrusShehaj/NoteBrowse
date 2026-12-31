import assert from 'node:assert/strict';
import { mkdir, mkdtemp, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, it } from 'node:test';
import {
  collectFiles,
  formatSha256Sums,
  sha256,
  sha256File,
  writeSha256Sums,
} from './sha256sums.mjs';

describe('sha256sums', () => {
  it('formats GNU coreutils lines with two spaces, sorted by code point', () => {
    const text = formatSha256Sums([
      { name: 'b.bin', hash: 'bb' },
      { name: 'a.bin', hash: 'aa' },
      { name: 'Z.bin', hash: 'zz' },
    ]);
    // 'Z' (0x5A) sorts before 'a' (0x61); localeCompare would not be stable.
    assert.equal(text, 'zz  Z.bin\naa  a.bin\nbb  b.bin\n');
  });

  it('hashes known bytes and skips SHA256SUMS plus directories', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'nb-sha256-'));
    await writeFile(join(dir, 'abc.txt'), 'abc');
    await writeFile(join(dir, 'SHA256SUMS'), 'stale');
    await mkdir(join(dir, 'nested'));
    await writeFile(join(dir, 'nested', 'ignored.txt'), 'nope');

    const files = await collectFiles(dir);
    assert.deepEqual(files.map((file) => file.name).sort(), ['abc.txt']);

    const expected = sha256(Buffer.from('abc'));
    assert.equal(expected, 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');
    assert.equal(await sha256File(join(dir, 'abc.txt')), expected);

    const text = await writeSha256Sums(dir, join(dir, 'SHA256SUMS'));
    assert.equal(text, `${expected}  abc.txt\n`);
  });

  it('fails when the directory has nothing to hash', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'nb-sha256-empty-'));
    await writeFile(join(dir, 'SHA256SUMS'), 'only checksums');
    await assert.rejects(() => writeSha256Sums(dir), /no files to hash/);
  });
});
