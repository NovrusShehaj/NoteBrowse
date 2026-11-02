---
name: NoteBrowse Engineering Plan
overview: "Implementation-ready PLAN.md for NoteBrowse: a Tauri 2 + React/TypeScript local-vault notes app with Markdown and HTML authoring, a sandboxed browser-style preview, folder-level CSS/Tailwind styling, an integrated permissioned AI agent, and MCP-based external agent integration, taken from the current near-empty repository through implementation, testing, packaging, commit, and push."
todos:
  - id: phase-0-scaffold
    content: "Phase 0: workspaces, Tauri 2 scaffold, security config, lint/format, ts-rs, CI, repo files (NB-001..006)"
    status: pending
  - id: phase-1-vault
    content: "Phase 1: VaultPath, atomic IO, watcher, vault commands, explorer, tabs, Markdown editor, drafts, onboarding (NB-010..018)"
    status: pending
  - id: phase-2-preview
    content: "Phase 2: nbpreview protocol, comrak+ammonia render, shim, PreviewHost, sandbox escape suite (NB-020..024)"
    status: pending
  - id: phase-3-html
    content: "Phase 3: HTML editor, lol_html rewriter, trust levels/CSP, console, navigation, watchdog (NB-025..028)"
    status: pending
  - id: phase-4-styles
    content: "Phase 4: Tailwind worker validation, cascade resolver, cache/invalidation, diagnostics, isolation tests (NB-030..034)"
    status: pending
  - id: phase-5-index
    content: "Phase 5: SQLite FTS5 index, extractors, incremental indexer, search/backlinks/tags UI, command palette, rename link rewrite (NB-040..046)"
    status: pending
  - id: phase-6-agent
    content: "Phase 6: agent-core, Anthropic + OpenAI-compatible adapters, Rust net gateway + keychain, policy engine, tools, change sets, agent panel, injection tests (NB-050..059)"
    status: pending
  - id: phase-7-mcp
    content: "Phase 7: notebrowse-mcp stdio server, conformance tests, AGENTS.md and AI integration docs (NB-060..062)"
    status: pending
  - id: phase-8-polish
    content: "Phase 8: settings, themes, accessibility, performance pass, HTML export (NB-070..073)"
    status: pending
  - id: phase-9-release
    content: "Phase 9: icons, tauri build matrix, release workflow, documentation set (NB-080..081)"
    status: pending
  - id: phase-10-git
    content: "Phase 10: Git finalization — review tree, ignores, checks, build, stage, commit, verify remote, push, confirm (NB-090)"
    status: pending
isProject: false
---

# NoteBrowse — Engineering Implementation Plan

> Status: proposed. Repository state at planning time: `main` branch, one commit (`LICENSE`, `README.md`), remote `origin` configured to `git@github.com:NovrusShehaj/NoteBrowse.git`. Every path in this document is relative to the repository root.

## 1. Product Summary

NoteBrowse is a local-first desktop notes application. A **vault** is an ordinary folder of Markdown (`.md`), HTML (`.html`), CSS, and asset files that the user owns and can edit with any tool. NoteBrowse adds:

- An Obsidian-like workflow: file explorer, wikilinks, backlinks, tags, full-text search, quick open, command palette, tabs.
- A **browser-style reading mode** in which both Markdown and HTML notes are rendered inside a sandboxed, vault-origin iframe, so HTML notes look and behave like web pages without ever gaining access to the application.
- **Folder-level styling**: `_note.css` and `_note.tailwind.css` files cascade down a folder tree and restyle rendered notes only — never the NoteBrowse UI.
- An **integrated, permissioned AI agent** (Cursor-like) that reads, searches, and proposes diffs against the vault through explicit tools; writes happen only after review/approval, are atomic, and are undoable.
- **External-agent interoperability** via plain files, a documented vault convention, and a stdio **MCP server** (`notebrowse-mcp`) so Claude Code, Codex CLI, Gemini CLI, Antigravity, and future agents can use vault-aware tools without knowing internals.

Non-goals for v1: cloud sync, collaboration, mobile, a public plugin marketplace, WYSIWYG HTML editing.

## 2. Recommended Technology Stack

### 2.1 Desktop runtime decision: Tauri 2

| Criterion | Electron | Tauri 2 (chosen) | Native (Swift/WinUI/GTK) |
|---|---|---|---|
| Cross-platform | Yes, one Chromium | Yes; OS webview (WKWebView / WebView2 / WebKitGTK) | Three codebases |
| Bundle size | 150–250 MB | 10–25 MB | Small |
| FS boundary | Node in main process; renderer can be locked down but many footguns | Rust backend; frontend has zero FS access except through explicitly registered commands governed by a capabilities manifest | Native |
| Rendering consistency | Best (single engine) | Good; engine differs per OS — must test | N/A |
| Security posture | Good with discipline | Strong by default: no Node in webview, per-window capabilities, CSP built into config | Strong |
| Performance/memory | Heavier | Light; Rust for indexing/watching/HTML rewriting | Best |
| AI/agent integration | Node ecosystem | Rust HTTP + keychain; MCP server binary shares core crate | Hard |
| Dev experience | Mature | Good (Vite HMR + `cargo`); Rust learning curve | Slow |
| Packaging | electron-builder | `tauri build` + `tauri-action` (dmg, msi/nsis, AppImage/deb) | Per-OS |

**Decision:** Tauri 2. Rationale: the product's core risk is executing user-authored HTML/JS; Tauri's default-deny IPC, capability manifest, and Rust-owned filesystem boundary make a defensible privilege separation the *default* rather than something maintained by discipline. Small binaries and low memory suit a notes app. The main cost — per-OS webview differences — is mitigated by keeping the app UI on well-supported web features and by a cross-platform CI smoke matrix. Rust is also the right place for the search index, file watcher, atomic writes, HTML rewriting, and the MCP server, all of which share one crate.

### 2.2 Stack table

| Area | Choice | Purpose / rationale |
|---|---|---|
| Language (frontend) | TypeScript 5.x, `strict` | Type safety across UI, agent core, IPC types |
| Language (backend) | Rust (stable), Cargo workspace | Tauri host, vault core, indexer, MCP server |
| UI | React 19 + Vite | Largest ecosystem for editor/diff components; Vite HMR with Tauri |
| Styling (app UI) | Tailwind CSS v4 + CSS variables for themes | Fast, themeable; **note styling is a separate Tailwind pipeline** (see §8) |
| Component primitives | Radix UI primitives (dialog, menu, tabs, tooltip) | Accessible, unstyled; avoids building a11y from scratch |
| Icons | Lucide | Consistent, friendly |
| Editor | CodeMirror 6 (`@codemirror/lang-markdown`, `lang-html`, `lang-css`, `@codemirror/merge`) | Lightweight, extensible, excellent Markdown mode, built-in merge/diff view; Monaco is heavy and HTML-only-oriented |
| State | Zustand (slices) + Tauri events | Small, no boilerplate; server state is the Rust core, not a client cache |
| Markdown rendering | Rust `comrak` (GFM, footnotes, task lists, wikilinks extension) + `ammonia` sanitizer | Single rendering pipeline reused by preview and MCP server; sanitization in Rust before content reaches any webview |
| HTML rewriting | Rust `lol_html` (streaming HTML rewriter) | Inject folder CSS, `<base>`, rewrite external links, strip forbidden elements, without parsing to DOM |
| Search/index | SQLite via `rusqlite` (bundled) with FTS5 | One DB for FTS, links, tags, metadata; incremental; no server |
| File watching | `notify` + `notify-debouncer-full` | Cross-platform, debounced, rename-pairing |
| Diffs | Rust `similar` (unified diff), `@codemirror/merge` (UI) | Agent proposals and review |
| Secrets | Rust `keyring` crate (OS keychain) | API keys never enter the webview |
| HTTP (AI providers) | Rust `reqwest` with streaming, invoked via Tauri Channel | Secret injection and host allowlisting happen in Rust |
| Tailwind for notes | `tailwindcss` v4 core `compile()` in a Web Worker | Pure-JS compiler; no Node at runtime. **Assumption to validate in NB-030**; fallback: Tailwind standalone CLI as Tauri sidecar |
| Type sharing | `ts-rs` generating TS types from Rust structs | IPC contracts stay in sync |
| Tests (TS) | Vitest, React Testing Library, Playwright | Unit/component/E2E |
| Tests (Rust) | `cargo test`, `tempfile`, `insta` snapshots, `proptest` for path logic | Core correctness |
| Desktop E2E | `tauri-driver` + WebdriverIO (Linux/Windows CI); manual macOS checklist | tauri-driver does not support macOS; stated honestly |
| Lint/format | ESLint (typescript-eslint, react-hooks, jsx-a11y), Prettier, `cargo fmt`, `cargo clippy -D warnings` | |
| Package mgmt | pnpm workspaces + Cargo workspace | |
| CI/CD | GitHub Actions (`ci.yml`, `release.yml` with `tauri-apps/tauri-action`) | |
| MCP | Rust MCP SDK (`rmcp`, official `modelcontextprotocol/rust-sdk`) over stdio; verify version at implementation, fall back to hand-written JSON-RPC 2.0 | External agent integration |

## 3. System Architecture

```mermaid
flowchart LR
  subgraph webview [App Webview - tauri origin]
    UI[React UI]
    Editor[CodeMirror 6]
    AgentCore[Agent Core TS: sessions, tools, adapters]
    TwWorker[Tailwind Worker]
    PreviewHost[Preview Host component]
  end
  subgraph iframe [Preview iframe - sandboxed, nbpreview origin]
    Rendered[Rendered MD or HTML note]
  end
  subgraph rust [Rust Host Process]
    Cmds[Tauri Commands - capability gated]
    Policy[Permission Policy Engine]
    Vault[nb-core: vault, atomic IO, paths]
    Index[nb-core: SQLite FTS5 index]
    Watcher[notify watcher]
    Proto[nbpreview protocol handler: comrak, ammonia, lol_html]
    Net[Provider gateway: reqwest + keyring]
    History[Snapshot history]
  end
  MCP[notebrowse-mcp stdio binary]
  Ext[Claude Code / Codex / Gemini CLI / Antigravity]
  FS[(Vault folder on disk)]

  UI --> Cmds
  Editor --> Cmds
  AgentCore --> Cmds
  AgentCore --> Net
  TwWorker --> Cmds
  PreviewHost -- loads URL --> iframe
  iframe -- postMessage only --> PreviewHost
  iframe -- subresource requests --> Proto
  Cmds --> Policy --> Vault --> FS
  Cmds --> Index
  Watcher --> Index
  Watcher -- events --> UI
  Proto --> Vault
  Vault --> History
  Ext --> MCP --> Vault
  Ext --> FS
```

### 3.1 Process and trust model

- **Rust host (privileged):** owns the vault root, all filesystem I/O, the index, the watcher, the preview protocol, secrets, network egress, and the permission policy engine. Every command validates that paths resolve inside the vault root (§13).
- **App webview (semi-trusted, `tauri://localhost` / `http://tauri.localhost`):** React UI and Agent Core. Reaches disk only through commands enumerated in `src-tauri/capabilities/main.json`. Cannot read secrets; requests network via the provider gateway only.
- **Preview iframe (untrusted):** `sandbox` without `allow-same-origin` → opaque origin. Content is served from a dedicated custom scheme (`nbpreview`) that is a *different origin* from the app. Parent CSP `frame-src` allows only `nbpreview:`. The iframe has no Tauri IPC (`__TAURI_INTERNALS__` is not injected into non-app origins; verified by test NB-024). Communication is `postMessage` with strict schema validation and origin checks.
- **External agents:** operate on the plain filesystem and/or via `notebrowse-mcp`, which enforces the same path and policy rules through `nb-core`.

### 3.2 IPC/command boundary

Commands are grouped by module and exposed as typed TS wrappers generated from Rust (`ts-rs`). Naming: `vault_*`, `note_*`, `index_*`, `preview_*`, `style_*`, `agent_*`, `secrets_*`, `net_*`, `app_*`. Every mutating command takes a `VaultId` and vault-relative POSIX-style path; Rust canonicalizes and rejects escapes. Events (Rust → UI): `vault:changed` (batched watcher events), `index:progress`, `preview:external-link`, `agent:stream`, `net:chunk`.

### 3.3 Storage layout

| Data | Location | Reason |
|---|---|---|
| Notes, HTML, CSS, assets | Vault folder | User-owned, portable |
| Vault-portable settings (`workspace.json`: pinned notes, default view mode per extension, ignore globals) | `<vault>/.notebrowse/` | Travels with vault, safe to commit to git |
| Trust decisions (script execution, network allowances), API keys, recent vaults, window state | App data dir (`~/Library/Application Support/NoteBrowse`, `%APPDATA%/NoteBrowse`, `~/.local/share/notebrowse`) keyed by vault id | A downloaded vault must never be able to grant itself trust |
| Search index (`index.sqlite`), Tailwind compile cache, snapshot history | App cache/data dir per vault id | Rebuildable; avoids git noise and vault bloat |
| Vault id | `<vault>/.notebrowse/vault.json` (`{ "id": uuid, "version": 1 }`) | Stable key for external metadata; if missing/duplicate, regenerate and re-associate |

## 4. Vault Model

- A vault is any folder chosen by the user. Opening a folder without `.notebrowse/` offers to initialize it (creates `.notebrowse/vault.json`, `workspace.json`; optional starter `_note.css` and `Welcome.md`).
- **Recognized note types:** `.md` (Markdown), `.html`/`.htm` (HTML). Other text files (`.css`, `.txt`, `.json`, `.js`) open in the source editor. Binary assets (images, fonts, PDFs) are listed and openable via system default or inline image viewer.
- **Style files:** `_note.css`, `_note.tailwind.css` in any folder (§8). Displayed in the explorer with a distinct icon, editable like any file.
- **Ignore rules:** built-in ignores (`.git`, `node_modules`, `.notebrowse/cache`, `.DS_Store`, `Thumbs.db`) plus user globs in `workspace.json` `ignore: []`. Ignored paths are excluded from index and explorer (toggle "show ignored").
- **Symlinks:** not followed by default (`followSymlinks: false`); if enabled, resolved targets must remain inside the vault root or are skipped and logged.
- **Encoding:** UTF-8 read/write; BOM preserved if present; non-UTF-8 files open read-only with a banner. Line endings preserved per file (detect on load; default LF).
- **Limits:** files > 20 MB are not indexed and open read-only with a warning; vaults > 50k files enable "lazy explorer" mode (directory contents fetched on expand).

## 5. File Explorer and Note Management

| Operation | Behavior |
|---|---|
| Create note | `Cmd/Ctrl+N` → new `.md` in current folder (`Untitled.md`, deduped `Untitled 2.md`), inline rename focused; "New HTML note" creates a minimal HTML5 skeleton |
| Open | Single click opens in current tab (preview tab pattern), double click pins; middle click new tab |
| Edit/Save | Autosave after 1 s idle and on blur/tab switch (configurable); `Cmd/Ctrl+S` forces save; dirty indicator on tab |
| Save As | Command palette action; native save dialog constrained to vault (paths outside vault rejected with explanation) |
| Rename/Move | Inline rename (F2) and drag/drop between folders; on `.md`/`.html` rename, offer to update wikilinks and relative links in referencing notes (uses link index); move is `rename(2)` when same volume, copy+verify+delete otherwise |
| Delete | Moves to OS trash via Tauri `trash` plugin behavior (fallback: `<appdata>/trash/<vaultid>/` with restore UI); confirm dialog lists backlink count |
| Create folder | Explorer context menu; nested creation allowed |
| External change detection | Watcher events reconciled against open buffers: if buffer clean → reload; if dirty → conflict banner: "Keep mine / Load theirs / Compare" (merge view) |
| Unsaved changes | Dirty buffers persisted every 5 s to `<appdata>/drafts/<vaultid>/<hash>.json`; restored on next launch with a "Recovered unsaved changes" banner |
| Restore state | Open tabs, active tab, sidebar widths, scroll positions in `<appdata>/state/<vaultid>.json`; missing files are silently dropped at restore |

## 6. Markdown Editing and Preview

- **Editor:** CodeMirror 6 with `lang-markdown`, syntax highlighting, line wrapping, bracket/pair autocompletion, `[[` wikilink autocomplete backed by `index_suggest_notes`, `#tag` autocomplete, drag/drop image → copies asset into `attachments/` (configurable) and inserts `![](...)`, task-list toggle, heading fold.
- **Modes:** Source, Preview (browser-style), Split (side-by-side, scroll-synced via heading anchors). Default per extension configurable; Markdown defaults to Split, HTML to Source + Preview toggle.
- **Renderer:** Rust `comrak` with options: GFM tables, strikethrough, task lists, autolinks, footnotes, front matter (YAML, parsed with `serde_yaml` for `title`, `tags`, `aliases`), wikilinks `[[Note]]`, `[[Note|Alias]]`, `[[Note#Heading]]`. Output passed through `ammonia` (allowlist: standard block/inline tags, `img`, `table`, `code`, `pre`, `input[type=checkbox][disabled]`, `a[href]` with `nbpreview:`/`https:`/`http:`/`mailto:` schemes; all `on*` and `style` attributes stripped; raw HTML blocks in Markdown are sanitized, not executed).
- **Code blocks:** syntax highlighting in Rust via `syntect` (class-based output), themed by the preview base stylesheet.
- **Link resolution:** wikilinks resolve by (1) exact vault-relative path, (2) unique basename match, (3) alias from front matter; ambiguous → first match plus a "disambiguate" tooltip; unresolved → rendered with `data-nb-unresolved` and clicking offers to create the note.
- **Images/assets:** relative URLs resolve via `<base>` to the note's folder under the `nbpreview` origin; the protocol handler serves only files inside the vault.
- **Preview shim:** a NoteBrowse-owned script injected into Markdown previews (content is sanitized so the shim is the only script) to post `nb:link-click`, `nb:scroll`, `nb:checkbox-toggle` (line-based task toggle applied through `note_toggle_task`).
- **Future:** Mermaid/math via opt-in preview processors (§12), live WYSIWYG-ish Markdown.

## 7. HTML Editing and Browser Preview

### 7.1 Rendering mechanism

- Editing: CodeMirror `lang-html` (with embedded CSS/JS highlighting), Emmet-style abbreviation expansion post-MVP.
- Preview: the note is loaded in the **Preview iframe** at `nbpreview://localhost/<vaultId>/<rel/path.html>` (Windows: `http://nbpreview.localhost/<vaultId>/<rel/path.html>`, produced by Tauri's URL helper). A **webview** (separate Tauri webview) was considered and rejected for MVP: a second webview cannot be composed inside the React layout on all platforms, cannot be styled/animated with the UI, and gets no additional isolation over an opaque-origin sandboxed iframe served from a distinct scheme. Revisit only if webview-level isolation becomes necessary (ADR-4).
- **Draft previews:** `preview_set_draft(vaultId, path, content)` stores the unsaved buffer; the handler prefers drafts over disk so preview reflects unsaved edits (debounced 300 ms; manual refresh also available).

### 7.2 Protocol handler (`nbpreview`)

Registered via `tauri::Builder::register_asynchronous_uri_scheme_protocol`. Per request:

1. Parse `<vaultId>/<path>`; resolve against the vault root; canonicalize; reject if outside root, ignored, or a disallowed symlink → `403`.
2. Dispatch by extension:
   - `.md` → render (comrak → ammonia) → wrap in preview document template (`<!doctype html>`, `<base>`, base stylesheet, folder CSS links, shim) → `text/html`.
   - `.html`/`.htm` → stream through `lol_html` rewriter: inject `<base href>` if absent; inject `<link rel="stylesheet" href="/__nb/style/<folderHash>.css">` (folder cascade, §8) as the *first* stylesheet unless the file declares `<meta name="notebrowse-styles" content="off">`; rewrite external `<a href="http(s)://...">` to `href="/__nb/external?u=<urlencoded>"`; remove `<meta http-equiv="Content-Security-Policy">` from user content (the handler's header is authoritative); strip `<base>` pointing outside the vault.
   - Other files → static bytes with mime from extension; `Cache-Control: no-cache`.
   - `/__nb/style/<hash>.css` → compiled folder stylesheet (§8). `/__nb/external?u=` → `204` and emits `preview:external-link` event to the app, which shows an "Open in browser?" toast (allowlist "always for this domain" stored in app data). `/__nb/shim.js` → shim.
3. Attach headers: `Content-Security-Policy` per trust level (below), `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`.

### 7.3 Trust levels and policy

| Trust level | Sandbox attributes | CSP served with `.html` | Default |
|---|---|---|---|
| **Static** | `sandbox=""` (no scripts, no forms, no popups, no top nav) | `default-src 'none'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; font-src 'self' data:; media-src 'self'; frame-src 'none'` | Yes, for every vault and file |
| **Scripts** | `sandbox="allow-scripts allow-forms allow-modals"` | Static + `script-src 'self' 'unsafe-inline'`; `connect-src 'none'` | Off; enabled per vault ("Trust this vault to run scripts") or per folder/file |
| **Scripts + Network** | as Scripts | `connect-src https:` (optionally domain allowlist); `img-src`, `script-src`, `style-src`, `font-src` add `https:` | Off; explicit per vault, with warning that notes can exfiltrate data |

Always denied regardless of level: `allow-same-origin`, `allow-popups`, `allow-top-navigation*`, `allow-downloads`, `allow-pointer-lock`, `allow-presentation`. Permissions Policy on the iframe: `allow="clipboard-write 'none'; camera 'none'; microphone 'none'; geolocation 'none'; fullscreen 'none'"` (clipboard write can be user-enabled per vault since some notes want copy buttons). The parent document's CSP: `default-src 'self'; frame-src nbpreview: http://nbpreview.localhost; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' asset: data:; connect-src 'self' ipc: http://ipc.localhost` — so the iframe can never navigate itself to an arbitrary external site (the parent's `frame-src` governs the child's navigations).

Trust decisions are stored in app data, never in the vault. Trust UI: shield icon in the preview toolbar (Static / Scripts / Scripts+Network), "trust for: this file / this folder / this vault", and a one-click revoke. Trust prompts appear only when a note contains `<script>` or event handlers and is opened in preview (detected by the rewriter, reported via header `X-NB-Has-Script: 1`).

### 7.4 Navigation and behaviors

- **In-vault links** (`.html`, `.md`, assets): permitted inside the iframe; the host listens to iframe `load` and reads the current path via shim postMessage (Scripts mode) or via the handler emitting `preview:navigated` (both modes) to update tab title, breadcrumb, and back/forward stack (browser-style toolbar: back, forward, reload, path, open-source toggle).
- **External links:** never load in the iframe (blocked by `frame-src` and rewritten anyway); routed to system browser after confirmation via Tauri `opener` plugin with scheme allowlist `http`, `https`, `mailto`.
- **Popups/downloads/top-navigation:** blocked by sandbox. `window.open` returns null.
- **Forms:** allowed in Scripts mode; submission targets must be in-vault or are blocked by `frame-src`/`form-action 'self'`.
- **Network:** blocked unless Scripts+Network; blocked requests are visible in a "Preview console" panel (the shim forwards `console.*` and `error`/`unhandledrejection`, `securitypolicyviolation` events to the host).
- **Filesystem attempts:** impossible — no IPC bridge, no `file:` (`file:` not in any CSP source list, and the app's Tauri asset protocol scope excludes the preview).
- **Cross-origin:** opaque origin means `localStorage`, `indexedDB`, cookies are unavailable/ephemeral; documented as a limitation of note scripts.
- **Malicious HTML:** cannot reach the app DOM, Tauri IPC, disk, or network (unless network trust granted); cannot navigate the app; cannot open windows. Residual risk: CPU-heavy scripts — a "Stop scripts" button reloads the iframe in Static mode; a watchdog reloads if the shim heartbeat stops for 10 s in Scripts mode.
- **Refresh:** automatic on save/draft change (debounced) with scroll position restoration; manual reload button; "hard reload" clears the Tailwind cache for that folder.
- **Errors:** handler errors render a NoteBrowse-styled error page inside the iframe (`404 not in vault`, `403 outside vault`, `Non-UTF-8`), plus the console panel.

## 8. Folder-Level CSS and TailwindCSS

### 8.1 Conventions

| File | Meaning |
|---|---|
| `_note.css` | Plain CSS applied to rendered notes in this folder and all descendants |
| `_note.tailwind.css` | Tailwind v4 entry stylesheet (CSS-first: `@import "tailwindcss"; @theme { ... } @layer ...`). Nearest ancestor wins (Tailwind entries are **not** concatenated because two Tailwind bases conflict) |
| `_note.css` first-line directive `/* @nb-inherit: none */` | Stops inheritance of ancestor `_note.css` files (Tailwind entry lookup is unaffected) |
| `<meta name="notebrowse-styles" content="off">` in an HTML note | Opt this HTML file out of folder styles entirely |
| `notebrowse-styles: off` in Markdown front matter | Same for Markdown |

Leading underscore keeps the files sorted first and visibly "special"; they are never treated as notes, are excluded from search results by default, and are indexed as style files for the explorer.

### 8.2 Cascade and scope

For a note at `a/b/c/note.md`, the effective stylesheet is built in order: preview base stylesheet (NoteBrowse-provided, `data-nb-base`) → compiled Tailwind output of the nearest `_note.tailwind.css` (search `a/b/c`, `a/b`, `a`, root) → `_note.css` of root, `a`, `a/b`, `a/b/c` (root first, so descendants override by source order; stop at the nearest `@nb-inherit: none`). Result is served as one `/__nb/style/<hash>.css` where `hash` = hash of the folder chain file contents + the note's Tailwind candidate set. All of this is injected **only** into the preview iframe document; the app webview never loads user CSS. The iframe cannot style the parent (different browsing context). This is the entire isolation mechanism — simple and testable (NB-034).

### 8.3 Tailwind compilation

- Runs in a dedicated Web Worker in the app webview using the `tailwindcss` v4 JS core: `compile(css, { base, loadStylesheet })` then `build(candidates)`. Candidates are extracted from the rendered note's HTML (class attributes) by the Rust rewriter and passed as part of `style_compile_request`. The worker returns CSS to Rust (`style_put_compiled`) which caches it in `<cache>/<vaultid>/tw/<hash>.css` and serves it.
- `@import` inside `_note.tailwind.css` may reference only files within the vault; resolution goes through `loadStylesheet` → `vault_read_text` (policy-checked). `@plugin`/`@config` JS files are **not supported** (would execute user JS in the app context) — rejected with a clear diagnostic.
- Cache invalidation: any change to files in the folder chain or the note's class set. Compile latency target < 150 ms warm.
- **Validation task (NB-030):** confirm `tailwindcss` core compiles in a worker without Node polyfills; if it does not, switch to the Tailwind standalone CLI as a Tauri sidecar with identical inputs/outputs (the interface `StyleCompiler` is fixed so the swap is local).

### 8.4 Errors and hot reload

- Invalid CSS: served as-is (browsers skip bad rules) plus a diagnostic parsed by `lightningcss` in Rust shown in a "Styles" status chip on the preview toolbar (file, line, message). Never blocks preview.
- Invalid Tailwind entry: compile error → fall back to previous good compiled output (if any) or none; diagnostic in the chip; the offending file gets a gutter marker when open.
- Hot reload: watcher event on any `_note.*` file → invalidate hash → refresh open previews under that folder (CSS-only swap via shim when possible, else reload).
- Security: user CSS runs only inside the sandboxed iframe; `url()` loads are bound by the iframe CSP (`'self'`/`data:` only unless network trust). CSS cannot exfiltrate without network trust.

## 9. Knowledge Features by Phase

| Feature | MVP | Post-MVP | Future |
|---|---|---|---|
| Internal wikilinks, relative links | Yes | | |
| Backlinks panel | Yes | Unlinked mentions | |
| Filename quick open (`Cmd/Ctrl+P`) | Yes | | |
| Full-text search with highlights | Yes | Regex, path filters, saved searches | |
| Tags (`#tag`, front matter) | Yes (index + filter) | Tag pane, nested tags | |
| Recent notes | Yes | | |
| Command palette (`Cmd/Ctrl+Shift+P`) | Yes | | |
| Tabs | Yes | Tab groups | |
| Split panes | Editor/preview split only | Arbitrary panes | |
| Outline | | Yes | |
| Favorites/bookmarks | | Yes | |
| File history/recovery (snapshots) | Basic snapshot on agent apply and every save (ring buffer) | Timeline UI | |
| Templates | | Yes | |
| Graph view | | | Yes |
| Plugins | | | Yes (§12) |
| Daily notes, canvas, publish | | | Maybe |

## 10. Integrated Agentic AI

### 10.1 UX

- **Agent panel** (right sidebar, toggle `Cmd/Ctrl+L`): session list, active session transcript, composer with context chips, provider/model picker, permission mode selector, "Stop" button, token/cost readout when the provider reports usage.
- **Context chips:** Current note (default on), Selection (auto-added when text selected), `@file`, `@folder`, `@vault` (retrieval-based, not whole dump), `@search "query"`. Each chip shows approximate tokens.
- **Tool activity:** inline collapsible blocks per tool call (name, args summary, status, duration, result preview). File edits render as diffs with Apply / Reject / Apply all / Edit in merge view.
- **Permission prompts:** modal-free inline cards ("Agent wants to edit `Ideas/Plan.md`") with Allow once / Allow for session / Allow folder / Deny; keyboard accessible.
- **Undo:** every applied change set becomes one undo entry ("Undo agent change set #12") restoring snapshots; also available from file history.
- **Status:** streaming indicator, "waiting for permission", "cancelled", error card with retry and provider error text.
- **Settings → AI:** providers (add key → stored in keychain, "Test connection"), default model, permission mode default, shell tool toggle (off), network domain allowlist for tools.

### 10.2 Architecture

```mermaid
sequenceDiagram
  participant U as User
  participant P as Agent Panel
  participant S as Session Runner TS
  participant A as Provider Adapter TS
  participant G as net_request_stream Rust
  participant T as Tool Executor TS
  participant PE as Policy Engine Rust
  participant V as Vault Commands Rust
  U->>P: prompt + context chips
  P->>S: run(session, message)
  S->>A: toProviderRequest(messages, toolSchemas)
  A->>G: request with secret placeholder
  G-->>A: SSE chunks via Channel
  A-->>S: normalized StreamEvents
  S->>T: tool_call(name,args)
  T->>PE: authorize(tool, path, mode)
  PE-->>T: allow / ask / deny
  T->>V: vault_read / index_search / propose_edit
  V-->>T: result or ChangeSet
  T-->>S: tool_result
  S-->>P: stream text, diffs
  U->>P: Apply change set
  P->>V: vault_apply_change_set (snapshot + atomic write)
```

- **`packages/agent-core`** (TS, no React): `ProviderAdapter` interface, `Session`, `SessionRunner` (agent loop with max steps, cancellation via `AbortController` + `net_cancel`), `ToolRegistry`, `ContextBuilder`, `ChangeSet` model, cost estimator. Fully unit-testable with mocked commands.
- **Provider adapters (MVP):** `AnthropicMessagesAdapter` (Messages API, streaming, tool use), `OpenAICompatibleAdapter` (Chat Completions with tools; configurable `baseUrl` covers OpenAI, Ollama, LM Studio, OpenRouter, Azure-compatible endpoints). **Post-MVP:** `GeminiAdapter` (Generative Language API function calling), OpenAI Responses API variant, MCP-client-exposed tools. Adapters translate to a shared `StreamEvent` union (`text_delta`, `tool_call_start`, `tool_call_delta`, `tool_call_end`, `usage`, `done`, `error`); a `never`-checked exhaustive switch is used wherever events are consumed. Capability flags (`supportsTools`, `supportsStreaming`, `supportsSystemPrompt`, `reportsUsage`, `maxContextTokens?`) drive UI, not assumptions.
- **Provider gateway (Rust):** `net_request_stream({ providerId, url, method, headers, body })`. Rust: verifies `url.host` is in the provider's allowlist (built-in for known providers; user-set base URLs are pinned at configuration time), substitutes `{{secret:<providerId>}}` header values from the keychain, streams bytes via Tauri Channel, supports cancel. No secret ever enters the webview. Webview CSP `connect-src` therefore stays closed to the internet.
- **Tools (MVP set):** `read_note`, `list_folder`, `search_vault` (FTS + filename), `get_links`/`get_backlinks`, `get_open_note_context` (path, mode, selection with line ranges), `propose_create_file`, `propose_edit_file` (full replacement or unified diff hunks; validated to apply cleanly), `propose_rename`, `propose_create_folder`, `review_markdown`/`review_html` (return parse diagnostics from comrak/lol_html/lightningcss), `get_folder_styles`. **Post-MVP:** `apply_change_set` (auto-apply mode), `run_shell` (explicitly enabled; runs in vault cwd, args logged, output truncated), MCP-client tools. Tool JSON schemas live in `packages/agent-core/src/tools/schemas/` and are reused verbatim by the MCP server.
- **Permission modes** (enforced in Rust `PolicyEngine`, mirrored in UI): `read_only` → propose_* return the diff but the Apply button is disabled with explanation; `ask_before_edits` (default) → each Apply requires a click; `approved_folders` → applies auto-run inside allowlisted folders, ask elsewhere; `full_vault` → auto-apply anywhere within the vault; `shell` → separate boolean, per-session, never persisted as default. All modes: paths must be inside the vault; `.notebrowse/` and `_note.tailwind.css` edits always ask (styling can hide content; workspace config affects behavior). Anything the agent writes is text; binary writes are refused.
- **Prompt-injection defense:** note content is wrapped as `<document source="path">…</document>` user-role data, never as system instructions; the system prompt states that document content is untrusted. Tool authorization is decided solely by the Rust policy engine from user settings — text produced by the model cannot change mode, and tool calls asking for "elevated" permission are rejected with a fixed message. Every tool call and applied change set is written to an audit log (`<appdata>/logs/agent-audit.jsonl`).
- **Retrieval:** `@vault` uses FTS5 BM25 top-k chunks (chunk = heading section, max ~800 tokens) rather than embeddings for MVP; embedding-based retrieval is a future `Retriever` implementation behind the same interface.
- **Local/remote:** local providers via OpenAI-compatible adapter with `http://localhost` base URL (allowed hosts `localhost`, `127.0.0.1`).
- **Sessions:** persisted in `<appdata>/sessions/<vaultid>/<sessionId>.json` (messages, tool calls, change set ids); never in the vault by default (opt-in export to `.notebrowse/sessions/`).

## 11. External Agent Integration

1. **Plain filesystem (zero integration):** any agent can already edit vault files. NoteBrowse's watcher picks up changes, reindexes, reloads clean buffers, and raises conflicts for dirty ones. `docs/vault-format.md` documents conventions so agents can be instructed with a single link.
2. **`AGENTS.md` / vault instructions:** on vault init, NoteBrowse offers to create `<vault>/AGENTS.md` describing the conventions (wikilinks, `_note.css`, front matter, `.notebrowse/` do-not-edit). Many CLI agents read such files; it costs nothing when they do not.
3. **MCP server `notebrowse-mcp`** (Rust binary in `crates/nb-mcp`, shipped alongside the app and installable standalone): stdio transport; `--vault <path>` argument; tools mirror the internal set (`search_vault`, `read_note`, `list_folder`, `get_backlinks`, `get_links`, `resolve_wikilink`, `render_preview_html`, `get_folder_styles`, `lint_note`, `write_note`, `rename_note`, `create_folder`) with the same JSON schemas; resources: `notebrowse://vault/<path>` for notes; prompts: `summarize_note`, `review_styles`. Write tools respect a `--mode read-only|write` flag (default read-only) and an ignore/allowlist file `.notebrowse/mcp-policy.json`. Writes go through the same `nb-core` atomic-write + snapshot code and are visible to the running app via the watcher. Example client configs for Claude Code (`claude mcp add`), Codex CLI, Gemini CLI, and generic `mcpServers` JSON are provided in `docs/ai-integration.md`; specific client flags must be checked against each tool's current docs at implementation time (not assumed).
4. **Live context handoff (post-MVP):** while the app runs, `notebrowse-mcp` can connect to a local Unix socket / named pipe (`<appdata>/run/<vaultid>.sock`) to expose `get_open_note_context` (active note, selection) and to push `propose_change_set` into the app's review UI instead of writing directly. Authentication: per-launch random token written to a 0600 file in app data; the MCP server reads it from disk (same user), so remote processes cannot connect.
5. **Deep links (post-MVP):** `notebrowse://open?vault=<id>&path=<rel>&line=<n>` via Tauri deep-link plugin; paths validated exactly like commands.
6. **CLI (post-MVP):** `notebrowse-cli` subcommands `search`, `render`, `lint`, `index` on top of `nb-core` for scripts and agents that prefer shells.
7. **Capability discovery:** MCP `tools/list` and `resources/list`; a `notebrowse-mcp --describe` JSON output; `AGENTS.md` for prose.
8. **Auditing:** MCP writes append to `<appdata>/logs/mcp-audit.jsonl` (tool, path, bytes, timestamp, client name from `initialize`).

## 12. Extensibility Points (internal, stable interfaces)

| Extension point | Interface (location) | MVP implementations |
|---|---|---|
| Note types | `NoteTypeHandler` (Rust `nb-core::notes`): `extensions()`, `render()`, `extract_text()`, `extract_links()` | Markdown, HTML |
| Preview processors | Ordered `PreviewProcessor` (Rust) on rendered HTML | base template, folder styles, link rewriter |
| Style compilers | `StyleCompiler` (TS) | Tailwind worker |
| AI providers | `ProviderAdapter` (TS) | Anthropic, OpenAI-compatible |
| Agent tools | `AgentTool<TArgs,TResult>` + JSON schema (TS), shared with MCP | §10 set |
| Commands | `CommandRegistry` (TS): id, title, keybinding, `when`, run | all palette actions |
| Themes | CSS variable sets in `apps/desktop/src/styles/themes/*.css` | Light, Dark, High-contrast |
| Exporters/Importers | `Exporter`/`Importer` (TS + Rust helpers) | Export note to standalone HTML (MVP), import folder of `.md` (trivial) |
| Plugins | Deferred; the above registries are designed so a future sandboxed plugin host can register into them | — |

## 13. Data Integrity

- **Atomic writes:** write to `<dir>/.<name>.<rand>.tmp`, `fsync`, `rename` over target (Windows: `ReplaceFileW` semantics via `std::fs::rename` fallback with retry on `ERROR_SHARING_VIOLATION`), preserve file mode. Never truncate in place.
- **Snapshots:** before every agent apply and on each save (debounced per file, keep last 25 per file, 7-day retention, max 200 MB per vault) under `<appdata>/history/<vaultid>/`.
- **Crash recovery:** drafts (§5) + snapshots; on startup, check `.tmp` leftovers and remove them.
- **Concurrency:** per-vault write lock in Rust; buffer versioning (`mtime + size + content hash` read at load) → `note_write` fails with `Conflict` if disk changed since load unless `force`.
- **Watcher races:** debounce 250 ms; self-writes registered in a "recently written" set (path + hash) so echo events are ignored; renames reconciled by `notify` rename-pairing with fallback to delete+create.
- **Paths:** all vault-relative paths normalized to forward slashes, NFC-normalized on macOS for comparison, case-insensitivity respected on Windows/macOS default volumes (index stores a case-folded key + original). Reject `..` segments, absolute paths, drive letters, UNC prefixes, NUL bytes, reserved Windows names (`CON`, `NUL`, …), trailing spaces/dots on Windows. After joining, `canonicalize()` both root and target and require prefix match.
- **Symlinks:** see §4; `nbpreview` handler applies the same check.
- **Permissions:** read-only vaults open in read-only mode with a banner; `EACCES` errors surface as toasts, never silent.
- **Binary assets:** never loaded into the editor; served by preview; not indexed beyond filename.

## 14. Security and Privacy Summary

| Threat | Control |
|---|---|
| Arbitrary HTML/JS in notes | Opaque-origin sandboxed iframe, separate scheme, strict CSP per trust level, parent `frame-src`, default Static mode |
| XSS in Markdown | Rust-side `ammonia` allowlist; preview shim is the only script; app UI never `innerHTML`s vault content |
| iframe → app escalation | No `allow-same-origin`; no IPC in non-app origins (tested); postMessage schema/origin validation |
| Path traversal / symlink | Canonicalize + prefix check in one `VaultPath` type used by all commands, protocol, MCP |
| Shell | Disabled by default; explicit per-session enable; command + args logged; cwd = vault |
| Agent tool misuse | Rust policy engine; proposals not writes; audit log; write refusals for binaries and outside vault |
| Prompt injection | Untrusted-document framing; permissions not model-controllable; visible tool cards |
| Secrets | OS keychain via Rust; placeholders in requests; redaction filter in logs |
| Network | Webview `connect-src` closed; egress only via Rust gateway with host allowlist; preview network off by default |
| Logs/telemetry | No telemetry in v1; logs local (`tracing` + rolling files), secrets redacted, content excerpts truncated |
| Dependencies | `cargo audit`/`cargo deny` and `pnpm audit` in CI; lockfiles committed; Dependabot |
| Plugins | Not in v1 |
| Tauri capabilities | `capabilities/main.json` enumerates only app commands; `fs`/`shell` plugins not exposed to the webview; `withGlobalTauri: false` |

## 15. UI/UX Plan

- **Layout:** left activity strip (Files, Search, Tags, Agent toggle) + collapsible left sidebar (explorer/search/backlinks), center tab bar + editor/preview area, right agent panel (collapsible), bottom status bar (vault name, index status, trust shield, word count, cursor position, styles chip). All panes resizable (`react-resizable-panels`), widths persisted.
- **Preview toolbar:** back/forward/reload, breadcrumb path, mode segmented control (Source / Split / Preview), trust shield, open-in-browser, styles chip, console toggle. In Preview mode the toolbar collapses to a slim bar so notes read like web pages.
- **Visual tone:** rounded surfaces, generous spacing, a warm neutral palette with one accent, system font stack (Inter optional), subtle motion (150 ms). Not a monospace-everywhere IDE look; the code editor uses a monospace font only within the editor.
- **Themes:** Light, Dark, follows system; high-contrast variant; CSS variables in `styles/themes/`.
- **Onboarding:** first-launch screen — "Create a new vault" (pick folder, optional sample notes demonstrating Markdown, HTML, and folder styling) / "Open existing folder" / recent vaults. Sample vault includes `Web Notes/_note.tailwind.css` to show off dramatic styling safely.
- **Empty states:** no vault, empty folder, no search results, no backlinks, no agent provider configured (with "Add provider" CTA).
- **Errors/loading:** toasts (non-blocking), inline banners (conflicts, read-only), skeletons for explorer/index, progress in status bar.
- **Keyboard shortcuts (defaults):** New note `Cmd/Ctrl+N`, Quick open `Cmd/Ctrl+P`, Command palette `Cmd/Ctrl+Shift+P`, Search `Cmd/Ctrl+Shift+F`, Toggle preview `Cmd/Ctrl+E`, Toggle split `Cmd/Ctrl+\`, Toggle sidebar `Cmd/Ctrl+B`, Toggle agent `Cmd/Ctrl+L`, Save `Cmd/Ctrl+S`, Close tab `Cmd/Ctrl+W`, Next/prev tab `Ctrl+Tab`/`Ctrl+Shift+Tab`, Rename `F2`, Follow link `Cmd/Ctrl+Enter`, Back/Forward `Cmd/Ctrl+[`/`]`. All remappable in settings (`keybindings.json` in app data).
- **Accessibility:** Radix primitives, focus rings, `aria-live` for agent streaming and status, reduced-motion support, minimum 4.5:1 contrast, full keyboard navigation of explorer (roving tabindex), screen-reader labels on icon buttons, preview iframe `title`.
- **Responsiveness:** minimum window 900×600; below 1100 px sidebars auto-collapse into overlays.

## 16. Search and Indexing

- **Schema (`index.sqlite`):** `files(id, path, path_ci, ext, size, mtime, hash, title, kind)`, `content_fts` (FTS5, external content, `porter unicode61`, columns `title`, `body`, `path`), `links(src_file, target_raw, target_file NULL, kind wiki|md|html, line)`, `tags(file_id, tag)`, `headings(file_id, level, text, line)`, `frontmatter(file_id, json)`, `style_files(path, kind css|tailwind, diagnostics json)`, `meta(key, value)` with `schema_version`.
- **Extraction:** Markdown → comrak AST text, headings, wikilinks/md links, tags (`#tag` outside code), front matter. HTML → `lol_html`/`scraper` text extraction: `<title>`, `h1–h6`, visible text (skip `script`, `style`, `noscript`), `<a href>` in-vault links, `<meta name="tags">`. CSS → diagnostics only.
- **Incremental:** initial scan uses `mtime+size` vs index; content hash confirms; changes from the watcher enqueue per-path work on a dedicated indexer thread with coalescing; progress events every 200 ms; UI usable during indexing (results marked "partial").
- **Queries:** quick open = trigram-ish fuzzy match on `path`/`title` in Rust (`nucleo` or `fuzzy-matcher`) over an in-memory file list; full-text = FTS5 `bm25()` with `snippet()` highlights, filters `path:`, `tag:`, `ext:`; backlinks = `links.target_file = ?`; unresolved links list.
- **Large vaults:** batched transactions (500 files), WAL mode, `PRAGMA synchronous=NORMAL`; target 10k files in < 20 s cold.
- **Corruption:** unreadable files recorded with `kind='error'` and shown in a diagnostics view; corrupt DB (integrity check on open) → rebuild automatically.

## 17. Repository Structure

```
NoteBrowse/
├── .editorconfig
├── .gitattributes                 # text=auto eol=lf; binaries marked
├── .gitignore
├── .github/
│   ├── workflows/ci.yml           # lint, typecheck, test (TS+Rust), build matrix
│   ├── workflows/release.yml      # tauri-action on tag v*
│   └── dependabot.yml
├── .env.example                   # NB_LOG=info, VITE_DEVTOOLS=1 (no secrets)
├── .husky/pre-commit              # lint-staged: prettier, eslint, cargo fmt --check
├── LICENSE
├── README.md
├── PLAN.md
├── package.json                   # pnpm workspace root scripts
├── pnpm-workspace.yaml
├── Cargo.toml                     # [workspace] members = crates/*, apps/desktop/src-tauri
├── rust-toolchain.toml
├── tsconfig.base.json
├── eslint.config.js
├── prettier.config.js
├── deny.toml                      # cargo-deny licenses/advisories
├── docs/
│   ├── architecture.md
│   ├── security-model.md
│   ├── vault-format.md
│   ├── ai-integration.md
│   ├── development.md
│   ├── keyboard-shortcuts.md
│   ├── troubleshooting.md
│   ├── adr/                       # 0001-tauri.md ... one file per ADR
│   └── CONTRIBUTING.md
├── crates/
│   ├── nb-core/                   # vault, paths, atomic IO, index, links, render, styles, policy
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── vault/{mod.rs,path.rs,io.rs,ignore.rs,watcher.rs,snapshots.rs}
│   │       ├── notes/{mod.rs,markdown.rs,html.rs,frontmatter.rs,links.rs}
│   │       ├── index/{mod.rs,schema.sql,writer.rs,query.rs,extract.rs}
│   │       ├── render/{mod.rs,markdown.rs,html_rewrite.rs,template.rs,sanitize.rs}
│   │       ├── styles/{mod.rs,cascade.rs,diagnostics.rs,cache.rs}
│   │       ├── policy/{mod.rs,modes.rs,audit.rs}
│   │       ├── changeset.rs       # ChangeSet model, diff apply/validate
│   │       └── types.rs           # #[derive(TS)] shared types
│   └── nb-mcp/                    # stdio MCP server binary
│       ├── Cargo.toml
│       └── src/{main.rs,server.rs,tools.rs,resources.rs,policy.rs}
├── packages/
│   ├── agent-core/                # TS, framework-free
│   │   ├── package.json
│   │   └── src/
│   │       ├── index.ts
│   │       ├── providers/{types.ts,anthropic.ts,openaiCompatible.ts,registry.ts}
│   │       ├── session/{session.ts,runner.ts,context.ts,cost.ts}
│   │       ├── tools/{registry.ts,types.ts,vaultTools.ts,schemas/*.json}
│   │       ├── permissions/{client.ts,types.ts}
│   │       └── changeset/{types.ts,format.ts}
│   ├── shared-types/              # generated by ts-rs (checked in), IPC contracts
│   └── preview-shim/              # tiny TS bundle injected into preview docs
├── apps/
│   └── desktop/
│       ├── package.json
│       ├── index.html
│       ├── vite.config.ts
│       ├── tailwind (app UI) via @tailwindcss/vite
│       ├── src/
│       │   ├── main.tsx
│       │   ├── app/{App.tsx,routes.tsx,layout/*}
│       │   ├── ipc/                # typed invoke wrappers per module
│       │   ├── stores/             # zustand slices: vault, tabs, editor, preview, agent, settings, ui
│       │   ├── features/
│       │   │   ├── explorer/
│       │   │   ├── editor/         # CodeMirror setup, extensions, wikilink autocomplete
│       │   │   ├── preview/        # PreviewHost, toolbar, trust shield, console, postMessage bridge
│       │   │   ├── search/
│       │   │   ├── backlinks/
│       │   │   ├── commandPalette/
│       │   │   ├── agent/          # panel, transcript, tool cards, diff review, permission cards
│       │   │   ├── styles/         # Tailwind worker host, StyleCompiler, diagnostics chip
│       │   │   ├── settings/
│       │   │   └── onboarding/
│       │   ├── workers/tailwind.worker.ts
│       │   ├── commands/           # CommandRegistry + default commands + keybindings
│       │   ├── styles/{app.css,themes/light.css,themes/dark.css,themes/hc.css}
│       │   └── test/               # test utils, tauri mocks
│       ├── e2e/                    # Playwright (mocked IPC) + wdio (tauri-driver) suites
│       └── src-tauri/
│           ├── Cargo.toml
│           ├── tauri.conf.json     # CSP, windows, bundle
│           ├── capabilities/main.json
│           ├── build.rs
│           ├── icons/
│           └── src/
│               ├── main.rs, lib.rs
│               ├── commands/{vault.rs,note.rs,index.rs,preview.rs,style.rs,agent.rs,secrets.rs,net.rs,app.rs}
│               ├── protocol/nbpreview.rs
│               ├── state.rs        # AppState: open vaults, drafts, locks
│               └── events.rs
└── scripts/
    ├── gen-types.sh               # cargo test --features ts-export → packages/shared-types
    ├── sample-vault/              # copied on "create sample vault"
    └── check-all.sh               # fmt, lint, typecheck, tests, build
```

## 18. Implementation Phases

Each phase ends with `pnpm check` (format, lint, typecheck, TS tests) and `cargo test --workspace` green, plus the phase's acceptance criteria.

### Phase 0 — Repository and toolchain scaffold
- **Objective:** empty repo → running Tauri window with CI.
- **Work:** pnpm + Cargo workspaces, Vite React TS app, Tauri 2 init, Tailwind for app UI, ESLint/Prettier/husky, `tauri.conf.json` CSP and `capabilities/main.json` (no plugins exposed), `ts-rs` pipeline, CI workflow (Ubuntu/macOS/Windows matrix: lint, typecheck, `cargo test`, `tauri build --debug` on Linux), docs skeleton, `.gitignore`, `.gitattributes`, `.editorconfig`, `.env.example`.
- **Tests:** smoke Vitest + `cargo test` placeholder; CI green.
- **Exit:** `pnpm tauri dev` opens a window showing "NoteBrowse"; CI passes on all three OSes.

### Phase 1 — Vault core, explorer, Markdown editor
- **Objective:** open a folder, browse it, edit and save Markdown safely.
- **Work:** `nb-core::vault` (`VaultPath`, ignore rules, listing, atomic write, read with version), commands `vault_open/list/read/write/create/rename/delete/mkdir`, watcher with debounced `vault:changed` events, explorer UI with context menus and drag/drop, tabs, CodeMirror Markdown editor, autosave, drafts, state restore, onboarding (create/open/recent).
- **Tests:** Rust: path traversal/symlink/Windows-name proptests, atomic write crash simulation (kill between tmp write and rename), rename conflict; TS: explorer component tests; Playwright mocked-IPC flow: create → edit → autosave → reopen.
- **Exit:** editing a note in NoteBrowse and in an external editor concurrently produces the conflict banner; no data loss in tests.

### Phase 2 — Preview infrastructure and Markdown preview
- **Objective:** browser-style preview pipeline for Markdown.
- **Work:** `nbpreview` protocol handler, `render::markdown` (comrak + ammonia + template), preview shim, `PreviewHost` with sandbox attributes and postMessage bridge, Source/Split/Preview modes, draft previews, wikilink resolution (temporary basename resolver until index), image assets, external link routing, preview error pages.
- **Tests:** ammonia snapshot tests for hostile Markdown (script, `javascript:` links, `onerror`); protocol handler path tests; Playwright sandbox harness (§20) confirming no parent access.
- **Exit:** Markdown with images and wikilinks renders; hostile Markdown renders inert.

### Phase 3 — HTML editing, HTML preview, trust levels
- **Work:** HTML editor mode, `lol_html` rewriter (base, style link, link rewrite, CSP meta removal, script detection), trust store in app data, trust shield UI, CSP per level, console panel, navigation stack, watchdog, "Stop scripts".
- **Tests:** NB-024 escape suite (§20); rewriter snapshots; trust persistence tests.
- **Exit:** an HTML note with JS runs only after trust; attempts to open popups, navigate top, fetch external, or reach IPC fail and are visible in the console panel.

### Phase 4 — Folder-level CSS and Tailwind
- **Work:** cascade resolver, `/__nb/style/<hash>.css`, Tailwind worker + `StyleCompiler`, candidate extraction, cache, diagnostics chip, hot reload, opt-outs, sample vault styles.
- **Tests:** cascade order unit tests, `@nb-inherit: none`, isolation test (user CSS with `html, body, * { display:none !important }` leaves app UI unaffected), Tailwind compile tests with fixtures, invalid CSS/Tailwind fallback tests.
- **Exit:** two sibling folders render the same Markdown dramatically differently; the app UI is untouched.

### Phase 5 — Index, search, links, palette
- **Work:** SQLite schema, extractors, incremental indexer thread, quick open, full-text search UI, backlinks panel, tags filter, recent notes, command palette + `CommandRegistry` + keybindings, rename-with-link-update, unresolved link creation.
- **Tests:** indexer incremental correctness (create/modify/rename/delete sequences), HTML text extraction, 10k-file synthetic vault benchmark, corrupt DB rebuild.
- **Exit:** search returns highlighted results < 100 ms on 5k notes; backlinks correct after renames.

### Phase 6 — Agent core, providers, tools, permissions, diff review
- **Work:** `packages/agent-core`, Anthropic and OpenAI-compatible adapters, Rust `net_request_stream` + keychain `secrets_*`, policy engine, tools, change sets + snapshots + undo, agent panel UI, context chips, permission cards, diff review with `@codemirror/merge`, sessions persistence, audit log, settings → AI.
- **Tests:** adapter tests against recorded fixtures (streaming SSE), mock provider for E2E, policy matrix tests (mode × tool × path), prompt-injection tests (document asks for full access → denied), change set apply/undo round trip, cancellation mid-stream.
- **Exit:** "Reformat this note's headings and add a summary" produces a reviewable diff; Apply writes atomically; Undo restores; read-only mode blocks Apply.

### Phase 7 — MCP server and external agent docs
- **Work:** `crates/nb-mcp` stdio server, tool parity with shared schemas, resources, policy flag, audit log, `AGENTS.md` generator, `docs/ai-integration.md` with example client configs.
- **Tests:** MCP conformance tests using an in-process client (initialize, tools/list, tools/call, resources/read); write-mode denial; changes made via MCP appear in the running app (watcher integration test on Linux CI).
- **Exit:** an external MCP client can search and read the sample vault and, in write mode, create a note that appears in the app.

### Phase 8 — Polish: settings, themes, accessibility, performance
- **Work:** settings UI, themes, keybinding editor, a11y audit fixes, empty/loading/error states, performance pass against §22 targets, lazy explorer for huge vaults, export note to standalone HTML.
- **Tests:** axe-core in Playwright, performance benchmarks in CI (non-blocking thresholds recorded), visual snapshots of key screens.
- **Exit:** all §23 acceptance criteria met except packaging.

### Phase 9 — Packaging, release, documentation
- **Work:** icons, `tauri build` on three OSes, `release.yml` via `tauri-action` producing dmg/msi+nsis/AppImage+deb (unsigned in v1, documented), `notebrowse-mcp` bundled as external binary, README and all docs finalized, troubleshooting.
- **Exit:** artifacts install and launch on each OS (macOS Gatekeeper caveat documented).

### Phase 10 — Git finalization (§25)

## 19. Task List

| ID | Phase | Task | Depends on |
|---|---|---|---|
| NB-001 | 0 | Init pnpm + Cargo workspaces, root scripts, `rust-toolchain.toml` | — |
| NB-002 | 0 | Scaffold `apps/desktop` (Vite+React+TS) and `src-tauri` (Tauri 2), window opens | NB-001 |
| NB-003 | 0 | Tauri security config: CSP, `capabilities/main.json`, `withGlobalTauri:false`, no fs/shell plugins in webview | NB-002 |
| NB-004 | 0 | Lint/format/typecheck: ESLint, Prettier, `cargo fmt/clippy`, husky + lint-staged | NB-001 |
| NB-005 | 0 | `ts-rs` type generation script and `packages/shared-types` | NB-002 |
| NB-006 | 0 | CI workflow matrix; `.gitignore`, `.gitattributes`, `.editorconfig`, `.env.example`, docs skeleton | NB-004 |
| NB-010 | 1 | `nb-core::vault::path::VaultPath` with normalization and traversal/symlink/Windows checks (+proptests) | NB-001 |
| NB-011 | 1 | Atomic write, versioned read, tmp cleanup, per-vault lock | NB-010 |
| NB-012 | 1 | Ignore rules + directory listing (eager and lazy) | NB-010 |
| NB-013 | 1 | Watcher with debouncing, self-write echo suppression, rename pairing; `vault:changed` event | NB-011 |
| NB-014 | 1 | Vault commands (`vault_*`) + typed TS wrappers | NB-011, NB-012, NB-005 |
| NB-015 | 1 | Explorer UI: tree, context menu, inline rename, drag/drop, trash | NB-014 |
| NB-016 | 1 | Tabs store + tab bar + state restore | NB-014 |
| NB-017 | 1 | CodeMirror Markdown editor, autosave, dirty state, drafts, conflict banner + merge view | NB-013, NB-016 |
| NB-018 | 1 | Onboarding: create/open vault, recent vaults, `.notebrowse/` init, sample vault | NB-014 |
| NB-020 | 2 | `nbpreview` protocol handler skeleton: path resolution, static files, error pages | NB-010 |
| NB-021 | 2 | Markdown render pipeline: comrak options, front matter, wikilinks, ammonia allowlist, syntect | NB-020 |
| NB-022 | 2 | Preview document template + `packages/preview-shim` build | NB-021 |
| NB-023 | 2 | `PreviewHost`: sandbox attrs, permissions policy, postMessage bridge with schema validation, modes, draft sync, external link toast | NB-022 |
| NB-024 | 2 | Sandbox escape test suite (Playwright harness + Linux tauri-driver) | NB-023 |
| NB-025 | 3 | HTML editor mode + new HTML note template | NB-017 |
| NB-026 | 3 | `lol_html` rewriter: base, style link, external-link rewrite, CSP meta strip, script detection header | NB-020 |
| NB-027 | 3 | Trust store (app data), trust shield UI, CSP per level, per file/folder/vault, revoke | NB-026, NB-023 |
| NB-028 | 3 | Preview console, navigation stack toolbar, watchdog, stop scripts | NB-027 |
| NB-030 | 4 | Validate Tailwind v4 core in Web Worker; implement `StyleCompiler` (or sidecar fallback) | NB-002 |
| NB-031 | 4 | Cascade resolver + `@nb-inherit` + opt-outs + `/__nb/style/<hash>.css` | NB-026 |
| NB-032 | 4 | Candidate extraction, compile request flow, cache, invalidation on watcher events | NB-030, NB-031, NB-013 |
| NB-033 | 4 | Diagnostics (`lightningcss`), styles chip, gutter markers, hot reload | NB-032 |
| NB-034 | 4 | CSS isolation and hostile-stylesheet tests | NB-031 |
| NB-040 | 5 | SQLite schema, migrations, integrity check/rebuild | NB-001 |
| NB-041 | 5 | Extractors: Markdown, HTML, tags, headings, links | NB-021, NB-040 |
| NB-042 | 5 | Incremental indexer thread + progress events + watcher integration | NB-041, NB-013 |
| NB-043 | 5 | Query API: fuzzy quick open, FTS with snippets/filters, backlinks, unresolved | NB-042 |
| NB-044 | 5 | Search UI, quick open, backlinks panel, tags filter, recent notes | NB-043 |
| NB-045 | 5 | `CommandRegistry`, command palette, keybindings, settings persistence | NB-016 |
| NB-046 | 5 | Rename with link rewriting; create-note-from-unresolved-link; wikilink autocomplete | NB-043, NB-017 |
| NB-050 | 6 | `agent-core` types: `ProviderAdapter`, `StreamEvent`, `AgentTool`, `ChangeSet` | NB-005 |
| NB-051 | 6 | Rust `secrets_*` (keyring) and `net_request_stream` gateway with host allowlist, cancel | NB-003 |
| NB-052 | 6 | Anthropic adapter (streaming + tool use) with fixture tests | NB-050, NB-051 |
| NB-053 | 6 | OpenAI-compatible adapter (configurable base URL) with fixture tests | NB-050, NB-051 |
| NB-054 | 6 | Policy engine (Rust) + `PermissionClient` (TS); mode matrix tests | NB-014 |
| NB-055 | 6 | Vault tools (read/list/search/links/context/propose_*/review_*) + JSON schemas | NB-043, NB-054 |
| NB-056 | 6 | Change sets: validate/apply atomically with snapshots; undo; audit log | NB-011, NB-055 |
| NB-057 | 6 | `SessionRunner` loop, cancellation, context builder, retrieval, cost display | NB-052, NB-053, NB-055 |
| NB-058 | 6 | Agent panel UI: transcript, tool cards, permission cards, diff review, sessions, settings → AI | NB-057, NB-056 |
| NB-059 | 6 | Prompt-injection and permission E2E tests with mock provider | NB-058 |
| NB-060 | 7 | `nb-mcp` binary: stdio server, tools/resources/prompts, policy flag, audit | NB-055, NB-056 |
| NB-061 | 7 | MCP conformance tests + app watcher integration test | NB-060 |
| NB-062 | 7 | `AGENTS.md` generator, `docs/ai-integration.md`, `docs/vault-format.md` | NB-060 |
| NB-070 | 8 | Settings UI, themes (light/dark/hc), keybinding editor | NB-045 |
| NB-071 | 8 | Accessibility pass (axe, keyboard nav, aria-live), empty/loading/error states | NB-070 |
| NB-072 | 8 | Performance pass vs §22, lazy explorer, benchmarks in CI | NB-042 |
| NB-073 | 8 | Export note to standalone HTML (inlines folder styles) | NB-031 |
| NB-080 | 9 | Icons, bundle config, `release.yml`, external binary bundling for `notebrowse-mcp` | NB-060 |
| NB-081 | 9 | README, architecture, security model, development, shortcuts, troubleshooting, ADRs | all |
| NB-090 | 10 | Git finalization checklist (§25) | all |

### Key task details

**NB-010 VaultPath.** Goal: one type through which every path enters the core. Notes: `VaultPath::new(root, user_input) -> Result<VaultPath, PathError>`; store vault-relative normalized string and absolute canonical path; provide `join`, `parent`, `ext`, `display`. Validation: proptests generating `..`, `%2e%2e`, `\`, NUL, `C:`, `\\?\`, reserved names, trailing dots; symlink fixtures pointing outside root. DoD: no other module calls `Path::join` on user input.

**NB-011 Atomic write.** Notes: temp in same directory, `fsync` file then directory (Unix), `rename`; Windows retry loop (5 × 20 ms) on sharing violations; return new `FileVersion { mtime, size, hash }`. Validation: test that simulates crash after temp write (file absent, target intact); concurrent writes serialize via lock. DoD: all writers in core use `write_atomic`.

**NB-023 PreviewHost.** Notes: iframe `sandbox` string derived from trust level via exhaustive switch; `allow` permissions policy; `referrerpolicy="no-referrer"`; message handler validates `event.source === iframe.contentWindow`, message shape via zod, ignores unknown; never uses `srcdoc`. DoD: unit tests for sandbox string per level; E2E harness passes NB-024.

**NB-024 Sandbox escape suite.** Test pages: `window.parent.document` access → SecurityError; `window.top.location = ...` → blocked; `window.open` → null; `fetch('https://example.com')` → CSP violation (Static/Scripts); `new Image().src = 'https://...'` → blocked; `<a target=_blank>` → no new window; `<a href="https://...">` → rewritten, host toast; `<form action="https://...">` → blocked; `__TAURI_INTERNALS__`/`__TAURI__` → undefined; `fetch('ipc://localhost/...')`/`http://ipc.localhost` → fails; `<script>` in Static → not executed; `<meta http-equiv=CSP>` from user → removed; `<a download>` → blocked; `<base href="file:///">` → stripped; navigation to `nbpreview://.../../../etc/passwd` → 403. Runs in Playwright against a Node test server emulating the handler for fast feedback, and in `tauri-driver` on Linux CI against the real protocol.

**NB-030 Tailwind validation.** Notes: spike in `apps/desktop/src/workers/tailwind.worker.ts`; input `{ entryCss, candidates, loadStylesheet }` → `{ css, diagnostics }`; measure compile time; confirm no `fs`/`path` requirements. If fails: sidecar `tailwindcss` standalone binary with `--input`/`--content` on a temp dir, same interface. DoD: decision recorded in `docs/adr/0006-tailwind-runtime.md`.

**NB-054 Policy engine.** Notes: `authorize(ctx: { vault, mode, tool, paths, session_grants }) -> Allow | Ask(reason) | Deny(reason)`; grants are session-scoped and folder-scoped; `.notebrowse/` and `_note.tailwind.css` force `Ask` in all modes; shell requires `session.shell_enabled`. Validation: table-driven tests covering every (mode, tool) pair; exhaustive `match` on mode enum. DoD: TS `PermissionClient` never decides; it only renders prompts and forwards user answers.

**NB-056 Change sets.** Notes: `ChangeSet { id, ops: [Create|Edit{hunks|full}|Rename|Mkdir], base_versions }`; `validate` re-reads files and checks versions and hunk applicability; `apply` snapshots each touched file, writes atomically in dependency order, returns results; failure midway → roll back from snapshots. Validation: property test random op sequences on temp vault; apply+undo == identity. DoD: agent UI Apply/Undo both use these commands.

**NB-060 nb-mcp.** Notes: `notebrowse-mcp --vault <path> [--mode read-only|write] [--policy <file>]`; reuse `nb-core` index (open existing `index.sqlite` read-only if present, otherwise build a temp index); tool schemas loaded from the same JSON as agent-core (embedded at build via `include_str!` copied by `scripts/gen-types.sh` check); log to stderr only (stdout is protocol). Validation: in-process client tests; schema parity test (agent-core schemas == embedded schemas). DoD: documented example configs.

## 20. Testing Strategy

| Layer | Tooling | High-risk cases |
|---|---|---|
| Rust unit | `cargo test`, `proptest`, `insta` | path traversal matrix; Unicode normalization collisions; case-insensitive duplicates; atomic write crash; ammonia hostile Markdown; lol_html rewrite of malformed HTML (unclosed tags, `<base>` injection, nested `<meta>` CSP); cascade order; policy matrix |
| Rust integration | temp vaults | watcher: external create/modify/rename/delete sequences and echo suppression; indexer incremental equivalence to full rebuild; DB corruption rebuild; snapshot retention; MCP client round trips |
| TS unit | Vitest | adapters against recorded SSE fixtures (Anthropic, OpenAI-compatible incl. Ollama-style), malformed chunks, mid-stream errors, cancellation; `SessionRunner` step limits; tool arg validation; sandbox attribute derivation; command registry conflicts |
| Component | RTL | explorer keyboard nav; conflict banner actions; diff review apply/reject; permission card outcomes; trust shield states |
| E2E (mocked IPC) | Playwright + `@tauri-apps/api/mocks` | onboarding → create → edit → preview → style → search → agent diff → apply → undo; prompt-injection scenario with mock provider whose reply demands `full_vault` |
| Security | Playwright harness + tauri-driver (Linux) | NB-024 suite; CSS isolation NB-034; secret never in webview (inspect network mock and DOM for key string) |
| Desktop runtime | `tauri-driver` on Linux/Windows CI; manual macOS checklist in `docs/development.md` | real protocol handler, real sandbox, window state restore, deep link (later) |
| Crash/recovery | Rust + E2E | kill during save → draft restored; tmp cleanup; corrupt `state.json` ignored gracefully |
| Cross-platform | CI matrix | path tests on Windows runner; WebKitGTK rendering smoke on Ubuntu; file name case tests on macOS |
| Performance | criterion (Rust) + Playwright timings | §22 targets, recorded as CI artifacts; regression fails only on >2x |

## 21. Developer Experience

- **Scripts (root `package.json`):** `dev` (`tauri dev`), `build`, `check` (format:check + lint + typecheck + test), `test`, `test:e2e`, `test:rust`, `gen:types`, `fmt`, `lint`, `typecheck`; `scripts/check-all.sh` runs everything including `cargo clippy -D warnings`, `cargo audit`, `cargo deny check`.
- **Config:** `.env.example` documents `NB_LOG` (tracing filter), `NB_DEVTOOLS`, `NB_CACHE_DIR` override; no secrets in env — keys live in keychain; a dev-only `NB_ALLOW_INSECURE_PROVIDER_HOSTS` for local mock servers (never in release builds via `cfg!(debug_assertions)`).
- **Logging:** `tracing` with `tracing-appender` rolling files in app data; frontend `console` forwarded to Rust logger in dev; secret redaction layer; log level chip in settings.
- **Debugging:** Tauri devtools in debug builds; `pnpm dev:web` runs UI against mocked IPC for fast iteration; `RUST_BACKTRACE=1`.
- **Git hooks:** pre-commit lint-staged (Prettier, ESLint, `cargo fmt --check` on staged Rust); commit-msg conventional commits (lightweight).

```bash
# Initialization (representative)
pnpm init && pnpm add -D typescript vite @vitejs/plugin-react eslint prettier vitest @playwright/test
pnpm create tauri-app@latest apps/desktop --template react-ts --manager pnpm   # or manual tauri init inside apps/desktop
cargo new --lib crates/nb-core && cargo new --bin crates/nb-mcp
# Development
pnpm install && pnpm --filter desktop tauri dev
# Quality
pnpm check && cargo fmt --all --check && cargo clippy --workspace -- -D warnings && cargo test --workspace
pnpm --filter desktop test:e2e
# Build
pnpm --filter desktop tauri build
```

## 22. Performance Targets (engineering goals, measured on a 2020-class laptop)

| Metric | Target |
|---|---|
| Cold start to interactive window | < 1.5 s |
| Open 5k-file vault (explorer usable) | < 1 s; full index of 5k notes (~50 MB) < 15 s cold, < 2 s warm |
| Quick open results | < 50 ms |
| Full-text search (5k notes) | < 100 ms |
| File switch (tab open, editor ready) | < 100 ms |
| Markdown preview refresh after keystroke | < 200 ms end to end |
| HTML preview reload | < 300 ms |
| Tailwind compile (warm) | < 150 ms |
| Agent UI | first token rendered < 100 ms after receipt; UI stays at 60 fps while streaming |
| Memory | idle < 250 MB with one vault; < 400 MB with 10 tabs and agent panel |
| Watcher event to UI reflection | < 500 ms |

## 23. Acceptance Criteria (initial release)

1. User can create or open a vault folder, and all notes remain plain `.md`/`.html` files editable by other tools.
2. Markdown notes support editing with Source/Split/Preview, wikilinks, images, tasks, code highlighting; hostile Markdown renders without executing scripts (NB-024 subset passes).
3. HTML notes can be edited as source and previewed; scripts do not run until the user grants trust; with trust, popups, top navigation, downloads, IPC access, and (without network trust) network requests are blocked and reported.
4. Folder `_note.css` and `_note.tailwind.css` restyle rendered notes with the documented cascade; a hostile stylesheet cannot alter the app UI; invalid styles never block preview and show diagnostics.
5. Quick open, full-text search with highlights, backlinks, tags, recent notes, command palette, and tabs work; rename updates links.
6. External edits are detected; dirty-buffer conflicts offer keep/load/compare; unsaved drafts are recovered after a forced quit.
7. At least Anthropic and one OpenAI-compatible provider work with keys stored in the OS keychain; keys are never present in webview memory or logs.
8. The agent can read/search the vault and propose diffs; Apply is atomic, snapshotted, and undoable; permission modes behave per §10; a note instructing the agent to escalate permissions does not change behavior.
9. `notebrowse-mcp` serves search/read tools over stdio to an MCP client and, in write mode, writes appear in the running app.
10. Light/dark themes, keyboard-only operation of core flows, and axe-core with no critical violations.
11. `tauri build` produces installable artifacts for macOS, Windows, and Linux from CI.
12. All CI checks (format, lint, typecheck, TS and Rust tests, Linux desktop smoke) pass on `main`.

## 24. Architecture Decision Records (summary)

| ID | Decision | Alternatives | Rationale | Consequences |
|---|---|---|---|---|
| ADR-1 | Tauri 2 desktop runtime | Electron; native | Default-deny IPC, Rust FS boundary, small bundles | Per-OS webview differences; Rust skill required |
| ADR-2 | Rendering pipeline in Rust (comrak + ammonia + lol_html) served via custom scheme | Render in TS and use `srcdoc` | Single pipeline for preview, MCP, export; sanitization before webview; real URLs make relative assets and navigation natural | Draft previews need `preview_set_draft`; outline extraction also from Rust |
| ADR-3 | Sandboxed iframe (opaque origin, distinct scheme) for preview | Separate Tauri webview; render in app DOM | Composable in layout, strong isolation via sandbox + CSP + parent `frame-src` | No `localStorage` for note scripts; must keep the shim the only trusted script |
| ADR-4 | Trust stored outside vault | Inside `.notebrowse/` | Vaults are portable and may be untrusted | Trust does not travel between machines |
| ADR-5 | `_note.css` / `_note.tailwind.css` convention, root-first concatenation, nearest Tailwind entry | Single `styles/` dir; JSON config | Discoverable, git-friendly, predictable overrides | Two Tailwind bases cannot combine |
| ADR-6 | Tailwind v4 core compiled in a Web Worker | Sidecar CLI; PostCSS at dev time only | No Node at runtime; fast; same-process | Must validate in NB-030; JS plugins unsupported |
| ADR-7 | SQLite FTS5 index | tantivy; in-memory JS index | One DB for FTS + graph + metadata; incremental | FTS5 tokenizer limits for CJK (add trigram tokenizer later) |
| ADR-8 | Agent core in TS, network + secrets + policy in Rust | Whole agent in Rust; whole agent in TS | Fast adapter iteration; secrets and enforcement stay privileged | Two languages share schemas via `ts-rs` and JSON |
| ADR-9 | Proposal-first edits (change sets + snapshots) | Direct writes with confirm dialogs | Reviewable, atomic, undoable; same code for MCP | Slight latency; more UI |
| ADR-10 | MCP server as separate Rust binary sharing `nb-core` | Embed in app only; Node MCP server | Works without app running; one code path for policy and paths | Two binaries to bundle |

## 25. Risk Register

| Risk | Likelihood | Impact | Mitigation | Trigger |
|---|---|---|---|---|
| Webview differences (WebKitGTK/WebView2/WKWebView) break editor or sandbox behavior | Medium | High | CI smoke on all OSes; avoid bleeding-edge CSS/JS; NB-024 runs per OS where possible | Failing OS-specific smoke test |
| Tailwind core does not run in a worker | Medium | Medium | NB-030 spike early; sidecar fallback behind `StyleCompiler` | Spike fails |
| Custom protocol semantics differ on Windows (`http://nbpreview.localhost`) affecting origin/CSP | Medium | High | Use Tauri URL helper; parent CSP lists both forms; Windows CI test | Preview fails to load on Windows |
| Sandbox escape via unforeseen browser behavior | Low | Critical | Defense in depth (sandbox + CSP + scheme + no IPC + frame-src); escape suite; security doc | Any NB-024 failure |
| Prompt injection leading to unwanted edits | Medium | High | Proposals not writes; Rust policy; untrusted-document framing; audit | Test NB-059 regression |
| Provider API changes | High | Medium | Adapters + fixtures; capability flags; version pinning in adapter | Fixture tests fail |
| Watcher unreliability (large vaults, network drives) | Medium | Medium | Debounce, periodic rescan fallback (every 5 min), manual "Rescan" | Missed events in tests/user reports |
| Data loss from concurrent edits | Low | Critical | Versioned writes, atomic rename, drafts, snapshots | Conflict tests fail |
| Scope creep (graph view, plugins) | High | Medium | Phase gating; §9 table | Phase slip > 1 week |
| Rust learning curve slows delivery | Medium | Medium | Keep Rust surface small and well-typed; TS for UI/agent | Velocity drop |
| Unsigned binaries blocked by Gatekeeper/SmartScreen | High | Low (v1) | Document; plan signing post-v1 | User reports |
| MCP SDK churn | Medium | Low | Small tool surface; fallback hand-rolled JSON-RPC | Build breaks on update |

## 26. Documentation Requirements

- `README.md`: what NoteBrowse is, screenshots, install, quick start, vault conventions summary, AI setup summary, links to docs.
- `docs/architecture.md`: §3 diagrams, module map, IPC list, data flow for preview and agent.
- `docs/security-model.md`: trust levels, sandbox/CSP tables, threat model (§14), what note scripts can and cannot do, reporting.
- `docs/vault-format.md`: file types, `.notebrowse/`, `_note.css`/`_note.tailwind.css` rules, front matter keys, link syntax, ignore rules.
- `docs/ai-integration.md`: providers, permission modes, MCP server usage with example client configs (verified against each tool's docs at time of writing), `AGENTS.md` template, audit logs.
- `docs/development.md`: prerequisites (Rust, Node 20+, pnpm, OS deps for Tauri), scripts, mocked-IPC dev, tests, manual macOS checklist, release process.
- `docs/keyboard-shortcuts.md`, `docs/troubleshooting.md` (webview deps on Linux, keychain issues, index rebuild, preview trust reset), `docs/CONTRIBUTING.md`, `docs/adr/*.md`.

## 27. Git and Repository Finalization (Phase 10, NB-090)

Remote `origin` (`git@github.com:NovrusShehaj/NoteBrowse.git`) exists on `main`; verify it is still correct before pushing, or configure it with `git remote add origin <url>` if absent.

```bash
git status                                   # 1. working tree overview
git status --porcelain --untracked-files=all # 2. review every untracked file
# 3. confirm ignores: node_modules, dist, target, src-tauri/gen, *.sqlite, .env, .DS_Store, coverage, playwright-report
git check-ignore -v node_modules apps/desktop/src-tauri/target .env || true
pnpm fmt && pnpm lint && pnpm typecheck      # 4–6. format, lint, types
cargo fmt --all --check && cargo clippy --workspace -- -D warnings
pnpm test && cargo test --workspace          # 7. tests
pnpm --filter desktop test:e2e               # 8. E2E (mocked IPC)
pnpm --filter desktop tauri build            # 9. production build validation
git diff                                     # 10. inspect unstaged changes
git add -A -- . ':!*.sqlite' ':!.env'        # 11. stage intended files (ignores already exclude outputs)
git diff --cached --stat && git diff --cached | rg -i 'api[_-]?key|secret|sk-|BEGIN (RSA|OPENSSH)' || true  # 12. verify staged diff, secret grep
git commit -m "feat: NoteBrowse MVP — Tauri vault app with Markdown/HTML notes, sandboxed preview, folder styling, permissioned AI agent, MCP server"
git branch --show-current && git remote -v   # 13. verify branch and remote
git push -u origin main                      # 14. push
git fetch origin && git status -sb && git log --oneline -1 origin/main   # 15. confirm remote matches local
```

Checklist:
- [ ] Working tree reviewed; no stray build outputs, caches, `.sqlite`, `.env`, session or log files
- [ ] `.gitignore`, `.gitattributes` (`* text=auto eol=lf`, `*.png binary`, `*.icns binary`, `*.ico binary`), `.editorconfig` present
- [ ] No secrets in tracked files (grep above; `.env.example` only)
- [ ] Format, lint, typecheck, Rust and TS tests, E2E, and production build all pass locally
- [ ] Staged diff inspected
- [ ] Meaningful commit message
- [ ] Branch `main`, remote `origin` verified
- [ ] Push succeeded; `origin/main` equals local `HEAD`
- [ ] No destructive Git operations used (no force-push, no history rewrite)

## 28. MVP Definition

The MVP is Phases 0–7 with Phase 8 limited to themes and critical a11y, and Phase 9 producing unsigned builds. It proves: a local vault of plain files; Markdown editing with browser-style preview; HTML editing with a sandboxed, trust-gated preview; folder-specific CSS/Tailwind that cannot touch the app; quick open, full-text search, backlinks, tags, command palette; two provider adapters with keychain secrets; agent-proposed, reviewable, undoable diffs under graduated permissions; and an MCP server for external agents. Post-MVP: Gemini adapter, MCP client, live context handoff socket, deep links, CLI, outline, bookmarks, templates, history timeline, embeddings retrieval. Future: graph view, plugins, signing/notarization, sync.

## 29. Assumptions to Validate

- Tailwind v4 core compiles in a Web Worker (NB-030).
- Tauri 2 custom scheme URLs are treated as a distinct origin from the app on all three platforms and `__TAURI_INTERNALS__` is not injected into iframes of other origins (NB-024, per-OS).
- `rmcp` provides stdio server support sufficient for tools/resources/prompts at the pinned version (NB-060; fallback documented).
- FTS5 performance targets hold for 5k–10k notes (NB-072 benchmark).
- Specific CLI flags for registering MCP servers in Claude Code, Codex CLI, Gemini CLI, and Antigravity are to be taken from each tool's current documentation when writing `docs/ai-integration.md`; the plan does not assume them.