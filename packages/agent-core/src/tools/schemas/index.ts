/**
 * Tool JSON schemas.
 *
 * These `.json` files are the single source of truth for the tool contract:
 * the in-app agent imports them here, and the MCP server embeds the same files
 * at build time with `include_str!`. A parity test compares the two, so a
 * schema change that reaches only one of them fails the build rather than
 * producing two subtly different tool surfaces.
 *
 * Nothing here assigns a capability. A schema describes arguments; what a tool
 * is *allowed* to do is set where it is registered, in TypeScript, and enforced
 * in Rust.
 */
import createFolder from './create_folder.json';
import getBacklinks from './get_backlinks.json';
import getFolderStyles from './get_folder_styles.json';
import getLinks from './get_links.json';
import getOpenNoteContext from './get_open_note_context.json';
import lintNote from './lint_note.json';
import listFolder from './list_folder.json';
import proposeCreateFile from './propose_create_file.json';
import proposeCreateFolder from './propose_create_folder.json';
import proposeEditFile from './propose_edit_file.json';
import proposeRename from './propose_rename.json';
import readNote from './read_note.json';
import renameNote from './rename_note.json';
import renderPreviewHtml from './render_preview_html.json';
import resolveWikilink from './resolve_wikilink.json';
import reviewChangeSet from './review_change_set.json';
import reviewHtml from './review_html.json';
import reviewMarkdown from './review_markdown.json';
import searchVault from './search_vault.json';
import writeNote from './write_note.json';

import type { ToolSchema } from '../../tools.js';

/** Every schema, keyed by tool name. */
export const SCHEMAS = {
  read_note: readNote as ToolSchema,
  list_folder: listFolder as ToolSchema,
  search_vault: searchVault as ToolSchema,
  get_links: getLinks as ToolSchema,
  get_backlinks: getBacklinks as ToolSchema,
  get_open_note_context: getOpenNoteContext as ToolSchema,
  get_folder_styles: getFolderStyles as ToolSchema,
  review_markdown: reviewMarkdown as ToolSchema,
  review_html: reviewHtml as ToolSchema,
  propose_create_file: proposeCreateFile as ToolSchema,
  propose_edit_file: proposeEditFile as ToolSchema,
  propose_rename: proposeRename as ToolSchema,
  propose_create_folder: proposeCreateFolder as ToolSchema,
  review_change_set: reviewChangeSet as ToolSchema,

  // Served by `notebrowse-mcp` rather than by the in-app agent. They live here
  // because the schema directory is the single definition of every NoteBrowse
  // tool, and a Rust parity test fails if either surface stops listing a file.
  //
  // The app has no use for them: it reads the open note directly, and it writes
  // through change sets so the user can review a diff before anything lands.
  // An external client has no review UI, so it writes directly under
  // `--mode write` or not at all.
  resolve_wikilink: resolveWikilink as ToolSchema,
  render_preview_html: renderPreviewHtml as ToolSchema,
  lint_note: lintNote as ToolSchema,
  write_note: writeNote as ToolSchema,
  rename_note: renameNote as ToolSchema,
  create_folder: createFolder as ToolSchema,
} as const satisfies Record<string, ToolSchema>;

/**
 * The tools the in-app agent registers.
 *
 * A name being in {@link SCHEMAS} is not permission to call it: the registry in
 * `vault-tools.ts` is what the model is offered, and the host decides what runs.
 */
export const AGENT_TOOL_NAMES = [
  'read_note',
  'list_folder',
  'search_vault',
  'get_links',
  'get_backlinks',
  'get_open_note_context',
  'get_folder_styles',
  'review_markdown',
  'review_html',
  'propose_create_file',
  'propose_edit_file',
  'propose_rename',
  'propose_create_folder',
  'review_change_set',
] as const satisfies readonly (keyof typeof SCHEMAS)[];

export type ToolName = keyof typeof SCHEMAS;

export function schemaFor(name: ToolName): ToolSchema {
  return SCHEMAS[name];
}
