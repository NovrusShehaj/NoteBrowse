//! NB-073 — export a note as a single self-contained HTML file.
//!
//! The export uses the same render and sanitise path as the preview, so what
//! the user exports is what they were looking at. The differences are all
//! subtractive: no `<base>`, no external stylesheet link, and no preview shim.
//!
//! An exported file therefore has no active content and nothing to fetch. It is
//! a document that opens anywhere, which is the whole point.

use std::path::PathBuf;

use nb_core::render::{export_document, render_markdown, ExportDocument, RenderContext};
use nb_core::styles::cascade;
use nb_core::vault::read_text;
use tauri::State;

use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// The exported HTML, plus a suggested filename.
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ExportedNote {
    pub html: String,
    pub suggested_name: String,
    /// True when folder styles were inlined, so the UI can say so.
    pub styles_inlined: bool,
}

/// Render a note to standalone HTML. Writes nothing.
fn render_export_html(state: &AppState, vault_id: &str, path: &str) -> CommandResult<ExportedNote> {
    let vault = state.vault(vault_id)?;
    let note = vault.root.resolve(path)?;
    let file = read_text(&note)?;

    let resolver = crate::links::VaultLinkResolver::new(&vault);
    let rendered = render_markdown(
        &file.content,
        &RenderContext {
            from_dir: note.parent_rel().unwrap_or(""),
            resolver: &resolver,
            highlight_code: true,
        },
    );

    let cascade = cascade::resolve(
        &vault.root,
        &note,
        rendered.front_matter.styles_off,
        &rendered.classes,
    );

    // Plain `_note.css` is read straight from the vault. A compiled Tailwind
    // sheet is used only when the cache already holds it — compiling needs the
    // worker in the webview, and an export must not silently produce a file
    // whose styles are half there. If it is missing, the export says so.
    let mut css = cascade::concatenate_css(&vault.root, &cascade);
    if let Some(compiled) = state.styles.get(&cascade.hash) {
        css.push('\n');
        css.push_str(&compiled);
    }

    let title = if rendered.title.is_empty() {
        note.stem().unwrap_or("Note").to_string()
    } else {
        rendered.title.clone()
    };

    let html = export_document(&ExportDocument {
        title: &title,
        body_html: &rendered.html,
        folder_css: &css,
        body_class: "",
        source_path: note.rel(),
    });

    Ok(ExportedNote {
        html,
        suggested_name: format!("{}.html", note.stem().unwrap_or("note")),
        styles_inlined: !css.trim().is_empty(),
    })
}

#[tauri::command]
pub async fn export_note_html(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<ExportedNote> {
    render_export_html(&state, &vault_id, &path)
}

/// Write an export to a path the user chose outside the vault.
///
/// This is the one command that writes outside `VaultRoot`, and it is safe for
/// exactly one reason: the path comes from the operating system's save dialog,
/// which the user drove. Nothing here accepts a path from the webview — the
/// dialog is opened by the host, and the caller never names a destination.
#[tauri::command]
pub async fn export_note_to_file(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<Option<String>> {
    let exported = render_export_html(&state, &vault_id, &path)?;

    let chosen: Option<PathBuf> = {
        use tauri_plugin_dialog::DialogExt;
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.dialog()
            .file()
            .set_file_name(&exported.suggested_name)
            .add_filter("HTML", &["html"])
            .save_file(move |path| {
                let _ = tx.send(path);
            });
        rx.await
            .map_err(|_| CommandError::internal("the save dialog closed unexpectedly"))?
            .and_then(|p| p.into_path().ok())
    };

    let Some(destination) = chosen else {
        return Ok(None);
    };
    tokio::fs::write(&destination, exported.html.as_bytes())
        .await
        .map_err(|e| CommandError::new("io", format!("could not write the export: {e}")))?;
    Ok(Some(destination.to_string_lossy().into_owned()))
}
