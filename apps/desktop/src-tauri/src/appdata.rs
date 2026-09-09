//! Where NoteBrowse keeps everything that is *not* the user's notes.
//!
//! The split matters for security, not just tidiness: trust decisions, secrets,
//! and recent-vault records live in the app data directory keyed by vault id, so
//! a vault that arrives from the internet cannot carry its own permissions with
//! it (§3.3 of the plan). Anything under the vault folder is user content and is
//! treated as untrusted input.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::error::{CommandError, CommandResult};

#[derive(Debug, Clone)]
pub struct Paths {
    data: PathBuf,
    cache: PathBuf,
}

impl Paths {
    #[cfg(test)]
    pub fn for_test(data: PathBuf) -> Self {
        Self {
            cache: data.clone(),
            data,
        }
    }

    pub fn resolve(app: &AppHandle) -> CommandResult<Self> {
        let data = app
            .path()
            .app_data_dir()
            .map_err(|e| CommandError::internal(format!("no app data directory: {e}")))?;
        // `NB_CACHE_DIR` exists so a developer can point the rebuildable state
        // somewhere else; it never redirects user content.
        let cache = match std::env::var_os("NB_CACHE_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => app
                .path()
                .app_cache_dir()
                .map_err(|e| CommandError::internal(format!("no app cache directory: {e}")))?,
        };
        fs::create_dir_all(&data)?;
        fs::create_dir_all(&cache)?;
        Ok(Self { data, cache })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache
    }

    pub fn recent_file(&self) -> PathBuf {
        self.data.join("recent.json")
    }

    pub fn settings_file(&self) -> PathBuf {
        self.data.join("settings.json")
    }

    /// Per-vault app data: trust, session state, drafts, audit log.
    pub fn vault_data(&self, vault_id: &str) -> PathBuf {
        self.data.join("vaults").join(sanitize_id(vault_id))
    }

    /// Per-vault rebuildable state: index, snapshots, compiled CSS.
    pub fn vault_cache(&self, vault_id: &str) -> PathBuf {
        self.cache.join("vaults").join(sanitize_id(vault_id))
    }

    pub fn session_file(&self, vault_id: &str) -> PathBuf {
        self.vault_data(vault_id).join("session.json")
    }

    /// Transcript and proposals only. Grants and permission mode are never stored here.
    pub fn agent_session_file(&self, vault_id: &str) -> PathBuf {
        self.vault_data(vault_id).join("agent-session.json")
    }

    pub fn drafts_dir(&self, vault_id: &str) -> PathBuf {
        self.vault_data(vault_id).join("drafts")
    }

    pub fn trash_dir(&self, vault_id: &str) -> PathBuf {
        self.vault_data(vault_id).join("trash")
    }

    pub fn trust_file(&self, vault_id: &str) -> PathBuf {
        self.vault_data(vault_id).join("trust.json")
    }

    /// Used by the agent and MCP audit log (Phase 6).
    #[allow(dead_code)]
    pub fn audit_file(&self, vault_id: &str) -> PathBuf {
        self.vault_data(vault_id).join("audit.jsonl")
    }

    pub fn history_dir(&self, vault_id: &str) -> PathBuf {
        self.vault_cache(vault_id).join("history")
    }

    /// Used by the search index (Phase 5).
    #[allow(dead_code)]
    pub fn index_file(&self, vault_id: &str) -> PathBuf {
        self.vault_cache(vault_id).join("index.sqlite")
    }

    /// Used by the Tailwind compile cache (Phase 4).
    #[allow(dead_code)]
    pub fn tailwind_cache_dir(&self, vault_id: &str) -> PathBuf {
        self.vault_cache(vault_id).join("tw")
    }
}

/// Vault ids are uuids we generated, but they are read back from a file inside
/// the vault, so they are input. Anything that is not a plain id becomes one
/// harmless directory name rather than a path.
fn sanitize_id(id: &str) -> String {
    let cleaned: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect();
    if cleaned.is_empty() {
        "unknown".to_string()
    } else {
        cleaned
    }
}

// ---------------------------------------------------------------------------
// Recent vaults
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RecentVault {
    pub id: String,
    pub path: String,
    pub name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub last_opened_ms: i64,
    /// False when the folder is no longer where it was.
    pub exists: bool,
}

const MAX_RECENT: usize = 12;

pub fn load_recent(paths: &Paths) -> Vec<RecentVault> {
    let Ok(text) = fs::read_to_string(paths.recent_file()) else {
        return Vec::new();
    };
    let mut list: Vec<RecentVault> = serde_json::from_str(&text).unwrap_or_default();
    for r in &mut list {
        r.exists = Path::new(&r.path).is_dir();
    }
    list.sort_by_key(|r| std::cmp::Reverse(r.last_opened_ms));
    list
}

pub fn remember_vault(paths: &Paths, entry: RecentVault) {
    let mut list = load_recent(paths);
    list.retain(|r| r.id != entry.id && r.path != entry.path);
    list.insert(0, entry);
    list.truncate(MAX_RECENT);
    save_recent(paths, &list);
}

pub fn forget_vault(paths: &Paths, id: &str) {
    let mut list = load_recent(paths);
    list.retain(|r| r.id != id);
    save_recent(paths, &list);
}

fn save_recent(paths: &Paths, list: &[RecentVault]) {
    if let Ok(bytes) = serde_json::to_vec_pretty(list) {
        let _ = fs::write(paths.recent_file(), bytes);
    }
}

// ---------------------------------------------------------------------------
// Session state and drafts
// ---------------------------------------------------------------------------

/// Read a JSON file, treating a corrupt one as absent. Losing the tab layout is
/// a nuisance; refusing to start because of it is a bug.
pub fn read_json_lenient<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "ignoring unreadable state file");
            None
        }
    }
}

pub fn write_json(path: &Path, value: &serde_json::Value) -> CommandResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

/// One unsaved buffer, persisted so a crash does not lose typing.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub path: String,
    pub content: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub saved_at_ms: i64,
    /// Hash of the file the draft was based on, so a stale draft can be spotted.
    #[serde(default)]
    pub base_hash: Option<String>,
}

/// Drafts are stored one file per note, named by a hash of the note path so a
/// note name never becomes a filename in the app data directory.
pub fn draft_file(paths: &Paths, vault_id: &str, note_path: &str) -> PathBuf {
    paths.drafts_dir(vault_id).join(format!(
        "{}.json",
        nb_core::vault::hash_bytes(note_path.as_bytes())
    ))
}
