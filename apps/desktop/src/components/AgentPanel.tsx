/**
 * The agent panel: transcript, tool cards, permission cards, and diff review.
 *
 * The permission card is the part worth reading carefully. It shows the reason
 * text the Rust policy engine returned, verbatim, and its buttons map one to
 * one onto the answers the engine understands. There is no "always allow", and
 * no button appears at all when the engine said `deny` — the panel is never
 * asked in that case, so a refusal cannot be dressed up as a question.
 */
import { useEffect, useMemo, useRef, useState } from 'react';
import {
  TriangleAlert,
  Ban,
  Check,
  ChevronDown,
  CircleSlash,
  FileDiff,
  Loader2,
  Send,
  Sparkles,
  Square,
  Undo2,
  Wrench,
} from 'lucide-react';
import type { ChangeOp, PermissionMode } from '@notebrowse/shared-types';
import type { TranscriptItem } from '@notebrowse/agent-core';

import { Button } from '@/components/ui/Button';
import { Select, Textarea } from '@/components/ui/Input';
import { TextMergeView } from '@/components/TextMergeView';
import { dirname } from '@/lib/paths';
import { useAgent, type PanelProposal } from '@/stores/agent';
import { useTabs } from '@/stores/tabs';
import { useVault } from '@/stores/vault';

const MODES: { id: PermissionMode; label: string; hint: string }[] = [
  { id: 'read_only', label: 'Read only', hint: 'The agent can read and suggest, but not apply.' },
  {
    id: 'ask_before_edits',
    label: 'Ask before edits',
    hint: 'Every change asks first. The default.',
  },
  {
    id: 'approved_folders',
    label: 'Approved folders',
    hint: 'Changes inside folders you approved this session apply without asking.',
  },
  {
    id: 'full_vault',
    label: 'Full vault',
    hint: 'Changes anywhere in the vault apply without asking.',
  },
];

export function AgentPanel(): React.JSX.Element {
  const vault = useVault((s) => s.vault);
  const transcript = useAgent((s) => s.transcript);
  const proposals = useAgent((s) => s.proposals);
  const running = useAgent((s) => s.running);
  const pending = useAgent((s) => s.pending);
  const mode = useAgent((s) => s.mode);
  const providers = useAgent((s) => s.providers);
  const providerId = useAgent((s) => s.providerId);
  const error = useAgent((s) => s.error);
  const usage = useAgent((s) => s.session?.usage);
  const [draft, setDraft] = useState('');
  const scroller = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!vault) return;
    void useAgent.getState().init(vault.id);
  }, [vault]);

  useEffect(() => {
    const node = scroller.current;
    if (node) node.scrollTop = node.scrollHeight;
  }, [transcript, proposals, pending]);

  const provider = useMemo(
    () => providers.find((p) => p.id === providerId) ?? null,
    [providers, providerId],
  );

  if (!vault)
    return <div className="text-muted p-3 text-xs">Open a vault to use the assistant.</div>;

  const send = (): void => {
    const text = draft.trim();
    if (text === '' || running) return;
    setDraft('');
    void useAgent.getState().send(vault.id, text);
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <header className="flex min-h-8 flex-wrap items-center gap-2 px-3 py-1">
        <Sparkles size={14} aria-hidden className="text-accent" />
        <h2 className="text-ink flex-1 text-xs font-semibold">Assistant</h2>
        <label className="sr-only" htmlFor="agent-provider">
          Provider
        </label>
        {usage &&
        (typeof usage.inputTokens === 'number' || typeof usage.outputTokens === 'number') ? (
          <span className="text-muted font-mono text-micro" title="Token usage this session">
            {usage.inputTokens ?? '—'}↑ {usage.outputTokens ?? '—'}↓
          </span>
        ) : null}
        <Select
          id="agent-provider"
          className="border-line bg-sunken text-muted rounded-nb border px-1 py-0.5 text-micro"
          value={providerId ?? ''}
          onChange={(e) => useAgent.getState().setProvider(e.target.value)}
        >
          {providers.map((p) => (
            <option key={p.id} value={p.id}>
              {p.label}
              {p.hasKey ? '' : ' (no key)'}
            </option>
          ))}
        </Select>
      </header>

      <ModeBar mode={mode} onChange={(next) => useAgent.getState().setMode(next)} />

      {/* Only completed responses enter this log; token streaming stays quiet. */}
      <div
        role="log"
        aria-label="Assistant responses"
        aria-live="polite"
        aria-relevant="additions"
        className="sr-only"
      >
        {transcript
          .filter((item) => item.kind === 'assistant' && item.complete)
          .map((item) => (
            <p key={item.id}>{item.kind === 'assistant' ? item.text : ''}</p>
          ))}
      </div>
      <div ref={scroller} className="min-h-0 flex-1 space-y-2 overflow-y-auto p-3">
        {transcript.length === 0 ? (
          <p className="text-muted text-xs leading-relaxed">
            Ask about your vault. The assistant reads notes with tools and proposes changes you
            review before anything is written.
          </p>
        ) : null}
        {transcript.map((item) => (
          <TranscriptRow key={item.id} item={item} />
        ))}
        {proposals.map((proposal) => (
          <ProposalCard key={proposal.changeSet.id} proposal={proposal} vaultId={vault.id} />
        ))}
        {error ? (
          <p
            role="alert"
            className="text-danger border-danger bg-danger-soft rounded-nb border px-2 py-1 text-xs"
          >
            {error}
          </p>
        ) : null}
      </div>

      {pending ? <PermissionCard /> : null}

      <ChipRow />

      <form
        className="border-line border-t p-2"
        onSubmit={(e) => {
          e.preventDefault();
          send();
        }}
      >
        <div className="flex items-end gap-2">
          <label className="sr-only" htmlFor="agent-input">
            Message the assistant
          </label>
          <Textarea
            id="agent-input"
            rows={2}
            value={draft}
            disabled={running}
            placeholder={
              provider?.hasKey === false
                ? 'Add an API key in Settings → AI'
                : 'Ask about your notes…'
            }
            className="min-h-[38px] flex-1 resize-y"
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                send();
              }
            }}
          />
          {running ? (
            <Button
              type="button"
              className="rounded-nb border-line text-muted hover:bg-hover nb-motion border p-2"
              aria-label="Stop"
              title="Stop"
              onClick={() => useAgent.getState().cancel()}
            >
              <Square size={14} aria-hidden />
            </Button>
          ) : (
            <Button
              type="submit"
              variant="primary"
              aria-label="Send"
              title="Send"
              disabled={draft.trim() === ''}
            >
              <Send size={14} aria-hidden />
            </Button>
          )}
        </div>
      </form>
    </div>
  );
}

function ModeBar({
  mode,
  onChange,
}: {
  mode: PermissionMode;
  onChange: (mode: PermissionMode) => void;
}): React.JSX.Element {
  const current = MODES.find((m) => m.id === mode) ?? MODES[1];
  return (
    <div className="border-line bg-sunken border-b px-3 py-1.5">
      <label className="sr-only" htmlFor="agent-mode">
        Permission mode
      </label>
      <div className="flex items-center gap-2">
        <Select
          id="agent-mode"
          className="border-line bg-raised text-ink rounded-nb border px-1 py-0.5 text-micro"
          value={mode}
          onChange={(e) => onChange(e.target.value as PermissionMode)}
        >
          {MODES.map((m) => (
            <option key={m.id} value={m.id}>
              {m.label}
            </option>
          ))}
        </Select>
        <p className="text-muted flex-1 truncate text-micro" title={current?.hint}>
          {current?.hint}
        </p>
      </div>
    </div>
  );
}

function TranscriptRow({ item }: { item: TranscriptItem }): React.JSX.Element | null {
  switch (item.kind) {
    case 'user':
      return (
        <div className="bg-selected text-ink rounded-nb ml-6 px-2 py-1.5 text-xs whitespace-pre-wrap">
          {item.text}
        </div>
      );

    case 'assistant':
      return (
        <div className="text-ink px-0.5 text-xs leading-relaxed whitespace-pre-wrap">
          {item.text}
          {item.complete ? null : (
            <Loader2 size={12} aria-label="Thinking" className="ml-1 inline animate-spin" />
          )}
        </div>
      );

    case 'tool':
      return <ToolCard item={item} />;

    case 'error':
      return (
        <p className="text-danger flex items-start gap-1.5 px-0.5 text-xs">
          <TriangleAlert size={14} aria-hidden className="mt-0.5 shrink-0" />
          <span>{item.message}</span>
        </p>
      );

    case 'permission':
      return null;

    default: {
      const _never: never = item;
      return _never;
    }
  }
}

function ToolCard({
  item,
}: {
  item: Extract<TranscriptItem, { kind: 'tool' }>;
}): React.JSX.Element {
  const [open, setOpen] = useState(false);
  const denied = item.status === 'denied';
  const failed = item.status === 'error';
  return (
    <div
      className={`rounded-nb px-2 py-1 text-micro ${
        denied
          ? 'border border-warning bg-warning-soft'
          : failed
            ? 'border border-danger bg-danger-soft'
            : 'bg-sunken'
      }`}
    >
      <Button
        type="button"
        className="flex w-full items-center gap-1.5 text-left"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
      >
        {item.status === 'running' ? (
          <Loader2 size={12} aria-hidden className="animate-spin" />
        ) : denied ? (
          <Ban size={12} aria-hidden />
        ) : failed ? (
          <TriangleAlert size={12} aria-hidden />
        ) : (
          <Wrench size={12} aria-hidden />
        )}
        <span className="text-ink flex-1 truncate">{item.title}</span>
        <ChevronDown size={12} aria-hidden className={`nb-motion ${open ? 'rotate-180' : ''}`} />
      </Button>
      {open && item.result !== undefined ? (
        <pre className="text-muted mt-1 max-h-40 overflow-auto text-micro whitespace-pre-wrap">
          {item.result}
        </pre>
      ) : null}
    </div>
  );
}

/**
 * The permission card.
 *
 * Only ever shown for an `ask`. The reason text is the engine's; the buttons
 * are the three answers it accepts. "Allow for this session" appears only when
 * there is a folder to name, so the offer is always concrete.
 */
function PermissionCard(): React.JSX.Element | null {
  const pending = useAgent((s) => s.pending);
  if (!pending) return null;
  const { prompt } = pending;
  return (
    <div
      role="alertdialog"
      aria-labelledby="perm-title"
      aria-describedby="perm-reason"
      className="border-accent bg-raised m-2 rounded-nb border p-2"
    >
      <h3 id="perm-title" className="text-ink flex items-center gap-1.5 text-xs font-semibold">
        <CircleSlash size={14} aria-hidden className="text-accent" />
        {prompt.title}
      </h3>
      <p id="perm-reason" className="text-muted mt-1 text-micro">
        {prompt.reason}
      </p>
      {prompt.paths.length > 0 ? (
        <ul className="text-muted mt-1 max-h-20 overflow-auto text-micro">
          {prompt.paths.map((path) => (
            <li key={path} className="truncate font-mono">
              {path}
            </li>
          ))}
        </ul>
      ) : null}
      <div className="mt-2 flex flex-wrap gap-1.5">
        <Button
          type="button"
          variant="primary"
          onClick={() => useAgent.getState().answer({ kind: 'once' })}
        >
          Allow once
        </Button>
        {prompt.suggestedFolder ? (
          <Button
            type="button"
            className="rounded-nb border-line text-ink hover:bg-hover nb-motion border px-2 py-1 text-micro"
            onClick={() =>
              useAgent.getState().answer({
                kind: 'session_folder',
                folder: prompt.suggestedFolder as string,
              })
            }
          >
            Allow {prompt.suggestedFolder} this session
          </Button>
        ) : null}
        <Button
          type="button"
          className="rounded-nb border-line text-muted hover:bg-hover nb-motion border px-2 py-1 text-micro"
          onClick={() => useAgent.getState().answer({ kind: 'deny' })}
        >
          Don’t allow
        </Button>
      </div>
    </div>
  );
}

function ProposalCard({
  proposal,
  vaultId,
}: {
  proposal: PanelProposal;
  vaultId: string;
}): React.JSX.Element {
  const [open, setOpen] = useState(true);
  const { changeSet, status } = proposal;
  return (
    <div className="border-accent bg-sunken rounded-nb border">
      <Button
        type="button"
        className="flex w-full items-center gap-1.5 px-2 py-1.5 text-left"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
      >
        <FileDiff size={14} aria-hidden className="text-accent" />
        <span className="text-ink flex-1 truncate text-xs">{changeSet.summary}</span>
        <span className="text-muted text-micro">
          {proposal.ops} change{proposal.ops === 1 ? '' : 's'}
        </span>
      </Button>
      {open ? (
        <div className="border-line border-t px-2 py-1.5">
          <ul className="text-muted space-y-2 text-micro">
            {changeSet.ops.map((op, index) => (
              <li key={`${op.op}-${index}`}>
                <p className="truncate font-mono">
                  {op.op === 'rename' ? `${op.op} ${op.from} → ${op.to}` : `${op.op} ${op.path}`}
                </p>
                <OpDiff op={op} />
              </li>
            ))}
          </ul>
          {proposal.error ? <p className="text-danger mt-1 text-micro">{proposal.error}</p> : null}
          <div className="mt-2 flex gap-1.5">
            {status === 'proposed' || status === 'failed' ? (
              <>
                <Button
                  type="button"
                  variant="primary"
                  onClick={() => void useAgent.getState().apply(vaultId, changeSet.id)}
                >
                  <Check size={12} aria-hidden />
                  Apply
                </Button>
                <Button
                  type="button"
                  className="rounded-nb border-line text-muted hover:bg-hover nb-motion border px-2 py-1 text-micro"
                  onClick={() => useAgent.getState().reject(changeSet.id)}
                >
                  Reject
                </Button>
              </>
            ) : null}
            {status === 'applied' ? (
              <Button
                type="button"
                className="rounded-nb border-line text-ink hover:bg-hover nb-motion flex items-center gap-1 border px-2 py-1 text-micro"
                onClick={() => void useAgent.getState().undo(vaultId, changeSet.id)}
              >
                <Undo2 size={12} aria-hidden />
                Undo
              </Button>
            ) : null}
            {status === 'undone' ? <span className="text-muted text-micro">Undone.</span> : null}
            {status === 'rejected' ? (
              <span className="text-muted text-micro">Rejected. Nothing was written.</span>
            ) : null}
          </div>
        </div>
      ) : null}
    </div>
  );
}

function ChipRow(): React.JSX.Element {
  const chips = useAgent((s) => s.chips);
  const activePath = useTabs((s) => s.activePath);
  const selected = useVault((s) => s.selected);
  return (
    <div className="border-line flex flex-wrap items-center gap-1 border-t px-2 py-1.5">
      <span className="text-muted text-micro">Context</span>
      <Button
        type="button"
        className="border-line hover:bg-hover rounded-nb border px-1.5 py-0.5 text-micro nb-motion disabled:opacity-40"
        disabled={!activePath}
        onClick={() =>
          activePath && useAgent.getState().addChip({ kind: 'file', path: activePath })
        }
      >
        @file
      </Button>
      <Button
        type="button"
        className="border-line hover:bg-hover rounded-nb border px-1.5 py-0.5 text-micro nb-motion"
        onClick={() =>
          useAgent.getState().addChip({
            kind: 'folder',
            path: selected ? dirname(selected) : activePath ? dirname(activePath) : '',
          })
        }
      >
        @folder
      </Button>
      <Button
        type="button"
        className="border-line hover:bg-hover rounded-nb border px-1.5 py-0.5 text-micro nb-motion"
        onClick={() => useAgent.getState().addChip({ kind: 'vault' })}
      >
        @vault
      </Button>
      {chips.map((chip, index) => (
        <span
          key={`${chip.kind}-${'path' in chip ? chip.path : 'vault'}-${index}`}
          className="bg-selected text-ink rounded-nb flex items-center gap-1 px-1.5 py-0.5 text-micro"
        >
          {chip.kind === 'vault' ? '@vault' : `@${chip.kind} ${chip.path || '/'}`}
          <Button
            type="button"
            className="text-muted"
            aria-label="Remove context"
            onClick={() => useAgent.getState().removeChip(index)}
          >
            ×
          </Button>
        </span>
      ))}
    </div>
  );
}

function OpDiff({ op }: { op: ChangeOp }): React.JSX.Element | null {
  switch (op.op) {
    case 'create':
      return (
        <pre className="text-muted mt-1 max-h-32 overflow-auto font-mono whitespace-pre-wrap">
          {op.content}
        </pre>
      );
    case 'edit':
      if (op.edit.mode === 'full') {
        return <TextMergeView a="" b={op.edit.content} aLabel="Current" bLabel="Proposed" />;
      }
      return (
        <div className="space-y-2">
          {op.edit.hunks.map((hunk, index) => (
            <TextMergeView
              key={`${hunk.startLine}-${index}`}
              a={hunk.before}
              b={hunk.after}
              aLabel={`Line ${hunk.startLine}`}
              bLabel="Proposed"
            />
          ))}
        </div>
      );
    case 'rename':
    case 'mkdir':
      return null;
    default: {
      const _never: never = op;
      return _never;
    }
  }
}
