//! Filesystem watching with debouncing, rename pairing, and echo suppression.
//!
//! The hard part is not noticing changes; it is *not* noticing our own. When
//! NoteBrowse saves a file the OS reports a modification, and naively reacting
//! to it would reload the buffer the user is typing into. Every write is
//! recorded in the [`WriteJournal`] with its content hash, and an event whose
//! current content matches a journalled hash is dropped exactly once.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use notify::RecursiveMode;
use notify_debouncer_full::{new_debouncer, DebounceEventResult, Debouncer, RecommendedCache};
use serde::{Deserialize, Serialize};

use super::ignore::IgnoreSet;
use super::io::{hash_bytes, is_temp_artifact, WriteJournal};
use super::path::VaultRoot;

/// Debounce window. Long enough to coalesce an editor's write-then-touch
/// sequence, short enough to stay under the 500 ms "watcher event to UI" target.
pub const DEBOUNCE_MS: u64 = 250;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum VaultChange {
    Created { path: String, is_dir: bool },
    Modified { path: String },
    Removed { path: String },
    Renamed { from: String, to: String },
}

impl VaultChange {
    /// Every path this change touches, for cache and index invalidation.
    pub fn paths(&self) -> Vec<&str> {
        match self {
            VaultChange::Created { path, .. }
            | VaultChange::Modified { path }
            | VaultChange::Removed { path } => vec![path.as_str()],
            VaultChange::Renamed { from, to } => vec![from.as_str(), to.as_str()],
        }
    }
}

/// Handle to a running watcher. Dropping it stops watching.
pub struct VaultWatcher {
    _debouncer: Debouncer<notify::RecommendedWatcher, RecommendedCache>,
}

impl VaultWatcher {
    /// Start watching `root` recursively. `on_batch` is called on the watcher
    /// thread with each debounced, filtered batch; keep it short.
    pub fn start(
        root: VaultRoot,
        ignores: Arc<IgnoreSet>,
        journal: Arc<WriteJournal>,
        mut on_batch: impl FnMut(Vec<VaultChange>) + Send + 'static,
    ) -> notify::Result<Self> {
        let watch_root = root.path().to_path_buf();
        let mut debouncer = new_debouncer(
            Duration::from_millis(DEBOUNCE_MS),
            None,
            move |res: DebounceEventResult| match res {
                Ok(events) => {
                    let batch = translate(&root, &ignores, &journal, &events);
                    if !batch.is_empty() {
                        on_batch(batch);
                    }
                }
                Err(errors) => {
                    for e in errors {
                        tracing::warn!(error = %e, "vault watcher error");
                    }
                }
            },
        )?;
        debouncer.watch(&watch_root, RecursiveMode::Recursive)?;
        Ok(Self {
            _debouncer: debouncer,
        })
    }
}

/// Convert raw notify events into vault-relative changes, dropping anything
/// ignored, temporary, outside the vault, or produced by our own writes.
fn translate(
    root: &VaultRoot,
    ignores: &IgnoreSet,
    journal: &WriteJournal,
    events: &[notify_debouncer_full::DebouncedEvent],
) -> Vec<VaultChange> {
    use notify::event::{CreateKind, EventKind, ModifyKind, RemoveKind, RenameMode};

    let mut out: Vec<VaultChange> = Vec::new();

    for ev in events {
        let kind = ev.event.kind;

        // The debouncer pairs `Rename(From)`/`Rename(To)` into a single event
        // carrying both paths.
        if let EventKind::Modify(ModifyKind::Name(RenameMode::Both)) = kind {
            if ev.event.paths.len() == 2 {
                let from = to_rel(root, ignores, &ev.event.paths[0]);
                let to = to_rel(root, ignores, &ev.event.paths[1]);
                match (from, to) {
                    (Some(f), Some(t)) => {
                        // An atomic save renames a temp file over the target.
                        // The temp side is filtered out above, but a rename of
                        // two visible paths still has to be checked: the
                        // destination may hold bytes we just wrote.
                        if is_our_echo(root, journal, &t) {
                            continue;
                        }
                        push(&mut out, VaultChange::Renamed { from: f, to: t });
                    }
                    // Renamed in or out of the vault (or across an ignore
                    // boundary): report it as the half we can see.
                    (Some(f), None) => push(&mut out, VaultChange::Removed { path: f }),
                    (None, Some(t)) => {
                        // This is the shape `write_atomic` produces: the source
                        // is a hidden `.nbtmp` file, the destination is the note.
                        if is_our_echo(root, journal, &t) {
                            continue;
                        }
                        let is_dir = root.resolve(&t).map(|p| p.abs().is_dir()).unwrap_or(false);
                        push(&mut out, VaultChange::Created { path: t, is_dir });
                    }
                    (None, None) => {}
                }
                continue;
            }
        }

        for p in &ev.event.paths {
            let Some(rel) = to_rel(root, ignores, p) else {
                continue;
            };
            match kind {
                EventKind::Create(k) => {
                    if is_our_echo(root, journal, &rel) {
                        continue;
                    }
                    let is_dir = matches!(k, CreateKind::Folder)
                        || root
                            .resolve(&rel)
                            .map(|v| v.abs().is_dir())
                            .unwrap_or(false);
                    push(&mut out, VaultChange::Created { path: rel, is_dir });
                }
                EventKind::Remove(_) => push(&mut out, VaultChange::Removed { path: rel }),
                EventKind::Modify(ModifyKind::Name(_)) => {
                    // An unpaired rename half: whichever side exists tells us which it was.
                    let exists = root
                        .resolve(&rel)
                        .map(|v| v.abs().exists())
                        .unwrap_or(false);
                    if exists {
                        if is_our_echo(root, journal, &rel) {
                            continue;
                        }
                        push(
                            &mut out,
                            VaultChange::Created {
                                path: rel,
                                is_dir: false,
                            },
                        );
                    } else {
                        push(&mut out, VaultChange::Removed { path: rel });
                    }
                }
                EventKind::Modify(_) | EventKind::Any | EventKind::Other => {
                    let exists = root
                        .resolve(&rel)
                        .map(|v| v.abs().exists())
                        .unwrap_or(false);
                    if !exists {
                        push(&mut out, VaultChange::Removed { path: rel });
                    } else {
                        if is_our_echo(root, journal, &rel) {
                            continue;
                        }
                        push(&mut out, VaultChange::Modified { path: rel });
                    }
                }
                EventKind::Access(_) => {}
            }
            let _ = RemoveKind::Any;
        }
    }

    out
}

/// True when the file's current content matches something NoteBrowse just wrote.
fn is_our_echo(root: &VaultRoot, journal: &WriteJournal, rel: &str) -> bool {
    let Ok(vp) = root.resolve(rel) else {
        return false;
    };
    let Ok(bytes) = std::fs::read(vp.abs()) else {
        return false;
    };
    journal.is_ours(rel, &hash_bytes(&bytes))
}

fn to_rel(root: &VaultRoot, ignores: &IgnoreSet, abs: &Path) -> Option<String> {
    if abs
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(is_temp_artifact)
    {
        return None;
    }
    let vp = root.resolve_absolute(abs).ok()?;
    if vp.is_root() || ignores.is_ignored(vp.rel()) {
        return None;
    }
    Some(vp.rel().to_string())
}

/// Append, collapsing an exact duplicate of the previous change.
fn push(out: &mut Vec<VaultChange>, change: VaultChange) {
    if out.last() == Some(&change) {
        return;
    }
    out.push(change);
}
