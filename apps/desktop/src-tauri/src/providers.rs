//! Model providers: where requests may go, and which key unlocks them.
//!
//! A provider is a *pinned* destination. The host allowlist is fixed for known
//! providers and, for a custom base URL, taken from the URL the user typed when
//! they configured it. Nothing at request time can widen it: the agent chooses
//! among configured providers, it does not choose hosts.
//!
//! Keys are not here. They live in the operating system keychain and are read
//! only inside the network gateway, at the moment a header is built.

use serde::{Deserialize, Serialize};

use crate::appdata::{read_json_lenient, write_json, Paths};
use crate::error::{CommandError, CommandResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Anthropic,
    /// Any OpenAI-compatible endpoint, including local servers.
    // Named explicitly: snake_case would render this `open_ai_compatible`,
    // which is not how anyone writes it, and the name appears in the
    // user-visible `providers.json`.
    #[serde(rename = "openai_compatible")]
    #[cfg_attr(feature = "ts", ts(rename = "openai_compatible"))]
    OpenAiCompatible,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    /// Stable id, also the keychain account name.
    pub id: String,
    pub label: String,
    pub kind: ProviderKind,
    /// Base URL, without a trailing slash.
    pub base_url: String,
    pub model: String,
    /// True when a key for this provider is present in the keychain. Never the
    /// key itself.
    #[serde(default)]
    pub has_key: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderFile {
    #[serde(default)]
    providers: Vec<Provider>,
    #[serde(default)]
    selected: Option<String>,
}

pub fn load(paths: &Paths) -> Vec<Provider> {
    let file: ProviderFile =
        read_json_lenient(&paths.data_dir().join("providers.json")).unwrap_or_default();
    let mut providers = file.providers;
    if providers.is_empty() {
        providers = default_providers();
    }
    providers
}

pub fn save(paths: &Paths, providers: &[Provider]) -> CommandResult<()> {
    let file = ProviderFile {
        providers: providers.to_vec(),
        selected: None,
    };
    write_json(
        &paths.data_dir().join("providers.json"),
        &serde_json::to_value(&file)?,
    )
}

/// The providers NoteBrowse knows about out of the box. Neither has a key, so
/// neither can be used until the user adds one.
pub fn default_providers() -> Vec<Provider> {
    vec![
        Provider {
            id: "anthropic".into(),
            label: "Anthropic".into(),
            kind: ProviderKind::Anthropic,
            base_url: "https://api.anthropic.com".into(),
            model: "claude-opus-5".into(),
            has_key: false,
        },
        Provider {
            id: "openai".into(),
            label: "OpenAI".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: "https://api.openai.com".into(),
            model: "gpt-5".into(),
            has_key: false,
        },
    ]
}

/// The single host a provider may be contacted on.
pub fn allowed_host(provider: &Provider) -> CommandResult<String> {
    let url = url_host(&provider.base_url).ok_or_else(|| {
        CommandError::new(
            "bad_provider",
            format!("{} has no usable base URL.", provider.label),
        )
    })?;
    Ok(url)
}

/// Parse the host out of a URL without pulling in a URL crate for one field.
pub fn url_host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?;
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

/// True when a URL may be used at all: https everywhere, plus plain http to a
/// loopback address in development so a local model server can be tested.
pub fn is_acceptable_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    if lower.starts_with("https://") {
        return true;
    }
    if !lower.starts_with("http://") {
        return false;
    }
    let insecure_allowed =
        cfg!(debug_assertions) && std::env::var_os("NB_ALLOW_INSECURE_PROVIDER_HOSTS").is_some();
    if !insecure_allowed {
        return false;
    }
    matches!(
        url_host(&lower)
            .as_deref()
            .map(|h| h.split(':').next().unwrap_or(h).to_string())
            .as_deref(),
        Some("localhost") | Some("127.0.0.1") | Some("[::1]") | Some("::1")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_parsed_without_a_url_crate() {
        assert_eq!(
            url_host("https://api.anthropic.com/v1/messages").as_deref(),
            Some("api.anthropic.com")
        );
        assert_eq!(
            url_host("https://user:pw@example.com/x").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            url_host("http://localhost:11434").as_deref(),
            Some("localhost:11434")
        );
        assert_eq!(url_host("not a url"), None);
    }

    #[test]
    fn plain_http_is_refused_outside_development_loopback() {
        assert!(is_acceptable_url("https://api.openai.com/v1"));
        assert!(!is_acceptable_url("http://evil.example.com"));
        assert!(!is_acceptable_url("file:///etc/passwd"));
        assert!(!is_acceptable_url("ftp://example.com"));
        // Even a loopback URL needs the development opt-in.
        if std::env::var_os("NB_ALLOW_INSECURE_PROVIDER_HOSTS").is_none() {
            assert!(!is_acceptable_url("http://localhost:11434"));
        }
    }
}
