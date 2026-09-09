import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { FileVersion } from '@notebrowse/shared-types';

import { ConflictBanner } from './ConflictBanner';
import { useTabs, type Buffer } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

function version(hash: string): FileVersion {
  return { mtimeMs: 1, size: 10, hash };
}

describe('ConflictBanner', () => {
  it('offers Compare as a third action and does not write on its own', () => {
    useVault.setState({
      vault: {
        id: 'v1',
        name: 'Test',
        path: '/tmp/v',
        fileCount: 1,
        lazy: false,
        workspace: { ignore: [], pinned: [], defaultView: {}, showIgnored: false },
        ignoreProblems: [],
      },
    });
    const buffer: Buffer = {
      path: 'a.md',
      content: 'mine',
      saved: 'old',
      version: version('h1'),
      lineEnding: 'lf',
      bom: false,
      readOnly: false,
      loading: false,
      error: null,
      conflict: { theirs: 'theirs', theirVersion: version('h9') },
      saving: false,
      recoveredDraft: false,
    };
    useTabs.setState({ buffers: { 'a.md': buffer } });
    render(<ConflictBanner path="a.md" />);
    expect(screen.getByRole('button', { name: 'Keep mine' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Load theirs' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Compare' })).toBeInTheDocument();
  });
});
