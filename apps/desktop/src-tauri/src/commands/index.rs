//! `index_*` commands: search, quick open, links, and tags.
//!
//! Every query is read-only and takes a vault id. The index only ever contains
//! paths that passed the path gate when they were indexed, and every result is
//! re-resolved before it is used to open or render anything, so a stale or
//! tampered index cannot widen what the application will read.

use serde::{Deserialize, Serialize};
use tauri::State;

use nb_core::index::{Backlink, FileRow, IndexStats, OutgoingLink, QuickOpenHit, SearchHit};

use crate::error::CommandResult;
use crate::state::AppState;

const MAX_RESULTS: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct IndexState {
    /// False until the first full scan finishes, so the UI can say "indexing"
    /// rather than "no results".
    pub ready: bool,
    pub stats: IndexStats,
}

#[tauri::command]
pub async fn index_state(
    state: State<'_, AppState>,
    vault_id: String,
) -> CommandResult<IndexState> {
    let vault = state.vault(&vault_id)?;
    let stats = vault.index.with(|index| index.stats())?;
    Ok(IndexState {
        ready: vault.index.is_ready(),
        stats,
    })
}

#[tauri::command]
pub async fn index_rescan(state: State<'_, AppState>, vault_id: String) -> CommandResult<()> {
    state.vault(&vault_id)?.index.request_full_scan();
    Ok(())
}

#[tauri::command]
pub async fn index_search(
    state: State<'_, AppState>,
    vault_id: String,
    query: String,
    limit: Option<u32>,
) -> CommandResult<Vec<SearchHit>> {
    let vault = state.vault(&vault_id)?;
    let limit = clamp(limit);
    vault.index.with(|index| index.search(&query, limit))
}

#[tauri::command]
pub async fn index_quick_open(
    state: State<'_, AppState>,
    vault_id: String,
    query: String,
    limit: Option<u32>,
) -> CommandResult<Vec<QuickOpenHit>> {
    let vault = state.vault(&vault_id)?;
    let limit = clamp(limit);
    vault.index.with(|index| index.quick_open(&query, limit))
}

#[tauri::command]
pub async fn index_backlinks(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<Vec<Backlink>> {
    let vault = state.vault(&vault_id)?;
    let note = vault.root.resolve(&path)?;
    vault.index.with(|index| index.backlinks(note.rel()))
}

#[tauri::command]
pub async fn index_outgoing_links(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<Vec<OutgoingLink>> {
    let vault = state.vault(&vault_id)?;
    let note = vault.root.resolve(&path)?;
    vault.index.with(|index| index.outgoing_links(note.rel()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UnresolvedLink {
    pub from_path: String,
    pub target: String,
    pub line: u32,
}

#[tauri::command]
pub async fn index_unresolved_links(
    state: State<'_, AppState>,
    vault_id: String,
    limit: Option<u32>,
) -> CommandResult<Vec<UnresolvedLink>> {
    let vault = state.vault(&vault_id)?;
    let limit = clamp(limit);
    let rows = vault.index.with(|index| index.unresolved_links(limit))?;
    Ok(rows
        .into_iter()
        .map(|(from_path, target, line)| UnresolvedLink {
            from_path,
            target,
            line,
        })
        .collect())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TagCount {
    pub tag: String,
    pub count: u32,
}

#[tauri::command]
pub async fn index_tags(
    state: State<'_, AppState>,
    vault_id: String,
) -> CommandResult<Vec<TagCount>> {
    let vault = state.vault(&vault_id)?;
    let rows = vault.index.with(|index| index.tags())?;
    Ok(rows
        .into_iter()
        .map(|(tag, count)| TagCount { tag, count })
        .collect())
}

#[tauri::command]
pub async fn index_files_with_tag(
    state: State<'_, AppState>,
    vault_id: String,
    tag: String,
) -> CommandResult<Vec<FileRow>> {
    let vault = state.vault(&vault_id)?;
    vault.index.with(|index| index.files_with_tag(&tag))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct OutlineHeading {
    pub level: u8,
    pub text: String,
    pub slug: String,
    pub line: u32,
}

#[tauri::command]
pub async fn index_outline(
    state: State<'_, AppState>,
    vault_id: String,
    path: String,
) -> CommandResult<Vec<OutlineHeading>> {
    let vault = state.vault(&vault_id)?;
    let note = vault.root.resolve(&path)?;
    let rows = vault.index.with(|index| index.headings(note.rel()))?;
    Ok(rows
        .into_iter()
        .map(|(level, text, slug, line)| OutlineHeading {
            level,
            text,
            slug,
            line,
        })
        .collect())
}

/// Notes most recently written on disk, for the recents list.
#[tauri::command]
pub async fn index_recent_notes(
    state: State<'_, AppState>,
    vault_id: String,
    limit: Option<u32>,
) -> CommandResult<Vec<FileRow>> {
    let vault = state.vault(&vault_id)?;
    let limit = clamp(limit).min(30);
    vault.index.with(|index| index.recent_notes(limit))
}

/// Note suggestions for `[[` autocomplete in the editor.
#[tauri::command]
pub async fn index_suggest_notes(
    state: State<'_, AppState>,
    vault_id: String,
    query: String,
    limit: Option<u32>,
) -> CommandResult<Vec<QuickOpenHit>> {
    let vault = state.vault(&vault_id)?;
    let limit = clamp(limit).min(20);
    vault.index.with(|index| index.quick_open(&query, limit))
}

fn clamp(limit: Option<u32>) -> usize {
    (limit.unwrap_or(50) as usize).clamp(1, MAX_RESULTS)
}
