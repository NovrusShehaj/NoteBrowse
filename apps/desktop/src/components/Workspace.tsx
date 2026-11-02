import { useCallback, useEffect, useRef, useState } from 'react';
import { Group, Panel, Separator, type PanelSize } from 'react-resizable-panels';
import { FolderTree, Hash, Link, Search, Sparkles } from 'lucide-react';
import type { Draft } from '@notebrowse/shared-types';

import { IconButton } from '@/components/ui/Button';
import { AgentPanel } from '@/components/AgentPanel';
import { BacklinksPanel } from '@/components/BacklinksPanel';
import { CommandPalette } from '@/components/CommandPalette';
import { DraftRestoreBanner } from '@/components/DraftRestoreBanner';
import { EditorPane } from '@/components/EditorPane';
import { Explorer } from '@/components/Explorer';
import { SearchPanel } from '@/components/SearchPanel';
import { Settings } from '@/components/Settings';
import { StatusBar } from '@/components/StatusBar';
import { TabBar } from '@/components/TabBar';
import { TagsPanel } from '@/components/TagsPanel';
import { TitleBar } from '@/components/TitleBar';
import * as ipc from '@/ipc/commands';
import { describeError } from '@/ipc/error';
import { useCommands, type Command } from '@/lib/commands';
import { dirname } from '@/lib/paths';
import { toast } from '@/lib/toast';
import { useSettings } from '@/stores/settings';
import { useTabs } from '@/stores/tabs';
import { useAgent } from '@/stores/agent';
import { useVault } from '@/stores/vault';

type SidebarTab = 'files' | 'search' | 'tags';

function percentSize(value: number): string {
  return `${value}`;
}

function onPercentResize(setSize: (value: number) => void) {
  return (panelSize: PanelSize) => {
    if (Number.isFinite(panelSize.asPercentage)) {
      setSize(panelSize.asPercentage);
    }
  };
}

interface SessionState {
  version: 1;
  tabs: { path: string; pinned: boolean }[];
  activePath: string | null;
  sidebar: SidebarTab;
  backlinksOpen: boolean;
  agentOpen?: boolean;
  sidebarSize?: number;
  backlinksSize?: number;
  agentSize?: number;
  recentNotes?: string[];
}

function isSession(value: unknown): value is SessionState {
  return (
    typeof value === 'object' &&
    value !== null &&
    (value as { version?: unknown }).version === 1 &&
    Array.isArray((value as { tabs?: unknown }).tabs)
  );
}

const SIDEBAR_TABS: { id: SidebarTab; label: string; icon: React.ReactNode }[] = [
  { id: 'files', label: 'Files', icon: <FolderTree size={16} aria-hidden /> },
  { id: 'search', label: 'Search', icon: <Search size={16} aria-hidden /> },
  { id: 'tags', label: 'Tags', icon: <Hash size={16} aria-hidden /> },
];

export function Workspace(): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const tabs = useTabs((s) => s.tabs);
  const activePath = useTabs((s) => s.activePath);
  const recentNotes = useTabs((s) => s.recentNotes);
  const [sidebar, setSidebar] = useState<SidebarTab>('files');
  const [backlinksOpen, setBacklinksOpen] = useState(false);
  const [agentOpen, setAgentOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [palette, setPalette] = useState<{ open: boolean; mode: 'files' | 'commands' | 'search' }>({
    open: false,
    mode: 'files',
  });
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [sidebarSize, setSidebarSize] = useState(22);
  const [backlinksSize, setBacklinksSize] = useState(20);
  const [agentSize, setAgentSize] = useState(26);
  const restored = useRef(false);

  // Restore the previous layout once per vault. Files that have since been
  // deleted are dropped silently rather than reported as errors.
  useEffect(() => {
    if (!vault || restored.current) return;
    restored.current = true;
    void (async () => {
      const raw = await ipc.loadSession(vault.id).catch(() => null);
      if (isSession(raw)) {
        setSidebar(raw.sidebar ?? 'files');
        setBacklinksOpen(raw.backlinksOpen ?? false);
        setAgentOpen(raw.agentOpen ?? false);
        if (typeof raw.sidebarSize === 'number') setSidebarSize(raw.sidebarSize);
        if (typeof raw.backlinksSize === 'number') setBacklinksSize(raw.backlinksSize);
        if (typeof raw.agentSize === 'number') setAgentSize(raw.agentSize);
        if (raw.recentNotes) {
          for (const path of [...raw.recentNotes].reverse()) {
            useTabs.getState().touchRecent(path);
          }
        }
        await useTabs.getState().restore(
          vault.id,
          raw.tabs.map((t) => t.path),
          raw.activePath,
        );
      }
      const listed = await ipc.listDrafts(vault.id).catch(() => []);
      setDrafts(listed);
    })();
  }, [vault]);

  const persist = useCallback(() => {
    if (!vault) return;
    const state: SessionState = {
      version: 1,
      tabs: useTabs.getState().tabs,
      activePath: useTabs.getState().activePath,
      sidebar,
      backlinksOpen,
      agentOpen,
      sidebarSize,
      backlinksSize,
      agentSize,
      recentNotes: useTabs.getState().recentNotes,
    };
    void ipc.saveSession(vault.id, state).catch(() => undefined);
  }, [vault, sidebar, backlinksOpen, agentOpen, sidebarSize, backlinksSize, agentSize]);

  useEffect(() => {
    const timer = setTimeout(persist, 500);
    return () => clearTimeout(timer);
  }, [tabs, activePath, persist, recentNotes]);

  // Everything the palette can run, and everything a key can trigger.
  useEffect(() => {
    if (!vault) return undefined;
    const commands: Command[] = [
      {
        id: 'palette.commands',
        title: 'Show all commands',
        category: 'General',
        keys: 'Mod+Shift+P',
        run: () => setPalette({ open: true, mode: 'commands' }),
      },
      {
        id: 'palette.files',
        title: 'Go to note…',
        category: 'General',
        keys: 'Mod+P',
        run: () => setPalette({ open: true, mode: 'files' }),
      },
      {
        id: 'palette.search',
        title: 'Search in notes…',
        category: 'General',
        keys: 'Mod+Shift+F',
        run: () => setPalette({ open: true, mode: 'search' }),
      },
      {
        id: 'note.new',
        title: 'New note',
        category: 'Notes',
        keys: 'Mod+N',
        run: async () => {
          const selected = useVault.getState().selected;
          const dir = selected ? dirname(selected) : '';
          try {
            const path = await ipc.createNote(vault.id, dir, 'markdown');
            await useVault.getState().refresh(dir);
            await useTabs.getState().openFile(vault.id, path, { pinned: true });
          } catch (error) {
            toast.error(describeError(error));
          }
        },
      },
      {
        id: 'note.save',
        title: 'Save note',
        category: 'Notes',
        keys: 'Mod+S',
        enabled: () => useTabs.getState().activePath !== null,
        run: () => {
          const path = useTabs.getState().activePath;
          if (path) void useTabs.getState().save(vault.id, path);
        },
      },
      {
        id: 'note.saveAs',
        title: 'Save note as…',
        category: 'Notes',
        keys: 'Mod+Shift+S',
        enabled: () => useTabs.getState().activePath !== null,
        run: () => {
          const path = useTabs.getState().activePath;
          if (path) void useTabs.getState().saveAs(vault.id, path);
        },
      },
      {
        id: 'note.close',
        title: 'Close note',
        category: 'Notes',
        keys: 'Mod+W',
        enabled: () => useTabs.getState().activePath !== null,
        run: () => {
          const path = useTabs.getState().activePath;
          if (path) useTabs.getState().closeTab(path);
        },
      },
      {
        id: 'view.source',
        title: 'View: source',
        category: 'View',
        keys: 'Mod+1',
        run: () => withActive((p) => useTabs.getState().setViewMode(p, 'source')),
      },
      {
        id: 'view.preview',
        title: 'View: preview',
        category: 'View',
        keys: 'Mod+2',
        run: () => withActive((p) => useTabs.getState().setViewMode(p, 'preview')),
      },
      {
        id: 'view.split',
        title: 'View: split',
        category: 'View',
        keys: 'Mod+3',
        run: () => withActive((p) => useTabs.getState().setViewMode(p, 'split')),
      },
      {
        id: 'view.backlinks',
        title: 'Toggle backlinks panel',
        category: 'View',
        keys: 'Mod+Shift+B',
        run: () => setBacklinksOpen((open) => !open),
      },
      {
        id: 'note.exportHtml',
        title: 'Export note as HTML…',
        category: 'Notes',
        enabled: () => useTabs.getState().activePath !== null,
        run: async () => {
          const path = useTabs.getState().activePath;
          if (!path) return;
          try {
            const saved = await ipc.exportNoteToFile(vault.id, path);
            if (saved) toast.success(`Exported to ${saved}`);
          } catch (error) {
            toast.error(describeError(error));
          }
        },
      },
      {
        id: 'app.settings',
        title: 'Settings',
        category: 'General',
        keys: 'Mod+,',
        run: () => setSettingsOpen(true),
      },
      {
        id: 'agent.toggle',
        title: 'Toggle the assistant panel',
        category: 'Assistant',
        keys: 'Mod+Shift+A',
        run: () => setAgentOpen((open) => !open),
      },
      {
        id: 'agent.newSession',
        title: 'New assistant session',
        category: 'Assistant',
        run: () => {
          // Ends the session, which is also what drops every grant it earned.
          useAgent.getState().reset();
          setAgentOpen(true);
          toast.info('Started a new assistant session.');
        },
      },
      {
        id: 'view.files',
        title: 'Show files',
        category: 'View',
        run: () => setSidebar('files'),
      },
      {
        id: 'view.search',
        title: 'Show search',
        category: 'View',
        run: () => setSidebar('search'),
      },
      { id: 'view.tags', title: 'Show tags', category: 'View', run: () => setSidebar('tags') },
      {
        id: 'vault.rescan',
        title: 'Rebuild the search index',
        category: 'Vault',
        run: () => {
          void ipc.rescanIndex(vault.id);
          toast.info('Reindexing the vault…');
        },
      },
      {
        id: 'vault.close',
        title: 'Close vault',
        category: 'Vault',
        run: () => {
          useTabs.getState().reset();
          void useVault.getState().close();
        },
      },
      {
        id: 'styles.clearCache',
        title: 'Clear the compiled style cache',
        category: 'Styles',
        run: () => {
          void ipc.clearStyleCache();
          toast.info('Compiled folder styles cleared.');
        },
      },
      {
        id: 'theme.cycle',
        title: 'Switch theme',
        category: 'View',
        run: () => {
          const order = ['system', 'light', 'dark', 'hc'];
          const current = useSettings.getState().settings.theme;
          const next = order[(order.indexOf(current) + 1) % order.length] ?? 'system';
          void useSettings.getState().update({ theme: next });
        },
      },
    ];
    return useCommands.getState().register(commands);
  }, [vault]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent): void {
      const command = useCommands.getState().match(event);
      if (!command) return;
      // A command bound to a key wins over the browser default only when it
      // actually matched; anything else is left to the editor.
      event.preventDefault();
      useCommands.getState().run(command.id);
    }
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  return (
    <div className="flex h-full flex-col">
      <TitleBar onSettings={() => setSettingsOpen(true)} />
      <div className="flex min-h-0 flex-1">
        <nav
          aria-label="Sidebar"
          className="bg-sunken flex w-11 shrink-0 flex-col items-center gap-1 py-2"
        >
          {SIDEBAR_TABS.map((tab) => (
            <IconButton
              key={tab.id}
              type="button"
              aria-pressed={sidebar === tab.id}
              aria-label={tab.label}
              title={tab.label}
              className={`h-9 w-9 border-l-2 border-transparent ${
                sidebar === tab.id ? 'nb-selected text-ink' : 'text-muted hover:bg-hover'
              }`}
              onClick={() => setSidebar(tab.id)}
            >
              {tab.icon}
            </IconButton>
          ))}
          <div className="flex-1" />
          <IconButton
            type="button"
            aria-pressed={agentOpen}
            aria-label="Assistant"
            title="Assistant"
            className={`h-9 w-9 border-l-2 border-transparent ${
              agentOpen ? 'nb-selected text-ink' : 'text-muted hover:bg-hover'
            }`}
            onClick={() => setAgentOpen((open) => !open)}
          >
            <Sparkles size={16} aria-hidden />
          </IconButton>
          <IconButton
            type="button"
            aria-pressed={backlinksOpen}
            aria-label="Backlinks"
            title="Backlinks"
            className={`h-9 w-9 border-l-2 border-transparent ${
              backlinksOpen ? 'nb-selected text-ink' : 'text-muted hover:bg-hover'
            }`}
            onClick={() => setBacklinksOpen((open) => !open)}
          >
            <Link size={16} aria-hidden />
          </IconButton>
        </nav>

        <Group orientation="horizontal" className="min-w-0 flex-1">
          <Panel
            defaultSize={percentSize(sidebarSize)}
            minSize="12"
            maxSize="45"
            className="bg-sunken flex flex-col"
            onResize={onPercentResize(setSidebarSize)}
          >
            {sidebar === 'files' ? <Explorer /> : null}
            {sidebar === 'search' ? <SearchPanel /> : null}
            {sidebar === 'tags' ? <TagsPanel /> : null}
          </Panel>
          <Separator className="bg-line hover:bg-accent w-px nb-motion" />
          <Panel className="flex min-w-0 flex-col">
            {vault && drafts.length > 0 ? (
              <DraftRestoreBanner
                vaultId={vault.id}
                drafts={drafts}
                onResolved={(path) =>
                  setDrafts((current) => current.filter((d) => d.path !== path))
                }
              />
            ) : null}
            <TabBar />
            <EditorPane />
          </Panel>
          {backlinksOpen && activePath ? (
            <>
              <Separator className="bg-line hover:bg-accent w-px nb-motion" />
              <Panel
                defaultSize={percentSize(backlinksSize)}
                minSize="12"
                maxSize="40"
                className="bg-sunken flex flex-col"
                onResize={onPercentResize(setBacklinksSize)}
              >
                <BacklinksPanel path={activePath} />
              </Panel>
            </>
          ) : null}
          {agentOpen ? (
            <>
              <Separator className="bg-line hover:bg-accent w-px nb-motion" />
              <Panel
                defaultSize={percentSize(agentSize)}
                minSize="16"
                maxSize="50"
                className="bg-sunken flex flex-col"
                onResize={onPercentResize(setAgentSize)}
              >
                <AgentPanel />
              </Panel>
            </>
          ) : null}
        </Group>
      </div>
      <StatusBar />
      <Settings open={settingsOpen} onOpenChange={setSettingsOpen} />
      <CommandPalette
        open={palette.open}
        initialMode={palette.mode}
        onOpenChange={(open) => setPalette((p) => ({ ...p, open }))}
      />
    </div>
  );
}

function withActive(run: (path: string) => void): void {
  const path = useTabs.getState().activePath;
  if (path) run(path);
}
