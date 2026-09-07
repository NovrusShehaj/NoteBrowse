//! File and folder operations on a vault.
//!
//! Everything here takes already-validated [`VaultPath`]s. Nothing in this
//! module ever joins a raw string onto a filesystem path.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::ignore::EntryKind;
use super::io::{is_temp_artifact, write_atomic, IoError, WriteGuard};
use super::path::{PathError, VaultPath, VaultRoot};

#[derive(Debug, thiserror::Error)]
pub enum OpError {
    #[error(transparent)]
    Path(#[from] PathError),
    #[error(transparent)]
    Io(#[from] IoError),
    #[error("{0} already exists")]
    AlreadyExists(String),
    #[error("{0} does not exist")]
    NotFound(String),
    #[error("cannot move a folder into itself: {0}")]
    IntoItself(String),
    #[error("refusing to operate on the vault root")]
    IsVaultRoot,
    #[error("filesystem error: {0}")]
    Fs(String),
}

/// New-note templates. Kept here so the desktop app and the MCP server create
/// identical files.
pub fn new_note_template(kind: EntryKind, title: &str) -> String {
    match kind {
        EntryKind::Html => format!(
            "<!doctype html>\n<html lang=\"en\">\n  <head>\n    <meta charset=\"utf-8\" />\n    \
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n    \
             <title>{t}</title>\n  </head>\n  <body>\n    <h1>{t}</h1>\n    \
             <p>Write anything a web page can hold. Scripts stay off until you grant trust.</p>\n  \
             </body>\n</html>\n",
            t = escape_html_text(title)
        ),
        EntryKind::StyleFile => {
            "/* Styles for rendered notes in this folder and its descendants.\n   \
             These rules apply only inside the note preview, never to the NoteBrowse UI. */\n\n\
             .nb-note {\n  max-width: 46rem;\n}\n"
                .to_string()
        }
        _ => format!("# {title}\n\n"),
    }
}

fn escape_html_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Pick a non-colliding file name in `dir`, e.g. `Untitled.md`, `Untitled 2.md`.
pub fn dedupe_name(
    root: &VaultRoot,
    dir_rel: &str,
    stem: &str,
    ext: &str,
) -> Result<String, PathError> {
    for n in 1..10_000u32 {
        let name = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} {n}.{ext}")
        };
        let rel = if dir_rel.is_empty() {
            name.clone()
        } else {
            format!("{dir_rel}/{name}")
        };
        let vp = root.resolve(&rel)?;
        if !vp.abs().exists() {
            return Ok(rel);
        }
    }
    Err(PathError::Io("could not find an unused file name".into()))
}

/// Create a new note with the standard template for its kind.
pub fn create_note(
    root: &VaultRoot,
    dir_rel: &str,
    stem: &str,
    kind: EntryKind,
) -> Result<VaultPath, OpError> {
    let ext = match kind {
        EntryKind::Html => "html",
        EntryKind::StyleFile => "css",
        _ => "md",
    };
    let rel = dedupe_name(root, dir_rel, stem, ext)?;
    let vp = root.resolve(&rel)?;
    let title = vp.stem().unwrap_or(stem).to_string();
    write_atomic(
        &vp,
        new_note_template(kind, &title).as_bytes(),
        &WriteGuard::MustNotExist,
    )?;
    Ok(vp)
}

pub fn create_folder(root: &VaultRoot, rel: &str) -> Result<VaultPath, OpError> {
    let vp = root.resolve(rel)?;
    if vp.is_root() {
        return Err(OpError::IsVaultRoot);
    }
    if vp.abs().exists() {
        return Err(OpError::AlreadyExists(vp.rel().to_string()));
    }
    fs::create_dir_all(vp.abs()).map_err(|e| OpError::Fs(e.to_string()))?;
    Ok(vp)
}

/// Rename or move. Both paths are validated; the destination must not exist.
///
/// A same-volume rename is atomic. Across volumes `fs::rename` fails, so the
/// content is copied, verified, and only then is the source removed — a failed
/// copy never destroys the original.
pub fn rename(root: &VaultRoot, from_rel: &str, to_rel: &str) -> Result<VaultPath, OpError> {
    let from = root.resolve(from_rel)?;
    let to = root.resolve(to_rel)?;

    if from.is_root() || to.is_root() {
        return Err(OpError::IsVaultRoot);
    }
    if !from.abs().exists() {
        return Err(OpError::NotFound(from.rel().to_string()));
    }
    // Case-only renames on case-insensitive filesystems legitimately "exist".
    if to.abs().exists() && from.ci_key() != to.ci_key() {
        return Err(OpError::AlreadyExists(to.rel().to_string()));
    }
    if from.abs().is_dir() && to.abs().starts_with(from.abs()) {
        return Err(OpError::IntoItself(from.rel().to_string()));
    }

    if let Some(parent) = to.abs().parent() {
        fs::create_dir_all(parent).map_err(|e| OpError::Fs(e.to_string()))?;
    }

    match fs::rename(from.abs(), to.abs()) {
        Ok(()) => Ok(to),
        Err(_) => {
            // Cross-device: copy, verify, then remove.
            copy_recursive(from.abs(), to.abs()).map_err(|e| OpError::Fs(e.to_string()))?;
            verify_copy(from.abs(), to.abs()).map_err(|e| {
                let _ = remove_recursive(to.abs());
                OpError::Fs(format!("copy verification failed: {e}"))
            })?;
            remove_recursive(from.abs()).map_err(|e| OpError::Fs(e.to_string()))?;
            Ok(to)
        }
    }
}

/// Where a deleted item went, so the UI can say so honestly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum TrashOutcome {
    /// Moved to the operating system's trash / recycle bin.
    SystemTrash { path: String },
    /// The OS trash was unavailable; moved to NoteBrowse's own trash folder.
    AppTrash { path: String, token: String },
}

/// Delete a note or folder by moving it to the trash. NoteBrowse never unlinks
/// user content directly.
pub fn move_to_trash(
    root: &VaultRoot,
    rel: &str,
    app_trash_dir: &Path,
) -> Result<TrashOutcome, OpError> {
    let vp = root.resolve(rel)?;
    if vp.is_root() {
        return Err(OpError::IsVaultRoot);
    }
    if !vp.abs().exists() {
        return Err(OpError::NotFound(vp.rel().to_string()));
    }

    match trash::delete(vp.abs()) {
        Ok(()) => Ok(TrashOutcome::SystemTrash {
            path: vp.rel().to_string(),
        }),
        Err(e) => {
            tracing::warn!(error = %e, path = %vp.rel(), "system trash unavailable, using app trash");
            let token = format!("{}-{}", super::io::now_ms(), uuid::Uuid::new_v4().simple());
            let dest = app_trash_dir.join(&token);
            fs::create_dir_all(&dest).map_err(|er| OpError::Fs(er.to_string()))?;
            let name = vp.file_name().unwrap_or("item");
            let target = dest.join(name);
            if fs::rename(vp.abs(), &target).is_err() {
                copy_recursive(vp.abs(), &target).map_err(|er| OpError::Fs(er.to_string()))?;
                remove_recursive(vp.abs()).map_err(|er| OpError::Fs(er.to_string()))?;
            }
            // A manifest so the item can be put back where it came from.
            let manifest = serde_json::json!({
                "original_path": vp.rel(),
                "name": name,
                "deleted_at_ms": super::io::now_ms(),
            });
            fs::write(
                dest.join("_notebrowse-trash.json"),
                serde_json::to_vec_pretty(&manifest).unwrap_or_default(),
            )
            .map_err(|er| OpError::Fs(er.to_string()))?;
            Ok(TrashOutcome::AppTrash {
                path: vp.rel().to_string(),
                token,
            })
        }
    }
}

/// Restore an item previously moved to NoteBrowse's own trash.
pub fn restore_from_app_trash(
    root: &VaultRoot,
    app_trash_dir: &Path,
    token: &str,
) -> Result<VaultPath, OpError> {
    // `token` comes from our own manifest, but it is still user-reachable input,
    // so refuse anything that is not a plain single segment.
    if token.is_empty()
        || token.contains('/')
        || token.contains('\\')
        || token.contains("..")
        || token.contains('\0')
    {
        return Err(OpError::NotFound(token.to_string()));
    }
    let dir = app_trash_dir.join(token);
    let raw = fs::read(dir.join("_notebrowse-trash.json"))
        .map_err(|_| OpError::NotFound(token.to_string()))?;
    let manifest: serde_json::Value =
        serde_json::from_slice(&raw).map_err(|e| OpError::Fs(e.to_string()))?;
    let original = manifest
        .get("original_path")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let name = manifest
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("item");

    let target = root.resolve(original)?;
    if target.abs().exists() {
        return Err(OpError::AlreadyExists(target.rel().to_string()));
    }
    if let Some(parent) = target.abs().parent() {
        fs::create_dir_all(parent).map_err(|e| OpError::Fs(e.to_string()))?;
    }
    let src = dir.join(name);
    if fs::rename(&src, target.abs()).is_err() {
        copy_recursive(&src, target.abs()).map_err(|e| OpError::Fs(e.to_string()))?;
        remove_recursive(&src).map_err(|e| OpError::Fs(e.to_string()))?;
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(target)
}

fn copy_recursive(from: &Path, to: &Path) -> std::io::Result<()> {
    let md = fs::symlink_metadata(from)?;
    if md.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_str().is_some_and(is_temp_artifact) {
                continue;
            }
            copy_recursive(&entry.path(), &to.join(name))?;
        }
        Ok(())
    } else {
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(from, to)?;
        Ok(())
    }
}

/// Confirm every byte arrived before the source is removed.
fn verify_copy(from: &Path, to: &Path) -> std::io::Result<()> {
    let md = fs::symlink_metadata(from)?;
    if md.is_dir() {
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_str().is_some_and(is_temp_artifact) {
                continue;
            }
            verify_copy(&entry.path(), &to.join(name))?;
        }
        Ok(())
    } else {
        let a = fs::read(from)?;
        let b = fs::read(to)?;
        if a == b {
            Ok(())
        } else {
            Err(std::io::Error::other(format!(
                "content mismatch for {}",
                from.display()
            )))
        }
    }
}

fn remove_recursive(p: &Path) -> std::io::Result<()> {
    if fs::symlink_metadata(p)?.is_dir() {
        fs::remove_dir_all(p)
    } else {
        fs::remove_file(p)
    }
}
