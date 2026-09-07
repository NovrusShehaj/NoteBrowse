//! Append-only audit log for anything that touches the vault on an agent's or
//! external client's behalf.
//!
//! Written as JSON Lines so it can be tailed, grepped, and rotated without a
//! parser. Content excerpts are truncated and secrets are never included.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One line of the audit log.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub at_ms: i64,
    /// "agent" or "mcp".
    pub source: String,
    /// Session or client identifier.
    pub actor: String,
    pub tool: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    /// "allow" | "ask" | "deny" | "applied" | "failed"
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct AuditLog {
    path: PathBuf,
}

/// Truncate long free text so a note's contents never end up wholesale in a log.
const MAX_DETAIL: usize = 400;

impl AuditLog {
    pub fn new(path: impl Into<PathBuf>) -> std::io::Result<Self> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn append(&self, mut entry: AuditEntry) {
        if let Some(d) = entry.detail.take() {
            entry.detail = Some(redact(&d));
        }
        let Ok(line) = serde_json::to_string(&entry) else {
            return;
        };
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = writeln!(f, "{line}");
        }
    }

    /// Read the most recent `limit` entries, newest last.
    pub fn tail(&self, limit: usize) -> Vec<AuditEntry> {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return Vec::new();
        };
        let lines: Vec<&str> = text.lines().collect();
        lines
            .iter()
            .rev()
            .take(limit)
            .rev()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }
}

/// Remove anything that looks like a credential, then truncate.
///
/// Defence in depth: secrets are not supposed to reach this code at all, since
/// the network gateway substitutes them in Rust and never hands them to callers.
pub fn redact(s: &str) -> String {
    let mut out = String::with_capacity(s.len().min(MAX_DETAIL) + 16);
    for token in s.split_inclusive(char::is_whitespace) {
        let t = token.trim();
        let looks_secret = t.starts_with("sk-")
            || t.starts_with("sk_")
            || t.starts_with("Bearer")
            || t.starts_with("xoxb-")
            || t.starts_with("ghp_")
            || t.starts_with("AKIA")
            || (t.len() >= 32
                && t.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                && t.chars().any(|c| c.is_ascii_digit())
                && t.chars().any(|c| c.is_ascii_alphabetic()));
        out.push_str(if looks_secret { "[redacted] " } else { token });
        if out.len() > MAX_DETAIL {
            break;
        }
    }
    if out.len() > MAX_DETAIL {
        out.truncate(MAX_DETAIL);
        out.push('…');
    }
    out
}
