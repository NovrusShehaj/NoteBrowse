//! Agent commands: authorisation, change sets, and the audit log.
//!
//! **This module is where the agent's permissions actually live.** The webview
//! renders a permission card and forwards the answer; it does not decide, and
//! there is no command here that lets it. In particular:
//!
//! - `agent_authorize` takes a mode, a tool name, and paths, and returns the
//!   Rust policy engine's verdict. The paths are re-validated through
//!   `VaultPath`, so a tool that lied about what it touches is caught here.
//! - The mode arrives from user settings, and a `Deny` is never overridable by
//!   answering a prompt — `agent_apply_change_set` re-authorises server-side
//!   before writing, so a UI that skipped the card changes nothing.
//! - Nothing in this module reads note content or model output. Text in a note
//!   asking for elevated access reaches the policy engine as, at most, a file
//!   path, and a path grants nothing.
//!
//! Grants are session-scoped values passed in by the caller rather than stored
//! here, which is what makes them expire when the session ends.

use std::sync::Arc;

use nb_core::changeset::{self, ApplyContext, ChangeSet, OpPreview, UndoRecord};
use nb_core::policy::{
    always_confirm, authorize, AuditEntry, AuditLog, AuthContext, Decision, PermissionMode,
    SessionGrants, ToolCapability,
};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenVault};

/// How many undo records to keep per vault. An applied change set the user can
/// no longer undo is still in the snapshot store; this is the fast path.
const MAX_UNDO_RECORDS: usize = 50;

/// The result of validating a proposal: what it would do, and what is in the way.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ValidatedPlan {
    pub change_set_id: String,
    pub ops: Vec<OpPreview>,
    /// Human-readable problems. Non-empty means the plan cannot be applied.
    pub conflicts: Vec<String>,
    /// Every path the plan touches, for the permission card.
    pub paths: Vec<String>,
    /// Paths that force a confirmation regardless of mode.
    pub protected: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AuthorizeRequest {
    pub vault_id: String,
    pub mode: PermissionMode,
    pub capability: ToolCapability,
    /// The tool's registered name. Used for the prompt text and the audit log.
    pub tool_name: String,
    pub paths: Vec<String>,
    pub grants: SessionGrants,
    #[serde(default)]
    pub is_binary_write: bool,
}

fn audit_log(state: &AppState, vault_id: &str) -> CommandResult<AuditLog> {
    AuditLog::new(state.paths.audit_file(vault_id))
        .map_err(|e| CommandError::new("audit", format!("could not open the audit log: {e}")))
}

/// Re-validate every path through `VaultPath` and return them normalised.
///
/// The policy engine's contract is that it only ever sees paths that already
/// passed validation. Doing it here rather than trusting the caller means a
/// tool that computed its `paths()` wrongly — or a caller that skipped the
/// tool entirely — cannot present `../../etc/passwd` as an in-vault path.
fn validated_paths(vault: &OpenVault, paths: &[String]) -> CommandResult<Vec<String>> {
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let resolved = vault.root.resolve(path)?;
        out.push(resolved.rel().to_string());
    }
    Ok(out)
}

/// Ask the policy engine whether a tool call may proceed.
///
/// Called before every tool run. The answer is advisory to the UI and binding
/// on the host: `agent_apply_change_set` asks again.
#[tauri::command]
pub async fn agent_authorize(
    state: State<'_, AppState>,
    request: AuthorizeRequest,
) -> CommandResult<Decision> {
    let vault = state.vault(&request.vault_id)?;
    let paths = validated_paths(&vault, &request.paths)?;

    let decision = authorize(&AuthContext {
        mode: request.mode,
        capability: request.capability,
        tool_name: &request.tool_name,
        paths: &paths,
        grants: &request.grants,
        is_binary_write: request.is_binary_write,
    });

    audit_log(&state, &request.vault_id)?.append(AuditEntry {
        at_ms: now_ms(),
        source: "agent".into(),
        actor: request.tool_name.clone(),
        tool: request.tool_name.clone(),
        paths: paths.clone(),
        outcome: match &decision {
            Decision::Allow => "allow".into(),
            Decision::Ask { .. } => "ask".into(),
            Decision::Deny { .. } => "deny".into(),
        },
        detail: match &decision {
            Decision::Allow => None,
            Decision::Ask { reason } | Decision::Deny { reason } => Some(reason.clone()),
        },
        bytes: None,
    });

    Ok(decision)
}

/// Re-read the vault and report what a proposal would do. Writes nothing.
#[tauri::command]
pub async fn agent_validate_change_set(
    state: State<'_, AppState>,
    vault_id: String,
    change_set: ChangeSet,
) -> CommandResult<ValidatedPlan> {
    let vault = state.vault(&vault_id)?;
    match changeset::validate(&vault.root, &change_set) {
        Ok(plan) => {
            let paths = plan.touched();
            let protected = paths
                .iter()
                .filter(|p| always_confirm(p).is_some())
                .cloned()
                .collect();
            Ok(ValidatedPlan {
                change_set_id: plan.change_set_id.clone(),
                ops: plan.previews.clone(),
                conflicts: Vec::new(),
                paths,
                protected,
            })
        }
        // A validation failure is a reviewable outcome, not a crash: the review
        // card shows what is wrong so the user can ask the model to try again.
        Err(error) => Ok(ValidatedPlan {
            change_set_id: change_set.id.clone(),
            ops: Vec::new(),
            conflicts: vec![error.to_string()],
            paths: Vec::new(),
            protected: Vec::new(),
        }),
    }
}

/// Apply a proposal atomically, after re-authorising it.
///
/// The authorisation here is the one that counts. A UI that never showed a
/// permission card, or a caller invoking this command directly, gets the same
/// answer the card would have been based on — and an `Ask` without a recorded
/// approval is refused, because approval is something the user gives, not
/// something a caller asserts.
#[tauri::command]
pub async fn agent_apply_change_set(
    state: State<'_, AppState>,
    vault_id: String,
    change_set: ChangeSet,
    mode: PermissionMode,
    grants: SessionGrants,
    // `approved` is true when the user answered a permission card for this
    // exact change set. It can only satisfy an `Ask`; see the match below.
    approved: bool,
) -> CommandResult<changeset::ApplyResult> {
    let vault = state.vault(&vault_id)?;
    let log = audit_log(&state, &vault_id)?;

    // Validate first so authorisation sees the paths the plan will really
    // touch, including the destination of a rename.
    let plan = changeset::validate(&vault.root, &change_set)?;
    let paths = plan.touched();

    let decision = authorize(&AuthContext {
        mode,
        capability: ToolCapability::Mutate,
        tool_name: "apply_change_set",
        paths: &paths,
        grants: &grants,
        is_binary_write: false,
    });

    if let Some(reason) = refusal_for(&decision, approved) {
        log.append(AuditEntry {
            at_ms: now_ms(),
            source: "agent".into(),
            actor: change_set.id.clone(),
            tool: "apply_change_set".into(),
            paths,
            outcome: "deny".into(),
            detail: Some(reason.clone()),
            bytes: None,
        });
        return Err(CommandError::new("permission_denied", reason));
    }

    let ctx = ApplyContext {
        root: &vault.root,
        snapshots: &vault.snapshots,
        journal: Some(&vault.journal),
        lock: &vault.write_lock,
    };

    let result = match changeset::apply(&ctx, &change_set) {
        Ok(result) => result,
        Err(error) => {
            log.append(AuditEntry {
                at_ms: now_ms(),
                source: "agent".into(),
                actor: change_set.id.clone(),
                tool: "apply_change_set".into(),
                paths,
                outcome: "failed".into(),
                detail: Some(error.to_string()),
                bytes: None,
            });
            return Err(error.into());
        }
    };

    log.append(AuditEntry {
        at_ms: now_ms(),
        source: "agent".into(),
        actor: change_set.id.clone(),
        tool: "apply_change_set".into(),
        paths: result.written.clone(),
        outcome: "applied".into(),
        detail: Some(change_set.summary.clone()),
        bytes: None,
    });

    remember_undo(&vault, result.undo.clone());
    vault.invalidate_link_map();
    Ok(result)
}

/// Undo a change set NoteBrowse applied, from its snapshots.
#[tauri::command]
pub async fn agent_undo_change_set(
    state: State<'_, AppState>,
    vault_id: String,
    change_set_id: String,
) -> CommandResult<()> {
    let vault = state.vault(&vault_id)?;
    let record = take_undo(&vault, &change_set_id).ok_or_else(|| {
        CommandError::new(
            "no_undo",
            "That change set is no longer undoable in this session.",
        )
    })?;

    let ctx = ApplyContext {
        root: &vault.root,
        snapshots: &vault.snapshots,
        journal: Some(&vault.journal),
        lock: &vault.write_lock,
    };
    changeset::undo(&ctx, &record)?;

    audit_log(&state, &vault_id)?.append(AuditEntry {
        at_ms: now_ms(),
        source: "agent".into(),
        actor: change_set_id.clone(),
        tool: "undo_change_set".into(),
        paths: Vec::new(),
        outcome: "applied".into(),
        detail: Some(format!("undid {change_set_id}")),
        bytes: None,
    });
    vault.invalidate_link_map();
    Ok(())
}

/// Append one line to the audit log on the UI's behalf.
///
/// Used for permission answers, which happen in the webview. The entry is
/// *evidence*, never authorisation: nothing reads this log back to decide
/// anything, and `source` is stamped here rather than taken from the caller so
/// a UI-written line cannot masquerade as one the host wrote.
#[tauri::command]
pub fn agent_audit_append(
    state: State<'_, AppState>,
    vault_id: String,
    tool: String,
    paths: Vec<String>,
    outcome: String,
    detail: Option<String>,
) -> CommandResult<()> {
    let vault = state.vault(&vault_id)?;
    // Best effort: an unresolvable path is logged as given rather than dropped,
    // because the log should record what was attempted.
    let paths = validated_paths(&vault, &paths).unwrap_or(paths);
    audit_log(&state, &vault_id)?.append(AuditEntry {
        at_ms: now_ms(),
        source: "agent".into(),
        actor: "ui".into(),
        tool,
        paths,
        outcome,
        detail,
        bytes: None,
    });
    Ok(())
}

/// The tail of the audit log, for the settings screen.
#[tauri::command]
pub fn agent_audit_tail(
    state: State<'_, AppState>,
    vault_id: String,
    limit: Option<usize>,
) -> CommandResult<Vec<AuditEntry>> {
    Ok(audit_log(&state, &vault_id)?.tail(limit.unwrap_or(200).min(1000)))
}

/// Turn a decision plus the user's answer into a refusal, or nothing.
///
/// Split out so the rule can be tested directly. The rule is small and the
/// reason it matters is not: `approved` is a claim made by the caller, and the
/// only thing it may satisfy is an `Ask`. A `Deny` comes from the permission
/// mode, which is a setting the user changes deliberately — clicking a button
/// must never be able to stand in for changing it.
fn refusal_for(decision: &Decision, approved: bool) -> Option<String> {
    match decision {
        Decision::Allow => None,
        Decision::Ask { reason } => (!approved).then(|| reason.clone()),
        Decision::Deny { reason } => Some(reason.clone()),
    }
}

fn remember_undo(vault: &Arc<OpenVault>, record: UndoRecord) {
    let mut undos = vault.undos.write().expect("undos poisoned");
    undos.push(record);
    if undos.len() > MAX_UNDO_RECORDS {
        let excess = undos.len() - MAX_UNDO_RECORDS;
        undos.drain(..excess);
    }
}

fn take_undo(vault: &Arc<OpenVault>, change_set_id: &str) -> Option<UndoRecord> {
    let mut undos = vault.undos.write().expect("undos poisoned");
    let index = undos
        .iter()
        .position(|r| r.change_set_id == change_set_id)?;
    Some(undos.remove(index))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nb_core::vault::VaultRoot;

    fn allow() -> Decision {
        Decision::Allow
    }
    fn ask() -> Decision {
        Decision::Ask {
            reason: "edit a.md".into(),
        }
    }
    fn deny() -> Decision {
        Decision::Deny {
            reason: "The agent is in read-only mode.".into(),
        }
    }

    #[test]
    fn an_allow_needs_no_approval() {
        assert_eq!(refusal_for(&allow(), false), None);
        assert_eq!(refusal_for(&allow(), true), None);
    }

    #[test]
    fn an_ask_is_refused_until_the_user_answers() {
        assert_eq!(refusal_for(&ask(), false).as_deref(), Some("edit a.md"));
        assert_eq!(refusal_for(&ask(), true), None);
    }

    /// The important one: a caller that sets `approved` cannot turn a policy
    /// refusal into a write. This is the shape a prompt-injected agent would
    /// take if the UI could be talked into asserting consent.
    #[test]
    fn approval_cannot_override_a_deny() {
        assert!(refusal_for(&deny(), true).is_some());
        assert!(refusal_for(&deny(), false).is_some());
    }

    #[test]
    fn paths_are_revalidated_rather_than_trusted() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("Notes")).expect("mkdir");
        std::fs::write(dir.path().join("Notes/a.md"), "hi").expect("write");
        let root = VaultRoot::open(dir.path()).expect("vault root");

        // A legal path comes back normalised.
        assert_eq!(
            root.resolve("Notes/a.md").expect("resolve").rel(),
            "Notes/a.md"
        );

        // Everything a tool might claim it touches, but must not.
        for hostile in [
            "../outside.md",
            "Notes/../../outside.md",
            "/etc/passwd",
            "Notes/a\0.md",
        ] {
            assert!(
                root.resolve(hostile).is_err(),
                "{hostile} must not resolve inside the vault"
            );
        }
    }
}
