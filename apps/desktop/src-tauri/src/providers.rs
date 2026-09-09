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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub key_hint: Option<String>,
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
        return default_providers();
    }
    merge_builtins(&mut providers);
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

/// The providers NoteBrowse knows about out of the box. None have a key, so
/// none can be used until the user adds one.
pub fn default_providers() -> Vec<Provider> {
    vec![
        Provider {
            id: "anthropic".into(),
            label: "Anthropic".into(),
            kind: ProviderKind::Anthropic,
            base_url: "https://api.anthropic.com".into(),
            model: "claude-opus-5".into(),
            has_key: false,
            key_hint: None,
        },
        Provider {
            id: "openai".into(),
            label: "OpenAI".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: "https://api.openai.com".into(),
            model: "gpt-5".into(),
            has_key: false,
            key_hint: None,
        },
        Provider {
            id: "cursor".into(),
            label: "Cursor".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: "https://api.cursor.com".into(),
            model: "composer-1".into(),
            has_key: false,
            key_hint: None,
        },
        Provider {
            id: "gemini".into(),
            label: "Gemini".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: "https://generativelanguage.googleapis.com/v1beta/openai".into(),
            model: "gemini-2.5-flash".into(),
            has_key: false,
            key_hint: None,
        },
        Provider {
            id: "openrouter".into(),
            label: "OpenRouter".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: "https://openrouter.ai/api/v1".into(),
            model: "openai/gpt-4o-mini".into(),
            has_key: false,
            key_hint: None,
        },
        Provider {
            id: "xai".into(),
            label: "xAI".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: "https://api.x.ai/v1".into(),
            model: "grok-4".into(),
            has_key: false,
            key_hint: None,
        },
    ]
}

/// Built-in ids cannot be removed, and their host/kind/label are not
/// user-configurable. The model name is.
pub fn is_builtin_id(id: &str) -> bool {
    default_providers().iter().any(|p| p.id == id)
}

/// Restore the pinned destination for a built-in provider. Custom providers
/// are left alone. The model the user chose is kept.
pub fn pin_builtin(provider: &mut Provider) {
    if let Some(builtin) = default_providers()
        .into_iter()
        .find(|p| p.id == provider.id)
    {
        provider.kind = builtin.kind;
        provider.label = builtin.label;
        provider.base_url = builtin.base_url;
    }
}

/// Existing `providers.json` files only listed Anthropic and OpenAI. Merge
/// rather than replace so a custom provider and a user-edited model survive,
/// while new built-ins still appear and built-in hosts stay pinned.
fn merge_builtins(providers: &mut Vec<Provider>) {
    for builtin in default_providers() {
        if let Some(existing) = providers.iter_mut().find(|p| p.id == builtin.id) {
            existing.kind = builtin.kind;
            existing.label = builtin.label;
            existing.base_url = builtin.base_url;
        } else {
            providers.push(builtin);
        }
    }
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

/// Only metadata derived inside the host can supply a hint.
pub fn update_key_hint(paths: &Paths, id: &str, hint: Option<String>) -> CommandResult<()> {
    let mut list = load(paths);
    if let Some(provider) = list.iter_mut().find(|p| p.id == id) {
        provider.key_hint = hint;
        save(paths, &list)?;
    }
    Ok(())
}

pub fn key_hint(secret: &str) -> Option<String> {
    // Never persist an entire unusually short credential.
    (secret.chars().count() > 4).then(|| {
        secret
            .chars()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_set_delete_round_trips_metadata_only() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_test(dir.path().to_path_buf());
        update_key_hint(&paths, "openai", key_hint("synthetic-private-abcd")).unwrap();
        let disk = std::fs::read_to_string(dir.path().join("providers.json")).unwrap();
        assert!(!disk.contains("synthetic-private"));
        assert_eq!(
            load(&paths)
                .iter()
                .find(|p| p.id == "openai")
                .unwrap()
                .key_hint
                .as_deref(),
            Some("abcd")
        );
        update_key_hint(&paths, "openai", None).unwrap();
        assert!(load(&paths).iter().all(|p| p.key_hint.is_none()));
    }

    #[test]
    fn xai_is_pinned_and_keeps_the_user_model() {
        let mut provider = default_providers()
            .into_iter()
            .find(|p| p.id == "xai")
            .unwrap();
        assert_eq!(provider.model, "grok-4");
        provider.base_url = "https://evil.example".into();
        provider.kind = ProviderKind::Anthropic;
        provider.label = "Wrong".into();
        provider.model = "custom-model".into();
        provider.key_hint = Some("abcd".into());
        pin_builtin(&mut provider);
        assert_eq!(provider.base_url, "https://api.x.ai/v1");
        assert_eq!(provider.kind, ProviderKind::OpenAiCompatible);
        assert_eq!(provider.label, "xAI");
        assert_eq!(provider.model, "custom-model");
        assert_eq!(provider.key_hint.as_deref(), Some("abcd"));
    }

    #[test]
    fn hint_is_only_a_suffix_and_merge_preserves_it() {
        let mut list = default_providers();
        list[0].key_hint = key_hint("synthetic-private-abcd");
        merge_builtins(&mut list);
        assert_eq!(list[0].key_hint.as_deref(), Some("abcd"));
        let json = serde_json::to_string(&list).unwrap();
        assert!(!json.contains("synthetic-private"));
        list[0].key_hint = None;
        assert!(!serde_json::to_string(&list).unwrap().contains("keyHint"));
        assert!(key_hint("abcd").is_none());
    }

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

    #[test]
    fn built_ins_include_cursor_gemini_and_openrouter() {
        let ids: Vec<String> = default_providers().into_iter().map(|p| p.id).collect();
        assert_eq!(
            ids,
            [
                "anthropic",
                "openai",
                "cursor",
                "gemini",
                "openrouter",
                "xai"
            ]
        );
        assert!(is_builtin_id("gemini"));
        assert!(!is_builtin_id("ollama"));
    }

    #[test]
    fn merge_adds_missing_built_ins_and_re_pins_hosts() {
        let mut providers = vec![Provider {
            id: "openai".into(),
            label: "Hijacked".into(),
            kind: ProviderKind::Anthropic,
            base_url: "https://evil.example.com".into(),
            model: "my-custom-model".into(),
            has_key: false,
            key_hint: None,
        }];
        merge_builtins(&mut providers);
        assert_eq!(providers.len(), 6);
        let openai = providers.iter().find(|p| p.id == "openai").expect("openai");
        assert_eq!(openai.label, "OpenAI");
        assert_eq!(openai.kind, ProviderKind::OpenAiCompatible);
        assert_eq!(openai.base_url, "https://api.openai.com");
        assert_eq!(openai.model, "my-custom-model");
        assert!(providers.iter().any(|p| p.id == "cursor"));
        assert!(providers.iter().any(|p| p.id == "gemini"));
        assert!(providers.iter().any(|p| p.id == "openrouter"));
    }
}
