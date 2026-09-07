//! Which paths NoteBrowse pretends not to see.
//!
//! Built-in ignores keep tool debris and NoteBrowse's own cache out of the
//! explorer and index. User globs from `workspace.json` are layered on top.
//! Ignoring is a *display and indexing* decision, never a security one: a path
//! being non-ignored grants nothing, and an ignored path is still validated
//! through `VaultPath` if something asks for it explicitly.

use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::{Deserialize, Serialize};

/// Always ignored, in every vault.
pub const BUILTIN_IGNORES: &[&str] = &[
    ".git",
    ".git/**",
    ".hg",
    ".hg/**",
    ".svn",
    ".svn/**",
    "node_modules",
    "node_modules/**",
    "**/node_modules/**",
    ".notebrowse/cache",
    ".notebrowse/cache/**",
    ".DS_Store",
    "**/.DS_Store",
    "Thumbs.db",
    "**/Thumbs.db",
    "desktop.ini",
    "**/desktop.ini",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IgnoreConfig {
    /// User globs from `workspace.json`.
    #[serde(default)]
    pub patterns: Vec<String>,
    /// Show files that match an ignore rule (explorer toggle).
    #[serde(default)]
    pub show_ignored: bool,
}

/// Compiled ignore matcher. Cheap to query, rebuilt when `workspace.json` changes.
#[derive(Debug, Clone)]
pub struct IgnoreSet {
    builtin: GlobSet,
    user: GlobSet,
    /// Patterns that failed to compile, reported to the user rather than
    /// silently dropped.
    invalid: Vec<(String, String)>,
}

impl IgnoreSet {
    pub fn new(config: &IgnoreConfig) -> Self {
        let mut builtin = GlobSetBuilder::new();
        for p in BUILTIN_IGNORES {
            if let Ok(g) = Glob::new(p) {
                builtin.add(g);
            }
        }
        let mut user = GlobSetBuilder::new();
        let mut invalid = Vec::new();
        for p in &config.patterns {
            match Glob::new(p) {
                Ok(g) => {
                    user.add(g);
                }
                Err(e) => invalid.push((p.clone(), e.to_string())),
            }
        }
        Self {
            builtin: builtin.build().unwrap_or_else(|_| GlobSet::empty()),
            user: user.build().unwrap_or_else(|_| GlobSet::empty()),
            invalid,
        }
    }

    pub fn empty() -> Self {
        Self::new(&IgnoreConfig::default())
    }

    pub fn invalid_patterns(&self) -> &[(String, String)] {
        &self.invalid
    }

    /// Is this vault-relative path ignored? Matches the path itself and every
    /// ancestor directory, so ignoring `build` also ignores `build/x/y.md`.
    pub fn is_ignored(&self, rel: &str) -> bool {
        if rel.is_empty() {
            return false;
        }
        if self.matches(rel) {
            return true;
        }
        let mut acc = String::new();
        for seg in rel.split('/') {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            if acc.len() < rel.len() && self.matches(&acc) {
                return true;
            }
        }
        false
    }

    fn matches(&self, p: &str) -> bool {
        self.builtin.is_match(p) || self.user.is_match(p)
    }
}

/// What kind of thing an entry is, from NoteBrowse's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Directory,
    /// `.md`
    Markdown,
    /// `.html` / `.htm`
    Html,
    /// `_note.css` or `_note.tailwind.css` — folder styling, not a note.
    StyleFile,
    /// Any other text file that can open in the source editor.
    Text,
    /// Images, fonts, PDFs and anything else that is not editable text.
    Asset,
}

impl EntryKind {
    /// Classify by file name. Style files win over the plain `.css` case.
    pub fn of_file(name: &str) -> Self {
        if is_style_file(name) {
            return EntryKind::StyleFile;
        }
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "md" | "markdown" | "mdown" => EntryKind::Markdown,
            "html" | "htm" => EntryKind::Html,
            "css" | "txt" | "json" | "js" | "mjs" | "ts" | "jsx" | "tsx" | "yml" | "yaml"
            | "toml" | "csv" | "xml" | "svg" | "sh" | "py" | "rs" => EntryKind::Text,
            _ => EntryKind::Asset,
        }
    }

    pub fn is_note(self) -> bool {
        matches!(self, EntryKind::Markdown | EntryKind::Html)
    }

    /// Can this open in the text editor at all?
    pub fn is_editable_text(self) -> bool {
        matches!(
            self,
            EntryKind::Markdown | EntryKind::Html | EntryKind::Text | EntryKind::StyleFile
        )
    }
}

pub const NOTE_CSS: &str = "_note.css";
pub const NOTE_TAILWIND_CSS: &str = "_note.tailwind.css";

pub fn is_style_file(name: &str) -> bool {
    name.eq_ignore_ascii_case(NOTE_CSS) || name.eq_ignore_ascii_case(NOTE_TAILWIND_CSS)
}
