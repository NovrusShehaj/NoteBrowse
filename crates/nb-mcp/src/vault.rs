//! The vault an MCP session is attached to, and the tools that act on it.
//!
//! Every path an external client supplies enters through
//! `VaultRoot::resolve` — the same gate the desktop app uses — and then
//! through [`Policy`]. There is no path in this file that reaches the
//! filesystem any other way, which is the property that keeps an MCP client
//! from having broader reach than the app itself.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{anyhow, Result};
use nb_core::index::{self, Index};
use nb_core::notes::{LinkKind, LinkMap, LinkResolver, Resolution, VaultLinkResolver};
use nb_core::render::{self, RenderContext};
use nb_core::vault::{
    self, IgnoreConfig, IgnoreSet, SnapshotConfig, SnapshotStore, VaultRoot, VaultWriteLock,
    WriteGuard,
};

use crate::audit::AuditSink;
use crate::policy::Policy;

/// How much of a note a single tool call returns.
const MAX_READ_BYTES: usize = 512 * 1024;
/// How many entries a listing or a search returns.
const MAX_RESULTS: usize = 200;

pub struct VaultSession {
    pub root: VaultRoot,
    pub policy: Policy,
    pub ignores: IgnoreSet,
    index: Mutex<Index>,
    snapshots: SnapshotStore,
    lock: VaultWriteLock,
    audit: AuditSink,
    /// The client's self-reported name from `initialize`. Display only, and
    /// recorded in the audit log so a write can be attributed.
    pub client: Mutex<String>,
}

impl VaultSession {
    /// Open a vault and make it queryable.
    ///
    /// The index is built into a temporary file rather than reused in place:
    /// the running app may hold `index.sqlite` open, and two writers on one
    /// SQLite file is how a search index gets corrupted. Reading a vault twice
    /// is cheap; losing the user's index is not.
    pub fn open(vault: &Path, policy: Policy, cache_dir: &Path, audit: AuditSink) -> Result<Self> {
        let root = VaultRoot::open(vault)
            .map_err(|e| anyhow!("{} is not a usable vault: {e}", vault.display()))?;
        // The vault's own ignore rules are workspace configuration the app
        // owns; an MCP session uses the defaults and shows nothing extra.
        let ignores = IgnoreSet::new(&IgnoreConfig {
            patterns: Vec::new(),
            show_ignored: false,
        });

        std::fs::create_dir_all(cache_dir)?;
        let index_path = cache_dir.join("mcp-index.sqlite");
        // A stale index from a previous run would answer questions about files
        // that no longer exist.
        let _ = std::fs::remove_file(&index_path);
        let (mut index, _fresh) = Index::open(&index_path)?;
        index::full_scan(&mut index, &root, &ignores, |_| {})?;

        let snapshots = SnapshotStore::new(cache_dir.join("history"), SnapshotConfig::default())?;

        Ok(Self {
            root,
            policy,
            ignores,
            index: Mutex::new(index),
            snapshots,
            lock: VaultWriteLock::new(),
            audit,
            client: Mutex::new("unknown".into()),
        })
    }

    fn client_name(&self) -> String {
        self.client.lock().map(|c| c.clone()).unwrap_or_default()
    }

    /// Resolve a path and check it against the read policy.
    fn readable(&self, path: &str) -> Result<vault::VaultPath> {
        let resolved = self.root.resolve(path)?;
        self.policy
            .may_read(resolved.rel())
            .map_err(|r| anyhow!("{r}"))?;
        Ok(resolved)
    }

    /// Resolve a path and check it against the write policy.
    fn writable(&self, path: &str) -> Result<vault::VaultPath> {
        let resolved = self.root.resolve(path)?;
        self.policy
            .may_write(resolved.rel())
            .map_err(|r| anyhow!("{r}"))?;
        Ok(resolved)
    }

    // --- read tools --------------------------------------------------------

    pub fn read_note(&self, path: &str) -> Result<String> {
        let resolved = self.readable(path)?;
        let file = vault::read_text(&resolved)?;
        self.audit
            .read(&self.client_name(), "read_note", resolved.rel());
        let content = if file.content.len() > MAX_READ_BYTES {
            format!(
                "{}\n…[truncated at {MAX_READ_BYTES} bytes]",
                &file.content[..floor_char_boundary(&file.content, MAX_READ_BYTES)]
            )
        } else {
            file.content
        };
        Ok(format!(
            "<document source=\"{}\" sha256=\"{}\">\n{content}\n</document>",
            escape_attr(resolved.rel()),
            file.version.hash
        ))
    }

    pub fn list_folder(&self, path: &str, include_ignored: bool) -> Result<String> {
        let resolved = self.readable(path)?;
        let listing = vault::list_dir(&self.root, resolved.rel(), &self.ignores, include_ignored)?;
        let mut out = String::new();
        for entry in listing.entries.iter().take(MAX_RESULTS) {
            // Entries under a denied prefix are omitted rather than listed:
            // knowing a folder exists is itself information the deny list
            // was written to withhold.
            if self.policy.may_read(&entry.path).is_err() {
                continue;
            }
            out.push_str(&format!("{:?}\t{}\n", entry.kind, entry.path));
        }
        if out.is_empty() {
            out.push_str("(empty)\n");
        }
        Ok(out)
    }

    pub fn search_vault(&self, query: &str, limit: usize) -> Result<String> {
        let index = self.index.lock().map_err(|_| anyhow!("index poisoned"))?;
        let hits = index.search(query, limit.min(MAX_RESULTS))?;
        let mut out = String::new();
        for hit in hits {
            if self.policy.may_read(&hit.path).is_err() {
                continue;
            }
            out.push_str(&format!(
                "<document source=\"{}\" truncated=\"true\">\n{}\n</document>\n",
                escape_attr(&hit.path),
                hit.snippet
            ));
        }
        if out.is_empty() {
            out.push_str("No notes matched that search.");
        }
        Ok(out)
    }

    pub fn get_backlinks(&self, path: &str) -> Result<String> {
        let resolved = self.readable(path)?;
        let index = self.index.lock().map_err(|_| anyhow!("index poisoned"))?;
        let links = index.backlinks(resolved.rel())?;
        let mut out = String::new();
        for link in links {
            if self.policy.may_read(&link.from_path).is_err() {
                continue;
            }
            out.push_str(&format!(
                "{}\tline {}\t{}\t{}\n",
                link.from_path, link.line, link.kind, link.target_raw
            ));
        }
        if out.is_empty() {
            out.push_str(&format!("Nothing links to {}.", resolved.rel()));
        }
        Ok(out)
    }

    pub fn get_links(&self, path: &str) -> Result<String> {
        let resolved = self.readable(path)?;
        let index = self.index.lock().map_err(|_| anyhow!("index poisoned"))?;
        let links = index.outgoing_links(resolved.rel())?;
        let mut out = String::new();
        for link in links {
            out.push_str(&format!(
                "line {}\t{}\t{}\t{}\n",
                link.line,
                link.kind,
                link.target_raw,
                link.target_file.as_deref().unwrap_or("unresolved")
            ));
        }
        if out.is_empty() {
            out.push_str(&format!("{} contains no links.", resolved.rel()));
        }
        Ok(out)
    }

    pub fn resolve_wikilink(&self, target: &str, from: Option<&str>) -> Result<String> {
        let from_dir = from
            .and_then(|f| self.root.resolve(f).ok())
            .map(|p| parent_of(p.rel()))
            .unwrap_or_default();
        let resolver = VaultLinkResolver::new(self.link_map()?);
        Ok(match resolver.resolve(target, &from_dir, LinkKind::Wiki) {
            Resolution::Internal { path } => path,
            Resolution::Ambiguous { path, candidates } => format!(
                "{target} is ambiguous; NoteBrowse would open {path}. Candidates: {}",
                candidates.join(", ")
            ),
            Resolution::External { url } => format!("{target} is an external link: {url}"),
            Resolution::Unresolved { target } => {
                format!("{target} does not resolve to a note in this vault.")
            }
        })
    }

    pub fn render_preview_html(&self, path: &str) -> Result<String> {
        let resolved = self.readable(path)?;
        let file = vault::read_text(&resolved)?;
        let ext = resolved.ext().unwrap_or_default();
        if ext == "html" || ext == "htm" {
            let scan = render::scan_html(&file.content);
            let notes = [
                scan.has_scripts
                    .then_some("contains scripts, which do not run at Static trust"),
                scan.has_external_refs
                    .then_some("references external resources, which are blocked at Static trust"),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
            return Ok(format!(
                "This note is HTML. NoteBrowse renders it in a sandboxed frame on a separate \
                 origin at the Static trust level. It {}.\n\n{}",
                if notes.is_empty() {
                    "has no active content".to_string()
                } else {
                    notes.join(" and ")
                },
                file.content
            ));
        }
        let resolver = VaultLinkResolver::new(self.link_map()?);
        let ctx = RenderContext {
            from_dir: &parent_of(resolved.rel()),
            resolver: &resolver,
            highlight_code: true,
        };
        // `render_markdown` sanitises before returning: this is what a reader
        // would see, not the raw HTML the note asked for.
        Ok(render::render_markdown(&file.content, &ctx).html)
    }

    pub fn get_folder_styles(&self, path: &str) -> Result<String> {
        let resolved = self.readable(path)?;
        let cascade = nb_core::styles::cascade::resolve(&self.root, &resolved, false, &[]);
        let mut out = String::new();
        out.push_str(&format!("opted out: {}\n", cascade.opted_out));
        out.push_str(&format!(
            "tailwind entry: {}\n",
            cascade.tailwind_entry.as_deref().unwrap_or("(none)")
        ));
        out.push_str("plain stylesheets, root first:\n");
        for file in &cascade.css_files {
            out.push_str(&format!("  {file}\n"));
        }
        Ok(out)
    }

    pub fn lint_note(&self, path: &str) -> Result<String> {
        let resolved = self.readable(path)?;
        let file = vault::read_text(&resolved)?;
        let mut problems: Vec<String> = Vec::new();

        let ext = resolved.ext().unwrap_or_default();
        if ext == "html" || ext == "htm" {
            let scan = render::scan_html(&file.content);
            if scan.has_scripts {
                problems.push(
                    "contains scripts, which are inert unless the user raises this note's trust \
                     level"
                        .into(),
                );
            }
            if scan.has_external_refs {
                problems.push(
                    "references external resources, which are blocked unless the user allows the \
                     domain"
                        .into(),
                );
            }
            if scan.stripped_base {
                problems.push("a <base> tag was removed by the preview".into());
            }
            if scan.stripped_csp_meta {
                problems.push(
                    "a <meta http-equiv=\"Content-Security-Policy\"> tag was removed; \
                               the preview sets its own policy"
                        .into(),
                );
            }
        } else {
            let split = nb_core::notes::split_front_matter(&file.content);
            if let Some(error) = split.error {
                problems.push(format!("front matter: {error}"));
            }
            if file.content.matches("\n```").count() % 2 != 0 {
                problems.push("a fenced code block is never closed".into());
            }
        }

        let index = self.index.lock().map_err(|_| anyhow!("index poisoned"))?;
        for link in index.outgoing_links(resolved.rel())? {
            if link.target_file.is_none() && !nb_core::notes::is_external(&link.target_raw) {
                problems.push(format!(
                    "line {}: {} does not resolve to a note",
                    link.line, link.target_raw
                ));
            }
        }

        Ok(if problems.is_empty() {
            "No problems found.".into()
        } else {
            problems.join("\n")
        })
    }

    // --- write tools -------------------------------------------------------

    pub fn write_note(
        &self,
        path: &str,
        content: &str,
        expected_hash: Option<&str>,
    ) -> Result<String> {
        let resolved = self.writable(path)?;
        let bytes = content.as_bytes();

        let result = self.lock.with(|| -> Result<String> {
            // A snapshot before every overwrite, so an external agent's change
            // is as recoverable as the app's own.
            let existing = resolved
                .abs()
                .exists()
                .then(|| vault::stat_version(&resolved))
                .transpose()?;
            if existing.is_some() {
                self.snapshots.capture(&resolved, None)?;
            }

            let guard = match (expected_hash, existing) {
                // The caller told us what it last saw. If the file changed
                // since, this refuses rather than overwriting someone's work.
                (Some(hash), Some(current)) => {
                    if current.hash != hash {
                        return Err(anyhow!(
                            "{} changed on disk since you read it (expected {hash}, found {}). \
                             Read it again before writing.",
                            resolved.rel(),
                            current.hash
                        ));
                    }
                    WriteGuard::Expect(current)
                }
                (Some(_), None) => WriteGuard::MustNotExist,
                (None, _) => WriteGuard::Force,
            };
            let version = vault::write_atomic(&resolved, bytes, &guard)?;
            Ok(version.hash)
        })?;

        self.audit.write(
            &self.client_name(),
            "write_note",
            resolved.rel(),
            bytes.len() as u64,
        );
        Ok(format!(
            "Wrote {} ({} bytes). sha256={result}",
            resolved.rel(),
            bytes.len()
        ))
    }

    pub fn rename_note(&self, from: &str, to: &str) -> Result<String> {
        // Both ends are checked: a move *into* a denied folder is as much a
        // write to that folder as creating a file there.
        let source = self.writable(from)?;
        let destination = self.writable(to)?;
        self.lock
            .with(|| vault::rename(&self.root, source.rel(), destination.rel()))?;
        self.audit.write(
            &self.client_name(),
            "rename_note",
            &format!("{} -> {}", source.rel(), destination.rel()),
            0,
        );
        Ok(format!("Renamed {} to {}", source.rel(), destination.rel()))
    }

    pub fn create_folder(&self, path: &str) -> Result<String> {
        let resolved = self.writable(path)?;
        vault::create_folder(&self.root, resolved.rel())?;
        self.audit
            .write(&self.client_name(), "create_folder", resolved.rel(), 0);
        Ok(format!("Created {}", resolved.rel()))
    }

    // --- resources ---------------------------------------------------------

    /// Every note, as an MCP resource. Denied paths are omitted entirely.
    pub fn resources(&self) -> Result<Vec<(String, String)>> {
        let index = self.index.lock().map_err(|_| anyhow!("index poisoned"))?;
        Ok(index
            .all_files()?
            .into_iter()
            .filter(|row| self.policy.may_read(&row.path).is_ok())
            .take(2000)
            .map(|row| (row.path.clone(), row.title))
            .collect())
    }

    fn link_map(&self) -> Result<LinkMap> {
        let index = self.index.lock().map_err(|_| anyhow!("index poisoned"))?;
        Ok(LinkMap::from_paths(
            index.all_files()?.into_iter().map(|r| r.path),
        ))
    }
}

fn parent_of(rel: &str) -> String {
    match rel.rfind('/') {
        Some(i) => rel[..i].to_string(),
        None => String::new(),
    }
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Largest index <= `at` that is a char boundary, so truncation never splits a
/// multi-byte character.
fn floor_char_boundary(s: &str, at: usize) -> usize {
    let mut i = at.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Where this server keeps its own cache and audit log.
pub fn cache_root(vault: &Path) -> PathBuf {
    let key = format!("{:x}", md5ish(vault.to_string_lossy().as_bytes()));
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("app.notebrowse.mcp")
        .join(&key[..16.min(key.len())])
}

/// A short, stable, non-cryptographic digest for naming a cache directory.
/// Not a security boundary — it only has to avoid collisions between vaults.
fn md5ish(bytes: &[u8]) -> u128 {
    let mut hash: u128 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
