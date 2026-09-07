//! Tool schemas, embedded from the same JSON the in-app agent uses.
//!
//! `include_str!` rather than a copy: there is one definition of each tool's
//! arguments in the repository, and if it changes, both this server and
//! `packages/agent-core` change with it. A parity test asserts that the names
//! and required arguments here match what agent-core loads, so the two
//! surfaces cannot drift into being subtly different tools with the same name.

use serde::Deserialize;

/// One tool as described by its schema file.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaFile {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Map<String, serde_json::Value>,
}

macro_rules! schemas {
    ($($name:literal),+ $(,)?) => {
        /// Every schema this server serves, in a stable order.
        pub const SCHEMA_JSON: &[(&str, &str)] = &[
            $(($name, include_str!(concat!(
                "../../../packages/agent-core/src/tools/schemas/", $name, ".json"
            )))),+
        ];
    };
}

// The MVP set from §11.3 of the plan. `write_note`, `rename_note` and
// `create_folder` are listed whatever the launch mode: a client should be able
// to *see* that a capability exists and be told plainly that it is off, rather
// than have the tool vanish and look like a version mismatch.
schemas![
    "search_vault",
    "read_note",
    "list_folder",
    "get_backlinks",
    "get_links",
    "resolve_wikilink",
    "render_preview_html",
    "get_folder_styles",
    "lint_note",
    "write_note",
    "rename_note",
    "create_folder",
];

/// Parse every embedded schema. Panics only on a malformed checked-in file,
/// which a test catches long before a user could.
pub fn all() -> Vec<SchemaFile> {
    SCHEMA_JSON
        .iter()
        .map(|(name, json)| {
            serde_json::from_str::<SchemaFile>(json)
                .unwrap_or_else(|e| panic!("{name}.json is not a valid tool schema: {e}"))
        })
        .collect()
}

/// Tool names that change the vault. Kept next to the schema list so adding a
/// write tool without classifying it is hard to do by accident.
pub const WRITE_TOOLS: &[&str] = &["write_note", "rename_note", "create_folder"];

pub fn is_write_tool(name: &str) -> bool {
    WRITE_TOOLS.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_schema_parses_and_names_itself() {
        for (name, _) in SCHEMA_JSON {
            let schema = all()
                .into_iter()
                .find(|s| s.name == *name)
                .unwrap_or_else(|| panic!("{name}.json does not declare name {name}"));
            assert_eq!(&schema.name, name);
            assert!(!schema.description.is_empty(), "{name} has no description");
            assert_eq!(
                schema.input_schema.get("type").and_then(|v| v.as_str()),
                Some("object"),
                "{name} must take an object"
            );
        }
    }

    #[test]
    fn every_write_tool_is_in_the_schema_list() {
        for name in WRITE_TOOLS {
            assert!(
                SCHEMA_JSON.iter().any(|(n, _)| n == name),
                "{name} is classified as a write tool but is not served"
            );
        }
    }
}

/// Guards against the two tool surfaces drifting apart.
///
/// `include_str!` already guarantees this server serves byte-identical files to
/// the ones `packages/agent-core` imports. What it cannot catch is a *new*
/// schema file that only one side lists. These tests read the directory and
/// check both barrels against it.
#[cfg(test)]
mod parity {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    fn schema_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages/agent-core/src/tools/schemas")
    }

    fn files_on_disk() -> BTreeSet<String> {
        std::fs::read_dir(schema_dir())
            .expect("the shared schema directory must exist")
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".json").map(str::to_string)
            })
            .collect()
    }

    /// Tools the in-app agent has and the MCP server deliberately does not.
    ///
    /// The `propose_*` family builds a change set the *user* reviews in the
    /// app. An external client has no review UI to show it in, so it writes
    /// directly under `--mode write` or not at all; offering a proposal that
    /// nothing could ever apply would be a dead end.
    const AGENT_ONLY: &[&str] = &[
        "propose_create_file",
        "propose_edit_file",
        "propose_rename",
        "propose_create_folder",
        "review_change_set",
        "get_open_note_context",
        "review_markdown",
        "review_html",
    ];

    #[test]
    fn every_schema_file_is_claimed_by_one_side_or_the_other() {
        let served: BTreeSet<String> = super::SCHEMA_JSON
            .iter()
            .map(|(n, _)| n.to_string())
            .collect();
        let agent_only: BTreeSet<String> = AGENT_ONLY.iter().map(|s| s.to_string()).collect();
        let unclaimed: Vec<String> = files_on_disk()
            .difference(&served.union(&agent_only).cloned().collect())
            .cloned()
            .collect();
        assert!(
            unclaimed.is_empty(),
            "these schema files are served by neither surface: {unclaimed:?}. Add them to \
             SCHEMA_JSON, or to AGENT_ONLY with a reason."
        );
    }

    #[test]
    fn the_agent_core_barrel_imports_every_schema_file() {
        let barrel = std::fs::read_to_string(schema_dir().join("index.ts"))
            .expect("the agent-core barrel must exist");
        for name in files_on_disk() {
            assert!(
                barrel.contains(&format!("./{name}.json")),
                "{name}.json exists but packages/agent-core/src/tools/schemas/index.ts does not \
                 import it"
            );
        }
    }

    #[test]
    fn nothing_this_server_serves_is_missing_from_disk() {
        let on_disk = files_on_disk();
        for (name, _) in super::SCHEMA_JSON {
            assert!(
                on_disk.contains(*name),
                "{name}.json is served but not on disk"
            );
        }
    }
}
