-- NoteBrowse search index.
--
-- Rebuildable machine state: it lives in the app cache directory, never in the
-- vault. If it is lost, corrupt, or from an older schema it is simply rebuilt
-- from the files, which are the only source of truth.

PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS files (
  id       INTEGER PRIMARY KEY,
  path     TEXT NOT NULL UNIQUE,
  -- Case-folded, NFC-normalised path, so duplicates are detectable on
  -- case-insensitive and normalisation-sensitive filesystems.
  path_ci  TEXT NOT NULL,
  ext      TEXT NOT NULL DEFAULT '',
  size     INTEGER NOT NULL DEFAULT 0,
  mtime    INTEGER NOT NULL DEFAULT 0,
  hash     TEXT NOT NULL DEFAULT '',
  title    TEXT NOT NULL DEFAULT '',
  -- 'markdown' | 'html' | 'style' | 'text' | 'asset' | 'error'
  kind     TEXT NOT NULL DEFAULT 'text',
  -- Populated when kind = 'error'; shown in the diagnostics view.
  error    TEXT
);

CREATE INDEX IF NOT EXISTS files_path_ci ON files(path_ci);
CREATE INDEX IF NOT EXISTS files_kind    ON files(kind);
CREATE INDEX IF NOT EXISTS files_ext     ON files(ext);

-- Full-text index. The rowid is files.id, so the two tables stay in step.
--
-- The content is stored in the FTS table rather than referenced with
-- `content=''`: a contentless table cannot be DELETEd from on every supported
-- SQLite build, and cannot produce snippet() highlights at all. Duplicating the
-- text costs disk in a directory that is already a rebuildable cache, and buys
-- working incremental updates and highlighted results.
CREATE VIRTUAL TABLE IF NOT EXISTS content_fts USING fts5(
  title,
  body,
  path,
  tokenize='porter unicode61 remove_diacritics 2'
);

CREATE TABLE IF NOT EXISTS links (
  src_file    INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  target_raw  TEXT NOT NULL,
  -- Resolved vault path, or NULL when the link does not resolve.
  target_file TEXT,
  -- 'wiki' | 'markdown' | 'html' | 'embed'
  kind        TEXT NOT NULL,
  line        INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS links_src    ON links(src_file);
CREATE INDEX IF NOT EXISTS links_target ON links(target_file);

CREATE TABLE IF NOT EXISTS tags (
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  tag     TEXT NOT NULL,
  tag_ci  TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS tags_file ON tags(file_id);
CREATE INDEX IF NOT EXISTS tags_ci   ON tags(tag_ci);

CREATE TABLE IF NOT EXISTS headings (
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  level   INTEGER NOT NULL,
  text    TEXT NOT NULL,
  anchor  TEXT NOT NULL DEFAULT '',
  line    INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS headings_file ON headings(file_id);

CREATE TABLE IF NOT EXISTS frontmatter (
  file_id INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
  json    TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS aliases (
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  alias   TEXT NOT NULL,
  alias_ci TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS aliases_ci ON aliases(alias_ci);

CREATE TABLE IF NOT EXISTS style_files (
  path        TEXT PRIMARY KEY,
  -- 'css' | 'tailwind'
  kind        TEXT NOT NULL,
  diagnostics TEXT NOT NULL DEFAULT '[]'
);
