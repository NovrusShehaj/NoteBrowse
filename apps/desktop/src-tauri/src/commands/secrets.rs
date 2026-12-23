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
fn store_secret(state: &AppState, provider_id: &str, secret: &str) -> CommandResult<()> {
    if secret.trim().is_empty() {
        return Err(CommandError::new(
            "empty_secret",
            "An empty key cannot be stored.",
        ));
    }
    entry_for(provider_id)?
        .set_password(secret)
        .map_err(|e| CommandError::new("keychain", format!("could not save the key: {e}")))?;
    providers::update_key_hint(&state.paths, provider_id, providers::key_hint(secret))?;
    Ok(())
}

/// Whether a key exists. Deliberately a boolean: there is no command that
/// returns the key itself.
fn has_secret(provider_id: &str) -> CommandResult<bool> {
    match entry_for(provider_id)?.get_password() {
        Ok(_) => Ok(true),
        Err(keyring::Error::NoEntry) => Ok(false),
        Err(e) => Err(CommandError::new("keychain", e.to_string())),
    }
}

fn delete_secret(state: &AppState, provider_id: &str) -> CommandResult<()> {
    match entry_for(provider_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {
            providers::update_key_hint(&state.paths, provider_id, None)?;
            Ok(())
        }
        Err(e) => Err(CommandError::new("keychain", e.to_string())),
    }
}

fn list_providers(state: &AppState) -> CommandResult<Vec<Provider>> {
    let mut providers = providers::load(&state.paths);
    for provider in &mut providers {
        provider.has_key = has_secret(&provider.id).unwrap_or(false);
    }
    Ok(providers)
}

#[tauri::command]
pub async fn secrets_set(
    state: State<'_, AppState>,
    provider_id: String,
    secret: String,
) -> CommandResult<()> {
    store_secret(&state, &provider_id, &secret)
}

#[tauri::command]
pub async fn secrets_has(provider_id: String) -> CommandResult<bool> {
    has_secret(&provider_id)
}

#[tauri::command]
pub async fn secrets_delete(state: State<'_, AppState>, provider_id: String) -> CommandResult<()> {
    delete_secret(&state, &provider_id)
}

#[tauri::command]
pub async fn providers_list(state: State<'_, AppState>) -> CommandResult<Vec<Provider>> {
    list_providers(&state)
}

/// Add or update a provider.
///
/// The base URL is checked here, once, and the host it names becomes the only
/// host requests to this provider may reach.
#[tauri::command]
pub async fn providers_upsert(
    state: State<'_, AppState>,
    provider: Provider,
) -> CommandResult<Vec<Provider>> {
    if provider.id.is_empty()
        || provider.id.len() > 64
        || !provider
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(CommandError::new(
            "bad_provider",
            "A provider id may only contain letters, numbers, hyphens, and underscores.",
        ));
    }
    if provider.label.trim().is_empty() || provider.model.trim().is_empty() {
        return Err(CommandError::new(
            "bad_provider",
            "A provider needs a label and a model name.",
        ));
    }

    let mut provider = provider;
    providers::pin_builtin(&mut provider);

    if !providers::is_acceptable_url(&provider.base_url) {
        return Err(CommandError::new(
            "bad_base_url",
            "A provider must use https. (Plain http to localhost is allowed only in development builds with NB_ALLOW_INSECURE_PROVIDER_HOSTS set.)",
        ));
    }
    providers::allowed_host(&provider)?;

    let mut providers_list = providers::load(&state.paths);
    provider.key_hint = providers_list
        .iter()
        .find(|p| p.id == provider.id)
        .and_then(|p| p.key_hint.clone());
    provider.has_key = false;
    match providers_list.iter_mut().find(|p| p.id == provider.id) {
        Some(existing) => *existing = provider,
        None => providers_list.push(provider),
    }
    providers::save(&state.paths, &providers_list)?;
    list_providers(&state)
}

#[tauri::command]
pub async fn providers_remove(
    state: State<'_, AppState>,
    provider_id: String,
) -> CommandResult<Vec<Provider>> {
    if providers::is_builtin_id(&provider_id) {
        return Err(CommandError::new(
            "builtin_provider",
            "Built-in providers cannot be removed.",
        ));
    }
    let mut list = providers::load(&state.paths);
    list.retain(|p| p.id != provider_id);
    providers::save(&state.paths, &list)?;
    // Removing a provider removes its key too: leaving an orphaned secret in
    // the keychain would be a surprise.
    delete_secret(&state, &provider_id)?;
    list_providers(&state)
}
