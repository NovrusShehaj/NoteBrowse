//! The `AGENTS.md` NoteBrowse offers to write into a vault.
//!
//! Many command-line agents read a file by this name before touching a
//! repository. Putting the vault's conventions there costs nothing when a tool
//! ignores it and saves a lot of explaining when it does not.
//!
//! Two deliberate properties:
//!
//! - **It is a document, not a permission.** Nothing in NoteBrowse reads this
//!   file back. It cannot grant an agent anything, and an agent that edits it
//!   has changed a note, not a policy. The security boundary is the Rust policy
//!   engine and, for MCP, the launch mode.
//! - **It is only ever written with the user's say-so.** `vault_write_agents_md`
//!   is a command the onboarding flow calls after asking; opening a vault never
//!   writes it on its own.

use nb_core::vault::{write_atomic, WriteGuard};
use tauri::State;

use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

pub const AGENTS_MD: &str = "AGENTS.md";

/// The text, with the vault's own name filled in.
pub fn contents(vault_name: &str) -> String {
    format!(
        r#"# Working in this vault

This folder is a [NoteBrowse](https://github.com/NovrusShehaj/NoteBrowse) vault
called **{vault_name}**. It is a plain folder of Markdown and HTML files — no
database, no lock file, no proprietary format. Edit it with any tool you like.

NoteBrowse watches the folder, so changes you make appear in the app within a
second. If a note is open and unmodified it reloads; if the user has unsaved
changes to that note, the app raises a conflict and lets them choose.

## Conventions

- **Notes** are `.md` (CommonMark + GFM: tables, task lists, footnotes) and
  `.html`. Both render in the app's preview.
- **Front matter** is optional YAML between `---` fences at the very top of a
  Markdown file. `title`, `tags`, and `aliases` are understood; anything else is
  preserved untouched.
- **Links** may be `[text](relative/path.md)` or `[[Wikilinks]]`. A wikilink
  resolves to an exact vault-relative path first, then to a unique file with
  that basename. Prefer relative Markdown links when writing new notes: they
  work outside NoteBrowse too.
- **Tags** are `#tag` in the body or a `tags:` list in front matter.
- **Attachments** live anywhere; the preview serves them relative to the note.

## Files to leave alone

- **`.notebrowse/`** is NoteBrowse's own state: workspace settings and the
  optional MCP policy file. Trust decisions live in the app's data directory,
  not in this folder. Editing `.notebrowse/` still changes how the app
  behaves. Do not write here.
- **`_note.css`** and **`_note.tailwind.css`** style every note in their folder
  and below. Changing one changes how the user sees their notes — including how
  a diff you are asking them to review is displayed. Treat them as you would a
  stylesheet in a production site: ask first.

## Styling

A folder may contain `_note.css` (plain CSS) or `_note.tailwind.css` (a Tailwind
v4 entry point). Both apply to notes in that folder and below, root first, so a
deeper folder overrides a shallower one. These stylesheets are loaded only into
the sandboxed preview, never into the application's own interface.

## What the preview will and will not run

Notes render in a sandboxed iframe on a separate origin, at the **Static** trust
level by default:

- Scripts do not run. Inline event handlers and `javascript:` URLs are removed.
- External images, fonts, and stylesheets are blocked.
- The user can raise the trust level per note or per folder, from the app's own
  interface. Nothing inside the vault can raise it.

So an HTML note with a `<script>` in it is not broken — it is inert until the
user decides otherwise. Write notes that read correctly without scripts.

## If you have a choice of interface

`notebrowse-mcp` is an MCP server over this vault. It gives you search,
backlinks, wikilink resolution, sanitized preview rendering, and linting, with
paths validated the same way the app validates them. It is read-only unless the
user launched it with `--mode write`. See `docs/ai-integration.md` in the
NoteBrowse repository for client configuration.
"#
    )
}

/// Write `AGENTS.md` into a vault. Refuses to overwrite an existing one.
#[tauri::command]
pub async fn vault_write_agents_md(
    state: State<'_, AppState>,
    vault_id: String,
    overwrite: bool,
) -> CommandResult<String> {
    let vault = state.vault(&vault_id)?;
    let path = vault.root.resolve(AGENTS_MD)?;
    let body = contents(&vault.name);

    // The user may well have written their own instructions for their agents.
    // Replacing those silently would be worse than not offering the file.
    let guard = if overwrite {
        WriteGuard::Force
    } else {
        WriteGuard::MustNotExist
    };
    write_atomic(&path, body.as_bytes(), &guard).map_err(|e| match e {
        nb_core::vault::IoError::AlreadyExists(_) => CommandError::new(
            "already_exists",
            "This vault already has an AGENTS.md. Open it to see what it says.",
        ),
        other => other.into(),
    })?;
    Ok(path.rel().to_string())
}

/// Whether the vault already has one, so the UI can offer the right thing.
#[tauri::command]
pub async fn vault_has_agents_md(
    state: State<'_, AppState>,
    vault_id: String,
) -> CommandResult<bool> {
    let vault = state.vault(&vault_id)?;
    Ok(vault.root.resolve(AGENTS_MD)?.abs().exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_document_names_the_vault_and_the_files_to_avoid() {
        let text = contents("Research");
        assert!(text.contains("**Research**"));
        assert!(text.contains(".notebrowse/"));
        assert!(text.contains("_note.tailwind.css"));
    }

    /// The file describes the trust model accurately. A vault that told agents
    /// scripts run would produce notes that silently do nothing.
    #[test]
    fn the_document_says_scripts_do_not_run_by_default() {
        let text = contents("V");
        assert!(text.contains("Scripts do not run"));
        assert!(text.contains("Nothing inside the vault can raise it"));
    }

    #[test]
    fn the_document_is_valid_markdown_with_no_unclosed_fence() {
        let text = contents("V");
        assert_eq!(
            text.matches("\n```").count() % 2,
            0,
            "unbalanced code fence"
        );
        assert!(text.starts_with("# Working in this vault"));
    }
}
