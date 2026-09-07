//! Updating the links that point at a note when it is renamed or moved.
//!
//! Renaming a note breaks every link to it. NoteBrowse offers to fix them, and
//! this module is that fix. Two rules shape it:
//!
//! - **Only links that actually resolved to the renamed note are touched.** The
//!   caller supplies the raw targets the index resolved; text that merely looks
//!   similar is left alone. A rename must never rewrite prose.
//! - **The rewrite is structural, not textual.** Wikilink targets are found by
//!   parsing `[[…]]` spans and Markdown targets by parsing `](…)`, so a word in
//!   a sentence that happens to match a filename is not a link and is not
//!   changed.

use std::collections::HashSet;

use super::links::normalize_target;
use crate::render::markdown::encode_path;

/// What one file's links became.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRewrite {
    pub content: String,
    /// How many link targets were changed.
    pub changed: usize,
}

/// The replacement target for a wikilink: a bare name when the old link used a
/// bare name, a path when it used a path.
pub fn wiki_target_for(old_raw: &str, new_path: &str) -> String {
    let new_stem = new_path
        .rsplit('/')
        .next()
        .unwrap_or(new_path)
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(new_path);
    if old_raw.contains('/') {
        // The author wrote a path, so keep writing one, minus the extension
        // that wikilinks do not use.
        new_path.strip_suffix(".md").unwrap_or(new_path).to_string()
    } else {
        new_stem.to_string()
    }
}

/// A relative URL from `from_dir` to `target`, percent-encoded per segment.
pub fn relative_url(from_dir: &str, target: &str) -> String {
    let from: Vec<&str> = if from_dir.is_empty() {
        Vec::new()
    } else {
        from_dir.split('/').collect()
    };
    let to: Vec<&str> = target.split('/').collect();

    let shared = from
        .iter()
        .zip(to.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let ups = from.len() - shared;
    let mut parts: Vec<String> = std::iter::repeat_n("..".to_string(), ups).collect();
    parts.extend(to[shared..].iter().map(|segment| encode_path(segment)));
    let joined = parts.join("/");
    // A sibling file reads better, and resolves identically, as `./name.md`.
    if ups == 0 && !joined.starts_with("./") {
        format!("./{joined}")
    } else {
        joined
    }
}

/// Rewrite every link in `source` that pointed at `old_path` so it points at
/// `new_path`.
///
/// `raw_targets` are the link targets the index resolved to `old_path` in this
/// file — the only strings this function will touch.
pub fn update_links(
    source: &str,
    from_dir: &str,
    old_path: &str,
    new_path: &str,
    raw_targets: &HashSet<String>,
) -> LinkRewrite {
    let mut out = String::with_capacity(source.len());
    let mut changed = 0usize;
    let bytes = source.as_bytes();
    let mut i = 0usize;

    // Compare in one normalised form so that `./Note.md`, `Note.md` and
    // `Note%20.md` are recognised as the same target — and *only* targets the
    // caller supplied are ever matched. `old_path` is not consulted: a link
    // that merely looks like the renamed note, but did not resolve to it, is
    // somebody else's link.
    let wanted: HashSet<String> = raw_targets
        .iter()
        .map(|t| normalize_target(&decode(t)))
        .collect();
    let _ = old_path;
    let matches_old = |raw: &str| -> bool { wanted.contains(&normalize_target(&decode(raw))) };

    while i < bytes.len() {
        // Code is not link syntax. A fenced block or a backtick span is copied
        // through untouched, so a rename never edits an example in a tutorial.
        if let Some(len) = code_span_len(source, i) {
            out.push_str(&source[i..i + len]);
            i += len;
            continue;
        }

        // [[wikilink]] — replace only the target segment, keeping any
        // `|alias` and `#heading` the author wrote.
        if bytes[i] == b'[' && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
            if let Some(end) = source[i + 2..].find("]]") {
                let body = &source[i + 2..i + 2 + end];
                let (target, rest) = split_wiki_body(body);
                if matches_old(target.trim()) {
                    out.push_str("[[");
                    out.push_str(&wiki_target_for(target.trim(), new_path));
                    out.push_str(rest);
                    out.push_str("]]");
                    changed += 1;
                    i += 2 + end + 2;
                    continue;
                }
            }
        }

        // ](target) — a Markdown link or image destination.
        if bytes[i] == b']' && i + 1 < bytes.len() && bytes[i + 1] == b'(' {
            if let Some(end) = source[i + 2..].find(')') {
                let inside = &source[i + 2..i + 2 + end];
                let (url, title) = split_destination(inside);
                if matches_old(&decode(url)) {
                    out.push_str("](");
                    out.push_str(&relative_url(from_dir, new_path));
                    out.push_str(title);
                    out.push(')');
                    changed += 1;
                    i += 2 + end + 1;
                    continue;
                }
            }
        }

        // href="target" / src="target" in raw HTML.
        if bytes[i] == b'=' {
            if let Some((attr_start, quote)) = attribute_before(source, i) {
                if let Some(end) = source[i + 2..].find(quote) {
                    let url = &source[i + 2..i + 2 + end];
                    if matches_old(&decode(url)) {
                        out.push('=');
                        out.push(quote);
                        out.push_str(&relative_url(from_dir, new_path));
                        out.push(quote);
                        changed += 1;
                        i += 2 + end + 1;
                        let _ = attr_start;
                        continue;
                    }
                }
            }
        }

        let ch = source[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    LinkRewrite {
        content: out,
        changed,
    }
}

/// Split `Target|Alias` or `Target#Heading`, returning the target and the rest.
fn split_wiki_body(body: &str) -> (&str, &str) {
    let cut = body.find(['|', '#']).unwrap_or(body.len());
    (&body[..cut], &body[cut..])
}

/// Split `url "title"` inside a Markdown destination.
fn split_destination(inside: &str) -> (&str, &str) {
    match inside.find(|c: char| c.is_whitespace()) {
        Some(at) => (&inside[..at], &inside[at..]),
        None => (inside, ""),
    }
}

/// True when position `i` is the `=` of an `href`/`src` attribute followed by a
/// quote; returns the attribute start and the quote character.
fn attribute_before(source: &str, i: usize) -> Option<(usize, char)> {
    let quote = source[i + 1..].chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let before = &source[..i];
    for name in ["href", "src"] {
        if before.ends_with(name) {
            return Some((i - name.len(), quote));
        }
    }
    None
}

/// The length of the code span or fenced block starting at `i`, if one does.
fn code_span_len(source: &str, i: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    if bytes[i] != b'`' && bytes[i] != b'~' {
        return None;
    }
    let marker = bytes[i];
    let run = bytes[i..].iter().take_while(|b| **b == marker).count();

    let at_line_start = i == 0 || bytes[i - 1] == b'\n';
    if run >= 3 && at_line_start {
        // A fenced block runs to a closing fence at the start of a line, or to
        // the end of the file if the author never closed it.
        let fence: String = std::iter::repeat_n(marker as char, run).collect();
        let after_open = source[i..].find('\n').map(|n| i + n + 1)?;
        let mut cursor = after_open;
        while cursor < source.len() {
            let line_end = source[cursor..]
                .find('\n')
                .map(|n| cursor + n + 1)
                .unwrap_or(source.len());
            if source[cursor..line_end].trim_start().starts_with(&fence) {
                return Some(line_end - i);
            }
            cursor = line_end;
        }
        return Some(source.len() - i);
    }

    if marker == b'`' {
        // An inline span ends at the next run of the same length.
        let closing: String = std::iter::repeat_n('`', run).collect();
        let rest = &source[i + run..];
        if let Some(at) = rest.find(&closing) {
            return Some(run + at + run);
        }
    }
    None
}

fn decode(url: &str) -> String {
    percent_encoding::percent_decode_str(url)
        .decode_utf8_lossy()
        .into_owned()
}
