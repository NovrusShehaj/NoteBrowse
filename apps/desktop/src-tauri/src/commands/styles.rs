//! `style_*` commands: the folder style cascade and the Tailwind compile loop.
//!
//! Tailwind's compiler is JavaScript, so it runs in a Web Worker in the app
//! webview rather than in the host. That is a deliberate boundary:
//!
//! - The worker is given *strings* — the entry stylesheet, the class names found
//!   in the note — and returns a string. It never sees a path and never touches
//!   the filesystem.
//! - `@import` inside a vault stylesheet is resolved by asking the host, which
//!   validates the path like any other (`style_read_import` below). A vault
//!   cannot import `/etc/passwd`, and cannot import its way out of the vault.
//! - `@plugin` and `@config` are refused outright: they would load JavaScript
//!   from the vault into the application's own context.

use serde::{Deserialize, Serialize};
use tauri::State;

use nb_core::styles::{cascade, diagnostics};

use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StyleRequest {
    /// Cache key for the compiled result: the hash of every input.
    pub hash: String,
    /// True when the compiled stylesheet for this hash is already available and
    /// nothing needs to be done.
    pub cached: bool,
    /// The note opted out of folder styles entirely.
    pub opted_out: bool,
    /// `_note.css` files that apply, root first.
    pub css_files: Vec<String>,
    /// The nearest `_note.tailwind.css`, if there is one.
    pub tailwind_entry: Option<String>,
    /// Contents of that entry, so the worker never reads a file itself.
    pub entry_css: Option<String>,
    /// Vault-relative folder the entry lives in, for resolving its imports.
    pub entry_dir: Option<String>,
    /// The class names the note actually uses.
    pub candidates: Vec<String>,
    /// Concatenated plain CSS, which is served whether or not Tailwind runs.
    pub plain_css: String,
    pub diagnostics: Vec<diagnostics::StyleDiagnostic>,
}

/// Work out what a note's preview needs before it is mounted.
///
/// The candidate class names are collected here rather than passed in: they are
/// part of the cache key, and a caller that could choose them could make two
/// different stylesheets share one key.
#[tauri::command]
pub async fn style_request(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<StyleRequest> {
    let vault = state.vault(&vault_id)?;
    let note = vault.root.resolve(&path)?;

    // Opting out is a property of the note's own text, which is why it is read
    // here rather than taken from the caller.
    let source = vault
        .draft(note.rel())
        .or_else(|| std::fs::read_to_string(note.abs()).ok())
        .unwrap_or_default();
    let opted_out = match note.ext().as_deref() {
        Some("html") | Some("htm") => nb_core::render::html_rewrite::scan(&source).styles_off,
        _ => {
            nb_core::notes::frontmatter::split(&source)
                .front_matter
                .styles_off
        }
    };

    let candidates = collect_candidates(&vault, &note, &source);
    let cascade = cascade::resolve(&vault.root, &note, opted_out, &candidates);
    let plain_css = cascade::concatenate_css(&vault.root, &cascade);

    let mut problems = Vec::new();
    for file in &cascade.css_files {
        if let Ok(vp) = vault.root.resolve(file) {
            if let Ok(text) = std::fs::read_to_string(vp.abs()) {
                problems.extend(diagnostics::check(file, &text));
            }
        }
    }

    let (entry_css, entry_dir) = match &cascade.tailwind_entry {
        Some(entry) => {
            let vp = vault.root.resolve(entry)?;
            let text = std::fs::read_to_string(vp.abs()).unwrap_or_default();
            problems.extend(diagnostics::check(entry, &text));
            (Some(text), Some(vp.parent_rel().unwrap_or("").to_string()))
        }
        None => (None, None),
    };

    Ok(StyleRequest {
        cached: state.styles.contains(&cascade.hash),
        hash: cascade.hash.clone(),
        opted_out: cascade.opted_out,
        css_files: cascade.css_files.clone(),
        tailwind_entry: cascade.tailwind_entry.clone(),
        entry_css,
        entry_dir,
        candidates,
        plain_css,
        diagnostics: problems,
    })
}

/// The class names a note actually uses, which is what Tailwind is asked to
/// generate utilities for.
fn collect_candidates(
    vault: &std::sync::Arc<crate::state::OpenVault>,
    note: &nb_core::vault::VaultPath,
    source: &str,
) -> Vec<String> {
    match note.ext().as_deref() {
        Some("html") | Some("htm") => nb_core::render::markdown::extract_classes(source),
        Some("md") | Some("markdown") => {
            let resolver = crate::links::VaultLinkResolver::new(vault);
            nb_core::render::markdown::render(
                source,
                &nb_core::render::markdown::RenderContext {
                    from_dir: note.parent_rel().unwrap_or(""),
                    resolver: &resolver,
                    // Highlighting does not change class *candidates* for the
                    // cascade, and skipping it keeps this call cheap.
                    highlight_code: false,
                },
            )
            .classes
        }
        _ => Vec::new(),
    }
}

/// Read a stylesheet a Tailwind entry `@import`ed.
///
/// This is the only way the worker can reach a file, and it goes through the
/// same path gate as everything else, so `@import "../../../../etc/passwd"` is
/// refused here rather than in the worker's own logic.
#[tauri::command]
pub async fn style_read_import(
    state: State<'_, AppState>,
    vault_id: String,
    base_dir: String,
    specifier: String,
) -> CommandResult<String> {
    let vault = state.vault(&vault_id)?;
    let joined = nb_core::notes::links::join_relative(&base_dir, &specifier);
    let vp = vault.root.resolve(&joined)?;
    if vp.ext().as_deref() != Some("css") {
        return Err(CommandError::new(
            "not_a_stylesheet",
            "A stylesheet can only import other .css files from the vault.",
        ));
    }
    let text = nb_core::vault::read_text(&vp)?;
    Ok(text.content)
}

/// Store a compiled stylesheet so the preview handler can serve it.
///
/// The hash is the cache key computed by the cascade, and it is checked here:
/// a caller cannot invent a key and have arbitrary CSS served under it, because
/// the key is validated as a bare hex string and the handler only ever asks for
/// keys it computed itself.
#[tauri::command]
pub async fn style_put_compiled(
    state: State<'_, AppState>,
    hash: String,
    css: String,
) -> CommandResult<()> {
    if hash.is_empty() || hash.len() > 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(CommandError::new(
            "bad_hash",
            "That is not a style cache key.",
        ));
    }
    state
        .styles
        .put(&hash, &css)
        .map_err(|e| CommandError::internal(e.to_string()))
}

/// Drop every compiled stylesheet. The "hard reload" action in the preview.
#[tauri::command]
pub async fn style_clear_cache(state: State<'_, AppState>) -> CommandResult<()> {
    state.styles.clear();
    Ok(())
}
