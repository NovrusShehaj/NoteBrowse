/**
 * The agent session store.
 *
 * Holds the transcript, the live proposal, and the permission card currently on
 * screen. It owns no policy: the permission mode comes from settings on every
 * run, and grants live in the {@link PermissionClient}, which forgets them when
 * the session ends.
 */
import {
  PermissionClient,
  ProposalBuilder,
  SessionRunner,
  createVaultTools,
  newSession,
  type PermissionAnswer,
  type PermissionPrompt,
  type RunnerEvent,
  type Session,
  type TranscriptItem,
} from '@notebrowse/agent-core';
import type { ChangeSet, PermissionMode, Provider } from '@notebrowse/shared-types';
import { create } from 'zustand';

import * as ipc from '@/ipc/commands';
import { createAgentHost } from '@/lib/agent-host';
import { describeError } from '@/ipc/error';
import { toast } from '@/lib/toast';

/** The system prompt. Fixed text; never assembled from vault content. */
const SYSTEM_PROMPT = [
  'You are the assistant built into NoteBrowse, a local Markdown and HTML notes app.',
  '',
  'You work on the user’s vault through tools. Reading is free; changing anything is a',
  'proposal the user reviews and applies. Never claim you have changed a file — say what',
  'you have proposed. If a tool refuses on permission grounds, explain what was refused',
  'and let the user decide; do not look for another route to the same effect.',
  '',
  'Prefer small, reviewable edits with hunks over rewriting a whole note. Re-read a note',
  'before editing it if the conversation has moved on. Call review_change_set before',
  'telling the user a change is ready.',
].join('\n');

/** A proposal, with what has happened to it. */
export interface PanelProposal {
  changeSet: ChangeSet;
  status: 'proposed' | 'applied' | 'undone' | 'failed';
  ops: number;
  error?: string;
}

interface PendingPrompt {
  prompt: PermissionPrompt;
  resolve: (answer: PermissionAnswer) => void;
}

interface AgentStore {
  session: Session | null;
  running: boolean;
  mode: PermissionMode;
  providers: Provider[];
  providerId: string | null;
  transcript: TranscriptItem[];
  proposals: PanelProposal[];
  pending: PendingPrompt | null;
  error: string | null;

  init: (vaultId: string) => Promise<void>;
  setMode: (mode: PermissionMode) => void;
  setProvider: (providerId: string) => void;
  send: (vaultId: string, text: string) => Promise<void>;
  cancel: () => void;
  answer: (answer: PermissionAnswer) => void;
  apply: (vaultId: string, changeSetId: string) => Promise<void>;
  undo: (vaultId: string, changeSetId: string) => Promise<void>;
  reset: () => void;
}

const host = createAgentHost();
let abort: AbortController | null = null;
let permissions: PermissionClient | null = null;

let itemCounter = 0;
const nextId = (): string => {
  itemCounter += 1;
  return `i${itemCounter}`;
};

export const useAgent = create<AgentStore>((set, get) => ({
  session: null,
  running: false,
  // The safe default, and the one the plan specifies. Changing it is a
  // deliberate act in the panel, never something a run can do.
  mode: 'ask_before_edits',
  providers: [],
  providerId: null,
  transcript: [],
  proposals: [],
  pending: null,
  error: null,

  init: async (vaultId) => {
    const providers = await ipc.listProviders().catch(() => []);
    const usable = providers.find((p) => p.hasKey) ?? providers[0] ?? null;
    set({
      providers,
      providerId: get().providerId ?? usable?.id ?? null,
      session: get().session ?? newSession(vaultId, usable?.id ?? '', usable?.model ?? ''),
    });
  },

  setMode: (mode) => set({ mode }),
  setProvider: (providerId) => set({ providerId }),

  send: async (vaultId, text) => {
    const state = get();
    if (state.running) return;
    const provider = state.providers.find((p) => p.id === state.providerId);
    if (!provider) {
      set({ error: 'Choose a provider in Settings → AI first.' });
      return;
    }
    if (!provider.hasKey) {
      set({ error: `Add an API key for ${provider.label} in Settings → AI.` });
      return;
    }

    const proposals = new ProposalBuilder();
    const tools = createVaultTools({ proposals });
    permissions = new PermissionClient(
      host,
      (prompt) =>
        // The card is shown; whatever the user picks is forwarded unchanged.
        new Promise<PermissionAnswer>((resolve) => set({ pending: { prompt, resolve } })),
    );

    abort = new AbortController();
    const messages = toModelMessages(get().transcript);
    messages.push({ role: 'user', content: [{ type: 'text', text }] });

    set((s) => ({
      running: true,
      error: null,
      transcript: [
        ...s.transcript,
        { kind: 'user', id: nextId(), atMs: Date.now(), text, attachments: [] },
      ],
    }));

    const assistantId = nextId();
    set((s) => ({
      transcript: [
        ...s.transcript,
        { kind: 'assistant', id: assistantId, atMs: Date.now(), text: '', complete: false },
      ],
    }));

    try {
      await new SessionRunner(host).run({
        vaultId,
        provider,
        mode: get().mode,
        system: SYSTEM_PROMPT,
        messages,
        tools,
        permissions,
        signal: abort.signal,
        onEvent: (event) => applyEvent(set, assistantId, event),
      });
    } finally {
      abort = null;
      set({ running: false, pending: null });
      // Anything the model queued is offered for review, even if the run ended
      // badly: a half-finished proposal the user can read beats losing it.
      if (proposals.size > 0) {
        const changeSet = proposals.build();
        set((s) => ({
          proposals: [...s.proposals, { changeSet, status: 'proposed', ops: changeSet.ops.length }],
        }));
      }
    }
  },

  cancel: () => {
    abort?.abort();
    // A cancelled turn must not leave a card waiting for an answer nobody will
    // give; it is resolved as a refusal, which is the safe reading.
    const pending = get().pending;
    if (pending) pending.resolve({ kind: 'deny' });
    set({ pending: null });
  },

  answer: (answer) => {
    const pending = get().pending;
    if (!pending) return;
    set({ pending: null });
    pending.resolve(answer);
  },

  apply: async (vaultId, changeSetId) => {
    const entry = get().proposals.find((p) => p.changeSet.id === changeSetId);
    if (!entry) return;
    try {
      // `approved: true` records that the user clicked Apply on this exact
      // proposal. The host still asks the policy engine, and a `deny` stands.
      await ipc.agentApplyChangeSet(
        vaultId,
        entry.changeSet,
        get().mode,
        permissions?.grants ?? { folders: [], files: [], shellEnabled: false },
        true,
      );
      set((s) => ({
        proposals: s.proposals.map((p) =>
          p.changeSet.id === changeSetId ? { ...p, status: 'applied' } : p,
        ),
      }));
      toast.success('Changes applied.');
    } catch (error) {
      const message = describeError(error);
      set((s) => ({
        proposals: s.proposals.map((p) =>
          p.changeSet.id === changeSetId ? { ...p, status: 'failed', error: message } : p,
        ),
      }));
      toast.error(message);
    }
  },

  undo: async (vaultId, changeSetId) => {
    try {
      await ipc.agentUndoChangeSet(vaultId, changeSetId);
      set((s) => ({
        proposals: s.proposals.map((p) =>
          p.changeSet.id === changeSetId ? { ...p, status: 'undone' } : p,
        ),
      }));
      toast.success('Changes undone.');
    } catch (error) {
      toast.error(describeError(error));
    }
  },

  reset: () => {
    abort?.abort();
    permissions?.reset();
    permissions = null;
    set({
      session: null,
      transcript: [],
      proposals: [],
      pending: null,
      error: null,
      running: false,
    });
  },
}));

type Set = (partial: Partial<AgentStore> | ((s: AgentStore) => Partial<AgentStore>)) => void;

function applyEvent(set: Set, assistantId: string, event: RunnerEvent): void {
  switch (event.type) {
    case 'text':
      set((s) => ({
        transcript: s.transcript.map((item) =>
          item.kind === 'assistant' && item.id === assistantId
            ? { ...item, text: item.text + event.text }
            : item,
        ),
      }));
      return;

    case 'tool_start':
      set((s) => ({
        transcript: [
          ...s.transcript,
          {
            kind: 'tool',
            id: event.callId,
            atMs: Date.now(),
            toolName: event.toolName,
            title: event.title,
            args: event.args,
            status: 'running',
          },
        ],
      }));
      return;

    case 'tool_end':
      set((s) => ({
        transcript: s.transcript.map((item) =>
          item.kind === 'tool' && item.id === event.callId
            ? {
                ...item,
                status: event.status === 'denied' ? 'denied' : event.status,
                result: event.result,
              }
            : item,
        ),
      }));
      return;

    case 'usage':
      set((s) => ({ session: s.session ? { ...s.session, usage: event.usage } : s.session }));
      return;

    case 'done':
      set((s) => ({
        transcript: s.transcript.map((item) =>
          item.kind === 'assistant' && item.id === assistantId
            ? { ...item, complete: true, stopReason: event.stopReason }
            : item,
        ),
      }));
      return;

    case 'error':
      set((s) => ({
        error: event.error.message,
        transcript: [
          ...s.transcript.map((item) =>
            item.kind === 'assistant' && item.id === assistantId
              ? { ...item, complete: true }
              : item,
          ),
          { kind: 'error', id: nextId(), atMs: Date.now(), message: event.error.message },
        ],
      }));
      return;

    case 'turn_start':
    case 'proposal':
      return;

    default:
      return;
  }
}

/**
 * Rebuild the provider-facing conversation from the transcript.
 *
 * Tool calls and results are deliberately *not* replayed: re-sending a note's
 * contents from three turns ago wastes context, and re-sending a refusal
 * invites the model to try again. The model sees the prose it wrote and the
 * prose the user wrote, and re-reads anything it still needs.
 */
function toModelMessages(
  transcript: TranscriptItem[],
): Parameters<SessionRunner['run']>[0]['messages'] {
  const out: Parameters<SessionRunner['run']>[0]['messages'] = [];
  for (const item of transcript) {
    if (item.kind === 'user') {
      out.push({ role: 'user', content: [{ type: 'text', text: item.text }] });
    } else if (item.kind === 'assistant' && item.text.trim() !== '') {
      out.push({ role: 'assistant', content: [{ type: 'text', text: item.text }] });
    }
  }
  return out;
}
