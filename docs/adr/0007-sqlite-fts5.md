# ADR-7: SQLite with FTS5 for search and the link graph

- **Status:** Accepted
- **Date:** 2026-09-06
- **Task:** NB-040

## Context

NoteBrowse needs full-text search, backlinks, tags, and quick open over a vault
that may hold thousands of notes, updating as files change.

Candidates: SQLite with the FTS5 extension; tantivy, a Rust search library; or
an in-memory index in the webview.

## Decision

SQLite with FTS5, bundled with rusqlite, one database per vault in the cache
directory.

## Why

**One store for three problems.** Search wants an inverted index, backlinks want
a graph, and quick open wants file metadata. SQLite holds all three, and a query
can join across them — "notes tagged `#work` containing `deadline`" is one
statement rather than an intersection computed in application code.

**BM25 and snippets are built in.** FTS5 ships ranking and highlighted extracts.
tantivy is a better search engine in isolation, and would have meant maintaining
the graph and the metadata separately.

**Incremental updates are ordinary writes.** The file watcher reports a change,
one row is replaced, done. No segment merging to schedule.

**In-memory in the webview** was never viable: it would mean sending the whole
vault's text across IPC on startup, and losing the index on every reload.

## Consequences

**The index is a cache.** Deleting it costs a rescan and nothing else. Nothing
in it is authoritative — the files are.

**One writer.** A background thread owns the connection; commands hand it jobs.
Two writers on one SQLite file is how an index gets corrupted, which is also why
`notebrowse-mcp` builds its own index in its own cache directory rather than
opening the app's.

**The FTS5 tokenizer is word-based**, which does not segment CJK text. Search in
those languages will be poor until a trigram tokenizer is added. This is a known
limitation, not an oversight.

**Quick open does not use FTS.** A filename match wants different scoring from a
document match, so it walks the file list with a custom fuzzy matcher. That is
why it has its own performance target and its own benchmark.
