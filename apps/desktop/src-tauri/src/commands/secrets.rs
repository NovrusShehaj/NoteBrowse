//! `secrets_*` and `providers_*` commands.
//!
//! **No command in this module ever returns a key.** The frontend can say
//! "there is a key for this provider", set one, and delete one. Reading is the
//! network gateway's business, and it happens in Rust, at the moment a request
//! header is assembled.
//!
//! Keys live in the operating system keychain (Keychain on macOS, the Credential
//! Manager on Windows, the Secret Service on Linux) — never in a file NoteBrowse
//! writes, never in the vault, and never in a log line.

use keyring::Entry;
use tauri::State;

use crate::error::{CommandError, CommandResult};
use crate::providers::{self, Provider};
use crate::state::AppState;

const SERVICE: &str = "app.notebrowse.desktop";

pub fn entry_for(provider_id: &str) -> CommandResult<Entry> {
    if provider_id.is_empty()
        || provider_id.len() > 64
        || !provider_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(CommandError::new(
            "bad_provider",
            "That is not a provider id.",
        ));
    }
    Entry::new(SERVICE, provider_id)
        .map_err(|e| CommandError::new("keychain", format!("keychain unavailable: {e}")))
}

/// Store a key. The value is moved straight into the keychain and is not logged,
/// echoed, or kept in memory beyond this call.
#[tauri::command]
pub fn secrets_set(provider_id: String, secret: String) -> CommandResult<()> {
    if secret.trim().is_empty() {
        return Err(CommandError::new(
            "empty_secret",
            "An empty key cannot be stored.",
        ));
    }
    entry_for(&provider_id)?
        .set_password(&secret)
        .map_err(|e| CommandError::new("keychain", format!("could not save the key: {e}")))?;
    tracing::info!(provider = %provider_id, "stored a provider key in the keychain");
    Ok(())
}

/// Whether a key exists. Deliberately a boolean: there is no command that
/// returns the key itself.
#[tauri::command]
pub fn secrets_has(provider_id: String) -> CommandResult<bool> {
    match entry_for(&provider_id)?.get_password() {
        Ok(_) => Ok(true),
        Err(keyring::Error::NoEntry) => Ok(false),
        Err(e) => Err(CommandError::new("keychain", e.to_string())),
    }
}

#[tauri::command]
pub fn secrets_delete(provider_id: String) -> CommandResult<()> {
    match entry_for(&provider_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {
            tracing::info!(provider = %provider_id, "removed a provider key");
            Ok(())
        }
        Err(e) => Err(CommandError::new("keychain", e.to_string())),
    }
}

#[tauri::command]
pub fn providers_list(state: State<'_, AppState>) -> CommandResult<Vec<Provider>> {
    let mut providers = providers::load(&state.paths);
    for provider in &mut providers {
        provider.has_key = secrets_has(provider.id.clone()).unwrap_or(false);
    }
    Ok(providers)
}

/// Add or update a provider.
///
/// The base URL is checked here, once, and the host it names becomes the only
/// host requests to this provider may reach.
#[tauri::command]
pub fn providers_upsert(
    state: State<'_, AppState>,
    provider: Provider,
) -> CommandResult<Vec<Provider>> {
    if !providers::is_acceptable_url(&provider.base_url) {
        return Err(CommandError::new(
            "bad_base_url",
            "A provider must use https. (Plain http to localhost is allowed only in development builds with NB_ALLOW_INSECURE_PROVIDER_HOSTS set.)",
        ));
    }
    providers::allowed_host(&provider)?;

    let mut providers_list = providers::load(&state.paths);
    match providers_list.iter_mut().find(|p| p.id == provider.id) {
        Some(existing) => *existing = provider,
        None => providers_list.push(provider),
    }
    providers::save(&state.paths, &providers_list)?;
    self::providers_list(state)
}

#[tauri::command]
pub fn providers_remove(
    state: State<'_, AppState>,
    provider_id: String,
) -> CommandResult<Vec<Provider>> {
    let mut list = providers::load(&state.paths);
    list.retain(|p| p.id != provider_id);
    providers::save(&state.paths, &list)?;
    // Removing a provider removes its key too: leaving an orphaned secret in
    // the keychain would be a surprise.
    let _ = secrets_delete(provider_id);
    providers_list(state)
}
