//! Types shared across the Rust host, the MCP server, and (via ts-rs) the
//! TypeScript frontend.

use serde::{Deserialize, Serialize};

/// How much a rendered note is allowed to do.
///
/// These are three distinct privileges, never a single "trusted" boolean:
/// running scripts and reaching the network are separate decisions, and the
/// difference between them is the difference between a broken layout and a
/// note that can exfiltrate the vault.
///
/// Trust is stored in the application data directory, keyed by vault id —
/// **never inside the vault**. A vault downloaded from the internet therefore
/// arrives with no privileges and cannot grant itself any.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize, Hash,
)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum TrustLevel {
    /// No scripts, no forms, no popups, no network. The default for every
    /// vault, every folder, and every file.
    #[default]
    Static,
    /// Scripts and forms may run. Network access is still denied.
    Scripts,
    /// Scripts may also reach the network over https. The most dangerous level:
    /// a note can send anything it can read to anywhere.
    ScriptsAndNetwork,
}

impl TrustLevel {
    /// The `sandbox` attribute for a preview iframe at this trust level.
    ///
    /// Computed in Rust so the privileged side stays authoritative; the
    /// frontend renders the string it is given rather than deriving its own.
    ///
    /// Never granted at any level:
    /// - `allow-same-origin` — would collapse the origin barrier that makes the
    ///   iframe opaque, and is the single most important omission here.
    /// - `allow-popups`, `allow-top-navigation*` — would let a note navigate or
    ///   spawn windows outside the preview.
    /// - `allow-downloads` — would let a note write to the user's disk.
    /// - `allow-pointer-lock`, `allow-presentation` — no legitimate use in a note.
    pub fn sandbox_attr(self) -> &'static str {
        match self {
            // Static CSP allows only our nonce-bearing shim, never author scripts.
            // Without this token even the trusted theme/scroll bridge cannot run.
            TrustLevel::Static => "allow-scripts",
            TrustLevel::Scripts | TrustLevel::ScriptsAndNetwork => {
                "allow-scripts allow-forms allow-modals"
            }
        }
    }

    /// Permissions Policy for the iframe. Every powerful feature is denied;
    /// clipboard writing is enabled separately per vault for notes with copy
    /// buttons.
    pub fn allow_attr(self, clipboard_write: bool) -> String {
        // The iframe `allow` attribute takes an allowlist per feature, where
        // `'none'` denies it. The `()` form belongs in the Permissions-Policy
        // *header* and is rejected as a malformed origin here.
        let clip = if clipboard_write {
            "clipboard-write 'self'"
        } else {
            "clipboard-write 'none'"
        };
        format!(
            "{clip}; camera 'none'; microphone 'none'; geolocation 'none'; \
             fullscreen 'none'; payment 'none'; usb 'none'; midi 'none'; serial 'none'; \
             bluetooth 'none'; display-capture 'none'; accelerometer 'none'; \
             gyroscope 'none'; magnetometer 'none'; xr-spatial-tracking 'none'; \
             local-fonts 'none'; idle-detection 'none'; screen-wake-lock 'none'"
        )
    }

    pub fn allows_scripts(self) -> bool {
        matches!(self, TrustLevel::Scripts | TrustLevel::ScriptsAndNetwork)
    }

    pub fn allows_network(self) -> bool {
        matches!(self, TrustLevel::ScriptsAndNetwork)
    }

    pub fn label(self) -> &'static str {
        match self {
            TrustLevel::Static => "Static",
            TrustLevel::Scripts => "Scripts",
            TrustLevel::ScriptsAndNetwork => "Scripts + Network",
        }
    }
}

/// The scope a trust decision applies to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "scope",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum TrustScope {
    Vault,
    Folder { path: String },
    File { path: String },
}

/// A stored trust decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TrustGrant {
    pub scope: TrustScope,
    pub level: TrustLevel,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub granted_at_ms: i64,
    /// Domains the note may contact at `ScriptsAndNetwork`. Empty means "any
    /// https host", which the UI warns about explicitly.
    #[serde(default)]
    pub allowed_domains: Vec<String>,
}

/// Everything the frontend needs to mount a preview iframe. Produced by Rust so
/// the sandbox string, the CSP, and the URL cannot drift apart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PreviewFrameConfig {
    pub url: String,
    pub sandbox: String,
    pub allow: String,
    pub trust: TrustLevel,
    /// True when the note contains scripts, so the UI can offer a trust prompt
    /// rather than nagging about every static note.
    pub has_scripts: bool,
}
