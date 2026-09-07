/**
 * The application, running against a fake host.
 *
 * `mockIPC` intercepts every `invoke` before the app loads, so the React tree
 * under test is the real one — real stores, real components, real keyboard
 * handling — with a scripted vault behind it. That is what makes an
 * accessibility audit meaningful: axe walks the same DOM a user would.
 *
 * The fake host is deliberately not a simulator. It answers the handful of
 * commands the first screens need and returns empty results elsewhere, because
 * the point is the interface, not the filesystem.
 */
import { mockIPC } from '@tauri-apps/api/mocks';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from '@/App';
import '@/styles/app.css';

const NOTES: Record<string, string> = {
  'Roadmap.md': '---\ntitle: Roadmap\ntags: [planning]\n---\n\n# Roadmap\n\n- Ship it\n',
  'Notes/Ideas.md': '# Ideas\n\nSomething about [[Roadmap]].\n',
};

const VAULT = {
  id: 'v1',
  name: 'Test Vault',
  path: '/tmp/TestVault',
  displayPath: '/tmp/TestVault',
  fileCount: 2,
  lazy: false,
  readOnly: false,
  workspace: { ignore: [], showIgnored: false },
};

const version = (content: string) => ({
  mtimeMs: 0,
  size: content.length,
  hash: `h${content.length}`,
});

function entries(dir: string) {
  const seen = new Map<string, { path: string; name: string; kind: string }>();
  for (const path of Object.keys(NOTES)) {
    if (dir !== '' && !path.startsWith(`${dir}/`)) continue;
    const rest = dir === '' ? path : path.slice(dir.length + 1);
    const cut = rest.indexOf('/');
    if (cut === -1) {
      seen.set(path, { path, name: rest, kind: 'markdown' });
    } else {
      const name = rest.slice(0, cut);
      const full = dir === '' ? name : `${dir}/${name}`;
      seen.set(full, { path: full, name, kind: 'directory' });
    }
  }
  return [...seen.values()].map((e) => ({
    ...e,
    size: 0,
    mtimeMs: 0,
    hasChildren: e.kind === 'directory',
    ignored: false,
  }));
}

mockIPC((cmd, args) => {
  const a = (args ?? {}) as Record<string, unknown>;
  switch (cmd) {
    case 'app_info':
      return { name: 'NoteBrowse', version: '0.1.0', tauriVersion: '2', platform: 'test' };
    case 'app_get_settings':
    case 'app_set_settings':
      return (
        a['settings'] ?? {
          theme: 'light',
          autosaveMs: 1000,
          editorFontSize: 14,
          editorFontFamily: '',
          defaultView: { md: 'split', html: 'source' },
          keybindings: {},
          wordWrap: true,
          showLineNumbers: true,
        }
      );
    case 'app_recent_vaults':
      return [
        { id: 'v1', name: 'Test Vault', path: '/tmp/TestVault', lastOpenedMs: 0, exists: true },
      ];
    case 'vault_open':
    case 'vault_info':
    case 'vault_set_workspace':
      return VAULT;
    case 'vault_list_dir':
      return {
        path: String(a['path'] ?? ''),
        entries: entries(String(a['path'] ?? '')),
        truncated: false,
      };
    case 'vault_read_text': {
      const path = String(a['path']);
      const content = NOTES[path] ?? '';
      return {
        path,
        content,
        version: version(content),
        lineEnding: 'lf',
        hadBom: false,
        readOnly: false,
      };
    }
    case 'vault_stat':
      return version(NOTES[String(a['path'])] ?? '');
    case 'index_state':
      return { state: 'ready', files: 2, pending: 0 };
    case 'preview_config':
      // No preview frame in the harness: it would need the nbpreview origin,
      // which is the subject of its own suite.
      return { url: 'about:blank', sandbox: '', allow: '', trust: 'static' };
    case 'trust_state':
      return { level: 'static', source: 'default', allowedDomains: [], grants: [] };
    case 'providers_list':
      return [
        {
          id: 'anthropic',
          label: 'Anthropic',
          kind: 'anthropic',
          baseUrl: 'https://api.anthropic.com',
          model: 'claude-opus-5',
          hasKey: false,
        },
      ];
    case 'agent_audit_tail':
      return [];
    case 'index_search':
    case 'index_quick_open':
    case 'index_backlinks':
    case 'index_outgoing_links':
    case 'index_tags':
    case 'index_unresolved_links':
    case 'app_list_drafts':
      return [];
    case 'app_load_session':
      return null;
    default:
      return null;
  }
});

const container = document.getElementById('root');
if (!container) throw new Error('the harness page is missing #root');

createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
