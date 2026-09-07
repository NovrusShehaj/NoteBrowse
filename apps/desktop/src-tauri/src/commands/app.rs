//! `app_*` commands: application state that lives outside the vault.
//!
//! Session layout, recovered drafts, and settings are stored in the app data
//! directory keyed by vault id, never in the vault. A vault copied from
//! elsewhere therefore arrives with no opinions about how NoteBrowse should
//! behave.

use std::collections::HashMap;
use std::fs;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::appdata::{draft_file, read_json_lenient, write_json, Draft};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
    pub is_dev: bool,
}

#[tauri::command]
pub fn app_info(app: AppHandle) -> CommandResult<AppInfo> {
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        platform: std::env::consts::OS.to_string(),
        is_dev: cfg!(debug_assertions),
    })
}

/// Application settings. Preferences only: nothing here grants a capability.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    /// "system" | "light" | "dark" | "hc"
    pub theme: String,
    /// Idle delay before an autosave, in milliseconds. 0 disables autosave.
    pub autosave_ms: u32,
    pub editor_font_size: u32,
    pub editor_font_family: String,
    /// Extension → "source" | "preview" | "split".
    pub default_view: HashMap<String, String>,
    /// Command id → keybinding, overriding the defaults.
    pub keybindings: HashMap<String, String>,
    /// Wrap long lines in the editor.
    pub word_wrap: bool,
    pub show_line_numbers: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            autosave_ms: 1000,
            editor_font_size: 14,
            editor_font_family: String::new(),
            default_view: HashMap::from([
                ("md".to_string(), "split".to_string()),
                ("html".to_string(), "source".to_string()),
            ]),
            keybindings: HashMap::new(),
            word_wrap: true,
            show_line_numbers: true,
        }
    }
}

#[tauri::command]
pub fn app_get_settings(state: State<'_, AppState>) -> CommandResult<AppSettings> {
    Ok(read_json_lenient(&state.paths.settings_file()).unwrap_or_default())
}

#[tauri::command]
pub fn app_set_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> CommandResult<AppSettings> {
    write_json(
        &state.paths.settings_file(),
        &serde_json::to_value(&settings)?,
    )?;
    Ok(settings)
}

/// Open tabs, active tab, panel sizes. Opaque to Rust: the UI owns the shape,
/// and a version it cannot read is discarded rather than migrated.
#[tauri::command]
pub fn app_load_session(
    state: State<'_, AppState>,
    vault_id: String,
) -> CommandResult<Option<serde_json::Value>> {
    Ok(read_json_lenient(&state.paths.session_file(&vault_id)))
}

#[tauri::command]
pub fn app_save_session(
    state: State<'_, AppState>,
    vault_id: String,
    session: serde_json::Value,
) -> CommandResult<()> {
    write_json(&state.paths.session_file(&vault_id), &session)
}

#[tauri::command]
pub fn app_save_draft(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
    content: String,
    base_hash: Option<String>,
) -> CommandResult<()> {
    // The vault must be open, and the path must be a real vault path: a draft
    // file is named by a hash of the path, so an unresolvable path has no
    // business creating one.
    let vault = state.vault(&vault_id)?;
    let vp = vault.root.resolve(&path)?;
    let draft = Draft {
        path: vp.rel().to_string(),
        content,
        saved_at_ms: nb_core::vault::io::now_ms(),
        base_hash,
    };
    write_json(
        &draft_file(&state.paths, &vault_id, vp.rel()),
        &serde_json::to_value(&draft)?,
    )
}

#[tauri::command]
pub fn app_list_drafts(state: State<'_, AppState>, vault_id: String) -> CommandResult<Vec<Draft>> {
    let dir = state.paths.drafts_dir(&vault_id);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for entry in rd.filter_map(Result::ok) {
        if entry.path().extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        if let Some(d) = read_json_lenient::<Draft>(&entry.path()) {
            out.push(d);
        }
    }
    out.sort_by_key(|d| std::cmp::Reverse(d.saved_at_ms));
    Ok(out)
}

#[tauri::command]
pub fn app_clear_draft(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<()> {
    let file = draft_file(&state.paths, &vault_id, &path);
    if file.is_file() {
        fs::remove_file(file)?;
    }
    Ok(())
}

/// Ask the user for a folder.
///
/// The picker lives in Rust rather than being a plugin permission granted to the
/// webview: the UI can ask for *a folder*, and cannot ask the dialog plugin for
/// anything else. The returned path is only ever used to open a vault.
#[tauri::command]
pub async fn app_pick_folder(app: AppHandle) -> CommandResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Open vault folder")
        .pick_folder(move |chosen| {
            let _ = tx.send(chosen);
        });
    let chosen = rx
        .await
        .map_err(|_| CommandError::internal("the folder picker closed unexpectedly"))?;
    Ok(chosen.map(|p| p.to_string()))
}

/// Forward a webview console message into the host log during development.
///
/// Compiled out of release builds: the webview must not be able to write to the
/// host's log file in a shipped application.
#[tauri::command]
pub fn app_log(level: String, message: String) -> CommandResult<()> {
    if cfg!(debug_assertions) {
        let message = nb_core::policy::redact(&message);
        match level.as_str() {
            "error" => tracing::error!(target: "webview", "{message}"),
            "warn" => tracing::warn!(target: "webview", "{message}"),
            "debug" => tracing::debug!(target: "webview", "{message}"),
            _ => tracing::info!(target: "webview", "{message}"),
        }
    }
    Ok(())
}
