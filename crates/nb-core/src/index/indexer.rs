//! The incremental indexer.
//!
//! Two entry points: a full scan (first open, or after a forced rebuild) and a
//! per-path update driven by watcher events. Both funnel into `index_one`, so
//! an incrementally maintained index is bit-for-bit equivalent to a fresh full
//! scan — a property the tests assert directly.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::notes::links::RawLink;
use crate::vault::ignore::{is_style_file, EntryKind, IgnoreSet};
use crate::vault::io::{read_bytes, IoError};
use crate::vault::path::VaultRoot;
use crate::vault::tree::walk_files;
use crate::vault::watcher::VaultChange;

use super::db::{Index, IndexError};
use super::extract::extract;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct IndexProgress {
    pub done: u32,
    pub total: u32,
    pub current: String,
    pub complete: bool,
}

/// Result of a scan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanSummary {
    pub indexed: usize,
    pub skipped_unchanged: usize,
    pub removed: usize,
    pub errors: usize,
}

/// Index everything in the vault, skipping files whose `(mtime, size)` already
/// match the database, and dropping rows for files that no longer exist.
pub fn full_scan(
    index: &mut Index,
    root: &VaultRoot,
    ignores: &IgnoreSet,
    mut on_progress: impl FnMut(IndexProgress),
) -> Result<ScanSummary, IndexError> {
    let mut summary = ScanSummary::default();
    let known = index.file_signatures()?;

    let mut present: Vec<(String, i64, u64)> = Vec::new();
    walk_files(root, ignores, |rel, md| {
        let mtime = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        present.push((rel.to_string(), mtime, md.len()));
    });

    let total = present.len() as u32;
    let mut done = 0u32;
    let mut last_emit = std::time::Instant::now();

    for (rel, mtime, size) in &present {
        done += 1;
        if known.get(rel) == Some(&(*mtime, *size)) {
            summary.skipped_unchanged += 1;
        } else {
            match index_one(index, root, rel) {
                Ok(()) => summary.indexed += 1,
                Err(_) => summary.errors += 1,
            }
        }
        // Progress at ~5 Hz keeps the UI responsive without flooding the bridge.
        if last_emit.elapsed().as_millis() >= 200 || done == total {
            on_progress(IndexProgress {
                done,
                total,
                current: rel.clone(),
                complete: false,
            });
            last_emit = std::time::Instant::now();
        }
    }

    let present_set: std::collections::HashSet<&str> =
        present.iter().map(|(p, _, _)| p.as_str()).collect();
    for gone in known.keys().filter(|p| !present_set.contains(p.as_str())) {
        index.remove_file(gone)?;
        summary.removed += 1;
    }

    // Links can only be resolved once every file is known, so this runs last.
    resolve_links(index)?;

    on_progress(IndexProgress {
        done: total,
        total,
        current: String::new(),
        complete: true,
    });
    Ok(summary)
}

/// Apply a batch of watcher changes.
pub fn apply_changes(
    index: &mut Index,
    root: &VaultRoot,
    ignores: &IgnoreSet,
    changes: &[VaultChange],
) -> Result<ScanSummary, IndexError> {
    let mut summary = ScanSummary::default();
    let mut touched_links = false;

    for change in changes {
        match change {
            VaultChange::Created { path, is_dir } => {
                if *is_dir {
                    // A directory can appear with contents already in it.
                    if let Ok(vp) = root.resolve(path) {
                        walk_dir_into(index, root, ignores, vp.rel(), &mut summary);
                    }
                } else if !ignores.is_ignored(path) {
                    match index_one(index, root, path) {
                        Ok(()) => summary.indexed += 1,
                        Err(_) => summary.errors += 1,
                    }
                }
                touched_links = true;
            }
            VaultChange::Modified { path } => {
                if !ignores.is_ignored(path) {
                    match index_one(index, root, path) {
                        Ok(()) => summary.indexed += 1,
                        Err(_) => summary.errors += 1,
                    }
                    touched_links = true;
                }
            }
            VaultChange::Removed { path } => {
                index.remove_file(path)?;
                remove_subtree(index, path)?;
                summary.removed += 1;
                touched_links = true;
            }
            VaultChange::Renamed { from, to } => {
                index.remove_file(from)?;
                remove_subtree(index, from)?;
                if !ignores.is_ignored(to) {
                    if let Ok(vp) = root.resolve(to) {
                        if vp.abs().is_dir() {
                            walk_dir_into(index, root, ignores, vp.rel(), &mut summary);
                        } else {
                            let _ = index_one(index, root, to);
                            summary.indexed += 1;
                        }
                    }
                }
                summary.removed += 1;
                touched_links = true;
            }
        }
    }

    if touched_links {
        resolve_links(index)?;
    }
    Ok(summary)
}

fn walk_dir_into(
    index: &mut Index,
    root: &VaultRoot,
    ignores: &IgnoreSet,
    dir_rel: &str,
    summary: &mut ScanSummary,
) {
    let Ok(vp) = root.resolve(dir_rel) else {
        return;
    };
    if !vp.abs().is_dir() {
        return;
    }
    let mut files = Vec::new();
    walk_files(root, ignores, |rel, _| {
        if rel == dir_rel || rel.starts_with(&format!("{dir_rel}/")) || dir_rel.is_empty() {
            files.push(rel.to_string());
        }
    });
    for rel in files {
        match index_one(index, root, &rel) {
            Ok(()) => summary.indexed += 1,
            Err(_) => summary.errors += 1,
        }
    }
}

fn remove_subtree(index: &mut Index, prefix: &str) -> Result<(), IndexError> {
    let doomed: Vec<String> = index
        .all_files()?
        .into_iter()
        .map(|f| f.path)
        .filter(|p| p.starts_with(&format!("{prefix}/")))
        .collect();
    for p in doomed {
        index.remove_file(&p)?;
    }
    Ok(())
}

/// Index a single file.
pub fn index_one(index: &mut Index, root: &VaultRoot, rel: &str) -> Result<(), IndexError> {
    let Ok(vp) = root.resolve(rel) else {
        // A path the gate rejects is not indexed; it also cannot be opened, so
        // there is nothing to show the user.
        return Ok(());
    };
    let md = match std::fs::metadata(vp.abs()) {
        Ok(m) => m,
        Err(_) => return index.remove_file(rel),
    };
    if md.is_dir() {
        return Ok(());
    }

    let name = vp.file_name().unwrap_or_default();
    let kind = EntryKind::of_file(name);
    let ext = vp.ext().unwrap_or_default();
    let mtime = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    // Assets and oversized files are recorded by name only.
    if kind == EntryKind::Asset || md.len() > crate::vault::io::MAX_TEXT_FILE_BYTES {
        return index.upsert_file(
            rel,
            &vp.ci_key(),
            kind,
            &ext,
            md.len(),
            mtime,
            "",
            None,
            &|_: &RawLink| None,
        );
    }

    let bytes = match read_bytes(&vp) {
        Ok(b) => b,
        Err(IoError::TooLarge { .. }) => {
            return index.upsert_file(
                rel,
                &vp.ci_key(),
                kind,
                &ext,
                md.len(),
                mtime,
                "",
                None,
                &|_| None,
            )
        }
        Err(e) => return index.mark_error(rel, &vp.ci_key(), &e.to_string()),
    };
    let Ok(text) = String::from_utf8(bytes.clone()) else {
        return index.mark_error(rel, &vp.ci_key(), "file is not valid UTF-8");
    };
    let hash = crate::vault::io::hash_bytes(&bytes);

    if is_style_file(name) {
        let diagnostics = crate::styles::diagnostics::check(rel, &text);
        let _ = diagnostics;
    }

    let extracted = extract(kind, rel, &text);
    // Links are resolved in a second pass once every file is known.
    index.upsert_file(
        rel,
        &vp.ci_key(),
        kind,
        &ext,
        md.len(),
        mtime,
        &hash,
        Some(&extracted),
        &|_: &RawLink| None,
    )
}

/// Second pass: resolve every link now that the file table is complete.
pub fn resolve_links(index: &mut Index) -> Result<(), IndexError> {
    // `resolve_note` needs `&Index` while `relink` needs `&mut Index`, so the
    // resolution table is materialised first.
    let files: Vec<String> = index.all_files()?.into_iter().map(|f| f.path).collect();
    let by_lower: std::collections::HashMap<String, String> = files
        .iter()
        .map(|p| (p.to_lowercase(), p.clone()))
        .collect();
    let mut by_stem: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for p in &files {
        let name = p.rsplit('/').next().unwrap_or(p).to_lowercase();
        let stem = name
            .rsplit_once('.')
            .map(|(b, _)| b.to_string())
            .unwrap_or(name.clone());
        by_stem.entry(stem).or_default().push(p.clone());
        by_stem.entry(name).or_default().push(p.clone());
    }
    for v in by_stem.values_mut() {
        v.sort_by_key(|p| (p.len(), p.clone()));
        v.dedup();
    }
    let by_lower = Arc::new(by_lower);
    let by_stem = Arc::new(by_stem);

    index.relink(&move |target: &str, from_dir: &str| {
        if crate::notes::links::is_external(target) || target.starts_with('#') {
            return None;
        }
        let normalized = crate::notes::links::normalize_target(target);
        let normalized = normalized
            .split('#')
            .next()
            .unwrap_or(&normalized)
            .to_string();
        if normalized.is_empty() {
            return None;
        }
        let joined = crate::notes::links::join_relative(from_dir, &normalized);
        for candidate in [
            joined.clone(),
            format!("{joined}.md"),
            format!("{joined}.html"),
            normalized.clone(),
            format!("{normalized}.md"),
            format!("{normalized}.html"),
        ] {
            if let Some(p) = by_lower.get(&candidate.to_lowercase()) {
                return Some(p.clone());
            }
        }
        let stem = normalized
            .rsplit('/')
            .next()
            .unwrap_or(&normalized)
            .to_lowercase();
        let stem = stem.strip_suffix(".md").unwrap_or(&stem);
        by_stem.get(stem).and_then(|v| v.first().cloned())
    })
}
