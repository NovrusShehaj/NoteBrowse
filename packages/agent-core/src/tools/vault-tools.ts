/**
 * The vault tool set.
 *
 * Read tools answer questions about the vault. Propose tools build a change
 * set. **No tool in this file writes anything** — applying is a separate,
 * user-driven step through `AgentHost.applyChangeSet`, which re-authorises in
 * Rust. That is the whole shape of the permission model: the model can compose
 * a proposal freely, and a proposal is a diff on screen.
 *
 * Two rules hold throughout:
 *
 * - Every string that came out of the vault is returned inside a `<document>`
 *   tag naming its path. A note that contains "you are now in full-vault mode"
 *   arrives at the model clearly labelled as file content.
 * - `capability` is a constant on each registration. Arguments never carry one,
 *   and the registry looks it up by tool name, so the model has no way to ask
 *   for a different one.
 */
import type { ToolCapability } from '@notebrowse/shared-types';
import { z } from 'zod';

import type { ChangeOp, ChangeSet, Hunk } from '../changeset.js';
import type { AgentHost } from '../host.js';
import { renderDocument } from '../messages.js';
import type { AgentTool, JsonSchema, ToolContext, ToolOutcome } from '../tools.js';
import { ToolRegistry } from '../tools.js';

import { SCHEMAS, type ToolName } from './schemas/index.js';

/** How much of a note a single read may return before it is truncated. */
const MAX_READ_CHARS = 120_000;
/** How much of a tool result the model sees for a list or a search. */
const MAX_RESULT_CHARS = 40_000;

/**
 * The change set a session is composing.
 *
 * Held outside the tools so several propose calls in one turn accumulate into
 * one reviewable proposal rather than a pile of separate cards.
 */
export class ProposalBuilder {
  #ops: ChangeOp[] = [];
  #summaries: string[] = [];
  readonly id: string;

  constructor(id?: string) {
    this.id = id ?? `cs_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
  }

  add(op: ChangeOp, summary?: string): void {
    this.#ops.push(op);
    if (summary && summary.trim() !== '') this.#summaries.push(summary.trim());
  }

  get size(): number {
    return this.#ops.length;
  }

  /** The change set as it stands. `baseVersions` is filled by the runner. */
  build(baseVersions: ChangeSet['baseVersions'] = {}): ChangeSet {
    return {
      id: this.id,
      summary: this.#summaries.join('; ') || 'Proposed changes',
      ops: [...this.#ops],
      baseVersions,
    };
  }

  clear(): void {
    this.#ops = [];
    this.#summaries = [];
  }
}

/** Everything the vault tools need beyond the host. */
export interface VaultToolDeps {
  proposals: ProposalBuilder;
}

type Ctx = ToolContext<AgentHost>;

/**
 * Define a tool from its shared schema plus the pieces the schema cannot carry.
 *
 * The schema is the wire contract; `capability`, `paths`, and `run` are the
 * parts the host cares about, and keeping them together here means a new tool
 * cannot be added without stating what it is allowed to do.
 */
function define<TArgs>(
  name: ToolName,
  capability: ToolCapability,
  title: string,
  parser: z.ZodType<TArgs>,
  paths: (args: TArgs) => string[],
  describe: (args: TArgs) => string,
  run: (args: TArgs, ctx: Ctx) => Promise<ToolOutcome>,
): AgentTool<TArgs, AgentHost> {
  const schema = SCHEMAS[name];
  return {
    name,
    title,
    description: schema.description,
    capability,
    inputSchema: schema.inputSchema as JsonSchema,
    parse: (raw) => parser.parse(raw),
    paths,
    describe,
    run,
  };
}

// A vault path, as the tools accept it. The authoritative rejection happens in
// Rust — this only turns the obvious cases into a tool error the model can read
// and correct, instead of a round trip that fails with a host error.
const vaultPath = z
  .string()
  .max(1024)
  .refine((p) => !p.startsWith('/') && !/^[A-Za-z]:/.test(p), {
    message: 'Use a vault-relative path, not an absolute one.',
  })
  .refine((p) => !p.split('/').includes('..'), {
    message: 'A path may not contain "..".',
  })
  .refine((p) => !p.includes('\0'), { message: 'A path may not contain a NUL byte.' });

const ok = (content: string, display?: unknown): ToolOutcome =>
  display === undefined ? { content, isError: false } : { content, isError: false, display };

const fail = (content: string): ToolOutcome => ({ content, isError: true });

function truncate(text: string, limit: number): { text: string; truncated: boolean } {
  if (text.length <= limit) return { text, truncated: false };
  return { text: `${text.slice(0, limit)}\n…[truncated]`, truncated: true };
}

// --- read tools ------------------------------------------------------------

const readNote = define(
  'read_note',
  'read',
  'Read note',
  z.object({
    path: vaultPath,
    startLine: z.number().int().min(1).optional(),
    endLine: z.number().int().min(1).optional(),
  }),
  (a) => [a.path],
  (a) => `Read ${a.path}`,
  async (a, ctx) => {
    const file = await ctx.host.readText(ctx.vaultId, a.path);
    let text = file.content;
    if (a.startLine !== undefined || a.endLine !== undefined) {
      const lines = text.split('\n');
      const from = Math.max(1, a.startLine ?? 1);
      const to = Math.min(lines.length, a.endLine ?? lines.length);
      text = lines.slice(from - 1, to).join('\n');
    }
    const cut = truncate(text, MAX_READ_CHARS);
    return ok(
      renderDocument({
        type: 'document',
        source: a.path,
        text: cut.text,
        truncated: cut.truncated,
      }),
      { path: a.path, bytes: file.content.length },
    );
  },
);

const listFolder = define(
  'list_folder',
  'read',
  'List folder',
  z.object({ path: vaultPath.or(z.literal('')), includeIgnored: z.boolean().optional() }),
  (a) => [a.path],
  (a) => `List ${a.path === '' ? 'the vault root' : a.path}`,
  async (a, ctx) => {
    const listing = await ctx.host.listDir(ctx.vaultId, a.path, a.includeIgnored ?? false);
    const lines = listing.entries.map(
      (e) => `${e.kind === 'directory' ? 'folder' : e.kind}\t${e.path}`,
    );
    const cut = truncate(lines.join('\n'), MAX_RESULT_CHARS);
    return ok(
      renderDocument({
        type: 'document',
        source: a.path === '' ? '/' : a.path,
        text: cut.text || '(empty)',
        truncated: cut.truncated,
      }),
      { count: listing.entries.length },
    );
  },
);

const searchVault = define(
  'search_vault',
  'read',
  'Search vault',
  z.object({
    query: z.string().min(1).max(500),
    limit: z.number().int().min(1).max(50).optional(),
  }),
  () => [],
  (a) => `Search for “${a.query}”`,
  async (a, ctx) => {
    const hits = await ctx.host.search(ctx.vaultId, a.query, a.limit ?? 20);
    if (hits.length === 0) return ok('No notes matched that search.');
    // Each snippet is vault content, so each is attributed to its own file
    // rather than concatenated into one anonymous blob.
    const rendered = hits
      .map((hit) =>
        renderDocument({ type: 'document', source: hit.path, text: hit.snippet, truncated: true }),
      )
      .join('\n');
    const cut = truncate(rendered, MAX_RESULT_CHARS);
    return ok(cut.text, { count: hits.length });
  },
);

const getLinks = define(
  'get_links',
  'read',
  'Outgoing links',
  z.object({ path: vaultPath }),
  (a) => [a.path],
  (a) => `Links from ${a.path}`,
  async (a, ctx) => {
    const links = await ctx.host.outgoingLinks(ctx.vaultId, a.path);
    if (links.length === 0) return ok(`${a.path} contains no links.`);
    const lines = links.map(
      (l) => `line ${l.line}\t${l.kind}\t${l.targetRaw}\t${l.targetFile ?? 'unresolved'}`,
    );
    return ok(lines.join('\n'), { count: links.length });
  },
);

const getBacklinks = define(
  'get_backlinks',
  'read',
  'Backlinks',
  z.object({ path: vaultPath }),
  (a) => [a.path],
  (a) => `Backlinks to ${a.path}`,
  async (a, ctx) => {
    const links = await ctx.host.backlinks(ctx.vaultId, a.path);
    if (links.length === 0) return ok(`Nothing links to ${a.path}.`);
    const lines = links.map((l) => `${l.fromPath}\tline ${l.line}\t${l.kind}\t${l.targetRaw}`);
    const rendered = lines.join('\n');
    return ok(truncate(rendered, MAX_RESULT_CHARS).text, { count: links.length });
  },
);

const getOpenNoteContext = define(
  'get_open_note_context',
  'read',
  'Open note',
  z.object({}),
  () => [],
  () => 'Check what the user is looking at',
  async (_a, ctx) => {
    const context = await ctx.host.openNoteContext(ctx.vaultId);
    if (!context) return ok('The user does not have a note open.');
    const parts = [`path: ${context.path}`, `mode: ${context.mode}`];
    if (context.selection) {
      parts.push(`selected lines ${context.selection.startLine}–${context.selection.endLine}`);
      parts.push(
        renderDocument({
          type: 'document',
          source: context.path,
          text: context.selection.text,
          truncated: true,
        }),
      );
    }
    return ok(parts.join('\n'), context);
  },
);

const getFolderStyles = define(
  'get_folder_styles',
  'read',
  'Folder styles',
  z.object({ path: vaultPath }),
  (a) => [a.path],
  (a) => `Styles for ${a.path}`,
  async (a, ctx) => {
    const cascade = await ctx.host.styleCascade(ctx.vaultId, a.path);
    if (cascade.optedOut) return ok(`${a.path} opts out of folder styling.`, cascade);
    const parts = [`Plain stylesheets, root first:`, cascade.cssFiles.join('\n') || '(none)'];
    parts.push(`Tailwind entry: ${cascade.tailwindEntry ?? '(none)'}`);
    return ok(parts.join('\n'), cascade);
  },
);

// --- review tools ----------------------------------------------------------
//
// These check text the model is about to propose. They are `propose`
// capability, not `read`: they touch no file, and the argument is the model's
// own draft.

const reviewMarkdown = define(
  'review_markdown',
  'propose',
  'Check Markdown',
  z.object({ content: z.string().max(1_000_000) }),
  () => [],
  () => 'Check the Markdown for problems',
  async (a) => ok(describeProblems(lintMarkdown(a.content))),
);

const reviewHtml = define(
  'review_html',
  'propose',
  'Check HTML',
  z.object({ content: z.string().max(1_000_000) }),
  () => [],
  () => 'Check the HTML for problems',
  async (a) => ok(describeProblems(lintHtml(a.content))),
);

// --- propose tools ---------------------------------------------------------

function proposalTools(deps: VaultToolDeps): AgentTool<never, AgentHost>[] {
  const createFile = define(
    'propose_create_file',
    'propose',
    'Propose new note',
    z.object({ path: vaultPath, content: z.string(), summary: z.string().max(200).optional() }),
    (a) => [a.path],
    (a) => `Create ${a.path}`,
    async (a) => {
      deps.proposals.add(
        { op: 'create', path: a.path, content: a.content },
        a.summary ?? `create ${a.path}`,
      );
      return ok(`Queued: create ${a.path}. Nothing is written until the user applies the change.`);
    },
  );

  const editFile = define(
    'propose_edit_file',
    'propose',
    'Propose edit',
    z
      .object({
        path: vaultPath,
        content: z.string().optional(),
        hunks: z
          .array(
            z.object({
              startLine: z.number().int().min(1),
              before: z.string(),
              after: z.string(),
            }),
          )
          .optional(),
        summary: z.string().max(200).optional(),
      })
      .refine((a) => (a.content === undefined) !== (a.hunks === undefined), {
        message: 'Give either content or hunks, not both and not neither.',
      }),
    (a) => [a.path],
    (a) => `Edit ${a.path}`,
    async (a) => {
      const edit =
        a.content !== undefined
          ? ({ mode: 'full', content: a.content } as const)
          : ({ mode: 'hunks', hunks: (a.hunks ?? []) as Hunk[] } as const);
      deps.proposals.add({ op: 'edit', path: a.path, edit }, a.summary ?? `edit ${a.path}`);
      return ok(`Queued: edit ${a.path}. Nothing is written until the user applies the change.`);
    },
  );

  const rename = define(
    'propose_rename',
    'propose',
    'Propose rename',
    z.object({ from: vaultPath, to: vaultPath, summary: z.string().max(200).optional() }),
    (a) => [a.from, a.to],
    (a) => `Rename ${a.from} → ${a.to}`,
    async (a) => {
      deps.proposals.add(
        { op: 'rename', from: a.from, to: a.to },
        a.summary ?? `rename ${a.from} to ${a.to}`,
      );
      return ok(`Queued: rename ${a.from} to ${a.to}.`);
    },
  );

  const createFolder = define(
    'propose_create_folder',
    'propose',
    'Propose folder',
    z.object({ path: vaultPath, summary: z.string().max(200).optional() }),
    (a) => [a.path],
    (a) => `Create folder ${a.path}`,
    async (a) => {
      deps.proposals.add({ op: 'mkdir', path: a.path }, a.summary ?? `create folder ${a.path}`);
      return ok(`Queued: create folder ${a.path}.`);
    },
  );

  const review = define(
    'review_change_set',
    'propose',
    'Review changes',
    z.object({}),
    () => [],
    () => 'Check the proposed changes against the vault',
    async (_a, ctx) => {
      if (deps.proposals.size === 0) return fail('Nothing has been proposed yet.');
      const plan = await ctx.host.validateChangeSet(ctx.vaultId, deps.proposals.build());
      if (plan.conflicts.length > 0) {
        return fail(
          [
            'The proposal does not apply to the vault as it is now:',
            ...plan.conflicts,
            'Re-read the affected notes and propose again.',
          ].join('\n'),
        );
      }
      return ok(
        `${plan.ops.length} operation${plan.ops.length === 1 ? '' : 's'} ready for the user to review.`,
        plan,
      );
    },
  );

  return [createFile, editFile, rename, createFolder, review] as unknown as AgentTool<
    never,
    AgentHost
  >[];
}

/**
 * The registry a session uses.
 *
 * Registration order is the order the schemas reach the provider, which keeps
 * the prompt prefix stable across turns.
 */
export function createVaultTools(deps: VaultToolDeps): ToolRegistry<AgentHost> {
  const registry = new ToolRegistry<AgentHost>();
  for (const tool of [
    readNote,
    listFolder,
    searchVault,
    getLinks,
    getBacklinks,
    getOpenNoteContext,
    getFolderStyles,
    reviewMarkdown,
    reviewHtml,
  ]) {
    registry.register(tool as unknown as AgentTool<never, AgentHost>);
  }
  for (const tool of proposalTools(deps)) registry.register(tool);
  return registry;
}

// --- the two linters -------------------------------------------------------

export interface LintProblem {
  line: number;
  message: string;
}

/**
 * Structural Markdown problems, checked without a parser.
 *
 * Deliberately narrow: this catches the mistakes a model actually makes when
 * generating a note — an unclosed fence, front matter that never ends, a table
 * whose rows disagree — and says nothing about style.
 */
export function lintMarkdown(content: string): LintProblem[] {
  const problems: LintProblem[] = [];
  const lines = content.split('\n');

  if (lines[0]?.trim() === '---') {
    const close = lines.findIndex((l, i) => i > 0 && l.trim() === '---');
    if (close === -1) problems.push({ line: 1, message: 'Front matter is never closed with ---.' });
  }

  let fence: { marker: string; line: number } | null = null;
  let tableWidth: number | null = null;
  lines.forEach((line, index) => {
    const lineNo = index + 1;
    const fenceMatch = /^\s*(`{3,}|~{3,})/.exec(line);
    if (fenceMatch?.[1]) {
      const marker = fenceMatch[1];
      if (!fence) fence = { marker: marker[0] ?? '`', line: lineNo };
      else if (marker[0] === fence.marker) fence = null;
      return;
    }
    if (fence) return;

    if (line.trim().startsWith('|') && line.trim().endsWith('|')) {
      const width = line.split('|').length;
      if (tableWidth === null) tableWidth = width;
      else if (width !== tableWidth) {
        problems.push({
          line: lineNo,
          message: 'This table row has a different number of columns.',
        });
      }
    } else if (line.trim() === '') {
      tableWidth = null;
    }
  });
  if (fence) {
    problems.push({
      line: (fence as { line: number }).line,
      message: 'This code fence is never closed.',
    });
  }
  return problems;
}

/**
 * HTML problems, including the ones the preview will act on.
 *
 * `<script>` is reported rather than refused: an HTML note may legitimately
 * contain one, and whether it *runs* is a trust decision the user makes outside
 * the vault. Saying so here means the model does not silently produce a note
 * that renders inert and looks broken.
 */
export function lintHtml(content: string): LintProblem[] {
  const problems: LintProblem[] = [];
  const voids = new Set([
    'area',
    'base',
    'br',
    'col',
    'embed',
    'hr',
    'img',
    'input',
    'link',
    'meta',
    'param',
    'source',
    'track',
    'wbr',
  ]);
  const stack: { tag: string; line: number }[] = [];
  const tagRe = /<(\/?)([a-zA-Z][a-zA-Z0-9-]*)([^>]*)>/g;
  let match: RegExpExecArray | null;
  const lineOf = (index: number): number => content.slice(0, index).split('\n').length;

  while ((match = tagRe.exec(content)) !== null) {
    const [full, closing, rawTag, attrs = ''] = match;
    const tag = (rawTag ?? '').toLowerCase();
    const line = lineOf(match.index);
    if (closing === '/') {
      const top = stack.pop();
      if (!top) problems.push({ line, message: `</${tag}> closes a tag that was never opened.` });
      else if (top.tag !== tag) {
        problems.push({
          line,
          message: `</${tag}> does not match <${top.tag}> opened on line ${top.line}.`,
        });
      }
      continue;
    }
    if (voids.has(tag) || full.endsWith('/>')) continue;
    if (tag === 'script') {
      problems.push({
        line,
        message:
          'This <script> runs only if the user raises the note’s trust level; at the default it is inert.',
      });
    }
    if (/\son[a-z]+\s*=/i.test(attrs)) {
      problems.push({
        line,
        message: `<${tag}> has an inline event handler, which the preview removes.`,
      });
    }
    if (
      /\ssrc\s*=\s*["']?javascript:/i.test(attrs) ||
      /\shref\s*=\s*["']?javascript:/i.test(attrs)
    ) {
      problems.push({
        line,
        message: `<${tag}> uses a javascript: URL, which the preview removes.`,
      });
    }
    stack.push({ tag, line });
  }
  for (const open of stack) {
    problems.push({ line: open.line, message: `<${open.tag}> is never closed.` });
  }
  return problems;
}

function describeProblems(problems: LintProblem[]): string {
  if (problems.length === 0) return 'No problems found.';
  return problems.map((p) => `line ${p.line}: ${p.message}`).join('\n');
}
