//! Content-addressed snapshot history.
//!
//! A snapshot is taken before every agent-applied change and (debounced) on
//! save, so that "undo the agent's change set" and "recover the version from
//! ten minutes ago" are both cheap. Snapshots live in the app data directory,
//! never in the vault: they are rebuildable machine state, and putting them in
//! the vault would pollute the user's git history.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::io::{hex_lower, now_ms, FileVersion};
use super::path::VaultPath;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SnapshotConfig {
    pub keep_per_file: usize,
    pub retention_days: i64,
    pub max_total_bytes: u64,
}

impl Default for SnapshotConfig {
    fn default() -> Self {
        Self {
            keep_per_file: 25,
            retention_days: 7,
            max_total_bytes: 200 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SnapshotEntry {
    /// Opaque id; also the on-disk file name.
    pub id: String,
    /// Vault-relative path this snapshot is of.
    pub path: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub taken_at_ms: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size: u64,
    pub content_hash: String,
    /// Set when the snapshot was taken as part of an agent change set.
    pub change_set_id: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("snapshot store io error: {0}")]
    Io(String),
    #[error("snapshot {0} not found")]
    NotFound(String),
}

/// Per-vault snapshot store rooted at `<appdata>/history/<vaultId>/`.
#[derive(Debug, Clone)]
pub struct SnapshotStore {
    dir: PathBuf,
    config: SnapshotConfig,
}

impl SnapshotStore {
    pub fn new(dir: impl Into<PathBuf>, config: SnapshotConfig) -> Result<Self, SnapshotError> {
        let dir = dir.into();
        fs::create_dir_all(&dir).map_err(|e| SnapshotError::Io(e.to_string()))?;
        Ok(Self { dir, config })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn bucket(&self, rel: &str) -> PathBuf {
        // Bucket by a hash of the path so arbitrary note names never become
        // directory names in the store.
        let mut h = Sha256::new();
        h.update(rel.as_bytes());
        let digest = hex_lower(h.finalize().as_slice());
        self.dir.join(&digest[..16])
    }

    /// Capture the current contents of `vp`. A missing file records an empty
    /// "did not exist" snapshot so that undoing a *create* can delete it again.
    pub fn capture(
        &self,
        vp: &VaultPath,
        change_set_id: Option<&str>,
    ) -> Result<SnapshotEntry, SnapshotError> {
        let bytes = fs::read(vp.abs()).unwrap_or_default();
        let existed = vp.abs().exists();
        let bucket = self.bucket(vp.rel());
        fs::create_dir_all(&bucket).map_err(|e| SnapshotError::Io(e.to_string()))?;

        let taken_at_ms = now_ms();
        let id = format!("{}-{}", taken_at_ms, uuid::Uuid::new_v4().simple());
        fs::write(bucket.join(format!("{id}.blob")), &bytes)
            .map_err(|e| SnapshotError::Io(e.to_string()))?;

        let entry = SnapshotEntry {
            id: id.clone(),
            path: vp.rel().to_string(),
            taken_at_ms,
            size: bytes.len() as u64,
            content_hash: if existed {
                FileVersion::of_bytes(&bytes, taken_at_ms).hash
            } else {
                // Sentinel meaning "the file did not exist at this point".
                ABSENT.to_string()
            },
            change_set_id: change_set_id.map(str::to_string),
        };
        let meta =
            serde_json::to_vec_pretty(&entry).map_err(|e| SnapshotError::Io(e.to_string()))?;
        fs::write(bucket.join(format!("{id}.json")), meta)
            .map_err(|e| SnapshotError::Io(e.to_string()))?;

        self.prune(vp.rel())?;
        Ok(entry)
    }

    /// Read back the bytes of a snapshot. `None` means the file did not exist
    /// when the snapshot was taken, so restoring it means deleting the file.
    pub fn read(&self, rel: &str, id: &str) -> Result<Option<Vec<u8>>, SnapshotError> {
        let bucket = self.bucket(rel);
        let meta_path = bucket.join(format!("{id}.json"));
        let raw = fs::read(&meta_path).map_err(|_| SnapshotError::NotFound(id.to_string()))?;
        let entry: SnapshotEntry =
            serde_json::from_slice(&raw).map_err(|e| SnapshotError::Io(e.to_string()))?;
        if entry.content_hash == ABSENT {
            return Ok(None);
        }
        let bytes = fs::read(bucket.join(format!("{id}.blob")))
            .map_err(|_| SnapshotError::NotFound(id.to_string()))?;
        Ok(Some(bytes))
    }

    /// Snapshots for one file, newest first.
    pub fn list(&self, rel: &str) -> Vec<SnapshotEntry> {
        let mut entries = Vec::new();
        let bucket = self.bucket(rel);
        let Ok(rd) = fs::read_dir(&bucket) else {
            return entries;
        };
        for item in rd.filter_map(Result::ok) {
            let p = item.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if let Ok(raw) = fs::read(&p) {
                if let Ok(e) = serde_json::from_slice::<SnapshotEntry>(&raw) {
                    entries.push(e);
                }
            }
        }
        entries.sort_by(|a, b| b.taken_at_ms.cmp(&a.taken_at_ms).then(b.id.cmp(&a.id)));
        entries
    }

    /// Enforce per-file count and age limits, then the global size cap.
    fn prune(&self, rel: &str) -> Result<(), SnapshotError> {
        let bucket = self.bucket(rel);
        let mut entries = self.list(rel);
        let cutoff = now_ms() - self.config.retention_days * 86_400_000;

        let mut doomed: Vec<SnapshotEntry> = Vec::new();
        if entries.len() > self.config.keep_per_file {
            doomed.extend(entries.split_off(self.config.keep_per_file));
        }
        // Always keep at least one snapshot even if it is older than the window.
        let keep_one = entries.len() <= 1;
        if !keep_one {
            let (fresh, stale): (Vec<_>, Vec<_>) =
                entries.into_iter().partition(|e| e.taken_at_ms >= cutoff);
            if !fresh.is_empty() {
                doomed.extend(stale);
            }
        }
        for e in doomed {
            let _ = fs::remove_file(bucket.join(format!("{}.blob", e.id)));
            let _ = fs::remove_file(bucket.join(format!("{}.json", e.id)));
        }
        self.enforce_size_cap();
        Ok(())
    }

    /// Delete oldest snapshots across all files until under the size cap.
    fn enforce_size_cap(&self) {
        let mut all: Vec<(i64, PathBuf, u64)> = Vec::new();
        let mut total = 0u64;
        let Ok(buckets) = fs::read_dir(&self.dir) else {
            return;
        };
        for b in buckets.filter_map(Result::ok) {
            let Ok(rd) = fs::read_dir(b.path()) else {
                continue;
            };
            for f in rd.filter_map(Result::ok) {
                let p = f.path();
                if p.extension().and_then(|s| s.to_str()) != Some("blob") {
                    continue;
                }
                let size = f.metadata().map(|m| m.len()).unwrap_or(0);
                total += size;
                let ts = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.split('-').next())
                    .and_then(|s| s.parse::<i64>().ok())
                    .unwrap_or(0);
                all.push((ts, p, size));
            }
        }
        if total <= self.config.max_total_bytes {
            return;
        }
        all.sort_by_key(|(ts, _, _)| *ts);
        for (_, blob, size) in all {
            if total <= self.config.max_total_bytes {
                break;
            }
            let _ = fs::remove_file(&blob);
            let _ = fs::remove_file(blob.with_extension("json"));
            total = total.saturating_sub(size);
        }
    }
}

/// `content_hash` value marking "the file did not exist".
pub const ABSENT: &str = "__absent__";
