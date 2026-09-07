//! The MCP audit log.
//!
//! Every tool call that touches the vault appends one line. Written to
//! `<cache>/mcp-audit.jsonl` rather than into the vault, because a log inside
//! the vault would be editable by the very client it records.
//!
//! Reuses `nb_core::policy::AuditLog`, which redacts anything that looks like a
//! credential before writing.

use std::path::Path;

use nb_core::policy::{AuditEntry, AuditLog};

#[derive(Debug, Clone)]
pub struct AuditSink {
    log: Option<AuditLog>,
}

impl AuditSink {
    pub fn open(path: &Path) -> Self {
        Self {
            log: AuditLog::new(path).ok(),
        }
    }

    /// A sink that discards everything, for tests that are not about auditing.
    pub fn disabled() -> Self {
        Self { log: None }
    }

    pub fn read(&self, client: &str, tool: &str, path: &str) {
        self.append(client, tool, path, "allow", None);
    }

    pub fn write(&self, client: &str, tool: &str, path: &str, bytes: u64) {
        self.append(client, tool, path, "applied", Some(bytes));
    }

    pub fn refused(&self, client: &str, tool: &str, path: &str, reason: &str) {
        self.append_with(client, tool, path, "deny", Some(reason.to_string()), None);
    }

    fn append(&self, client: &str, tool: &str, path: &str, outcome: &str, bytes: Option<u64>) {
        self.append_with(client, tool, path, outcome, None, bytes);
    }

    fn append_with(
        &self,
        client: &str,
        tool: &str,
        path: &str,
        outcome: &str,
        detail: Option<String>,
        bytes: Option<u64>,
    ) {
        let Some(log) = &self.log else { return };
        log.append(AuditEntry {
            at_ms: now_ms(),
            source: "mcp".into(),
            actor: client.to_string(),
            tool: tool.to_string(),
            paths: if path.is_empty() {
                Vec::new()
            } else {
                vec![path.to_string()]
            },
            outcome: outcome.to_string(),
            detail,
            bytes,
        });
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
