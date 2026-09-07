/**
 * The settings dialog.
 *
 * Five tabs: Appearance, Editor, Keys, AI, and Privacy. Two of them carry
 * weight beyond preference:
 *
 * - **Keys** is the only place a binding changes, and it shows conflicts rather
 *   than silently letting one command shadow another.
 * - **AI** is where a provider key is entered. The field is write-only: it
 *   sends the key to the host, which puts it in the OS keychain, and there is
 *   no command that would let this component read one back. What it can show is
 *   whether a key exists.
 */
import { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';
import * as Dialog from '@radix-ui/react-dialog';
import * as Tabs from '@radix-ui/react-tabs';
import { AlertTriangle, Check, KeyRound, RotateCcw, Trash2, X } from 'lucide-react';
import type { AuditEntry, Provider } from '@notebrowse/shared-types';

import * as ipc from '@/ipc/commands';
import { describeError } from '@/ipc/error';
import { bindingFromEvent, formatBinding, useCommands } from '@/lib/commands';
import { toast } from '@/lib/toast';
import { useAgent } from '@/stores/agent';
import { useSettings } from '@/stores/settings';
import { useVault } from '@/stores/vault';

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

const THEMES = [
  { id: 'system', label: 'Match the system' },
  { id: 'light', label: 'Light' },
  { id: 'dark', label: 'Dark' },
  { id: 'hc', label: 'High contrast' },
];

export function Settings({ open, onOpenChange }: Props): React.JSX.Element {
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/25" />
        <Dialog.Content
          className="bg-raised border-line rounded-nb fixed top-1/2 left-1/2 z-50 flex max-h-[80vh] w-[min(46rem,92vw)] -translate-x-1/2 -translate-y-1/2 flex-col border shadow-xl"
          aria-describedby={undefined}
        >
          <div className="border-line flex items-center border-b px-4 py-2.5">
            <Dialog.Title className="text-ink flex-1 text-sm font-semibold">Settings</Dialog.Title>
            <Dialog.Close
              className="text-muted hover:bg-hover rounded-nb nb-motion p-1"
              aria-label="Close settings"
            >
              <X size={15} aria-hidden />
            </Dialog.Close>
          </div>
          <Tabs.Root defaultValue="appearance" className="flex min-h-0 flex-1 flex-col">
            <Tabs.List
              className="border-line flex gap-1 border-b px-3"
              aria-label="Settings sections"
            >
              {(
                [
                  ['appearance', 'Appearance'],
                  ['editor', 'Editor'],
                  ['keys', 'Keys'],
                  ['ai', 'AI'],
                  ['privacy', 'Privacy'],
                ] as const
              ).map(([value, label]) => (
                <Tabs.Trigger
                  key={value}
                  value={value}
                  className="text-ink data-[state=active]:border-accent nb-motion border-b-2 border-transparent px-2 py-1.5 text-xs opacity-70 data-[state=active]:opacity-100"
                >
                  {label}
                </Tabs.Trigger>
              ))}
            </Tabs.List>
            <div className="min-h-0 flex-1 overflow-y-auto p-4">
              <Tabs.Content value="appearance">
                <Appearance />
              </Tabs.Content>
              <Tabs.Content value="editor">
                <Editor />
              </Tabs.Content>
              <Tabs.Content value="keys">
                <Keys />
              </Tabs.Content>
              <Tabs.Content value="ai">
                <Ai />
              </Tabs.Content>
              <Tabs.Content value="privacy">
                <Privacy />
              </Tabs.Content>
            </div>
          </Tabs.Root>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/**
 * A labelled setting.
 *
 * `children` is a render prop taking the id the label points at, so every
 * control here is *actually* associated with its label rather than merely
 * sitting under some text that looks like one. A screen reader announcing
 * "edit text, blank" instead of "Autosave" is the failure this prevents.
 */
function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: (id: string) => React.ReactNode;
}): React.JSX.Element {
  const id = useId();
  const hintId = `${id}-hint`;
  return (
    <div className="mb-4">
      <div className="mb-1 flex items-baseline gap-2">
        <label htmlFor={id} className="text-ink text-xs font-medium">
          {label}
        </label>
        {hint ? (
          <span id={hintId} className="text-muted text-[11px]">
            {hint}
          </span>
        ) : null}
      </div>
      {children(id)}
    </div>
  );
}

function Appearance(): React.JSX.Element {
  const settings = useSettings((s) => s.settings);
  const update = useSettings.getState().update;
  return (
    <>
      <Field label="Theme">
        {(id) => (
          <select
            id={id}
            className="border-line bg-sunken text-ink rounded-nb border px-2 py-1 text-xs"
            value={settings.theme}
            onChange={(e) => void update({ theme: e.target.value })}
          >
            {THEMES.map((t) => (
              <option key={t.id} value={t.id}>
                {t.label}
              </option>
            ))}
          </select>
        )}
      </Field>
      <Field label="Editor font size" hint="points">
        {(id) => (
          <input
            id={id}
            type="number"
            min={9}
            max={32}
            className="border-line bg-sunken text-ink rounded-nb w-20 border px-2 py-1 text-xs"
            value={settings.editorFontSize}
            onChange={(e) => void update({ editorFontSize: Number(e.target.value) || 14 })}
          />
        )}
      </Field>
      <Field label="Editor font family" hint="blank uses the system monospace font">
        {(id) => (
          <input
            id={id}
            type="text"
            className="border-line bg-sunken text-ink rounded-nb w-full border px-2 py-1 text-xs"
            value={settings.editorFontFamily}
            placeholder="ui-monospace, SFMono-Regular, monospace"
            onChange={(e) => void update({ editorFontFamily: e.target.value })}
          />
        )}
      </Field>
    </>
  );
}

function Editor(): React.JSX.Element {
  const settings = useSettings((s) => s.settings);
  const update = useSettings.getState().update;
  return (
    <>
      <Field label="Autosave" hint="idle delay in milliseconds; 0 turns autosave off">
        {(id) => (
          <input
            id={id}
            type="number"
            min={0}
            max={60000}
            step={250}
            className="border-line bg-sunken text-ink rounded-nb w-24 border px-2 py-1 text-xs"
            value={settings.autosaveMs}
            onChange={(e) => void update({ autosaveMs: Math.max(0, Number(e.target.value) || 0) })}
          />
        )}
      </Field>
      <label className="mb-3 flex items-center gap-2 text-xs">
        <input
          type="checkbox"
          checked={settings.wordWrap}
          onChange={(e) => void update({ wordWrap: e.target.checked })}
        />
        <span className="text-ink">Wrap long lines</span>
      </label>
      <label className="mb-3 flex items-center gap-2 text-xs">
        <input
          type="checkbox"
          checked={settings.showLineNumbers}
          onChange={(e) => void update({ showLineNumbers: e.target.checked })}
        />
        <span className="text-ink">Show line numbers</span>
      </label>
      <Field label="Default view" hint="what opens when you click a note">
        {() => (
          <div className="flex gap-3">
            {(['md', 'html'] as const).map((ext) => (
              <label key={ext} className="flex items-center gap-1.5 text-xs">
                <span className="text-ink">.{ext}</span>
                <select
                  aria-label={`Default view for .${ext} notes`}
                  className="border-line bg-sunken text-ink rounded-nb border px-1.5 py-1 text-xs"
                  value={settings.defaultView[ext] ?? 'source'}
                  onChange={(e) =>
                    void update({ defaultView: { ...settings.defaultView, [ext]: e.target.value } })
                  }
                >
                  <option value="source">Source</option>
                  <option value="preview">Preview</option>
                  <option value="split">Split</option>
                </select>
              </label>
            ))}
          </div>
        )}
      </Field>
    </>
  );
}

/**
 * The keybinding editor.
 *
 * Capturing a keystroke rather than parsing typed text: users know what they
 * want to press, not how NoteBrowse spells it. Conflicts are shown as they
 * happen — a binding that shadows another is a real problem, and finding out
 * later, when the wrong command runs, is worse.
 */
function Keys(): React.JSX.Element {
  const commands = useCommands((s) => s.commands);
  const overrides = useCommands((s) => s.overrides);
  const settings = useSettings((s) => s.settings);
  const [capturing, setCapturing] = useState<string | null>(null);

  const conflicts = useCommands.getState().conflicts();
  const conflicting = useMemo(() => new Set(conflicts.flatMap((c) => c.ids)), [conflicts]);

  const rows = useMemo(
    () =>
      Object.values(commands).sort(
        (a, b) => a.category.localeCompare(b.category) || a.title.localeCompare(b.title),
      ),
    [commands],
  );

  // Persist the whole override map whenever it changes, so a rebind survives a
  // restart without every keystroke hitting the disk.
  useEffect(() => {
    const timer = setTimeout(() => {
      if (JSON.stringify(settings.keybindings) !== JSON.stringify(overrides)) {
        void useSettings.getState().update({ keybindings: overrides });
      }
    }, 400);
    return () => clearTimeout(timer);
  }, [overrides, settings.keybindings]);

  const capture = useCallback((id: string, event: React.KeyboardEvent) => {
    event.preventDefault();
    if (event.key === 'Escape') {
      setCapturing(null);
      return;
    }
    const binding = bindingFromEvent(event.nativeEvent);
    if (!binding) return;
    useCommands.getState().setBinding(id, binding);
    setCapturing(null);
  }, []);

  return (
    <>
      {conflicts.length > 0 ? (
        <p className="text-warning border-warning bg-warning-soft rounded-nb mb-3 flex items-start gap-1.5 border px-2 py-1 text-[11px]">
          <AlertTriangle size={12} aria-hidden className="mt-0.5 shrink-0" />
          <span>
            {conflicts.length} shortcut{conflicts.length === 1 ? '' : 's'} bound to more than one
            command. The first match wins, which is probably not what you meant.
          </span>
        </p>
      ) : null}
      <table className="w-full text-xs">
        <caption className="sr-only">Keyboard shortcuts, editable</caption>
        <thead>
          <tr className="text-muted text-left text-[11px]">
            <th scope="col" className="pb-1 font-medium">
              Command
            </th>
            <th scope="col" className="pb-1 font-medium">
              Shortcut
            </th>
            <th scope="col" className="pb-1" />
          </tr>
        </thead>
        <tbody>
          {rows.map((command) => {
            const binding = useCommands.getState().bindingFor(command.id);
            const isCapturing = capturing === command.id;
            return (
              <tr key={command.id} className="border-line border-t">
                <td className="py-1.5 pr-2">
                  <span className="text-ink">{command.title}</span>
                  <span className="text-muted ml-1.5 text-[10px]">{command.category}</span>
                </td>
                <td className="py-1.5 pr-2">
                  <button
                    type="button"
                    className={`rounded-nb border px-2 py-0.5 font-mono text-[11px] nb-motion ${
                      isCapturing
                        ? 'border-accent text-accent'
                        : conflicting.has(command.id)
                          ? 'border-warning text-warning'
                          : 'border-line text-muted hover:bg-hover'
                    }`}
                    onClick={() => setCapturing(command.id)}
                    onKeyDown={(e) => (isCapturing ? capture(command.id, e) : undefined)}
                    aria-label={
                      isCapturing
                        ? `Press a shortcut for ${command.title}, or Escape to cancel`
                        : `Change the shortcut for ${command.title}`
                    }
                  >
                    {isCapturing ? 'Press a key…' : binding ? formatBinding(binding) : 'Unbound'}
                  </button>
                </td>
                <td className="py-1.5 text-right">
                  {overrides[command.id] ? (
                    <button
                      type="button"
                      className="text-muted hover:bg-hover rounded-nb nb-motion p-1"
                      aria-label={`Reset the shortcut for ${command.title}`}
                      title="Reset to the default"
                      onClick={() => {
                        const next = { ...useCommands.getState().overrides };
                        delete next[command.id];
                        useCommands.setState({ overrides: next });
                      }}
                    >
                      <RotateCcw size={12} aria-hidden />
                    </button>
                  ) : null}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </>
  );
}

/**
 * The AI tab.
 *
 * The key field never displays a key, because it never has one: `setSecret`
 * sends it to the host and the host puts it in the keychain. `hasKey` is a
 * boolean the host computes. There is no read path, so there is nothing here
 * to leak into a screenshot, a crash report, or the DOM.
 */
function Ai(): React.JSX.Element {
  const providers = useAgent((s) => s.providers);
  const vault = useVault((s) => s.vault);
  const [entry, setEntry] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (vault) await useAgent.getState().init(vault.id);
  }, [vault]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const save = async (provider: Provider): Promise<void> => {
    const secret = entry[provider.id]?.trim();
    if (!secret) return;
    setBusy(provider.id);
    try {
      await ipc.setSecret(provider.id, secret);
      // Cleared immediately: the value has done its job and there is no reason
      // for it to sit in component state afterwards.
      setEntry((e) => ({ ...e, [provider.id]: '' }));
      await refresh();
      toast.success(`Saved the ${provider.label} key to your keychain.`);
    } catch (error) {
      toast.error(describeError(error));
    } finally {
      setBusy(null);
    }
  };

  const remove = async (provider: Provider): Promise<void> => {
    setBusy(provider.id);
    try {
      await ipc.deleteSecret(provider.id);
      await refresh();
      toast.success(`Removed the ${provider.label} key.`);
    } catch (error) {
      toast.error(describeError(error));
    } finally {
      setBusy(null);
    }
  };

  return (
    <>
      <p className="text-muted mb-4 text-[11px] leading-relaxed">
        Keys are stored in your operating system's keychain and are read only by NoteBrowse's own
        process, when a request is sent. NoteBrowse cannot show you a key you have saved — there is
        no command that returns one.
      </p>
      {providers.map((provider) => (
        <div key={provider.id} className="border-line rounded-nb mb-3 border p-3">
          <div className="mb-2 flex items-center gap-2">
            <KeyRound size={13} aria-hidden className="text-muted" />
            <span className="text-ink flex-1 text-xs font-medium">{provider.label}</span>
            {provider.hasKey ? (
              <span className="text-success flex items-center gap-1 text-[11px]">
                <Check size={12} aria-hidden />
                Key saved
              </span>
            ) : (
              <span className="text-muted text-[11px]">No key</span>
            )}
          </div>
          <dl className="text-muted mb-2 grid grid-cols-[auto_1fr] gap-x-2 text-[11px]">
            <dt>Endpoint</dt>
            <dd className="truncate font-mono">{provider.baseUrl}</dd>
            <dt>Model</dt>
            <dd className="font-mono">{provider.model}</dd>
          </dl>
          <div className="flex gap-1.5">
            <label className="sr-only" htmlFor={`key-${provider.id}`}>
              API key for {provider.label}
            </label>
            <input
              id={`key-${provider.id}`}
              type="password"
              autoComplete="off"
              spellCheck={false}
              className="border-line bg-sunken text-ink rounded-nb flex-1 border px-2 py-1 font-mono text-xs"
              placeholder={provider.hasKey ? 'Enter a new key to replace it' : 'Paste an API key'}
              value={entry[provider.id] ?? ''}
              onChange={(e) => setEntry((s) => ({ ...s, [provider.id]: e.target.value }))}
            />
            <button
              type="button"
              className="rounded-nb bg-accent text-accent-text nb-motion px-2 py-1 text-[11px] disabled:opacity-50"
              disabled={busy === provider.id || !(entry[provider.id] ?? '').trim()}
              onClick={() => void save(provider)}
            >
              Save
            </button>
            {provider.hasKey ? (
              <button
                type="button"
                className="border-line text-muted hover:bg-hover rounded-nb nb-motion border px-2 py-1"
                aria-label={`Remove the ${provider.label} key`}
                title="Remove the key"
                disabled={busy === provider.id}
                onClick={() => void remove(provider)}
              >
                <Trash2 size={12} aria-hidden />
              </button>
            ) : null}
          </div>
        </div>
      ))}
    </>
  );
}

/**
 * The audit log, which is the honest answer to "what has the assistant done".
 */
function Privacy(): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const [entries, setEntries] = useState<AuditEntry[]>([]);
  const loaded = useRef(false);

  useEffect(() => {
    if (!vault || loaded.current) return;
    loaded.current = true;
    void ipc
      .agentAuditTail(vault.id, 200)
      .then(setEntries)
      .catch(() => setEntries([]));
  }, [vault]);

  return (
    <>
      <p className="text-muted mb-3 text-[11px] leading-relaxed">
        Every tool call the assistant makes, and every change it applies, is written here. So is
        every refusal. Nothing in this log grants anything — it is a record, kept outside your vault
        so nothing in a vault can edit it.
      </p>
      {entries.length === 0 ? (
        <p className="text-muted text-xs">Nothing recorded for this vault yet.</p>
      ) : (
        <ul className="space-y-1">
          {entries
            .slice()
            .reverse()
            .map((entry, index) => (
              <li
                key={`${entry.atMs}-${index}`}
                className="border-line flex gap-2 border-b pb-1 text-[11px] last:border-b-0"
              >
                <time
                  className="text-muted shrink-0 font-mono"
                  dateTime={new Date(entry.atMs).toISOString()}
                >
                  {new Date(entry.atMs).toLocaleTimeString()}
                </time>
                <span
                  className={`shrink-0 font-medium ${
                    entry.outcome === 'deny' ? 'text-warning' : 'text-muted'
                  }`}
                >
                  {entry.outcome}
                </span>
                <span className="text-ink shrink-0">{entry.tool}</span>
                <span className="text-muted truncate font-mono">
                  {(entry.paths ?? []).join(', ')}
                </span>
              </li>
            ))}
        </ul>
      )}
    </>
  );
}
