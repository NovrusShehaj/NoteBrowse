//! Directory listing for the explorer.
//!
//! Two modes, as §4 of the plan requires: eager (walk the whole tree, used for
//! ordinary vaults) and lazy (one directory at a time, used above the large-vault
//! threshold so opening a 50k-file vault stays instant).

use serde::{Deserialize, Serialize};

use super::ignore::{EntryKind, IgnoreSet};
use super::io::is_temp_artifact;
use super::path::{PathError, VaultRoot};

/// Above this many entries the explorer switches to lazy mode.
pub const LAZY_THRESHOLD: usize = 50_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DirEntryInfo {
    /// Vault-relative POSIX path.
    pub path: String,
    pub name: String,
    pub kind: EntryKind,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub mtime_ms: i64,
    /// Directories only: whether anything inside is visible. Lets the explorer
    /// render a disclosure triangle without walking the subtree.
    pub has_children: bool,
    /// True when the entry matches an ignore rule and is shown anyway.
    pub ignored: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DirListing {
    pub path: String,
    pub entries: Vec<DirEntryInfo>,
    /// True when the listing stopped early because the directory is enormous.
    pub truncated: bool,
}

/// Maximum entries returned for a single directory before truncating.
const MAX_ENTRIES_PER_DIR: usize = 5_000;

/// List one directory. This is the only listing primitive; the eager tree walk
/// is built from it so both modes agree exactly on filtering and ordering.
pub fn list_dir(
    root: &VaultRoot,
    rel: &str,
    ignores: &IgnoreSet,
    show_ignored: bool,
) -> Result<DirListing, PathError> {
    let dir = root.resolve(rel)?;
    let mut entries = Vec::new();
    let mut truncated = false;

    let rd = match std::fs::read_dir(dir.abs()) {
        Ok(rd) => rd,
        Err(e) => return Err(PathError::Io(format!("{}: {e}", dir))),
    };

    for item in rd.filter_map(Result::ok) {
        if entries.len() >= MAX_ENTRIES_PER_DIR {
            truncated = true;
            break;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        if is_temp_artifact(&name) {
            continue;
        }
        // Every child goes back through the path gate: a directory entry with a
        // hostile name gets the same treatment as typed input.
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let Ok(vp) = root.resolve(&child_rel) else {
            continue;
        };

        let ignored = ignores.is_ignored(vp.rel());
        if ignored && !show_ignored {
            continue;
        }

        // `symlink_metadata` so a symlink is never silently followed here.
        let Ok(md) = std::fs::symlink_metadata(vp.abs()) else {
            continue;
        };
        if md.file_type().is_symlink() && !root.policy().follow_symlinks {
            continue;
        }
        let is_dir = md.is_dir();

        entries.push(DirEntryInfo {
            path: vp.rel().to_string(),
            name,
            kind: if is_dir {
                EntryKind::Directory
            } else {
                EntryKind::of_file(vp.file_name().unwrap_or_default())
            },
            size: if is_dir { 0 } else { md.len() },
            mtime_ms: md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0),
            has_children: is_dir && dir_has_visible_children(root, vp.rel(), ignores, show_ignored),
            ignored,
        });
    }

    sort_entries(&mut entries);
    Ok(DirListing {
        path: dir.rel().to_string(),
        entries,
        truncated,
    })
}

fn dir_has_visible_children(
    root: &VaultRoot,
    rel: &str,
    ignores: &IgnoreSet,
    show_ignored: bool,
) -> bool {
    let Ok(vp) = root.resolve(rel) else {
        return false;
    };
    let Ok(rd) = std::fs::read_dir(vp.abs()) else {
        return false;
    };
    for item in rd.filter_map(Result::ok).take(200) {
        let name = item.file_name().to_string_lossy().into_owned();
        if is_temp_artifact(&name) {
            continue;
        }
        let child = if rel.is_empty() {
            name
        } else {
            format!("{rel}/{name}")
        };
        if show_ignored || !ignores.is_ignored(&child) {
            return true;
        }
    }
    false
}

/// Directories first, then files; both case-insensitively by name, with a
/// numeric-aware comparison so `Note 2` sorts before `Note 10`.
fn sort_entries(entries: &mut [DirEntryInfo]) {
    entries.sort_by(|a, b| {
        let ad = a.kind == EntryKind::Directory;
        let bd = b.kind == EntryKind::Directory;
        bd.cmp(&ad).then_with(|| natural_cmp(&a.name, &b.name))
    });
}

/// Human-friendly ordering: case-insensitive, with digit runs compared as numbers.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                if x.is_ascii_digit() && y.is_ascii_digit() {
                    let mut xs = String::new();
                    while ai.peek().is_some_and(|c| c.is_ascii_digit()) {
                        xs.push(ai.next().unwrap());
                    }
                    let mut ys = String::new();
                    while bi.peek().is_some_and(|c| c.is_ascii_digit()) {
                        ys.push(bi.next().unwrap());
                    }
                    let xn: u128 = xs.parse().unwrap_or(u128::MAX);
                    let yn: u128 = ys.parse().unwrap_or(u128::MAX);
                    match xn.cmp(&yn) {
                        Ordering::Equal => continue,
                        o => return o,
                    }
                } else {
                    let xl = x.to_lowercase().next().unwrap_or(x);
                    let yl = y.to_lowercase().next().unwrap_or(y);
                    match xl.cmp(&yl) {
                        Ordering::Equal => {
                            ai.next();
                            bi.next();
                        }
                        o => return o,
                    }
                }
            }
        }
    }
}

/// Walk the whole vault, yielding every visible file (not directories).
/// Used by the initial index scan and by the eager explorer.
pub fn walk_files(
    root: &VaultRoot,
    ignores: &IgnoreSet,
    mut on_file: impl FnMut(&str, &std::fs::Metadata),
) -> usize {
    let mut count = 0usize;
    let walker = walkdir::WalkDir::new(root.path())
        .follow_links(root.policy().follow_symlinks)
        .into_iter()
        .filter_entry(|e| {
            let Ok(rel) = e.path().strip_prefix(root.path()) else {
                return false;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            if rel.is_empty() {
                return true;
            }
            if e.file_name().to_str().is_some_and(is_temp_artifact) {
                return false;
            }
            !ignores.is_ignored(&rel)
        });

    for entry in walker.filter_map(Result::ok) {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root.path()) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        // Re-validate: a file discovered on disk still has to satisfy the path rules.
        if root.resolve(&rel).is_err() {
            continue;
        }
        // walkdir 3's DirEntry::metadata() is walkdir::Metadata, not
        // std::fs::Metadata. Query the path so the public callback type stays
        // on the standard library.
        if let Ok(md) = std::fs::metadata(entry.path()) {
            on_file(&rel, &md);
            count += 1;
        }
    }
    count
}
