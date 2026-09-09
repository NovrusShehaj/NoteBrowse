//! The SQLite index: schema management, incremental writes, and queries.
//!
//! The index is a *cache*. Files on disk are the source of truth, so anything
//! unexpected — a corrupt database, an unknown schema version, a failed
//! integrity check — is resolved by throwing it away and rebuilding rather than
//! by attempting repair.

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::notes::links::{LinkKind, RawLink};
use crate::vault::ignore::EntryKind;

use super::extract::Extracted;

/// Bumped whenever the schema changes; a mismatch triggers a rebuild.
pub const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    #[error("index database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("index io error: {0}")]
    Io(String),
}

/// One link out of a note, as recorded by the indexer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct OutgoingLink {
    /// The target exactly as written in the note.
    pub target_raw: String,
    /// The file it resolves to, or `None` while it is unresolved.
    pub target_file: Option<String>,
    /// "wiki" | "markdown" | "html" | "embed".
    pub kind: String,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FileRow {
    pub path: String,
    pub title: String,
    pub kind: String,
    pub ext: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub mtime_ms: i64,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub path: String,
    pub title: String,
    pub kind: String,
    /// FTS snippet with `<mark>` around matches. Already escaped.
    pub snippet: String,
    /// BM25 score; lower is better in SQLite, normalised here so higher is better.
    pub score: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct QuickOpenHit {
    pub path: String,
    pub title: String,
    pub kind: String,
    pub score: i32,
    /// Char offsets in `path` that matched, for highlighting.
    pub positions: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Backlink {
    /// The note that links here.
    pub from_path: String,
    pub from_title: String,
    pub target_raw: String,
    pub kind: String,
    pub line: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct IndexStats {
    pub files: u32,
    pub notes: u32,
    pub links: u32,
    pub unresolved_links: u32,
    pub tags: u32,
}

/// Filters parsed out of a search query string (`tag:x path:y ext:md`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchFilters {
    pub tags: Vec<String>,
    pub paths: Vec<String>,
    pub exts: Vec<String>,
    pub terms: String,
}

impl SearchFilters {
    /// Split `tag:`, `path:` and `ext:` prefixes out of a raw query.
    pub fn parse(query: &str) -> Self {
        let mut f = SearchFilters::default();
        let mut terms: Vec<&str> = Vec::new();
        for token in query.split_whitespace() {
            if let Some(v) = token.strip_prefix("tag:") {
                if !v.is_empty() {
                    f.tags.push(v.trim_start_matches('#').to_lowercase());
                }
            } else if let Some(v) = token.strip_prefix("path:") {
                if !v.is_empty() {
                    f.paths.push(v.to_lowercase());
                }
            } else if let Some(v) = token.strip_prefix("ext:") {
                if !v.is_empty() {
                    f.exts.push(v.trim_start_matches('.').to_lowercase());
                }
            } else {
                terms.push(token);
            }
        }
        f.terms = terms.join(" ");
        f
    }
}

pub struct Index {
    conn: Connection,
    path: PathBuf,
}

impl Index {
    /// Open (creating if needed) the index at `path`.
    ///
    /// Returns `(index, rebuilt)`, where `rebuilt` is true when the caller must
    /// perform a full scan because the previous database was unusable or from an
    /// older schema.
    pub fn open(path: impl AsRef<Path>) -> Result<(Self, bool), IndexError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| IndexError::Io(e.to_string()))?;
        }

        let mut rebuilt = false;
        let conn = match Self::try_open_existing(&path) {
            Ok(Some(c)) => c,
            Ok(None) | Err(_) => {
                Self::discard(&path);
                rebuilt = true;
                Self::create(&path)?
            }
        };
        Ok((Self { conn, path }, rebuilt))
    }

    /// Open an existing index read-only, for the MCP server sharing the app's
    /// database. Returns `None` if it is missing or unusable.
    pub fn open_read_only(path: impl AsRef<Path>) -> Option<Self> {
        let path = path.as_ref().to_path_buf();
        if !path.is_file() {
            return None;
        }
        let conn = Connection::open_with_flags(
            &path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
        )
        .ok()?;
        let version: i64 = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get::<_, String>(0),
            )
            .ok()?
            .parse()
            .ok()?;
        if version != SCHEMA_VERSION {
            return None;
        }
        Some(Self { conn, path })
    }

    fn try_open_existing(path: &Path) -> Result<Option<Connection>, IndexError> {
        if !path.is_file() {
            return Ok(None);
        }
        let conn = Connection::open(path)?;
        // A corrupt database must not take the app down with it.
        let ok: String = conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap_or_else(|_| "failed".into());
        if ok != "ok" {
            tracing::warn!(check = %ok, "index integrity check failed; rebuilding");
            return Ok(None);
        }
        let version: Option<String> = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        match version.as_deref().and_then(|v| v.parse::<i64>().ok()) {
            Some(v) if v == SCHEMA_VERSION => Ok(Some(conn)),
            other => {
                tracing::info!(
                    ?other,
                    want = SCHEMA_VERSION,
                    "index schema mismatch; rebuilding"
                );
                Ok(None)
            }
        }
    }

    fn discard(path: &Path) {
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    fn create(path: &Path) -> Result<Connection, IndexError> {
        let conn = Connection::open(path)?;
        conn.execute_batch(include_str!("schema.sql"))?;
        conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', ?1)",
            params![SCHEMA_VERSION.to_string()],
        )?;
        Ok(conn)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Rebuild from scratch, keeping the same file on disk.
    pub fn reset(&mut self) -> Result<(), IndexError> {
        self.conn.execute_batch(
            "DELETE FROM links; DELETE FROM tags; DELETE FROM headings;
             DELETE FROM frontmatter; DELETE FROM aliases; DELETE FROM style_files;
             DELETE FROM content_fts; DELETE FROM files;",
        )?;
        Ok(())
    }

    /// `path -> (mtime_ms, size)` for the incremental scan's change detection.
    pub fn file_signatures(
        &self,
    ) -> Result<std::collections::HashMap<String, (i64, u64)>, IndexError> {
        let mut stmt = self.conn.prepare("SELECT path, mtime, size FROM files")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (r.get::<_, i64>(1)?, r.get::<_, i64>(2)? as u64),
            ))
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Insert or update one file's rows. Idempotent.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_file(
        &mut self,
        path: &str,
        path_ci: &str,
        kind: EntryKind,
        ext: &str,
        size: u64,
        mtime_ms: i64,
        hash: &str,
        extracted: Option<&Extracted>,
        resolve: &dyn Fn(&RawLink) -> Option<String>,
    ) -> Result<(), IndexError> {
        let tx = self.conn.transaction()?;
        let kind_str = kind_name(kind);

        let title = extracted.map(|e| e.title.as_str()).unwrap_or("");
        tx.execute(
            "INSERT INTO files (path, path_ci, ext, size, mtime, hash, title, kind)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(path) DO UPDATE SET
               path_ci=excluded.path_ci, ext=excluded.ext, size=excluded.size,
               mtime=excluded.mtime, hash=excluded.hash, title=excluded.title,
               kind=excluded.kind, error=NULL",
            params![
                path,
                path_ci,
                ext,
                size as i64,
                mtime_ms,
                hash,
                title,
                kind_str
            ],
        )?;
        let id: i64 = tx.query_row("SELECT id FROM files WHERE path = ?1", params![path], |r| {
            r.get(0)
        })?;

        tx.execute("DELETE FROM links WHERE src_file = ?1", params![id])?;
        tx.execute("DELETE FROM tags WHERE file_id = ?1", params![id])?;
        tx.execute("DELETE FROM headings WHERE file_id = ?1", params![id])?;
        tx.execute("DELETE FROM aliases WHERE file_id = ?1", params![id])?;
        tx.execute("DELETE FROM frontmatter WHERE file_id = ?1", params![id])?;
        tx.execute("DELETE FROM content_fts WHERE rowid = ?1", params![id])?;

        if let Some(ex) = extracted {
            tx.execute(
                "INSERT INTO content_fts (rowid, title, body, path) VALUES (?1, ?2, ?3, ?4)",
                params![id, ex.title, ex.body, path],
            )?;
            {
                let mut ins = tx.prepare(
                    "INSERT INTO links (src_file, target_raw, target_file, kind, line)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )?;
                for l in &ex.links {
                    ins.execute(params![
                        id,
                        l.target,
                        resolve(l),
                        link_kind_name(l.kind),
                        l.line as i64
                    ])?;
                }
            }
            {
                let mut ins =
                    tx.prepare("INSERT INTO tags (file_id, tag, tag_ci) VALUES (?1, ?2, ?3)")?;
                for t in &ex.tags {
                    ins.execute(params![id, t, t.to_lowercase()])?;
                }
            }
            {
                let mut ins = tx.prepare(
                    "INSERT INTO headings (file_id, level, text, anchor, line)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )?;
                for (level, text, anchor, line) in &ex.headings {
                    ins.execute(params![id, *level as i64, text, anchor, *line as i64])?;
                }
            }
            {
                let mut ins = tx.prepare(
                    "INSERT INTO aliases (file_id, alias, alias_ci) VALUES (?1, ?2, ?3)",
                )?;
                for a in &ex.aliases {
                    ins.execute(params![id, a, a.to_lowercase()])?;
                }
            }
            tx.execute(
                "INSERT INTO frontmatter (file_id, json) VALUES (?1, ?2)",
                params![id, ex.frontmatter_json],
            )?;
        }

        tx.commit()?;
        Ok(())
    }

    /// Record a file that could not be read, so it appears in diagnostics rather
    /// than vanishing.
    pub fn mark_error(
        &mut self,
        path: &str,
        path_ci: &str,
        message: &str,
    ) -> Result<(), IndexError> {
        self.conn.execute(
            "INSERT INTO files (path, path_ci, kind, error) VALUES (?1, ?2, 'error', ?3)
             ON CONFLICT(path) DO UPDATE SET kind='error', error=excluded.error",
            params![path, path_ci, message],
        )?;
        Ok(())
    }

    pub fn remove_file(&mut self, path: &str) -> Result<(), IndexError> {
        let id: Option<i64> = self
            .conn
            .query_row("SELECT id FROM files WHERE path = ?1", params![path], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(id) = id {
            self.conn
                .execute("DELETE FROM content_fts WHERE rowid = ?1", params![id])?;
            self.conn
                .execute("DELETE FROM files WHERE id = ?1", params![id])?;
        }
        Ok(())
    }

    /// Re-resolve every link whose target matches `path` (used after a create,
    /// so previously unresolved links light up).
    pub fn relink(
        &mut self,
        resolve_target: &dyn Fn(&str, &str) -> Option<String>,
    ) -> Result<(), IndexError> {
        let rows: Vec<(i64, String, String)> = {
            let mut stmt = self.conn.prepare(
                "SELECT l.rowid, l.target_raw, f.path FROM links l JOIN files f ON f.id = l.src_file",
            )?;
            let it = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            it.filter_map(Result::ok).collect()
        };
        let tx = self.conn.transaction()?;
        {
            let mut upd = tx.prepare("UPDATE links SET target_file = ?1 WHERE rowid = ?2")?;
            for (rowid, target_raw, src_path) in rows {
                let dir = src_path.rfind('/').map(|i| &src_path[..i]).unwrap_or("");
                upd.execute(params![resolve_target(&target_raw, dir), rowid])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn stats(&self) -> Result<IndexStats, IndexError> {
        let one = |sql: &str| -> i64 { self.conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
        Ok(IndexStats {
            files: one("SELECT COUNT(*) FROM files") as u32,
            notes: one("SELECT COUNT(*) FROM files WHERE kind IN ('markdown','html')") as u32,
            links: one("SELECT COUNT(*) FROM links") as u32,
            unresolved_links: one("SELECT COUNT(*) FROM links WHERE target_file IS NULL") as u32,
            tags: one("SELECT COUNT(DISTINCT tag_ci) FROM tags") as u32,
        })
    }

    pub fn all_files(&self) -> Result<Vec<FileRow>, IndexError> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, title, kind, ext, size, mtime, hash FROM files ORDER BY path")?;
        let rows = stmt.query_map([], |r| {
            Ok(FileRow {
                path: r.get(0)?,
                title: r.get(1)?,
                kind: r.get(2)?,
                ext: r.get(3)?,
                size: r.get::<_, i64>(4)? as u64,
                mtime_ms: r.get(5)?,
                hash: r.get(6)?,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Notes most recently written on disk, newest first.
    pub fn recent_notes(&self, limit: usize) -> Result<Vec<FileRow>, IndexError> {
        let limit = limit.clamp(1, 200);
        let mut stmt = self.conn.prepare(
            "SELECT path, title, kind, ext, size, mtime, hash FROM files
             WHERE kind IN ('markdown','html')
             ORDER BY mtime DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |r| {
            Ok(FileRow {
                path: r.get(0)?,
                title: r.get(1)?,
                kind: r.get(2)?,
                ext: r.get(3)?,
                size: r.get::<_, i64>(4)? as u64,
                mtime_ms: r.get(5)?,
                hash: r.get(6)?,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Full-text search with BM25 ranking, snippets, and `tag:`/`path:`/`ext:`
    /// filters.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, IndexError> {
        let filters = SearchFilters::parse(query);
        if filters.terms.trim().is_empty() {
            return self.search_by_filters_only(&filters, limit);
        }
        let fts_query = to_fts_query(&filters.terms);

        let mut sql = String::from(
            "SELECT f.path, f.title, f.kind,
                    snippet(content_fts, 1, '<mark>', '</mark>', '…', 24) AS snip,
                    bm25(content_fts, 4.0, 1.0, 2.0) AS rank
             FROM content_fts
             JOIN files f ON f.id = content_fts.rowid
             WHERE content_fts MATCH ?1",
        );
        for _ in &filters.tags {
            sql.push_str(
                " AND EXISTS (SELECT 1 FROM tags t WHERE t.file_id = f.id AND t.tag_ci = ?)",
            );
        }
        for _ in &filters.paths {
            sql.push_str(" AND f.path_ci LIKE ?");
        }
        if !filters.exts.is_empty() {
            sql.push_str(" AND f.ext IN (");
            sql.push_str(&vec!["?"; filters.exts.len()].join(","));
            sql.push(')');
        }
        sql.push_str(" ORDER BY rank LIMIT ?");

        let mut stmt = self.conn.prepare(&sql)?;
        let mut binds: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(fts_query)];
        for t in &filters.tags {
            binds.push(Box::new(t.clone()));
        }
        for p in &filters.paths {
            binds.push(Box::new(format!("%{p}%")));
        }
        for e in &filters.exts {
            binds.push(Box::new(e.clone()));
        }
        binds.push(Box::new(limit as i64));

        let refs: Vec<&dyn rusqlite::ToSql> = binds.iter().map(|b| b.as_ref()).collect();
        let rows = stmt.query_map(refs.as_slice(), |r| {
            Ok(SearchHit {
                path: r.get(0)?,
                title: r.get(1)?,
                kind: r.get(2)?,
                snippet: r.get(3)?,
                score: -r.get::<_, f64>(4)?,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    fn search_by_filters_only(
        &self,
        filters: &SearchFilters,
        limit: usize,
    ) -> Result<Vec<SearchHit>, IndexError> {
        let mut sql = String::from("SELECT path, title, kind FROM files WHERE 1=1");
        let mut binds: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        for t in &filters.tags {
            sql.push_str(
                " AND EXISTS (SELECT 1 FROM tags tg WHERE tg.file_id = files.id AND tg.tag_ci = ?)",
            );
            binds.push(Box::new(t.clone()));
        }
        for p in &filters.paths {
            sql.push_str(" AND path_ci LIKE ?");
            binds.push(Box::new(format!("%{p}%")));
        }
        for e in &filters.exts {
            sql.push_str(" AND ext = ?");
            binds.push(Box::new(e.clone()));
        }
        sql.push_str(" ORDER BY path LIMIT ?");
        binds.push(Box::new(limit as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let refs: Vec<&dyn rusqlite::ToSql> = binds.iter().map(|b| b.as_ref()).collect();
        let rows = stmt.query_map(refs.as_slice(), |r| {
            Ok(SearchHit {
                path: r.get(0)?,
                title: r.get(1)?,
                kind: r.get(2)?,
                snippet: String::new(),
                score: 0.0,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Fuzzy quick open over paths and titles.
    pub fn quick_open(&self, query: &str, limit: usize) -> Result<Vec<QuickOpenHit>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT path, title, kind FROM files WHERE kind IN ('markdown','html','text','style')",
        )?;
        let rows: Vec<(String, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .filter_map(Result::ok)
            .collect();

        let mut hits: Vec<QuickOpenHit> = Vec::new();
        for (path, title, kind) in rows {
            let by_path = super::fuzzy::match_score(query, &path);
            let by_title = if title.is_empty() {
                None
            } else {
                super::fuzzy::match_score(query, &title).map(|m| super::fuzzy::FuzzyMatch {
                    // Title matches are useful but should not outrank a direct
                    // path match; positions are relative to the title so they
                    // are not reported for highlighting the path.
                    score: m.score - 10,
                    positions: Vec::new(),
                })
            };
            let best = match (by_path, by_title) {
                (Some(a), Some(b)) => Some(if a.score >= b.score { a } else { b }),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            if let Some(m) = best {
                hits.push(QuickOpenHit {
                    path,
                    title,
                    kind,
                    score: m.score,
                    positions: m.positions.iter().map(|p| *p as u32).collect(),
                });
            }
        }
        hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
        hits.truncate(limit);
        Ok(hits)
    }

    pub fn backlinks(&self, path: &str) -> Result<Vec<Backlink>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT f.path, f.title, l.target_raw, l.kind, l.line
             FROM links l JOIN files f ON f.id = l.src_file
             WHERE l.target_file = ?1 AND f.path <> ?1
             ORDER BY f.path, l.line",
        )?;
        let rows = stmt.query_map(params![path], |r| {
            Ok(Backlink {
                from_path: r.get(0)?,
                from_title: r.get(1)?,
                target_raw: r.get(2)?,
                kind: r.get(3)?,
                line: r.get::<_, i64>(4)? as u32,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Outgoing links from a note.
    pub fn outgoing_links(&self, path: &str) -> Result<Vec<OutgoingLink>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT l.target_raw, l.target_file, l.kind, l.line
             FROM links l JOIN files f ON f.id = l.src_file WHERE f.path = ?1 ORDER BY l.line",
        )?;
        let rows = stmt.query_map(params![path], |r| {
            Ok(OutgoingLink {
                target_raw: r.get(0)?,
                target_file: r.get(1)?,
                kind: r.get(2)?,
                line: r.get::<_, i64>(3)? as u32,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Links that point at nothing, for the "unresolved links" view.
    pub fn unresolved_links(&self, limit: usize) -> Result<Vec<(String, String, u32)>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT f.path, l.target_raw, l.line FROM links l JOIN files f ON f.id = l.src_file
             WHERE l.target_file IS NULL AND l.kind IN ('wiki','markdown')
             ORDER BY f.path, l.line LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u32))
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// All tags with their counts, most used first.
    pub fn tags(&self) -> Result<Vec<(String, u32)>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT tag, COUNT(DISTINCT file_id) c FROM tags GROUP BY tag_ci ORDER BY c DESC, tag",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u32))
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn files_with_tag(&self, tag: &str) -> Result<Vec<FileRow>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT f.path, f.title, f.kind, f.ext, f.size, f.mtime, f.hash
             FROM files f JOIN tags t ON t.file_id = f.id
             WHERE t.tag_ci = ?1 ORDER BY f.path",
        )?;
        let rows = stmt.query_map(params![tag.to_lowercase()], |r| {
            Ok(FileRow {
                path: r.get(0)?,
                title: r.get(1)?,
                kind: r.get(2)?,
                ext: r.get(3)?,
                size: r.get::<_, i64>(4)? as u64,
                mtime_ms: r.get(5)?,
                hash: r.get(6)?,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn headings(&self, path: &str) -> Result<Vec<(u8, String, String, u32)>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT h.level, h.text, h.anchor, h.line FROM headings h
             JOIN files f ON f.id = h.file_id WHERE f.path = ?1 ORDER BY h.line",
        )?;
        let rows = stmt.query_map(params![path], |r| {
            Ok((
                r.get::<_, i64>(0)? as u8,
                r.get(1)?,
                r.get(2)?,
                r.get::<_, i64>(3)? as u32,
            ))
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Resolve a wikilink target the way the plan specifies: exact path, then
    /// unique basename, then alias.
    pub fn resolve_note(&self, target: &str, from_dir: &str) -> Option<(String, Vec<String>)> {
        let normalized = crate::notes::links::normalize_target(target);
        let joined = crate::notes::links::join_relative(from_dir, &normalized);

        // 1. Exact vault-relative path, with and without a `.md` extension.
        for candidate in [
            joined.clone(),
            format!("{joined}.md"),
            normalized.clone(),
            format!("{normalized}.md"),
        ] {
            if let Ok(Some(p)) = self.exact_path(&candidate) {
                return Some((p, Vec::new()));
            }
        }

        // 2. Basename match anywhere in the vault.
        let stem = normalized.rsplit('/').next().unwrap_or(&normalized);
        let stem = stem.strip_suffix(".md").unwrap_or(stem);
        if let Ok(matches) = self.by_basename(stem) {
            if !matches.is_empty() {
                let first = matches[0].clone();
                let others = if matches.len() > 1 {
                    matches
                } else {
                    Vec::new()
                };
                return Some((first, others));
            }
        }

        // 3. Front-matter alias.
        if let Ok(Some(p)) = self.by_alias(&normalized) {
            return Some((p, Vec::new()));
        }
        None
    }

    fn exact_path(&self, path: &str) -> Result<Option<String>, IndexError> {
        Ok(self
            .conn
            .query_row(
                "SELECT path FROM files WHERE path_ci = ?1 LIMIT 1",
                params![path.to_lowercase()],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn by_basename(&self, stem: &str) -> Result<Vec<String>, IndexError> {
        let needle = stem.to_lowercase();
        let mut stmt = self.conn.prepare(
            "SELECT path FROM files WHERE kind IN ('markdown','html','asset','text')
             ORDER BY LENGTH(path), path",
        )?;
        let rows: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .filter_map(Result::ok)
            .collect();
        Ok(rows
            .into_iter()
            .filter(|p| {
                let name = p.rsplit('/').next().unwrap_or(p).to_lowercase();
                let base = name
                    .rsplit_once('.')
                    .map(|(b, _)| b.to_string())
                    .unwrap_or(name.clone());
                base == needle || name == needle
            })
            .collect())
    }

    fn by_alias(&self, alias: &str) -> Result<Option<String>, IndexError> {
        Ok(self
            .conn
            .query_row(
                "SELECT f.path FROM aliases a JOIN files f ON f.id = a.file_id
                 WHERE a.alias_ci = ?1 LIMIT 1",
                params![alias.to_lowercase()],
                |r| r.get(0),
            )
            .optional()?)
    }
}

pub fn kind_name(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Directory => "directory",
        EntryKind::Markdown => "markdown",
        EntryKind::Html => "html",
        EntryKind::StyleFile => "style",
        EntryKind::Text => "text",
        EntryKind::Asset => "asset",
    }
}

pub fn link_kind_name(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::Wiki => "wiki",
        LinkKind::Markdown => "markdown",
        LinkKind::Html => "html",
        LinkKind::Embed => "embed",
    }
}

/// Turn a user query into an FTS5 expression.
///
/// User input never becomes raw FTS syntax: each term is quoted, so `"` and
/// operators like `NEAR` or `*` cannot change the query's shape. A trailing
/// prefix match is added to the final term for as-you-type search.
pub fn to_fts_query(terms: &str) -> String {
    let parts: Vec<String> = terms
        .split_whitespace()
        .map(|t| t.replace('"', ""))
        .filter(|t| !t.is_empty())
        .collect();
    if parts.is_empty() {
        return String::new();
    }
    let last = parts.len() - 1;
    parts
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if i == last && t.len() >= 2 {
                format!("\"{t}\" OR \"{t}\"*")
            } else {
                format!("\"{t}\"")
            }
        })
        .collect::<Vec<_>>()
        .join(" AND ")
}
