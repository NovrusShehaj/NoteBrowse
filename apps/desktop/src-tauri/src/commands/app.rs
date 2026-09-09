//! `app_*` commands: application state that lives outside the vault.
//!
//! Session layout, recovered drafts, and settings are stored in the app data
//! directory keyed by vault id, never in the vault. A vault copied from
//! elsewhere therefore arrives with no opinions about how NoteBrowse should
//! behave.

use std::collections::HashMap;
use std::fs;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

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
    pub reduce_motion: String,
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
            reduce_motion: "system".into(),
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

/// Font families are names/stacks, never executable CSS values.
pub fn sanitize_font_family(value: &str) -> String {
    let value = value.trim();
    if value.chars().count() > 80
        || !value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | ',' | '\'' | '"'))
    {
        return String::new();
    }
    value.to_string()
}

impl AppSettings {
    pub fn sanitized(mut self) -> Self {
        if !matches!(self.theme.as_str(), "system" | "light" | "dark" | "hc") {
            self.theme = "system".into();
        }
        if !matches!(self.reduce_motion.as_str(), "system" | "reduce") {
            self.reduce_motion = "system".into();
        }
        self.editor_font_size = self.editor_font_size.clamp(9, 32);
        self.editor_font_family = sanitize_font_family(&self.editor_font_family);
        self.autosave_ms = self.autosave_ms.min(60_000);
        for (ext, view) in &mut self.default_view {
            if !matches!(view.as_str(), "source" | "preview" | "split") {
                *view = if ext == "md" { "split" } else { "source" }.into();
            }
        }
        self
    }
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    #[test]
    fn sanitizes_settings_and_preserves_old_defaults() {
        let old: AppSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.reduce_motion, "system");
        let low = AppSettings {
            editor_font_size: 0,
            ..old.clone()
        }
        .sanitized();
        assert_eq!(low.editor_font_size, 9);
        let bad = AppSettings {
            theme: "invalid".into(),
            reduce_motion: "always".into(),
            editor_font_size: 500,
            autosave_ms: 90000,
            default_view: HashMap::from([
                ("md".into(), "bad".into()),
                ("html".into(), "bad".into()),
            ]),
            ..old
        }
        .sanitized();
        assert_eq!(bad.theme, "system");
        assert_eq!(bad.reduce_motion, "system");
        assert_eq!(bad.editor_font_size, 32);
        assert_eq!(bad.autosave_ms, 60000);
        assert_eq!(bad.default_view["md"], "split");
        assert_eq!(bad.default_view["html"], "source");
    }

    #[test]
    fn font_values_are_names_only() {
        for bad in [
            "URL(evil)",
            "@IMPORT x",
            "</style>",
            "mono; color:red",
            "a{b}",
            "var(--x)",
            "a\n b",
        ] {
            assert!(sanitize_font_family(bad).is_empty());
        }
        assert!(sanitize_font_family(&"a".repeat(81)).is_empty());
        assert_eq!(
            sanitize_font_family("'JetBrains Mono', monospace"),
            "'JetBrains Mono', monospace"
        );
        assert_eq!(sanitize_font_family(""), "");
    }
}

#[tauri::command]
pub fn app_get_settings(state: State<'_, AppState>) -> CommandResult<AppSettings> {
    Ok(
        read_json_lenient::<AppSettings>(&state.paths.settings_file())
            .unwrap_or_default()
            .sanitized(),
    )
}

#[tauri::command]
pub fn app_set_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> CommandResult<AppSettings> {
    let settings = settings.sanitized();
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

/// Persist an agent transcript. The UI is responsible for stripping grants and
/// permission mode before calling this; Rust stores the JSON as given and does
/// not treat it as authorisation state.
#[tauri::command]
pub fn app_load_agent_session(
    state: State<'_, AppState>,
    vault_id: String,
) -> CommandResult<Option<serde_json::Value>> {
    Ok(read_json_lenient(
        &state.paths.agent_session_file(&vault_id),
    ))
}

#[tauri::command]
pub fn app_save_agent_session(
    state: State<'_, AppState>,
    vault_id: String,
    session: serde_json::Value,
) -> CommandResult<()> {
    write_json(&state.paths.agent_session_file(&vault_id), &session)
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
///
/// `create` is true when the user clicked **New vault**: the picker still
/// chooses a folder (it can create one on macOS), and the caller initialises it.
#[tauri::command]
pub async fn app_pick_folder(
    app: AppHandle,
    create: Option<bool>,
) -> CommandResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let create = create.unwrap_or(false);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut builder = app
        .dialog()
        .file()
        .set_title(if create {
            "Create or choose a vault folder"
        } else {
            "Open vault folder"
        })
        .set_can_create_directories(true);
    if let Some(window) = app.get_webview_window("main") {
        builder = builder.set_parent(&window);
    }
    builder.pick_folder(move |chosen| {
        let _ = tx.send(chosen);
    });
    let chosen = rx
        .await
        .map_err(|_| CommandError::internal("the folder picker closed unexpectedly"))?;
    let Some(chosen) = chosen else {
        return Ok(None);
    };
    let path = chosen
        .into_path()
        .map_err(|_| CommandError::new("bad_path", "NoteBrowse could not use that folder."))?;
    if !path.is_dir() {
        return Err(CommandError::not_found(format!(
            "{} is not a folder.",
            path.display()
        )));
    }
    tracing::info!(path = %path.display(), create, "picked a vault folder");
    Ok(Some(path.to_string_lossy().into_owned()))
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

/// Complete the close handshake after the renderer has flushed settings.
#[tauri::command]
pub fn app_finish_close(app: AppHandle) -> CommandResult<()> {
    app.exit(0);
    Ok(())
}
