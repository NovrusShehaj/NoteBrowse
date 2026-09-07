//! One error type crossing the IPC boundary.
//!
//! Errors are returned as a stable `{ code, message, detail }` shape so the UI
//! can branch on `code` without parsing prose, and so a message can be shown to
//! the user without leaking an absolute filesystem path from the host.

use serde::{Deserialize, Serialize};

use nb_core::changeset::ChangeError;
use nb_core::index::IndexError;
use nb_core::vault::{IoError, OpError, PathError};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    /// Stable machine-readable discriminator, e.g. `path`, `conflict`, `not_found`.
    pub code: String,
    /// Short sentence suitable for display.
    pub message: String,
    /// Extra machine-readable context, e.g. the two hashes of a conflict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub detail: Option<serde_json::Value>,
}

impl CommandError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            detail: None,
        }
    }

    pub fn with_detail(mut self, detail: serde_json::Value) -> Self {
        self.detail = Some(detail);
        self
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("internal", message)
    }

    pub fn not_found(what: impl Into<String>) -> Self {
        Self::new("not_found", what)
    }

    pub fn unknown_vault(id: &str) -> Self {
        Self::new("unknown_vault", format!("No vault is open with id {id}."))
    }
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for CommandError {}

impl From<PathError> for CommandError {
    fn from(e: PathError) -> Self {
        // Path errors are the security boundary reporting a refusal. The
        // message describes the rule, never the absolute path it protected.
        CommandError::new("path", e.to_string())
    }
}

impl From<IoError> for CommandError {
    fn from(e: IoError) -> Self {
        match e {
            IoError::NotFound(p) => CommandError::new("not_found", format!("{p} does not exist.")),
            IoError::AlreadyExists(p) => {
                CommandError::new("already_exists", format!("{p} already exists."))
            }
            IoError::IsDirectory(p) => {
                CommandError::new("is_directory", format!("{p} is a folder."))
            }
            IoError::Conflict {
                ref path,
                ref expected_hash,
                ref actual_hash,
            } => CommandError::new(
                "conflict",
                format!("{path} changed on disk since it was loaded."),
            )
            .with_detail(serde_json::json!({
                "path": path,
                "expectedHash": expected_hash,
                "actualHash": actual_hash,
            })),
            IoError::TooLarge { size, limit } => CommandError::new(
                "too_large",
                format!("The file is {size} bytes; NoteBrowse opens files up to {limit} bytes."),
            ),
            IoError::NotUtf8(p) => CommandError::new("not_utf8", format!("{p} is not UTF-8 text.")),
            IoError::PermissionDenied(p) => {
                CommandError::new("permission_denied", format!("Not allowed to write {p}."))
            }
            other => CommandError::new("io", other.to_string()),
        }
    }
}

impl From<OpError> for CommandError {
    fn from(e: OpError) -> Self {
        match e {
            OpError::Path(p) => p.into(),
            OpError::Io(io) => io.into(),
            OpError::AlreadyExists(p) => {
                CommandError::new("already_exists", format!("{p} already exists."))
            }
            OpError::NotFound(p) => CommandError::new("not_found", format!("{p} does not exist.")),
            OpError::IntoItself(p) => {
                CommandError::new("into_itself", format!("{p} cannot be moved inside itself."))
            }
            OpError::IsVaultRoot => CommandError::new(
                "is_vault_root",
                "The vault folder itself cannot be changed.",
            ),
            OpError::Fs(m) => CommandError::new("io", m),
        }
    }
}

impl From<IndexError> for CommandError {
    fn from(e: IndexError) -> Self {
        CommandError::new("index", e.to_string())
    }
}

impl From<ChangeError> for CommandError {
    fn from(e: ChangeError) -> Self {
        let code = match &e {
            ChangeError::Empty | ChangeError::TooManyOps { .. } => "change_set",
            ChangeError::Path { .. } => "path",
            ChangeError::Conflict { .. } => "conflict",
            ChangeError::AlreadyExists { .. } => "already_exists",
            ChangeError::NotFound { .. } => "not_found",
            ChangeError::IsDirectory { .. } => "is_directory",
            ChangeError::NotText { .. } => "not_utf8",
            ChangeError::HunkMismatch { .. } | ChangeError::OverlappingHunks { .. } => "hunk",
            ChangeError::RenameDirectory { .. } => "rename_directory",
            ChangeError::IsVaultRoot { .. } => "is_vault_root",
            ChangeError::RolledBack { .. } => "rolled_back",
            ChangeError::RollbackFailed { .. } => "rollback_failed",
            ChangeError::Io { .. } | ChangeError::Fs { .. } => "io",
        };
        CommandError::new(code, e.to_string())
    }
}

impl From<std::io::Error> for CommandError {
    fn from(e: std::io::Error) -> Self {
        CommandError::new("io", e.to_string())
    }
}

impl From<serde_json::Error> for CommandError {
    fn from(e: serde_json::Error) -> Self {
        CommandError::new("json", e.to_string())
    }
}

pub type CommandResult<T> = Result<T, CommandError>;
