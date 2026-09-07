//! Change sets: the only way an agent's output reaches the user's files.
//!
//! A model produces *proposals*, never writes. A [`ChangeSet`] is that proposal
//! in structured form: a list of operations plus the versions the model saw
//! when it made them. Nothing in this module trusts the model to have looked at
//! a current file, to have stayed inside the vault, or to have described its
//! own changes honestly:
//!
//! - Every path is re-resolved through [`VaultRoot::resolve`], so a proposal is
//!   subject to exactly the same boundary as a click in the UI.
//! - [`validate`] re-reads the vault and refuses a change set whose base
//!   versions no longer match, so an edit computed against stale content cannot
//!   silently overwrite what the user typed in the meantime.
//! - [`apply`] snapshots every file it is about to touch *before* touching it,
//!   writes atomically, and on any failure walks its own journal backwards to
//!   put the vault back the way it found it.
//! - [`undo`] runs that same reversal on demand, which is what the Undo button
//!   in the review UI calls.
//!
//! Authorisation is not decided here. [`ChangeSet::touched_paths`] is what the
//! caller feeds to [`crate::policy::authorize`]; this module runs only after a
//! decision has been made.
//!
//! # Renames
//!
//! `Rename` moves a single file. Renaming a directory as part of a change set
//! is refused: a subtree move interacts with the other operations in ways that
//! cannot be rolled back from per-file snapshots, and the user-driven rename in
//! [`crate::vault::ops::rename`] handles folders directly.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;

use serde::{Deserialize, Serialize};

use crate::vault::io::{
    encode_text, hash_bytes, now_ms, read_bytes, stat_version, write_atomic_journaled, FileVersion,
    IoError, LineEnding, VaultWriteLock, WriteGuard, WriteJournal,
};
use crate::vault::path::{PathError, VaultPath, VaultRoot};
use crate::vault::snapshots::SnapshotStore;

/// Upper bound on operations in one change set. A proposal larger than this is
/// not reviewable, and an unreviewable change is not a change the user consented
/// to in any meaningful sense.
pub const MAX_OPS: usize = 200;

/// Largest diff kept in a preview, in bytes. Beyond this the preview is
/// truncated; the change itself is unaffected.
pub const MAX_DIFF_BYTES: usize = 128 * 1024;

/// Above this combined size, a line diff costs more than the preview is worth,
/// so the preview reports the change as a whole-file replacement instead. Only
/// the display is affected; the bytes written are the same either way.
pub const MAX_DIFF_INPUT_BYTES: usize = 1024 * 1024;

/// A diff that has not finished by now is abandoned and reported as a
/// whole-file replacement. Reviewing a change must never hang the UI.
const DIFF_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1500);

// ---------------------------------------------------------------------------
// The model
// ---------------------------------------------------------------------------

/// One line-anchored replacement inside a file.
///
/// `before` and `after` are line sequences joined with LF. The empty string
/// means *no lines*: an empty `before` inserts, an empty `after` deletes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    /// 1-based line number at which `before` starts. For a pure insertion, the
    /// line the new text is placed before.
    pub start_line: usize,
    /// The exact text expected at `start_line`. Checked against the file as it
    /// is on disk right now, not as the model remembers it.
    pub before: String,
    pub after: String,
}

/// How an edit describes itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "mode",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Edit {
    /// Replace the whole file.
    Full { content: String },
    /// Replace specific line ranges. Hunks may not overlap.
    Hunks { hunks: Vec<Hunk> },
}

/// A single operation. Deliberately small and closed: there is no "run this" and
/// no "delete that" — destructive removal stays a user action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "op", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum ChangeOp {
    Create { path: String, content: String },
    Edit { path: String, edit: Edit },
    Rename { from: String, to: String },
    Mkdir { path: String },
}

impl ChangeOp {
    pub fn kind(&self) -> &'static str {
        match self {
            ChangeOp::Create { .. } => "create",
            ChangeOp::Edit { .. } => "edit",
            ChangeOp::Rename { .. } => "rename",
            ChangeOp::Mkdir { .. } => "mkdir",
        }
    }

    /// Vault-relative paths this operation touches, in the order they appear.
    pub fn paths(&self) -> Vec<&str> {
        match self {
            ChangeOp::Create { path, .. }
            | ChangeOp::Edit { path, .. }
            | ChangeOp::Mkdir { path } => vec![path.as_str()],
            ChangeOp::Rename { from, to } => vec![from.as_str(), to.as_str()],
        }
    }
}

/// A proposal awaiting review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ChangeSet {
    pub id: String,
    /// One line for the review card. Free text from the model; display only.
    #[serde(default)]
    pub summary: String,
    pub ops: Vec<ChangeOp>,
    /// The version of each file as it was when the change set was built. A file
    /// whose hash no longer matches is a conflict, not something to overwrite.
    #[serde(default)]
    pub base_versions: BTreeMap<String, FileVersion>,
}

impl ChangeSet {
    pub fn new(summary: impl Into<String>, ops: Vec<ChangeOp>) -> Self {
        Self {
            id: uuid::Uuid::new_v4().simple().to_string(),
            summary: summary.into(),
            ops,
            base_versions: BTreeMap::new(),
        }
    }

    /// Every path the change set touches, de-duplicated, for the policy engine.
    pub fn touched_paths(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for op in &self.ops {
            for p in op.paths() {
                if seen.insert(p.to_string()) {
                    out.push(p.to_string());
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum ChangeError {
    #[error("change set is empty")]
    Empty,
    #[error("change set has {count} operations; the limit is {MAX_OPS}")]
    TooManyOps { count: usize },
    #[error("op {index}: {path} is outside the vault or not a legal vault path: {source}")]
    Path {
        index: usize,
        path: String,
        #[source]
        source: PathError,
    },
    #[error("op {index}: {path} changed on disk since the change was proposed")]
    Conflict {
        index: usize,
        path: String,
        expected: String,
        actual: String,
    },
    #[error("op {index}: {path} already exists")]
    AlreadyExists { index: usize, path: String },
    #[error("op {index}: {path} does not exist")]
    NotFound { index: usize, path: String },
    #[error("op {index}: {path} is a directory")]
    IsDirectory { index: usize, path: String },
    #[error("op {index}: {path} is not valid UTF-8 text and cannot be edited")]
    NotText { index: usize, path: String },
    #[error("op {index}: {path} line {start_line}: {detail}")]
    HunkMismatch {
        index: usize,
        path: String,
        start_line: usize,
        detail: String,
    },
    #[error("op {index}: hunks overlap at line {start_line}")]
    OverlappingHunks { index: usize, start_line: usize },
    #[error("op {index}: renaming the folder {path} is not supported in a change set")]
    RenameDirectory { index: usize, path: String },
    #[error("op {index}: {path} is the vault root")]
    IsVaultRoot { index: usize, path: String },
    #[error("op {index}: {path}: {source}")]
    Io {
        index: usize,
        path: String,
        #[source]
        source: IoError,
    },
    #[error("{context}: {detail}")]
    Fs { context: String, detail: String },
    #[error("change set could not be applied and the vault was restored")]
    RolledBack {
        #[source]
        cause: Box<ChangeError>,
    },
    #[error("change set failed and rollback also failed: {detail}")]
    RollbackFailed {
        detail: String,
        cause: Box<ChangeError>,
    },
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

/// What one operation will do, once the vault has actually been consulted.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct OpPreview {
    pub index: usize,
    pub kind: String,
    pub path: String,
    /// Set for renames.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub lines_added: usize,
    pub lines_removed: usize,
    /// Unified diff for the review UI. Truncated at [`MAX_DIFF_BYTES`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub diff: String,
    pub diff_truncated: bool,
}

/// A validated change set: what will happen, and the exact bytes that will be
/// written. Produced by [`validate`] and consumed by [`apply`].
#[derive(Debug, Clone)]
pub struct Plan {
    pub change_set_id: String,
    pub previews: Vec<OpPreview>,
    actions: Vec<Action>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }
    pub fn len(&self) -> usize {
        self.actions.len()
    }
    /// Every file the plan will write, create, or move, for display and audit.
    pub fn touched(&self) -> Vec<String> {
        let mut out = Vec::new();
        for a in &self.actions {
            match a {
                Action::Write { rel, .. } | Action::Mkdir { rel, .. } => out.push(rel.clone()),
                Action::Rename { from, to, .. } => {
                    out.push(from.clone());
                    out.push(to.clone());
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone)]
enum Action {
    /// Final bytes for a file, already re-encoded in the file's own conventions.
    Write {
        index: usize,
        rel: String,
        bytes: Vec<u8>,
        guard: WriteGuard,
    },
    Rename {
        index: usize,
        from: String,
        to: String,
    },
    Mkdir {
        index: usize,
        rel: String,
    },
}

/// Text decoded from the vault, remembering how to put it back exactly.
#[derive(Debug, Clone)]
struct Decoded {
    content: String,
    line_ending: LineEnding,
    had_bom: bool,
}

fn decode(bytes: &[u8], index: usize, path: &str) -> Result<Decoded, ChangeError> {
    let had_bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let body = if had_bom { &bytes[3..] } else { bytes };
    let raw = std::str::from_utf8(body).map_err(|_| ChangeError::NotText {
        index,
        path: path.to_string(),
    })?;
    let line_ending = LineEnding::detect(raw);
    let content = if line_ending == LineEnding::Crlf {
        raw.replace("\r\n", "\n")
    } else {
        raw.to_string()
    };
    Ok(Decoded {
        content,
        line_ending,
        had_bom,
    })
}

/// The vault as the plan will have left it, built up operation by operation so
/// that later operations see the effects of earlier ones.
struct Sim<'a> {
    root: &'a VaultRoot,
    /// `Some(bytes)` present, `None` known absent. Absence of a key means "ask
    /// the filesystem".
    files: HashMap<String, Option<Vec<u8>>>,
    dirs: HashSet<String>,
}

impl<'a> Sim<'a> {
    fn new(root: &'a VaultRoot) -> Self {
        Self {
            root,
            files: HashMap::new(),
            dirs: HashSet::new(),
        }
    }

    fn resolve(&self, index: usize, rel: &str) -> Result<VaultPath, ChangeError> {
        self.root.resolve(rel).map_err(|source| ChangeError::Path {
            index,
            path: rel.to_string(),
            source,
        })
    }

    fn exists(&self, vp: &VaultPath) -> bool {
        match self.files.get(vp.rel()) {
            Some(state) => state.is_some(),
            None => vp.abs().exists(),
        }
    }

    fn is_dir(&self, vp: &VaultPath) -> bool {
        if self.dirs.contains(vp.rel()) {
            return true;
        }
        // A path the plan has written to is a file, whatever is on disk.
        if matches!(self.files.get(vp.rel()), Some(Some(_))) {
            return false;
        }
        vp.abs().is_dir()
    }

    fn read(&self, index: usize, vp: &VaultPath) -> Result<Vec<u8>, ChangeError> {
        match self.files.get(vp.rel()) {
            Some(Some(bytes)) => Ok(bytes.clone()),
            Some(None) => Err(ChangeError::NotFound {
                index,
                path: vp.rel().to_string(),
            }),
            None => read_bytes(vp).map_err(|source| ChangeError::Io {
                index,
                path: vp.rel().to_string(),
                source,
            }),
        }
    }

    /// True once the plan itself has written this path, in which case the guard
    /// for a later write must not expect the on-disk version.
    fn written_by_plan(&self, rel: &str) -> bool {
        self.files.contains_key(rel)
    }
}

/// Re-read the vault and work out exactly what the change set would do.
///
/// Called before review (so the user sees a diff against current content) and
/// again inside [`apply`] under the write lock, so the check and the write are
/// not separated by a window in which the user can save.
pub fn validate(root: &VaultRoot, cs: &ChangeSet) -> Result<Plan, ChangeError> {
    if cs.ops.is_empty() {
        return Err(ChangeError::Empty);
    }
    if cs.ops.len() > MAX_OPS {
        return Err(ChangeError::TooManyOps {
            count: cs.ops.len(),
        });
    }

    let mut sim = Sim::new(root);
    let mut actions = Vec::new();
    let mut previews = Vec::new();

    for (index, op) in cs.ops.iter().enumerate() {
        match op {
            ChangeOp::Mkdir { path } => {
                let vp = sim.resolve(index, path)?;
                if vp.is_root() {
                    return Err(ChangeError::IsVaultRoot {
                        index,
                        path: path.clone(),
                    });
                }
                if sim.exists(&vp) && !sim.is_dir(&vp) {
                    return Err(ChangeError::AlreadyExists {
                        index,
                        path: path.clone(),
                    });
                }
                if !sim.is_dir(&vp) {
                    actions.push(Action::Mkdir {
                        index,
                        rel: vp.rel().to_string(),
                    });
                    previews.push(OpPreview {
                        index,
                        kind: "mkdir".into(),
                        path: vp.rel().to_string(),
                        from: None,
                        lines_added: 0,
                        lines_removed: 0,
                        diff: String::new(),
                        diff_truncated: false,
                    });
                }
                for d in vp.ancestor_dirs() {
                    sim.dirs.insert(d);
                }
                sim.dirs.insert(vp.rel().to_string());
            }

            ChangeOp::Create { path, content } => {
                let vp = sim.resolve(index, path)?;
                if vp.is_root() {
                    return Err(ChangeError::IsVaultRoot {
                        index,
                        path: path.clone(),
                    });
                }
                if sim.exists(&vp) {
                    return Err(ChangeError::AlreadyExists {
                        index,
                        path: path.clone(),
                    });
                }
                // A new file is written LF-only, without a BOM.
                let bytes = encode_text(content, LineEnding::Lf, false);
                previews.push(preview_for(index, "create", vp.rel(), None, "", content));
                actions.push(Action::Write {
                    index,
                    rel: vp.rel().to_string(),
                    bytes: bytes.clone(),
                    guard: if sim.written_by_plan(vp.rel()) {
                        WriteGuard::Force
                    } else {
                        WriteGuard::MustNotExist
                    },
                });
                sim.files.insert(vp.rel().to_string(), Some(bytes));
            }

            ChangeOp::Edit { path, edit } => {
                let vp = sim.resolve(index, path)?;
                if !sim.exists(&vp) {
                    return Err(ChangeError::NotFound {
                        index,
                        path: path.clone(),
                    });
                }
                if sim.is_dir(&vp) {
                    return Err(ChangeError::IsDirectory {
                        index,
                        path: path.clone(),
                    });
                }
                let from_plan = sim.written_by_plan(vp.rel());
                let current = sim.read(index, &vp)?;

                // Conflict detection against what the model actually saw. Only
                // meaningful for content the plan has not itself produced.
                if !from_plan {
                    if let Some(base) = cs.base_versions.get(vp.rel()) {
                        let actual = hash_bytes(&current);
                        if actual != base.hash {
                            return Err(ChangeError::Conflict {
                                index,
                                path: vp.rel().to_string(),
                                expected: base.hash.clone(),
                                actual,
                            });
                        }
                    }
                }

                let decoded = decode(&current, index, vp.rel())?;
                let updated = match edit {
                    Edit::Full { content } => content.clone(),
                    Edit::Hunks { hunks } => apply_hunks(index, vp.rel(), &decoded.content, hunks)?,
                };
                let bytes = encode_text(&updated, decoded.line_ending, decoded.had_bom);
                previews.push(preview_for(
                    index,
                    "edit",
                    vp.rel(),
                    None,
                    &decoded.content,
                    &updated,
                ));

                let guard = if from_plan {
                    WriteGuard::Force
                } else {
                    match stat_version(&vp) {
                        Ok(v) => WriteGuard::Expect(v),
                        Err(source) => {
                            return Err(ChangeError::Io {
                                index,
                                path: vp.rel().to_string(),
                                source,
                            })
                        }
                    }
                };
                actions.push(Action::Write {
                    index,
                    rel: vp.rel().to_string(),
                    bytes: bytes.clone(),
                    guard,
                });
                sim.files.insert(vp.rel().to_string(), Some(bytes));
            }

            ChangeOp::Rename { from, to } => {
                let from_vp = sim.resolve(index, from)?;
                let to_vp = sim.resolve(index, to)?;
                if from_vp.is_root() || to_vp.is_root() {
                    return Err(ChangeError::IsVaultRoot {
                        index,
                        path: from.clone(),
                    });
                }
                if !sim.exists(&from_vp) {
                    return Err(ChangeError::NotFound {
                        index,
                        path: from.clone(),
                    });
                }
                if sim.is_dir(&from_vp) {
                    return Err(ChangeError::RenameDirectory {
                        index,
                        path: from.clone(),
                    });
                }
                if from_vp.rel() != to_vp.rel() && sim.exists(&to_vp) {
                    return Err(ChangeError::AlreadyExists {
                        index,
                        path: to.clone(),
                    });
                }
                if let Some(base) = cs.base_versions.get(from_vp.rel()) {
                    if !sim.written_by_plan(from_vp.rel()) {
                        let actual = hash_bytes(&sim.read(index, &from_vp)?);
                        if actual != base.hash {
                            return Err(ChangeError::Conflict {
                                index,
                                path: from_vp.rel().to_string(),
                                expected: base.hash.clone(),
                                actual,
                            });
                        }
                    }
                }
                let bytes = sim.read(index, &from_vp)?;
                previews.push(OpPreview {
                    index,
                    kind: "rename".into(),
                    path: to_vp.rel().to_string(),
                    from: Some(from_vp.rel().to_string()),
                    lines_added: 0,
                    lines_removed: 0,
                    diff: String::new(),
                    diff_truncated: false,
                });
                actions.push(Action::Rename {
                    index,
                    from: from_vp.rel().to_string(),
                    to: to_vp.rel().to_string(),
                });
                sim.files.insert(from_vp.rel().to_string(), None);
                sim.files.insert(to_vp.rel().to_string(), Some(bytes));
            }
        }
    }

    Ok(Plan {
        change_set_id: cs.id.clone(),
        previews,
        actions,
    })
}

fn apply_hunks(
    index: usize,
    path: &str,
    content: &str,
    hunks: &[Hunk],
) -> Result<String, ChangeError> {
    let lines: Vec<&str> = content.split('\n').collect();

    let mut ordered: Vec<(usize, &Hunk)> = hunks.iter().map(|h| (h.start_line, h)).collect();
    ordered.sort_by_key(|(s, _)| *s);

    // Check every hunk against the *original* content, so a proposal is either
    // wholly applicable or rejected. Partially applied hunks are not a thing.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for (start, h) in &ordered {
        if *start == 0 {
            return Err(ChangeError::HunkMismatch {
                index,
                path: path.to_string(),
                start_line: 0,
                detail: "line numbers are 1-based".into(),
            });
        }
        let begin = start - 1;
        let expected: Vec<&str> = if h.before.is_empty() {
            Vec::new()
        } else {
            h.before.split('\n').collect()
        };
        let end = begin + expected.len();
        if end > lines.len() {
            return Err(ChangeError::HunkMismatch {
                index,
                path: path.to_string(),
                start_line: *start,
                detail: format!("the file has {} lines", lines.len()),
            });
        }
        if lines[begin..end] != expected[..] {
            return Err(ChangeError::HunkMismatch {
                index,
                path: path.to_string(),
                start_line: *start,
                detail: "the text to replace is not there any more".into(),
            });
        }
        ranges.push((begin, end));
    }
    for w in ranges.windows(2) {
        let (_, a_end) = w[0];
        let (b_begin, _) = w[1];
        if b_begin < a_end {
            return Err(ChangeError::OverlappingHunks {
                index,
                start_line: b_begin + 1,
            });
        }
    }

    // Apply back to front so earlier line numbers stay valid.
    let mut out: Vec<String> = lines.iter().map(|s| (*s).to_string()).collect();
    for ((begin, end), (_, h)) in ranges.iter().zip(ordered.iter()).rev() {
        let replacement: Vec<String> = if h.after.is_empty() {
            Vec::new()
        } else {
            h.after.split('\n').map(String::from).collect()
        };
        out.splice(*begin..*end, replacement);
    }
    Ok(out.join("\n"))
}

fn count_lines(s: &str) -> usize {
    if s.is_empty() {
        0
    } else {
        s.lines().count()
    }
}

fn preview_for(
    index: usize,
    kind: &str,
    path: &str,
    from: Option<String>,
    before: &str,
    after: &str,
) -> OpPreview {
    if before.len() + after.len() > MAX_DIFF_INPUT_BYTES {
        return OpPreview {
            index,
            kind: kind.to_string(),
            path: path.to_string(),
            from,
            lines_added: count_lines(after),
            lines_removed: count_lines(before),
            diff: String::new(),
            diff_truncated: true,
        };
    }
    let diff = similar::TextDiff::configure()
        .timeout(DIFF_TIMEOUT)
        .diff_lines(before, after);
    let mut added = 0usize;
    let mut removed = 0usize;
    for change in diff.iter_all_changes() {
        match change.tag() {
            similar::ChangeTag::Insert => added += 1,
            similar::ChangeTag::Delete => removed += 1,
            similar::ChangeTag::Equal => {}
        }
    }
    let mut text = diff
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{path}"), &format!("b/{path}"))
        .to_string();
    let truncated = text.len() > MAX_DIFF_BYTES;
    if truncated {
        let mut cut = MAX_DIFF_BYTES;
        while cut > 0 && !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        text.push_str("\n… diff truncated …\n");
    }
    OpPreview {
        index,
        kind: kind.to_string(),
        path: path.to_string(),
        from,
        lines_added: added,
        lines_removed: removed,
        diff: text,
        diff_truncated: truncated,
    }
}

// ---------------------------------------------------------------------------
// Apply, rollback, undo
// ---------------------------------------------------------------------------

/// Everything [`apply`] needs from the host.
pub struct ApplyContext<'a> {
    pub root: &'a VaultRoot,
    pub snapshots: &'a SnapshotStore,
    /// The vault's write journal, so the file watcher does not report our own
    /// writes back to the editor as external edits.
    pub journal: Option<&'a WriteJournal>,
    pub lock: &'a VaultWriteLock,
}

/// One reversible step, recorded in the order it happened.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "step",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum UndoStep {
    /// Put `path` back to the contents captured in `snapshot_id`. A snapshot of
    /// a file that did not exist restores by deleting it again.
    Restore { path: String, snapshot_id: String },
    /// A rename that was performed, undone by moving `to` back to `from`.
    Renamed { from: String, to: String },
    /// A directory this change set created, removed on undo if still empty.
    Created { path: String },
}

/// The receipt for an applied change set. Persisting this is what makes Undo
/// survive a restart.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UndoRecord {
    pub change_set_id: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub applied_at_ms: i64,
    pub steps: Vec<UndoStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ApplyResult {
    pub change_set_id: String,
    pub written: Vec<String>,
    pub renamed: Vec<(String, String)>,
    pub created_dirs: Vec<String>,
    pub undo: UndoRecord,
}

/// Validate and apply, or leave the vault exactly as it was.
///
/// The whole run holds the vault write lock, and validation happens inside it:
/// the version a guard expects is the version that was on disk moments earlier,
/// not the version the model saw.
pub fn apply(ctx: &ApplyContext<'_>, cs: &ChangeSet) -> Result<ApplyResult, ChangeError> {
    ctx.lock.with(|| apply_locked(ctx, cs))
}

fn apply_locked(ctx: &ApplyContext<'_>, cs: &ChangeSet) -> Result<ApplyResult, ChangeError> {
    let plan = validate(ctx.root, cs)?;

    let mut steps: Vec<UndoStep> = Vec::new();
    let mut written = Vec::new();
    let mut renamed = Vec::new();
    let mut created_dirs = Vec::new();

    for action in &plan.actions {
        let outcome = run_action(
            ctx,
            cs,
            action,
            &mut steps,
            &mut written,
            &mut renamed,
            &mut created_dirs,
        );
        if let Err(cause) = outcome {
            // Walk our own journal backwards. Anything we could not undo is
            // reported rather than swallowed: a half-applied vault the user
            // believes is clean is worse than an error.
            return Err(match rewind(ctx, &steps) {
                Ok(()) => ChangeError::RolledBack {
                    cause: Box::new(cause),
                },
                Err(detail) => ChangeError::RollbackFailed {
                    detail,
                    cause: Box::new(cause),
                },
            });
        }
    }

    Ok(ApplyResult {
        change_set_id: cs.id.clone(),
        written,
        renamed,
        created_dirs,
        undo: UndoRecord {
            change_set_id: cs.id.clone(),
            applied_at_ms: now_ms(),
            steps,
        },
    })
}

fn run_action(
    ctx: &ApplyContext<'_>,
    cs: &ChangeSet,
    action: &Action,
    steps: &mut Vec<UndoStep>,
    written: &mut Vec<String>,
    renamed: &mut Vec<(String, String)>,
    created_dirs: &mut Vec<String>,
) -> Result<(), ChangeError> {
    match action {
        Action::Mkdir { index, rel } => {
            let vp = resolve_here(*index, ctx.root, rel)?;
            for dir in vp
                .ancestor_dirs()
                .into_iter()
                .chain(std::iter::once(rel.clone()))
            {
                let d = resolve_here(*index, ctx.root, &dir)?;
                if d.is_root() || d.abs().is_dir() {
                    continue;
                }
                fs::create_dir(d.abs()).map_err(|e| ChangeError::Fs {
                    context: format!("creating {dir}"),
                    detail: e.to_string(),
                })?;
                steps.push(UndoStep::Created { path: dir.clone() });
                created_dirs.push(dir);
            }
            Ok(())
        }

        Action::Write {
            index,
            rel,
            bytes,
            guard,
        } => {
            let vp = resolve_here(*index, ctx.root, rel)?;
            ensure_parents(*index, ctx, &vp, steps, created_dirs)?;
            // Snapshot first. A file that does not exist yet is snapshotted as
            // absent, which is how undoing a create deletes it again.
            snapshot(ctx, cs, &vp, steps)?;
            write_atomic_journaled(&vp, bytes, guard, ctx.journal).map_err(|source| {
                ChangeError::Io {
                    index: *index,
                    path: rel.clone(),
                    source,
                }
            })?;
            written.push(rel.clone());
            Ok(())
        }

        Action::Rename { index, from, to } => {
            let from_vp = resolve_here(*index, ctx.root, from)?;
            let to_vp = resolve_here(*index, ctx.root, to)?;
            ensure_parents(*index, ctx, &to_vp, steps, created_dirs)?;
            snapshot(ctx, cs, &from_vp, steps)?;
            snapshot(ctx, cs, &to_vp, steps)?;
            fs::rename(from_vp.abs(), to_vp.abs()).map_err(|e| ChangeError::Fs {
                context: format!("renaming {from} to {to}"),
                detail: e.to_string(),
            })?;
            if let Some(j) = ctx.journal {
                j.forget(from);
                if let Ok(bytes) = read_bytes(&to_vp) {
                    j.record(to, &hash_bytes(&bytes));
                }
            }
            steps.push(UndoStep::Renamed {
                from: from.clone(),
                to: to.clone(),
            });
            renamed.push((from.clone(), to.clone()));
            Ok(())
        }
    }
}

fn resolve_here(index: usize, root: &VaultRoot, rel: &str) -> Result<VaultPath, ChangeError> {
    root.resolve(rel).map_err(|source| ChangeError::Path {
        index,
        path: rel.to_string(),
        source,
    })
}

fn ensure_parents(
    index: usize,
    ctx: &ApplyContext<'_>,
    vp: &VaultPath,
    steps: &mut Vec<UndoStep>,
    created_dirs: &mut Vec<String>,
) -> Result<(), ChangeError> {
    for dir in vp.ancestor_dirs() {
        let d = resolve_here(index, ctx.root, &dir)?;
        if d.is_root() || d.abs().is_dir() {
            continue;
        }
        fs::create_dir(d.abs()).map_err(|e| ChangeError::Fs {
            context: format!("creating {dir}"),
            detail: e.to_string(),
        })?;
        steps.push(UndoStep::Created { path: dir.clone() });
        created_dirs.push(dir);
    }
    Ok(())
}

fn snapshot(
    ctx: &ApplyContext<'_>,
    cs: &ChangeSet,
    vp: &VaultPath,
    steps: &mut Vec<UndoStep>,
) -> Result<(), ChangeError> {
    if vp.abs().is_dir() {
        return Err(ChangeError::IsDirectory {
            index: 0,
            path: vp.rel().to_string(),
        });
    }
    let entry = ctx
        .snapshots
        .capture(vp, Some(&cs.id))
        .map_err(|e| ChangeError::Fs {
            context: format!("snapshotting {}", vp.rel()),
            detail: e.to_string(),
        })?;
    steps.push(UndoStep::Restore {
        path: vp.rel().to_string(),
        snapshot_id: entry.id,
    });
    Ok(())
}

/// Undo an applied change set.
///
/// Same machinery as the mid-apply rollback: the steps are replayed backwards.
/// Undo is itself idempotent enough to be safe to retry — restoring a file to
/// bytes it already has, or deleting a file that is already gone, is a no-op.
pub fn undo(ctx: &ApplyContext<'_>, record: &UndoRecord) -> Result<(), ChangeError> {
    ctx.lock.with(|| match rewind(ctx, &record.steps) {
        Ok(()) => Ok(()),
        Err(detail) => Err(ChangeError::Fs {
            context: "undo".into(),
            detail,
        }),
    })
}

/// Replay `steps` backwards. Errors are collected rather than returned early,
/// so one stubborn file does not strand the rest of the vault.
fn rewind(ctx: &ApplyContext<'_>, steps: &[UndoStep]) -> Result<(), String> {
    let mut problems: Vec<String> = Vec::new();

    for step in steps.iter().rev() {
        match step {
            UndoStep::Restore { path, snapshot_id } => {
                let vp = match ctx.root.resolve(path) {
                    Ok(vp) => vp,
                    Err(e) => {
                        problems.push(format!("{path}: {e}"));
                        continue;
                    }
                };
                match ctx.snapshots.read(path, snapshot_id) {
                    Ok(Some(bytes)) => {
                        // Only write when the file actually differs. A step that
                        // was recorded but never reached — the snapshot taken
                        // just before a write that then failed — must not turn
                        // into a write of its own, or a rollback could fail on a
                        // file it never touched.
                        if read_bytes(&vp).map(|cur| cur != bytes).unwrap_or(true) {
                            if let Err(e) =
                                write_atomic_journaled(&vp, &bytes, &WriteGuard::Force, ctx.journal)
                            {
                                problems.push(format!("{path}: {e}"));
                            }
                        }
                    }
                    // The snapshot says the file did not exist: remove it again.
                    Ok(None) => {
                        if vp.abs().is_file() {
                            if let Err(e) = fs::remove_file(vp.abs()) {
                                problems.push(format!("{path}: {e}"));
                            } else if let Some(j) = ctx.journal {
                                j.forget(path);
                            }
                        }
                    }
                    Err(e) => problems.push(format!("{path}: {e}")),
                }
            }

            UndoStep::Renamed { from, to } => {
                let (Ok(from_vp), Ok(to_vp)) = (ctx.root.resolve(from), ctx.root.resolve(to))
                else {
                    problems.push(format!("{from} -> {to}: path no longer resolves"));
                    continue;
                };
                if !to_vp.abs().exists() {
                    continue;
                }
                if from_vp.abs().exists() {
                    // The original is already back, restored from a snapshot;
                    // the moved copy is the leftover.
                    if let Err(e) = fs::remove_file(to_vp.abs()) {
                        problems.push(format!("{to}: {e}"));
                    }
                    continue;
                }
                if let Some(parent) = from_vp.abs().parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if let Err(e) = fs::rename(to_vp.abs(), from_vp.abs()) {
                    problems.push(format!("{to} -> {from}: {e}"));
                } else if let Some(j) = ctx.journal {
                    j.forget(to);
                }
            }

            UndoStep::Created { path } => {
                let Ok(vp) = ctx.root.resolve(path) else {
                    continue;
                };
                // Only if still empty: a directory the user has since put files
                // in is theirs, not ours to remove.
                let _ = fs::remove_dir(vp.abs());
            }
        }
    }

    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}
