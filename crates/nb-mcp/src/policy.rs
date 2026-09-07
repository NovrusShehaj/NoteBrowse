//! What an external MCP client is allowed to do.
//!
//! Two independent gates, and both must open before anything is written:
//!
//! 1. **The launch mode.** `--mode read-only` is the default. A client that
//!    wants to write must have been started by the user with `--mode write`,
//!    which is a decision made outside the vault, in a config file the user
//!    controls.
//! 2. **The vault policy file.** `.notebrowse/mcp-policy.json` can narrow
//!    things further, listing folders that may be written and folders that are
//!    off limits entirely.
//!
//! The policy file lives *inside* the vault, which means it can only ever
//! narrow. A vault that arrives with `{"mode": "write"}` in it gains nothing:
//! the mode comes from the command line, and this file is never consulted for
//! permission it was not already given. That asymmetry is deliberate — a
//! downloaded vault must not be able to grant itself privileges.

use serde::{Deserialize, Serialize};

use nb_core::vault::VaultRoot;

/// What the server was launched to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// The default. Every write tool refuses.
    #[default]
    ReadOnly,
    Write,
}

impl Mode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "read-only" | "readonly" | "read_only" => Some(Mode::ReadOnly),
            "write" => Some(Mode::Write),
            _ => None,
        }
    }
}

/// The optional in-vault policy file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PolicyFile {
    /// Folders that may be written, vault-relative. Empty means "anywhere the
    /// launch mode already allows".
    pub allow_write: Vec<String>,
    /// Folders no tool may read or write, whatever the mode.
    pub deny: Vec<String>,
}

pub const POLICY_PATH: &str = ".notebrowse/mcp-policy.json";

/// Everything the server checks a path against.
#[derive(Debug, Clone)]
pub struct Policy {
    pub mode: Mode,
    file: PolicyFile,
}

/// Why a path was refused. Each maps to a message the client can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    ReadOnlyMode,
    NotInAllowlist(String),
    Denied(String),
    /// NoteBrowse's own configuration, which an external agent never edits.
    Reserved(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::ReadOnlyMode => write!(
                f,
                "This server is running read-only. Restart it with --mode write to allow changes."
            ),
            Refusal::NotInAllowlist(p) => write!(
                f,
                "{p} is outside the folders {POLICY_PATH} allows writing to."
            ),
            Refusal::Denied(p) => write!(f, "{p} is in this vault's deny list."),
            Refusal::Reserved(p) => write!(
                f,
                "{p} is NoteBrowse's own configuration and is not editable over MCP."
            ),
        }
    }
}

impl Policy {
    /// Load the policy for a vault. A missing or malformed file is the empty
    /// policy: it can only narrow, so failing to read it must not widen.
    pub fn load(root: &VaultRoot, mode: Mode) -> Self {
        let file = root
            .resolve(POLICY_PATH)
            .ok()
            .and_then(|p| std::fs::read_to_string(p.abs()).ok())
            .and_then(|text| serde_json::from_str::<PolicyFile>(&text).ok())
            .unwrap_or_default();
        Self { mode, file }
    }

    pub fn with_file(mode: Mode, file: PolicyFile) -> Self {
        Self { mode, file }
    }

    /// May this path be read?
    pub fn may_read(&self, path: &str) -> Result<(), Refusal> {
        if let Some(under) = covered_by(&self.file.deny, path) {
            return Err(Refusal::Denied(under));
        }
        Ok(())
    }

    /// May this path be written?
    ///
    /// Order matters: the launch mode is checked first, so a read-only server
    /// gives the same answer for every path and the policy file cannot even
    /// appear to be the thing granting access.
    pub fn may_write(&self, path: &str) -> Result<(), Refusal> {
        if self.mode != Mode::Write {
            return Err(Refusal::ReadOnlyMode);
        }
        if is_reserved(path) {
            return Err(Refusal::Reserved(path.to_string()));
        }
        if let Some(under) = covered_by(&self.file.deny, path) {
            return Err(Refusal::Denied(under));
        }
        if !self.file.allow_write.is_empty() && covered_by(&self.file.allow_write, path).is_none() {
            return Err(Refusal::NotInAllowlist(path.to_string()));
        }
        Ok(())
    }
}

/// `.notebrowse/` is NoteBrowse's own state: trust decisions, workspace
/// configuration, the MCP policy itself. A tool that could rewrite the policy
/// file could rewrite its own permissions, so it cannot.
fn is_reserved(path: &str) -> bool {
    path == ".notebrowse" || path.starts_with(".notebrowse/")
}

/// The first prefix in `prefixes` that covers `path`, matched on whole segments.
///
/// Segment matching is the point: `Projects` must not cover `Projects-old`,
/// which a plain `starts_with` would happily do.
fn covered_by(prefixes: &[String], path: &str) -> Option<String> {
    prefixes
        .iter()
        .find(|prefix| {
            let prefix = prefix.trim_end_matches('/');
            prefix.is_empty() || path == prefix || path.starts_with(&format!("{prefix}/"))
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(mode: Mode, allow: &[&str], deny: &[&str]) -> Policy {
        Policy::with_file(
            mode,
            PolicyFile {
                allow_write: allow.iter().map(|s| (*s).into()).collect(),
                deny: deny.iter().map(|s| (*s).into()).collect(),
            },
        )
    }

    #[test]
    fn read_only_is_the_default() {
        assert_eq!(Mode::default(), Mode::ReadOnly);
        assert_eq!(Mode::parse("write"), Some(Mode::Write));
        assert_eq!(Mode::parse("read-only"), Some(Mode::ReadOnly));
        assert_eq!(Mode::parse("full"), None);
        assert_eq!(Mode::parse(""), None);
    }

    #[test]
    fn read_only_refuses_every_write() {
        let p = policy(Mode::ReadOnly, &[], &[]);
        assert_eq!(p.may_write("a.md"), Err(Refusal::ReadOnlyMode));
        // Even a path the allowlist would otherwise permit.
        let p = policy(Mode::ReadOnly, &["Notes"], &[]);
        assert_eq!(p.may_write("Notes/a.md"), Err(Refusal::ReadOnlyMode));
    }

    #[test]
    fn write_mode_allows_the_vault_by_default() {
        let p = policy(Mode::Write, &[], &[]);
        assert!(p.may_write("Notes/a.md").is_ok());
    }

    #[test]
    fn an_allowlist_narrows_write_mode() {
        let p = policy(Mode::Write, &["Notes"], &[]);
        assert!(p.may_write("Notes/a.md").is_ok());
        assert!(p.may_write("Notes").is_ok());
        assert!(matches!(
            p.may_write("Archive/a.md"),
            Err(Refusal::NotInAllowlist(_))
        ));
    }

    /// A `starts_with` check would let `Notes-private` through on a `Notes`
    /// allowlist. Segment matching is what stops it.
    #[test]
    fn an_allowlist_entry_does_not_cover_a_sibling_with_the_same_prefix() {
        let p = policy(Mode::Write, &["Notes"], &[]);
        assert!(matches!(
            p.may_write("Notes-private/secret.md"),
            Err(Refusal::NotInAllowlist(_))
        ));
        let p = policy(Mode::Write, &[], &["Private"]);
        assert!(p.may_read("Private-ish/a.md").is_ok());
        assert!(matches!(
            p.may_read("Private/a.md"),
            Err(Refusal::Denied(_))
        ));
    }

    #[test]
    fn deny_beats_allow() {
        let p = policy(Mode::Write, &["Notes"], &["Notes/Secret"]);
        assert!(p.may_write("Notes/a.md").is_ok());
        assert!(matches!(
            p.may_write("Notes/Secret/a.md"),
            Err(Refusal::Denied(_))
        ));
        assert!(matches!(
            p.may_read("Notes/Secret/a.md"),
            Err(Refusal::Denied(_))
        ));
    }

    /// The whole point of the asymmetry: the file is inside the vault, so it
    /// may narrow but must never widen.
    #[test]
    fn the_policy_file_can_never_grant_write_access() {
        let p = policy(Mode::ReadOnly, &["", "Notes", "/"], &[]);
        assert_eq!(p.may_write("Notes/a.md"), Err(Refusal::ReadOnlyMode));
        assert_eq!(p.may_write("anything"), Err(Refusal::ReadOnlyMode));
    }

    #[test]
    fn notebrowses_own_configuration_is_never_writable() {
        let p = policy(Mode::Write, &[], &[]);
        assert!(matches!(
            p.may_write(".notebrowse/mcp-policy.json"),
            Err(Refusal::Reserved(_))
        ));
        assert!(matches!(
            p.may_write(".notebrowse"),
            Err(Refusal::Reserved(_))
        ));
        // A similarly named ordinary folder is not reserved.
        assert!(p.may_write(".notebrowse-notes/a.md").is_ok());
    }

    #[test]
    fn an_empty_deny_entry_denies_the_whole_vault() {
        // A user who writes `"deny": [""]` means "nothing", and gets it.
        let p = policy(Mode::Write, &[], &[""]);
        assert!(matches!(p.may_read("a.md"), Err(Refusal::Denied(_))));
        assert!(matches!(p.may_write("a.md"), Err(Refusal::Denied(_))));
    }

    #[test]
    fn a_missing_policy_file_narrows_nothing_but_grants_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = VaultRoot::open(dir.path()).expect("root");
        assert_eq!(Policy::load(&root, Mode::ReadOnly).mode, Mode::ReadOnly);
        assert!(Policy::load(&root, Mode::Write).may_write("a.md").is_ok());
    }

    #[test]
    fn a_malformed_policy_file_does_not_widen_access() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join(".notebrowse")).expect("mkdir");
        std::fs::write(dir.path().join(POLICY_PATH), "{ not json").expect("write");
        let root = VaultRoot::open(dir.path()).expect("root");
        let p = Policy::load(&root, Mode::ReadOnly);
        assert_eq!(p.may_write("a.md"), Err(Refusal::ReadOnlyMode));
    }
}
