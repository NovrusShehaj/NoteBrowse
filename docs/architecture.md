# Architecture

NoteBrowse is a Tauri 2 application: a Rust host process that owns everything
privileged, and a webview that owns the interface and nothing else.

```
┌─────────────────────────────────────────────────────────────┐
│ Webview (React 19 + TypeScript)                             │
│   components · stores (Zustand) · @notebrowse/agent-core     │
│   ─ no filesystem, no shell, no HTTP, no keychain ─          │
└──────────────┬──────────────────────────────────────────────┘
               │ Tauri IPC — the commands in src-tauri/src/commands/
┌──────────────┴──────────────────────────────────────────────┐
│ Host (Rust)                                                 │
│   nb-core: paths · atomic IO · render · index · policy       │
│   notebrowse-app: commands · protocol handler · secrets      │
└──────────────┬──────────────────────────────────────────────┘
               │ nbpreview:// custom scheme — a *different origin*
┌──────────────┴──────────────────────────────────────────────┐
│ Preview iframe (opaque origin, sandboxed, no IPC)           │
│   sanitized note HTML · compiled folder styles · the shim    │
└─────────────────────────────────────────────────────────────┘

  notebrowse-mcp (separate process) ──▶ nb-core ──▶ the same vault
```

## Layout

| Path                     | What lives there                                                                                                                                      |
| ------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/nb-core`         | Everything both hosts need: the path gate, atomic IO, note parsing and rendering, the search index, the style cascade, the policy engine, change sets |
| `crates/nb-mcp`          | `notebrowse-mcp`, the stdio MCP server                                                                                                                |
| `apps/desktop/src-tauri` | The Tauri host: IPC commands, the preview protocol handler, secrets, app data                                                                         |
| `apps/desktop/src`       | The React application                                                                                                                                 |
| `packages/agent-core`    | The agent loop, provider adapters, tool registry. No React, no I/O                                                                                    |
| `packages/shared-types`  | The IPC contract, generated from the Rust types by `scripts/gen-types.sh`                                                                             |
| `packages/preview-shim`  | The one script that runs inside the preview frame                                                                                                     |

## The three boundaries

**Webview → host.** The webview reaches the host only through the commands
registered in `lib.rs`. The Tauri capability manifest exposes no filesystem,
shell, HTTP, or dialog plugin to JavaScript, so that list is the complete reach
of the interface. `apps/desktop/src/ipc/commands.ts` is the only file that calls
`invoke`, which makes it the only file you have to read to audit that reach.

**Host → filesystem.** Every path from anywhere untrusted enters through
`VaultRoot::resolve`, which returns a `VaultPath` or an error. Nothing else
joins user input onto a path. `VaultPath` carries both the vault-relative form
(which crosses IPC, goes into the index, and appears in URLs) and the canonical
absolute form (which never leaves the host).

**Host → preview.** Note content is served on the `nbpreview` scheme, a
different origin from the application. The frame is sandboxed _without_
`allow-same-origin`, so its origin is opaque: it cannot reach the application's
DOM, storage, or IPC even in principle. The CSP names the explicit preview
origin rather than `'self'`, because `'self'` matches nothing in an opaque
origin.

## How a note reaches the screen

1. The user clicks a note. `vault_read_text` resolves the path, reads it,
   normalizes line endings for editing, and returns the content with a version
   (mtime, size, SHA-256) the editor holds onto.
2. The editor renders it in CodeMirror. Typing updates a draft in the host so
   the preview shows what is being typed rather than what is on disk.
3. The preview iframe loads `nbpreview://…/<vault>/<path>`. The protocol handler
   resolves the path again, renders the Markdown with comrak, sanitizes the
   result with ammonia, resolves the folder style cascade, and builds a document
   whose CSP matches the note's trust level and whose only script is the shim,
   carrying a nonce generated for that response.
4. The shim reports height, intercepted navigation, and task-checkbox clicks
   back to the app by `postMessage`. The app checks `event.source` against its
   own frame and validates every message with a zod schema before acting.
5. Saving calls `vault_write_text` with the version the editor loaded. If the
   file changed underneath, the write is refused as a conflict rather than
   overwriting.

## The index

SQLite with FTS5, one database per vault in the cache directory. A background
thread owns it; commands hand it jobs and it emits progress events. It is a
cache: deleting it costs a rescan and nothing else.

Ranking is BM25 with snippets from FTS5. Quick open uses a custom fuzzy matcher
over paths and titles rather than FTS, because a filename match wants different
scoring than a document match.

## The agent

`packages/agent-core` holds the loop and knows nothing about React or Tauri.
Everything privileged arrives through one interface, `AgentHost`, which the app
implements over IPC and the tests implement with plain objects. The loop:

1. An adapter turns the conversation into a provider request with a
   `{{secret:<id>}}` placeholder where the credential belongs.
2. The Rust gateway checks the URL against the provider's pinned host,
   substitutes the key from the keychain, refuses redirects, and streams bytes
   back over a Tauri Channel.
3. The adapter's decoder turns those bytes into a normalized `StreamEvent`
   union, identical across providers.
4. Tool calls go through the policy engine — in Rust, from user settings —
   before they run.
5. `propose_*` tools accumulate a change set. Applying it is a separate user
   action, re-authorized host-side, snapshotted, atomic, and undoable.

## Type generation

The IPC contract is generated from the Rust types by `scripts/gen-types.sh`,
which runs `cargo test` with the `ts` feature and lets ts-rs emit one file per
type into `packages/shared-types/src/generated`. The output is checked in so the
frontend typechecks without a Rust toolchain. Change the Rust type and re-run
`pnpm gen:types`; do not edit the generated files.

## Concurrency and data integrity

- A per-vault write lock serializes writes from every source in the process.
- Writes go to a temporary file in the same directory, are flushed, then renamed
  over the target. A reader never sees a partial note.
- Every write is registered in a journal so the file watcher recognizes the
  app's own echo instead of reloading the buffer the user is typing in.
- Snapshots are taken before every agent apply and on save, retained per file,
  and are what undo restores from.
