//! `preview_*` and `trust_*` commands.
//!
//! The frontend does not decide what a preview may do. It asks for a
//! [`PreviewFrameConfig`] and renders exactly what it is given: the sandbox
//! string, the permissions policy, and the URL all come from Rust, from the
//! stored trust level, so the attribute on the iframe and the CSP on the
//! response can never disagree.

use serde::{Deserialize, Serialize};
use tauri::State;

use nb_core::types::{PreviewFrameConfig, TrustGrant, TrustLevel, TrustScope};

use crate::error::{CommandError, CommandResult};
use crate::protocol;
use crate::state::AppState;

#[tauri::command]
pub async fn preview_config(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<PreviewFrameConfig> {
    let vault = state.vault(&vault_id)?;
    let note = vault.root.resolve(&path)?;
    let trust = state
        .trust
        .for_vault(&state.paths, &vault_id)
        .level_for(note.rel());

    // Whether the note *contains* scripts is a fact about its text, and only
    // decides whether to offer a prompt. It never affects what is granted.
    let has_scripts = match note.ext().as_deref() {
        Some("html") | Some("htm") => {
            let source = vault
                .draft(note.rel())
                .or_else(|| std::fs::read_to_string(note.abs()).ok())
                .unwrap_or_default();
            nb_core::render::html_rewrite::scan(&source).has_scripts
        }
        _ => false,
    };

    Ok(PreviewFrameConfig {
        url: protocol::preview_url(&vault_id, note.rel()),
        sandbox: trust.sandbox_attr().to_string(),
        allow: trust.allow_attr(false),
        trust,
        has_scripts,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TrustState {
    pub grants: Vec<TrustGrant>,
    /// The level in force for the note the UI is asking about.
    pub effective: TrustLevel,
}

#[tauri::command]
pub async fn trust_state(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<TrustState> {
    let vault = state.vault(&vault_id)?;
    let note = vault.root.resolve(&path)?;
    let store = state.trust.for_vault(&state.paths, &vault_id);
    Ok(TrustState {
        grants: store.all(),
        effective: store.level_for(note.rel()),
    })
}

/// Record a trust decision the user made.
///
/// The scope's path is validated against the vault even though nothing is read:
/// a grant that names a path outside the vault would be meaningless, and storing
/// it would make the trust file harder to reason about later.
#[tauri::command]
pub async fn trust_grant(
    state: State<'_, AppState>,
    vault_id: String,
    scope: TrustScope,
    level: TrustLevel,
    allowed_domains: Vec<String>,
) -> CommandResult<TrustState> {
    let vault = state.vault(&vault_id)?;
    match &scope {
        TrustScope::Vault => {}
        TrustScope::Folder { path } | TrustScope::File { path } => {
            vault.root.resolve(path)?;
        }
    }
    for domain in &allowed_domains {
        if !is_plausible_host(domain) {
            return Err(CommandError::new(
                "bad_domain",
                format!("{domain} is not a host name NoteBrowse can allow."),
            ));
        }
    }

    let store = state.trust.for_vault(&state.paths, &vault_id);
    store.grant(TrustGrant {
        scope: scope.clone(),
        level,
        granted_at_ms: nb_core::vault::io::now_ms(),
        allowed_domains,
    })?;
    tracing::info!(vault = %vault_id, level = trust_label(level), "trust granted");
    Ok(TrustState {
        grants: store.all(),
        // The level that applies at the granted scope, not the vault root's.
        effective: store.effective_for_scope(&scope),
    })
}

#[tauri::command]
pub async fn trust_revoke(
    state: State<'_, AppState>,
    vault_id: String,
    scope: TrustScope,
) -> CommandResult<Vec<TrustGrant>> {
    let store = state.trust.for_vault(&state.paths, &vault_id);
    store.revoke(&scope)?;
    Ok(store.all())
}

#[tauri::command]
pub async fn trust_revoke_all(
    state: State<'_, AppState>,
    vault_id: String,
) -> CommandResult<Vec<TrustGrant>> {
    let store = state.trust.for_vault(&state.paths, &vault_id);
    store.revoke_all()?;
    tracing::info!(vault = %vault_id, "all trust revoked");
    Ok(store.all())
}

/// Open a link from a preview in the user's browser, after they said yes.
///
/// The scheme allowlist is the point: a preview can ask for anything, and only
/// three schemes ever reach the operating system.
#[tauri::command]
pub async fn preview_open_external(app: tauri::AppHandle, url: String) -> CommandResult<()> {
    let lower = url.trim().to_ascii_lowercase();
    let allowed = lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:");
    if !allowed {
        return Err(CommandError::new(
            "scheme_not_allowed",
            "NoteBrowse only opens http, https, and mailto links outside the app.",
        ));
    }
    tauri_plugin_opener::OpenerExt::opener(&app)
        .open_url(url, None::<&str>)
        .map_err(|e| CommandError::internal(e.to_string()))
}

/// Tick or untick a task list item, by line, from the preview.
///
/// The line number arrives from the preview frame, which is untrusted, so it is
/// checked against the note's text rather than believed: an out-of-range line,
/// or a line that is not a task item, is refused instead of rewritten.
///
/// The preview renders the host draft when one exists, so line numbers refer
/// to the draft. A draft edit updates the draft only - the open editor buffer
/// owns saving it - rather than writing the older on-disk text and discarding
/// unsaved work. Without a draft, the file is version-checked, written
/// atomically, and journaled like any other edit.
#[tauri::command]
pub async fn note_toggle_task(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
    line: u32,
    checked: bool,
) -> CommandResult<()> {
    let vault = state.vault(&vault_id)?;
    let note = vault.root.resolve(&path)?;
    let (source, file) = match vault.draft(note.rel()) {
        Some(draft) => (draft, None),
        None => {
            let file = nb_core::vault::read_text(&note)?;
            if file.read_only {
                return Err(CommandError::new("not_utf8", "This file cannot be edited."));
            }
            let content = file.content.clone();
            (content, Some(file))
        }
    };
    let content = toggle_task_in(&source, line, checked)?;

    match file {
        Some(file) => {
            let bytes = nb_core::vault::encode_text(&content, file.line_ending, file.had_bom);
            vault.write_lock.with(|| {
                nb_core::vault::io::write_atomic_journaled(
                    &note,
                    &bytes,
                    &nb_core::vault::WriteGuard::Expect(file.version.clone()),
                    Some(&vault.journal),
                )
            })?;
            // No draft existed when the toggle started; a draft created while
            // the write ran is newer unsaved typing and must not be cleared.
        }
        None => vault.set_draft(note.rel(), Some(content)),
    }
    Ok(())
}

/// Apply a task-marker toggle to `content` at a 1-based line number.
fn toggle_task_in(content: &str, line: u32, checked: bool) -> CommandResult<String> {
    let mut lines: Vec<String> = content.split('\n').map(str::to_string).collect();
    let index = line
        .checked_sub(1)
        .ok_or_else(|| CommandError::new("bad_line", "Task lines are numbered from 1."))?
        as usize;
    let Some(target) = lines.get(index) else {
        return Err(CommandError::new(
            "bad_line",
            "That line is not in the file any more.",
        ));
    };
    let Some(replaced) = toggle_task_marker(target, checked) else {
        return Err(CommandError::new(
            "not_a_task",
            "That line is not a task list item any more.",
        ));
    };
    lines[index] = replaced;
    Ok(lines.join("\n"))
}

/// Replace `- [ ]` with `- [x]` (or back), preserving indentation and marker.
fn toggle_task_marker(line: &str, checked: bool) -> Option<String> {
    let trimmed = line.trim_start();
    let indent = &line[..line.len() - trimmed.len()];
    let rest = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))?;
    let marker = &trimmed[..2];
    let body = rest
        .strip_prefix("[ ]")
        .or_else(|| rest.strip_prefix("[x]"))
        .or_else(|| rest.strip_prefix("[X]"))?;
    Some(format!(
        "{indent}{marker}[{}]{body}",
        if checked { "x" } else { " " }
    ))
}

fn trust_label(level: TrustLevel) -> &'static str {
    level.label()
}

/// Hosts that can appear in a CSP source list without breaking out of it.
fn is_plausible_host(domain: &str) -> bool {
    !domain.is_empty()
        && domain.len() <= 253
        && domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '*')
        && !domain.contains("..")
}

#[cfg(test)]
mod tests {
    use super::{is_plausible_host, toggle_task_in, toggle_task_marker};

    #[test]
    fn task_toggle_edits_the_requested_line_and_rejects_bad_lines() {
        let source = "- [ ] one\n- [x] two";
        assert_eq!(
            toggle_task_in(source, 1, true).unwrap(),
            "- [x] one\n- [x] two"
        );
        assert_eq!(
            toggle_task_in(source, 2, false).unwrap(),
            "- [ ] one\n- [ ] two"
        );
        assert_eq!(
            toggle_task_in(source, 0, true).unwrap_err().code,
            "bad_line"
        );
        assert_eq!(
            toggle_task_in(source, 9, true).unwrap_err().code,
            "bad_line"
        );
        assert_eq!(
            toggle_task_in("just text", 1, true).unwrap_err().code,
            "not_a_task"
        );
    }

    #[test]
    fn task_markers_toggle_without_disturbing_the_line() {
        assert_eq!(
            toggle_task_marker("- [ ] buy milk", true).as_deref(),
            Some("- [x] buy milk")
        );
        assert_eq!(
            toggle_task_marker("  * [x] done", false).as_deref(),
            Some("  * [ ] done")
        );
        assert_eq!(
            toggle_task_marker("- [X] shouty", false).as_deref(),
            Some("- [ ] shouty")
        );
        assert_eq!(toggle_task_marker("just a line", true), None);
        assert_eq!(toggle_task_marker("- a bullet", true), None);
    }

    #[test]
    fn hosts_that_could_break_out_of_a_csp_are_refused() {
        assert!(is_plausible_host("api.example.com"));
        assert!(is_plausible_host("*.example.com"));
        assert!(!is_plausible_host("example.com; script-src *"));
        assert!(!is_plausible_host("example..com"));
        assert!(!is_plausible_host("example.com 'unsafe-inline'"));
        assert!(!is_plausible_host(""));
    }
}
