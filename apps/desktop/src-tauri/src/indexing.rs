//! The search index, per vault, kept up to date in the background.
//!
//! Indexing runs on its own thread so that opening a large vault, or saving a
//! note in one, never blocks the window. The thread owns nothing privileged: it
//! reads through the same `VaultRoot` as everything else, and a path the gate
//! refuses is simply not indexed.
//!
//! The index is a *cache*. It lives in the app cache directory, it is rebuilt
//! from the vault if it is missing or corrupt, and nothing in NoteBrowse trusts
//! it for anything but search results and link suggestions.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, RwLock};

use tauri::{AppHandle, Emitter};

use nb_core::index::{full_scan, Index, IndexProgress};
use nb_core::vault::{IgnoreSet, VaultChange, VaultRoot};

use crate::error::{CommandError, CommandResult};

/// Work for the indexing thread.
enum Job {
    FullScan,
    Changes(Vec<VaultChange>),
    Stop,
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ProgressEvent {
    vault_id: String,
    done: u32,
    total: u32,
    current: String,
    complete: bool,
}

pub struct IndexService {
    pub index: Arc<Mutex<Index>>,
    /// A dedicated read-only connection for UI queries. SQLite WAL lets this
    /// read while the indexer thread writes, so a search never queues behind
    /// the write lock held across a full scan.
    ///
    /// Opened lazily and retried: on the very first open of a vault the WAL
    /// sidecar files may not exist yet, and a read-only connection cannot
    /// create them. A query that arrives before the reader can open simply
    /// uses the writer lock; the next query tries again.
    reader: RwLock<Option<Arc<Mutex<Index>>>>,
    db_path: std::path::PathBuf,
    jobs: Sender<Job>,
    /// True once a full scan has finished at least once, so callers can tell
    /// "no results" from "not indexed yet".
    ready: Arc<AtomicBool>,
}

impl IndexService {
    /// Open (or rebuild) the index for a vault and start its worker thread.
    pub fn start(
        app: &AppHandle,
        vault_id: String,
        db_path: std::path::PathBuf,
        root: VaultRoot,
        ignores: Arc<IgnoreSet>,
    ) -> CommandResult<Self> {
        let (index, rebuilt) = Index::open(&db_path)?;
        if rebuilt {
            tracing::info!(vault = %vault_id, "search index was unusable and has been recreated");
        }
        let index = Arc::new(Mutex::new(index));
        let ready = Arc::new(AtomicBool::new(false));

        let (tx, rx) = mpsc::channel::<Job>();
        {
            let index = Arc::clone(&index);
            let ready = Arc::clone(&ready);
            let app = app.clone();
            std::thread::Builder::new()
                .name(format!("nb-index-{vault_id}"))
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        match job {
                            Job::Stop => break,
                            Job::FullScan => {
                                let mut guard = index.lock().expect("index poisoned");
                                let result = full_scan(&mut guard, &root, &ignores, |p| {
                                    emit_progress(&app, &vault_id, &p);
                                });
                                drop(guard);
                                match result {
                                    Ok(summary) => {
                                        ready.store(true, Ordering::SeqCst);
                                        tracing::info!(
                                            vault = %vault_id,
                                            indexed = summary.indexed,
                                            skipped = summary.skipped_unchanged,
                                            removed = summary.removed,
                                            errors = summary.errors,
                                            "index scan finished"
                                        );
                                    }
                                    Err(e) => {
                                        tracing::error!(vault = %vault_id, error = %e, "index scan failed")
                                    }
                                }
                                emit_progress(
                                    &app,
                                    &vault_id,
                                    &IndexProgress {
                                        done: 0,
                                        total: 0,
                                        current: String::new(),
                                        complete: true,
                                    },
                                );
                            }
                            Job::Changes(changes) => {
                                let mut guard = index.lock().expect("index poisoned");
                                if let Err(e) = nb_core::index::apply_changes(
                                    &mut guard,
                                    &root,
                                    &ignores,
                                    &changes,
                                ) {
                                    tracing::warn!(error = %e, "could not apply changes to the index");
                                }
                            }
                        }
                    }
                })
                .map_err(|e| CommandError::internal(format!("index thread: {e}")))?;
        }

        let service = Self {
            index,
            reader: RwLock::new(None),
            db_path,
            jobs: tx,
            ready,
        };
        service.request_full_scan();
        Ok(service)
    }

    pub fn request_full_scan(&self) {
        let _ = self.jobs.send(Job::FullScan);
    }

    pub fn apply(&self, changes: Vec<VaultChange>) {
        let _ = self.jobs.send(Job::Changes(changes));
    }

    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    /// Run a read query. Queries go through the read-only connection when it
    /// is available, so the indexer's write lock is never held across a scan
    /// while the UI waits for a search or quick-open result.
    pub fn with<T>(
        &self,
        f: impl FnOnce(&Index) -> Result<T, nb_core::index::IndexError>,
    ) -> CommandResult<T> {
        if let Some(reader) = self.reader() {
            let guard = reader.lock().expect("index reader poisoned");
            return Ok(f(&guard)?);
        }
        let guard = self.index.lock().expect("index poisoned");
        Ok(f(&guard)?)
    }

    /// The shared read-only connection, opened on first use and retried on
    /// later calls if the first attempt was too early for the WAL sidecars.
    fn reader(&self) -> Option<Arc<Mutex<Index>>> {
        if let Some(existing) = self.reader.read().expect("index reader poisoned").clone() {
            return Some(existing);
        }
        let mut slot = self.reader.write().expect("index reader poisoned");
        if let Some(existing) = slot.clone() {
            return Some(existing);
        }
        let opened = Index::open_read_only(&self.db_path).map(|r| Arc::new(Mutex::new(r)));
        if opened.is_none() {
            tracing::debug!(
                path = %self.db_path.display(),
                "read-only index connection not available yet; using the writer lock"
            );
        }
        *slot = opened.clone();
        opened
    }
}

impl Drop for IndexService {
    fn drop(&mut self) {
        let _ = self.jobs.send(Job::Stop);
    }
}

fn emit_progress(app: &AppHandle, vault_id: &str, progress: &IndexProgress) {
    let _ = app.emit(
        "index:progress",
        ProgressEvent {
            vault_id: vault_id.to_string(),
            done: progress.done,
            total: progress.total,
            current: progress.current.clone(),
            complete: progress.complete,
        },
    );
}
