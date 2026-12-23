//! `vault_*` commands: everything the explorer and the editor need.
//!
//! Two rules hold throughout this module:
//!
//! 1. A path arriving from the UI is a *vault-relative string*, and it becomes a
//!    `VaultPath` before it is used. There is no `PathBuf::join` on UI input.
//! 2. A write is atomic and version-guarded. `vault_write_text` refuses to
//!    overwrite a file that changed since the caller read it, so the conflict
//!    banner has something to react to instead of the edit being lost.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use nb_core::vault::io::{
    read_text, stat_version, write_atomic_journaled, FileVersion, LineEnding, TextFile, WriteGuard,
};
use nb_core::vault::tree::{list_dir, DirListing};
use nb_core::vault::{create_folder, create_note, move_to_trash, rename, EntryKind, TrashOutcome};

use crate::appdata::{forget_vault, remember_vault, RecentVault};
use crate::error::{CommandError, CommandResult};
use crate::state::{open_vault, AppState, OpenVault, WorkspaceConfig};

/// What the UI is told about an open vault.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct VaultInfo {
    pub id: String,
    pub name: String,
    /// Absolute path. Display only: no command accepts it back as a location.
    pub path: String,
    pub file_count: usize,
    /// True when the explorer should fetch directories on demand.
    pub lazy: bool,
    pub workspace: WorkspaceConfig,
    /// Ignore globs that did not compile, reported rather than dropped.
    pub ignore_problems: Vec<IgnoreProblem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct IgnoreProblem {
    pub pattern: String,
    pub message: String,
}

impl VaultInfo {
    pub fn of(vault: &OpenVault) -> Self {
        let ignores = vault.ignores();
        Self {
            id: vault.id.clone(),
            name: vault.name.clone(),
            path: vault.display_path.clone(),
            file_count: vault.file_count,
            lazy: vault.lazy,
            workspace: vault.workspace(),
            ignore_problems: ignores
                .invalid_patterns()
                .iter()
                .map(|(pattern, message)| IgnoreProblem {
                    pattern: pattern.clone(),
                    message: message.clone(),
                })
                .collect(),
        }
    }
}

fn vault_of(state: &AppState, vault_id: &str) -> CommandResult<Arc<OpenVault>> {
    state.vault(vault_id)
}

#[tauri::command]
pub async fn vault_open(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    initialize: bool,
) -> CommandResult<VaultInfo> {
    tracing::info!(path = %path, initialize, "vault_open");
    let folder = std::path::PathBuf::from(&path);
    let vault = open_vault(&app, &state, &folder, initialize)?;
    let info = VaultInfo::of(&vault);
    remember_vault(
        &state.paths,
        RecentVault {
            id: info.id.clone(),
            path: info.path.clone(),
            name: info.name.clone(),
            last_opened_ms: nb_core::vault::io::now_ms(),
            exists: true,
        },
    );
    Ok(info)
}

#[tauri::command]
pub fn vault_close(state: State<'_, AppState>, vault_id: String) -> CommandResult<()> {
    if let Some(v) = state.remove(&vault_id) {
        v.stop_watcher();
    }
    Ok(())
}

#[tauri::command]
pub fn vault_info(state: State<'_, AppState>, vault_id: String) -> CommandResult<VaultInfo> {
    let vault = vault_of(&state, &vault_id)?;
    Ok(VaultInfo::of(&vault))
}

#[tauri::command]
pub async fn vault_set_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    vault_id: String,
    workspace: WorkspaceConfig,
) -> CommandResult<VaultInfo> {
    let vault = vault_of(&state, &vault_id)?;
    vault.set_workspace(&app, workspace)?;
    Ok(VaultInfo::of(&vault))
}

#[tauri::command]
pub async fn vault_list_dir(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
    show_ignored: bool,
) -> CommandResult<DirListing> {
    let vault = vault_of(&state, &vault_id)?;
    let ignores = vault.ignores();
    Ok(list_dir(&vault.root, &path, &ignores, show_ignored)?)
}

#[tauri::command]
pub async fn vault_read_text(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<TextFile> {
    let vault = vault_of(&state, &vault_id)?;
    let vp = vault.root.resolve(&path)?;
    Ok(read_text(&vp)?)
}

#[tauri::command]
pub async fn vault_stat(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<FileVersion> {
    let vault = vault_of(&state, &vault_id)?;
    let vp = vault.root.resolve(&path)?;
    Ok(stat_version(&vp)?)
}

/// Save a buffer.
///
/// `expected` is the version the editor last read. Sending it is what turns a
/// simultaneous external edit into a conflict the user can resolve rather than
/// silent data loss; `None` means "overwrite", which the UI only sends after the
/// user has chosen to.
#[tauri::command]
pub async fn vault_write_text(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
    content: String,
    expected: Option<FileVersion>,
    line_ending: Option<LineEnding>,
    bom: Option<bool>,
) -> CommandResult<FileVersion> {
    let vault = vault_of(&state, &vault_id)?;
    let vp = vault.root.resolve(&path)?;
    let bytes = nb_core::vault::encode_text(
        &content,
        line_ending.unwrap_or_default(),
        bom.unwrap_or(false),
    );
    let guard = match expected {
        Some(v) => WriteGuard::Expect(v),
        None => WriteGuard::Force,
    };
    let version = vault
        .write_lock
        .with(|| write_atomic_journaled(&vp, &bytes, &guard, Some(&vault.journal)))?;
    // Only clear the draft if no newer keystroke replaced it while the write
    // was in flight.
    vault.clear_draft_if(vp.rel(), &content);
    Ok(version)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum NewNoteKind {
    Markdown,
    Html,
    Css,
}

impl From<NewNoteKind> for EntryKind {
    fn from(k: NewNoteKind) -> Self {
        match k {
            NewNoteKind::Markdown => EntryKind::Markdown,
            NewNoteKind::Html => EntryKind::Html,
            NewNoteKind::Css => EntryKind::StyleFile,
        }
    }
}

#[tauri::command]
pub async fn vault_create_note(
    state: State<'_, AppState>,
    vault_id: String,
    dir: String,
    kind: NewNoteKind,
    title: Option<String>,
) -> CommandResult<String> {
    let vault = vault_of(&state, &vault_id)?;
    let stem = title.unwrap_or_else(|| "Untitled".to_string());
    let vp = vault
        .write_lock
        .with(|| create_note(&vault.root, &dir, &stem, kind.into()))?;
    Ok(vp.rel().to_string())
}

#[tauri::command]
pub async fn vault_create_folder(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<String> {
    let vault = vault_of(&state, &vault_id)?;
    let vp = create_folder(&vault.root, &path)?;
    Ok(vp.rel().to_string())
}

/// How many notes link to `path`, so the UI can offer to update them before a
/// rename rather than after the links are already broken.
#[tauri::command]
pub async fn vault_rename_preview(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<RenamePreview> {
    let vault = vault_of(&state, &vault_id)?;
    let note = vault.root.resolve(&path)?;
    let backlinks = vault.index.with(|index| index.backlinks(note.rel()))?;
    let mut files: Vec<String> = backlinks.iter().map(|b| b.from_path.clone()).collect();
    files.sort();
    files.dedup();
    Ok(RenamePreview {
        links: backlinks.len() as u32,
        files,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RenamePreview {
    /// Number of links pointing at the note.
    pub links: u32,
    /// The notes those links are in.
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RenameResult {
    pub path: String,
    pub links_updated: u32,
    pub files_updated: u32,
    /// Notes whose links could not be updated, with the reason.
    pub failures: Vec<String>,
}

/// Rename or move, optionally repointing the links that referenced the note.
///
/// The referencing notes are collected *before* the rename: afterwards the
/// index no longer knows what those links used to point at.
#[tauri::command]
pub async fn vault_rename(
    state: State<'_, AppState>,
    vault_id: String,
    from: String,
    to: String,
    update_links: Option<bool>,
) -> CommandResult<RenameResult> {
    let vault = vault_of(&state, &vault_id)?;
    let old = vault.root.resolve(&from)?;

    // Grouped by referencing file: {file -> the raw targets that resolved here}.
    let mut referrers: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    if update_links.unwrap_or(false) {
        for link in vault.index.with(|index| index.backlinks(old.rel()))? {
            referrers
                .entry(link.from_path)
                .or_default()
                .insert(link.target_raw);
        }
    }

    let vp = vault.write_lock.with(|| rename(&vault.root, &from, &to))?;
    vault.journal.forget(&from);
    vault.set_draft(&from, None);
    vault.invalidate_link_map();

    let mut links_updated = 0u32;
    let mut files_updated = 0u32;
    let mut failures = Vec::new();

    for (file, raw_targets) in referrers {
        // A note that was itself moved by this rename is addressed by its new
        // path; anything else is untouched by it.
        let referencing = if file == old.rel() {
            vp.rel().to_string()
        } else {
            file.clone()
        };
        let Ok(target) = vault.root.resolve(&referencing) else {
            failures.push(format!("{referencing}: no longer in the vault"));
            continue;
        };
        let text = match nb_core::vault::read_text(&target) {
            Ok(t) => t,
            Err(e) => {
                failures.push(format!("{referencing}: {e}"));
                continue;
            }
        };
        if text.read_only {
            failures.push(format!("{referencing}: not editable text"));
            continue;
        }

        let rewrite = nb_core::notes::rename::update_links(
            &text.content,
            target.parent_rel().unwrap_or(""),
            old.rel(),
            vp.rel(),
            &raw_targets,
        );
        if rewrite.changed == 0 {
            continue;
        }

        let bytes = nb_core::vault::encode_text(&rewrite.content, text.line_ending, text.had_bom);
        let write = vault.write_lock.with(|| {
            nb_core::vault::io::write_atomic_journaled(
                &target,
                &bytes,
                &nb_core::vault::WriteGuard::Expect(text.version.clone()),
                Some(&vault.journal),
            )
        });
        match write {
            Ok(_) => {
                links_updated += rewrite.changed as u32;
                files_updated += 1;
            }
            // A referencing note that changed underneath us keeps its own
            // content; the user is told rather than having their edit lost.
            Err(e) => failures.push(format!("{referencing}: {e}")),
        }
    }

    Ok(RenameResult {
        path: vp.rel().to_string(),
        links_updated,
        files_updated,
        failures,
    })
}

#[tauri::command]
pub async fn vault_delete(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<TrashOutcome> {
    let vault = vault_of(&state, &vault_id)?;
    std::fs::create_dir_all(&vault.trash_dir)?;
    let outcome = vault
        .write_lock
        .with(|| move_to_trash(&vault.root, &path, &vault.trash_dir))?;
    vault.journal.forget(&path);
    vault.set_draft(&path, None);
    Ok(outcome)
}

#[tauri::command]
pub async fn vault_restore_from_trash(
    state: State<'_, AppState>,
    vault_id: String,
    token: String,
) -> CommandResult<String> {
    let vault = vault_of(&state, &vault_id)?;
    let vp = vault.write_lock.with(|| {
        nb_core::vault::ops::restore_from_app_trash(&vault.root, &vault.trash_dir, &token)
    })?;
    Ok(vp.rel().to_string())
}

/// Hand the preview the buffer the user is actually looking at.
#[tauri::command]
pub fn vault_set_draft(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
    content: Option<String>,
) -> CommandResult<()> {
    let vault = vault_of(&state, &vault_id)?;
    // Resolve even though nothing is written: an unresolvable path should not
    // be able to sit in the draft map and be served by the preview handler.
    let vp = vault.root.resolve(&path)?;
    vault.set_draft(vp.rel(), content);
    Ok(())
}

/// Save the current buffer under a new vault-relative path.
///
/// The destination comes from the operating system's save dialog, opened with
/// the vault as its starting directory. A path the user picks *outside* the
/// vault is refused — Save As is not an export.
#[tauri::command]
pub async fn vault_save_as(
    app: AppHandle,
    state: State<'_, AppState>,
    vault_id: String,
    from_path: String,
    content: String,
) -> CommandResult<Option<String>> {
    let vault = vault_of(&state, &vault_id)?;
    let suggested = std::path::Path::new(&from_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled.md")
        .to_string();

    let chosen: Option<std::path::PathBuf> = {
        use tauri_plugin_dialog::DialogExt;
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut builder = app
            .dialog()
            .file()
            .set_title("Save note as")
            .set_directory(std::path::PathBuf::from(&vault.display_path))
            .set_file_name(&suggested)
            .add_filter("Notes", &["md", "markdown", "html", "htm", "css", "txt"]);
        if let Some(window) = app.get_webview_window("main") {
            builder = builder.set_parent(&window);
        }
        builder.save_file(move |path| {
            let _ = tx.send(path);
        });
        rx.await
            .map_err(|_| CommandError::internal("the save dialog closed unexpectedly"))?
            .and_then(|p| p.into_path().ok())
    };

    let Some(destination) = chosen else {
        return Ok(None);
    };

    let vp = vault.root.resolve_absolute(&destination).map_err(|_| {
        CommandError::new(
            "outside_vault",
            "Save As can only write a file inside this vault.",
        )
    })?;
    if vp.is_root() || vp.abs().is_dir() {
        return Err(CommandError::new(
            "bad_path",
            "Save As needs a file path, not a folder.",
        ));
    }

    let bytes = nb_core::vault::encode_text(&content, LineEnding::Lf, false);
    vault
        .write_lock
        .with(|| write_atomic_journaled(&vp, &bytes, &WriteGuard::Force, Some(&vault.journal)))?;
    Ok(Some(vp.rel().to_string()))
}

/// Write a dropped image (or other attachment) under `attachments/`.
///
/// `filename` is a single path component. The host sanitises it and refuses
/// anything that would escape that folder.
#[tauri::command]
pub async fn vault_import_attachment(
    state: State<'_, AppState>,
    vault_id: String,
    filename: String,
    contents: Vec<u8>,
) -> CommandResult<String> {
    if contents.len() > nb_core::vault::io::MAX_TEXT_FILE_BYTES as usize {
        return Err(CommandError::new(
            "too_large",
            "That attachment is larger than NoteBrowse will store.",
        ));
    }
    if filename.is_empty()
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains("..")
    {
        return Err(CommandError::new(
            "bad_path",
            "That is not a usable attachment name.",
        ));
    }
    let safe: String = filename
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' '))
        .collect();
    if safe.is_empty() || safe == "." || safe == ".." || safe.starts_with('.') {
        return Err(CommandError::new(
            "bad_path",
            "That is not a usable attachment name.",
        ));
    }

    let vault = vault_of(&state, &vault_id)?;
    let stem = safe
        .rsplit_once('.')
        .map(|(s, _)| s)
        .filter(|s| !s.is_empty())
        .unwrap_or(&safe);
    let ext = safe
        .rsplit_once('.')
        .map(|(_, e)| e)
        .filter(|e| !e.is_empty());

    let mut n = 0u32;
    let rel = loop {
        let name = if n == 0 {
            safe.clone()
        } else if let Some(ext) = ext {
            format!("{stem} {n}.{ext}")
        } else {
            format!("{safe} {n}")
        };
        let candidate = format!("attachments/{name}");
        let vp = vault.root.resolve(&candidate)?;
        if !vp.abs().exists() {
            break candidate;
        }
        n += 1;
        if n > 200 {
            return Err(CommandError::new(
                "io",
                "could not find a free name in attachments/",
            ));
        }
    };

    let vp = vault.root.resolve(&rel)?;
    vault.write_lock.with(|| {
        write_atomic_journaled(&vp, &contents, &WriteGuard::Force, Some(&vault.journal))
    })?;
    Ok(rel)
}

#[tauri::command]
pub fn app_recent_vaults(state: State<'_, AppState>) -> CommandResult<Vec<RecentVault>> {
    Ok(crate::appdata::load_recent(&state.paths))
}

#[tauri::command]
pub fn app_forget_vault(state: State<'_, AppState>, vault_id: String) -> CommandResult<()> {
    forget_vault(&state.paths, &vault_id);
    Ok(())
}

/// Guard against a UI bug asking for a vault that was closed underneath it.
#[allow(dead_code)]
pub fn ensure_open(state: &AppState, vault_id: &str) -> CommandResult<()> {
    state
        .vault(vault_id)
        .map(|_| ())
        .map_err(|_| CommandError::unknown_vault(vault_id))
}
