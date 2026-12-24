//! Folder-level style resolution.
//!
//! For a note at `a/b/c/note.md` the effective stylesheet is, in order:
//!
//! 1. the NoteBrowse preview base stylesheet (injected by the template),
//! 2. the compiled output of the **nearest** `_note.tailwind.css` (searching
//!    `a/b/c`, `a/b`, `a`, then the root) — nearest only, because two Tailwind
//!    bases cannot be concatenated without fighting each other,
//! 3. every `_note.css` from the root down to `a/b/c`, **root first**, so a
//!    descendant folder overrides its ancestors by ordinary source order,
//!    stopping at the nearest `/* @nb-inherit: none */`.
//!
//! All of it is injected into the preview document only. The application
//! webview never loads a byte of user CSS, which is the whole isolation
//! mechanism: the iframe is a separate browsing context, so a stylesheet inside
//! it cannot reach the NoteBrowse chrome no matter what it says.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::vault::ignore::{NOTE_CSS, NOTE_TAILWIND_CSS};
use crate::vault::io::hex_lower;
use crate::vault::path::{VaultPath, VaultRoot};

/// Directive that stops inheritance of ancestor `_note.css` files. Must appear
/// in the first few lines of the file.
pub const INHERIT_NONE: &str = "@nb-inherit: none";

/// How many leading lines are scanned for the directive.
const DIRECTIVE_SCAN_LINES: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StyleCascade {
    /// Nearest `_note.tailwind.css`, vault-relative, if any.
    pub tailwind_entry: Option<String>,
    /// `_note.css` files that apply, root first.
    pub css_files: Vec<String>,
    /// Stable identity of this cascade's *inputs*. Changes whenever any
    /// contributing file's content changes, so it doubles as the cache key.
    pub hash: String,
    /// True when the note opted out of folder styling entirely.
    pub opted_out: bool,
}

impl StyleCascade {
    pub fn opted_out() -> Self {
        Self {
            tailwind_entry: None,
            css_files: Vec::new(),
            hash: "none".into(),
            opted_out: true,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tailwind_entry.is_none() && self.css_files.is_empty()
    }

    /// URL the preview document should link, or `None` when there is nothing
    /// to serve.
    pub fn style_href(&self) -> Option<String> {
        if self.opted_out || self.is_empty() {
            None
        } else {
            Some(format!("/__nb/style/{}.css", self.hash))
        }
    }
}

/// Resolve the cascade for a note.
///
/// `extra_hash_input` lets the caller fold in anything else the compiled output
/// depends on — in practice the note's Tailwind candidate set, so that adding a
/// class to a note produces a new cache key.
pub fn resolve(
    root: &VaultRoot,
    note: &VaultPath,
    opted_out: bool,
    extra_hash_input: &[String],
) -> StyleCascade {
    if opted_out {
        return StyleCascade::opted_out();
    }

    let dirs = note.ancestor_dirs(); // root first
    let mut hasher = Sha256::new();
    hasher.update(b"nb-style-cascade-v1");

    // Nearest Tailwind entry: search from the deepest directory upwards.
    let mut tailwind_entry = None;
    for dir in dirs.iter().rev() {
        let rel = join(dir, NOTE_TAILWIND_CSS);
        if let Ok(vp) = root.resolve(&rel) {
            if vp.abs().is_file() {
                if let Ok(bytes) = std::fs::read(vp.abs()) {
                    hasher.update(b"tw:");
                    hasher.update(rel.as_bytes());
                    hasher.update(&bytes);
                }
                tailwind_entry = Some(rel);
                break;
            }
        }
    }

    // `_note.css` chain, root first, stopping at the nearest `@nb-inherit: none`.
    let mut chain: Vec<(String, Vec<u8>)> = Vec::new();
    let mut cut_from = 0usize;
    for (i, dir) in dirs.iter().enumerate() {
        let rel = join(dir, NOTE_CSS);
        let Ok(vp) = root.resolve(&rel) else { continue };
        if !vp.abs().is_file() {
            continue;
        }
        let Ok(bytes) = std::fs::read(vp.abs()) else {
            continue;
        };
        if declares_inherit_none(&bytes) {
            // Everything above this file is dropped.
            cut_from = i;
        }
        chain.push((rel, bytes));
    }
    if cut_from > 0 {
        chain.retain(|(rel, _)| depth_of(rel) >= cut_from);
    }

    let mut css_files = Vec::with_capacity(chain.len());
    for (rel, bytes) in chain {
        hasher.update(b"css:");
        hasher.update(rel.as_bytes());
        hasher.update(&bytes);
        css_files.push(rel);
    }

    for extra in extra_hash_input {
        hasher.update(b"x:");
        hasher.update(extra.as_bytes());
    }

    let hash = hex_lower(hasher.finalize().as_slice())[..32].to_string();
    StyleCascade {
        tailwind_entry,
        css_files,
        hash,
        opted_out: false,
    }
}

/// Concatenate the plain-CSS part of the cascade, root first, with a source
/// comment before each file so diagnostics can point at the right one.
pub fn concatenate_css(root: &VaultRoot, cascade: &StyleCascade) -> String {
    let mut out = String::new();
    for rel in &cascade.css_files {
        let Ok(vp) = root.resolve(rel) else { continue };
        let Ok(text) = std::fs::read_to_string(vp.abs()) else {
            continue;
        };
        out.push_str(&format!("\n/* --- {rel} --- */\n"));
        out.push_str(&text);
        if !text.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

/// Does this `_note.css` stop inheritance from its ancestors?
fn declares_inherit_none(bytes: &[u8]) -> bool {
    let head: String = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).into_owned();
    head.lines().take(DIRECTIVE_SCAN_LINES).any(|l| {
        l.to_ascii_lowercase()
            .replace(' ', "")
            .contains(&INHERIT_NONE.replace(' ', ""))
    })
}

/// Directory depth: the root is 0, `a` is 1, `a/b` is 2.
fn depth_of(rel: &str) -> usize {
    rel.matches('/').count()
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// Every folder whose style files affect `dir` (that is, `dir` and its
/// ancestors). Used to decide which cached stylesheets a watcher event
/// invalidates.
pub fn affected_by(changed_style_file: &str) -> String {
    match changed_style_file.rfind('/') {
        Some(i) => changed_style_file[..i].to_string(),
        None => String::new(),
    }
}

/// True when a change to `changed_dir`'s style files should invalidate a
/// cascade computed for a note in `note_dir`.
pub fn invalidates(changed_dir: &str, note_dir: &str) -> bool {
    if changed_dir.is_empty() {
        return true;
    }
    note_dir == changed_dir || note_dir.starts_with(&format!("{changed_dir}/"))
}
