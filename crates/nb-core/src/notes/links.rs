//! Link and tag syntax shared by the renderer, the indexer, and the MCP server.
//!
//! One parser, one resolution order. If the preview and the backlinks panel ever
//! disagree about what `[[Plan]]` points at, it is a bug here, not two bugs.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// `[[Note]]`, `[[Note|Alias]]`, `[[Note#Heading]]`
    Wiki,
    /// Markdown `[text](target)`
    Markdown,
    /// HTML `<a href>` or `<img src>`
    Html,
    /// `![[Note]]` / `![](image.png)`
    Embed,
}

/// A link as written in the source, before resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RawLink {
    pub kind: LinkKind,
    /// Target exactly as authored (no decoding, no resolution).
    pub target: String,
    /// Display text, when different from the target.
    pub label: Option<String>,
    /// `#Heading` fragment, without the `#`.
    pub fragment: Option<String>,
    /// 1-based line in the source.
    pub line: usize,
}

/// Where a link points once resolved against the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "state",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Resolution {
    /// Points at a file in the vault.
    Internal { path: String },
    /// Points somewhere outside the vault (`https:`, `mailto:` …).
    External { url: String },
    /// No file matches. The preview marks these so the user can create the note.
    Unresolved { target: String },
    /// More than one file matched by basename; the first is used.
    Ambiguous {
        path: String,
        candidates: Vec<String>,
    },
}

/// Resolves a wikilink or relative target to a vault path.
///
/// Implemented by the index in the running app, and by a simple filesystem
/// scanner before the index exists (and in the MCP server).
pub trait LinkResolver {
    /// `target` is the raw link target; `from_dir` is the vault-relative
    /// directory of the note containing the link.
    fn resolve(&self, target: &str, from_dir: &str, kind: LinkKind) -> Resolution;
}

/// True for targets that address something outside the vault.
pub fn is_external(target: &str) -> bool {
    let lower = target.trim().to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || lower.starts_with("ftp://")
        // Anything with a scheme we do not explicitly serve is treated as
        // external so it can never be turned into a vault path.
        || (lower.starts_with("javascript:") || lower.starts_with("data:") || lower.starts_with("vbscript:") || lower.starts_with("file:"))
}

/// Schemes that must never survive into rendered output as a live link.
pub fn is_dangerous_scheme(target: &str) -> bool {
    let lower = target.trim_start().to_ascii_lowercase();
    // Strip characters browsers ignore when parsing a scheme.
    let lower: String = lower
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{0}')
        .collect();
    lower.starts_with("javascript:") || lower.starts_with("vbscript:") || lower.starts_with("data:")
}

/// Split `Target#Fragment` and `Target|Label` out of a wikilink body.
pub fn parse_wikilink_body(body: &str) -> (String, Option<String>, Option<String>) {
    let (target_part, label) = match body.split_once('|') {
        Some((t, l)) => (t, Some(l.trim().to_string())),
        None => (body, None),
    };
    let (target, fragment) = match target_part.split_once('#') {
        Some((t, f)) => (t, Some(f.trim().to_string())),
        None => (target_part, None),
    };
    (
        target.trim().to_string(),
        label,
        fragment.filter(|f| !f.is_empty()),
    )
}

/// Extract `[[wikilinks]]` and `![[embeds]]` from Markdown source, skipping
/// fenced and inline code so a documented example is not indexed as a link.
pub fn extract_wikilinks(source: &str) -> Vec<RawLink> {
    let mut out = Vec::new();
    let mut in_fence = false;
    let mut fence_marker = String::new();

    for (idx, line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = line.trim_start();

        if let Some(marker) = fence_start(trimmed) {
            if in_fence {
                if trimmed.starts_with(&fence_marker) {
                    in_fence = false;
                    fence_marker.clear();
                }
            } else {
                in_fence = true;
                fence_marker = marker;
            }
            continue;
        }
        if in_fence {
            continue;
        }

        for (start, is_embed) in wikilink_starts(line) {
            let after = &line[start..];
            let open = if is_embed { 3 } else { 2 };
            let Some(end) = after.find("]]") else {
                continue;
            };
            if end < open {
                continue;
            }
            let body = &after[open..end];
            if body.is_empty() {
                continue;
            }
            let (target, label, fragment) = parse_wikilink_body(body);
            if target.is_empty() && fragment.is_none() {
                continue;
            }
            out.push(RawLink {
                kind: if is_embed {
                    LinkKind::Embed
                } else {
                    LinkKind::Wiki
                },
                target,
                label,
                fragment,
                line: line_no,
            });
        }
    }
    out
}

fn fence_start(trimmed: &str) -> Option<String> {
    for marker in ["```", "~~~"] {
        if trimmed.starts_with(marker) {
            return Some(marker.to_string());
        }
    }
    None
}

/// Byte offsets of `[[` / `![[` outside inline code spans.
fn wikilink_starts(line: &str) -> Vec<(usize, bool)> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut in_code = false;
    while i + 1 < bytes.len() {
        if bytes[i] == b'`' {
            in_code = !in_code;
            i += 1;
            continue;
        }
        if !in_code && bytes[i] == b'[' && bytes[i + 1] == b'[' {
            let is_embed = i > 0 && bytes[i - 1] == b'!';
            out.push((if is_embed { i - 1 } else { i }, is_embed));
            i += 2;
            continue;
        }
        i += 1;
    }
    out
}

/// Extract `#tags` from Markdown body text, skipping code, headings (`# Title`
/// is not a tag), and URL fragments.
pub fn extract_tags(source: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut in_fence = false;
    let mut fence_marker = String::new();

    for line in source.lines() {
        let trimmed = line.trim_start();
        if let Some(marker) = fence_start(trimmed) {
            if in_fence {
                if trimmed.starts_with(&fence_marker) {
                    in_fence = false;
                    fence_marker.clear();
                }
            } else {
                in_fence = true;
                fence_marker = marker;
            }
            continue;
        }
        if in_fence {
            continue;
        }

        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut in_code = false;
        while i < bytes.len() {
            if bytes[i] == b'`' {
                in_code = !in_code;
                i += 1;
                continue;
            }
            if in_code || bytes[i] != b'#' {
                i += 1;
                continue;
            }
            // A `#` only starts a tag at the start of a word.
            let prev_ok = i == 0 || {
                let p = bytes[i - 1];
                p == b' ' || p == b'\t' || p == b'(' || p == b'[' || p == b'>' || p == b','
            };
            // ATX heading: `#` at the very start followed by a space.
            let is_heading = i == 0 || line[..i].trim().is_empty();
            if !prev_ok
                || (is_heading && bytes.get(i + 1).is_some_and(|c| *c == b' ' || *c == b'#'))
            {
                i += 1;
                continue;
            }
            let rest = &line[i + 1..];
            let len = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_' || c == '/'))
                .unwrap_or(rest.len());
            if len == 0 {
                i += 1;
                continue;
            }
            let tag = &rest[..len];
            // A purely numeric "#123" is an issue reference, not a tag.
            if !tag.chars().all(|c| c.is_ascii_digit()) && seen.insert(tag.to_lowercase()) {
                out.push(tag.to_string());
            }
            i += 1 + len;
        }
    }
    out
}

/// Normalise a link target for comparison: strip a leading `./`, decode nothing,
/// and unify separators.
pub fn normalize_target(target: &str) -> String {
    let t = target.trim().replace('\\', "/");
    t.strip_prefix("./").unwrap_or(&t).to_string()
}

/// Join a relative target against the directory of the note containing it,
/// collapsing `.` and `..` **textually**. The result is still validated through
/// `VaultRoot::resolve` before it reaches the filesystem; this only produces a
/// candidate string.
pub fn join_relative(from_dir: &str, target: &str) -> String {
    let target = normalize_target(target);
    if target.starts_with('/') {
        return target.trim_start_matches('/').to_string();
    }
    let mut parts: Vec<&str> = from_dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}
