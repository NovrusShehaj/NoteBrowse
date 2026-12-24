//! Atomic, versioned file IO for vault content.
//!
//! Vault files are user-owned and irreplaceable. Two rules follow from that and
//! are enforced here rather than at call sites:
//!
//! 1. **Never truncate in place.** Every write goes to a temp file in the same
//!    directory, is flushed and fsynced, and is then renamed over the target.
//!    A crash at any point leaves either the old file or the new one intact.
//! 2. **Never write blind.** A write carries the [`FileVersion`] the caller last
//!    read. If the file changed underneath, the write fails with
//!    [`IoError::Conflict`] instead of destroying the other writer's work.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::path::{VaultPath, VaultRoot};

/// Largest file NoteBrowse will load into an editor buffer or index.
pub const MAX_TEXT_FILE_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum IoError {
    #[error("file not found: {0}")]
    NotFound(String),
    #[error("path is a directory: {0}")]
    IsDirectory(String),
    #[error("path already exists: {0}")]
    AlreadyExists(String),
    #[error(
        "file changed on disk since it was read (expected {expected_hash}, found {actual_hash})"
    )]
    Conflict {
        path: String,
        expected_hash: String,
        actual_hash: String,
    },
    #[error("file is {size} bytes, larger than the {limit} byte limit")]
    TooLarge { size: u64, limit: u64 },
    #[error("file is not valid UTF-8: {0}")]
    NotUtf8(String),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("io error on {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

impl IoError {
    fn at(path: &Path, source: std::io::Error) -> Self {
        match source.kind() {
            std::io::ErrorKind::NotFound => IoError::NotFound(path.display().to_string()),
            std::io::ErrorKind::PermissionDenied => {
                IoError::PermissionDenied(path.display().to_string())
            }
            std::io::ErrorKind::AlreadyExists => IoError::AlreadyExists(path.display().to_string()),
            _ => IoError::Io {
                path: path.display().to_string(),
                source,
            },
        }
    }
}

/// Identity of a file at the moment it was read. Cheap to compare and stable
/// across processes, so external editors are detected reliably.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FileVersion {
    /// Milliseconds since the Unix epoch. Informational; `hash` is authoritative.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub mtime_ms: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size: u64,
    /// Lowercase hex SHA-256 of the file bytes.
    pub hash: String,
}

impl FileVersion {
    pub fn of_bytes(bytes: &[u8], mtime_ms: i64) -> Self {
        Self {
            mtime_ms,
            size: bytes.len() as u64,
            hash: hash_bytes(bytes),
        }
    }
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex_lower(h.finalize().as_slice())
}

/// Lowercase hex for a digest. Kept explicit because `sha2` 0.11 no longer
/// implements `LowerHex` for its output array.
pub fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Line ending style, detected on load and preserved on save so NoteBrowse
/// never rewrites a whole file just by opening it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "lowercase")]
pub enum LineEnding {
    #[default]
    Lf,
    Crlf,
}

impl LineEnding {
    pub fn detect(s: &str) -> Self {
        match s.find('\n') {
            Some(i) if i > 0 && s.as_bytes()[i - 1] == b'\r' => LineEnding::Crlf,
            _ => LineEnding::Lf,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            LineEnding::Lf => "\n",
            LineEnding::Crlf => "\r\n",
        }
    }
}

/// A text file loaded from the vault, normalised to LF for editing.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TextFile {
    pub path: String,
    /// Content with line endings normalised to LF and any BOM removed.
    pub content: String,
    pub version: FileVersion,
    pub line_ending: LineEnding,
    pub had_bom: bool,
    /// True when the file could not be decoded as UTF-8 and is therefore opened
    /// read-only. `content` is then a lossy rendering for display only.
    pub read_only: bool,
}

fn mtime_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Read the current version of a file without loading its contents twice.
pub fn stat_version(vp: &VaultPath) -> Result<FileVersion, IoError> {
    let bytes = read_bytes(vp)?;
    let meta = fs::metadata(vp.abs()).map_err(|e| IoError::at(vp.abs(), e))?;
    Ok(FileVersion::of_bytes(&bytes, mtime_ms(&meta)))
}

pub fn read_bytes(vp: &VaultPath) -> Result<Vec<u8>, IoError> {
    let meta = fs::metadata(vp.abs()).map_err(|e| IoError::at(vp.abs(), e))?;
    if meta.is_dir() {
        return Err(IoError::IsDirectory(vp.rel().to_string()));
    }
    if meta.len() > MAX_TEXT_FILE_BYTES {
        return Err(IoError::TooLarge {
            size: meta.len(),
            limit: MAX_TEXT_FILE_BYTES,
        });
    }
    let mut f = File::open(vp.abs()).map_err(|e| IoError::at(vp.abs(), e))?;
    let mut buf = Vec::with_capacity(meta.len() as usize);
    f.read_to_end(&mut buf)
        .map_err(|e| IoError::at(vp.abs(), e))?;
    Ok(buf)
}

/// Read a vault file as text. Non-UTF-8 files are returned lossily and flagged
/// `read_only` so the editor can refuse to save and corrupt them.
pub fn read_text(vp: &VaultPath) -> Result<TextFile, IoError> {
    let bytes = read_bytes(vp)?;
    let meta = fs::metadata(vp.abs()).map_err(|e| IoError::at(vp.abs(), e))?;
    let version = FileVersion::of_bytes(&bytes, mtime_ms(&meta));

    let had_bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let body = if had_bom { &bytes[3..] } else { &bytes[..] };

    let (raw, read_only) = match std::str::from_utf8(body) {
        Ok(s) => (s.to_string(), false),
        Err(_) => (String::from_utf8_lossy(body).into_owned(), true),
    };
    let line_ending = LineEnding::detect(&raw);
    let content = if line_ending == LineEnding::Crlf {
        raw.replace("\r\n", "\n")
    } else {
        raw
    };

    Ok(TextFile {
        path: vp.rel().to_string(),
        content,
        version,
        line_ending,
        had_bom,
        read_only,
    })
}

/// Re-apply the file's original encoding conventions before writing.
pub fn encode_text(content: &str, line_ending: LineEnding, bom: bool) -> Vec<u8> {
    let body = match line_ending {
        LineEnding::Lf => content.to_string(),
        LineEnding::Crlf => content.replace('\n', "\r\n"),
    };
    let mut out = Vec::with_capacity(body.len() + 3);
    if bom {
        out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    out.extend_from_slice(body.as_bytes());
    out
}

/// How a write should treat concurrent modification.
#[derive(Debug, Clone)]
pub enum WriteGuard {
    /// The file must not exist yet.
    MustNotExist,
    /// The file must currently match this version.
    Expect(FileVersion),
    /// Write regardless of the current contents. Only for explicit user
    /// "overwrite / keep mine" actions and rollback from snapshots.
    Force,
}

/// Records every write NoteBrowse performs so the file watcher can recognise
/// and ignore its own echo instead of reloading the buffer the user is typing in.
#[derive(Debug, Default)]
pub struct WriteJournal {
    entries: RwLock<Vec<(String, String, i64)>>,
}

impl WriteJournal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&self, rel: &str, hash: &str) {
        let mut g = self.entries.write().expect("write journal poisoned");
        g.push((rel.to_string(), hash.to_string(), now_ms()));
        Self::prune(&mut g);
    }

    /// True if the bytes currently at `rel` are exactly what NoteBrowse wrote
    /// there within the retention window.
    ///
    /// Deliberately non-consuming. One save can surface as several filesystem
    /// events (a create and a modify, or a rename plus a metadata touch), and
    /// consuming the entry on the first would let the rest through as phantom
    /// external edits. The rule is a statement about content, not about event
    /// counts: if what is on disk is what we last wrote, there is nothing to
    /// reload, however many times the OS mentions it.
    pub fn is_ours(&self, rel: &str, hash: &str) -> bool {
        let mut g = self.entries.write().expect("write journal poisoned");
        Self::prune(&mut g);
        g.iter().any(|(r, h, _)| r == rel && h == hash)
    }

    /// Forget the entry for `rel`, so the next event about it is reported even
    /// if the content still matches. Used when a buffer is closed or a file is
    /// deleted, where "unchanged since our write" stops being meaningful.
    pub fn forget(&self, rel: &str) {
        let mut g = self.entries.write().expect("write journal poisoned");
        g.retain(|(r, _, _)| r != rel);
    }

    fn prune(v: &mut Vec<(String, String, i64)>) {
        let cutoff = now_ms() - 10_000;
        v.retain(|(_, _, t)| *t >= cutoff);
        if v.len() > 4096 {
            let drop = v.len() - 4096;
            v.drain(0..drop);
        }
    }
}

/// Serialises writes within one vault. Cheap to clone; one per open vault.
#[derive(Debug, Clone, Default)]
pub struct VaultWriteLock(Arc<Mutex<()>>);

impl VaultWriteLock {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with<T>(&self, f: impl FnOnce() -> T) -> T {
        let _g = self.0.lock().unwrap_or_else(|p| p.into_inner());
        f()
    }
}

/// Write `bytes` to `vp` atomically, honouring `guard`.
///
/// The temp file is created in the destination directory so the final `rename`
/// is a same-filesystem atomic operation rather than a copy.
pub fn write_atomic(
    vp: &VaultPath,
    bytes: &[u8],
    guard: &WriteGuard,
) -> Result<FileVersion, IoError> {
    write_atomic_journaled(vp, bytes, guard, None)
}

/// As [`write_atomic`], but also records the write in `journal` so the file
/// watcher recognises the resulting filesystem event as our own.
///
/// The journal entry is written *before* the rename publishes the new bytes.
/// Recording afterwards would leave a window in which the watcher sees the file
/// but not the journal entry, and would reload the buffer the user is typing in.
pub fn write_atomic_journaled(
    vp: &VaultPath,
    bytes: &[u8],
    guard: &WriteGuard,
    journal: Option<&WriteJournal>,
) -> Result<FileVersion, IoError> {
    let target = vp.abs();
    let dir = target
        .parent()
        .ok_or_else(|| IoError::NotFound(vp.rel().to_string()))?;

    match guard {
        WriteGuard::MustNotExist => {
            if target.exists() {
                return Err(IoError::AlreadyExists(vp.rel().to_string()));
            }
        }
        WriteGuard::Expect(expected) => {
            let actual = match stat_version(vp) {
                Ok(v) => v,
                Err(IoError::NotFound(_)) => {
                    return Err(IoError::Conflict {
                        path: vp.rel().to_string(),
                        expected_hash: expected.hash.clone(),
                        actual_hash: "<deleted>".into(),
                    })
                }
                Err(e) => return Err(e),
            };
            if actual.hash != expected.hash {
                return Err(IoError::Conflict {
                    path: vp.rel().to_string(),
                    expected_hash: expected.hash.clone(),
                    actual_hash: actual.hash,
                });
            }
        }
        WriteGuard::Force => {}
    }

    fs::create_dir_all(dir).map_err(|e| IoError::at(dir, e))?;

    let tmp = temp_sibling(target);
    {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| IoError::at(&tmp, e))?;
        f.write_all(bytes).map_err(|e| IoError::at(&tmp, e))?;
        f.flush().map_err(|e| IoError::at(&tmp, e))?;
        // Durability: the bytes must be on disk before the rename makes them visible.
        f.sync_all().map_err(|e| IoError::at(&tmp, e))?;
    }

    // Preserve the destination's permissions if it already exists.
    if let Ok(meta) = fs::metadata(target) {
        let _ = fs::set_permissions(&tmp, meta.permissions());
    }

    // Publish our intent before the bytes become visible. A stale entry costs
    // nothing: entries expire, and one is only consumed by an exact hash match.
    let hash = hash_bytes(bytes);
    if let Some(j) = journal {
        j.record(vp.rel(), &hash);
    }

    if let Err(e) = rename_with_retry(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }

    // Persist the directory entry itself (Unix). Best effort: some filesystems
    // and platforms do not support fsync on a directory handle.
    #[cfg(unix)]
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }

    let meta = fs::metadata(target).map_err(|e| IoError::at(target, e))?;
    Ok(FileVersion {
        mtime_ms: mtime_ms(&meta),
        size: bytes.len() as u64,
        hash,
    })
}

/// Windows can transiently fail a rename while an indexer or antivirus holds the
/// target open. Retry briefly before surfacing the error.
fn rename_with_retry(from: &Path, to: &Path) -> Result<(), IoError> {
    let mut last: Option<std::io::Error> = None;
    for attempt in 0..5 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = Some(e);
                if attempt < 4 {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        }
    }
    Err(IoError::at(
        to,
        last.unwrap_or_else(|| std::io::Error::other("rename failed")),
    ))
}

fn temp_sibling(target: &Path) -> PathBuf {
    let dir = target.parent().unwrap_or_else(|| Path::new("."));
    let name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("note");
    // Random enough to avoid collisions between concurrent writers; the leading
    // dot and `.tmp` suffix keep it out of the explorer and the index.
    let token = uuid::Uuid::new_v4().simple().to_string();
    dir.join(format!(".{name}.{}.nbtmp", &token[..12]))
}

/// True for the temp files `write_atomic` creates. The watcher, indexer, and
/// explorer all skip these.
pub fn is_temp_artifact(name: &str) -> bool {
    name.starts_with('.') && name.ends_with(".nbtmp")
}

/// Remove temp files left behind by a crash. Called once when a vault opens.
pub fn cleanup_temp_files(root: &VaultRoot) -> usize {
    let mut removed = 0;
    for entry in walkdir::WalkDir::new(root.path())
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if entry.file_type().is_file() {
            if let Some(name) = entry.file_name().to_str() {
                if is_temp_artifact(name) && fs::remove_file(entry.path()).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    removed
}
