//! Turning a file's bytes into index rows.
//!
//! Reuses the same parsers as the renderer, so what search finds and what the
//! preview shows can never diverge.

use serde::{Deserialize, Serialize};

use crate::notes::frontmatter;
use crate::notes::links::{self, LinkKind, RawLink};
use crate::render::html_rewrite;
use crate::render::markdown::slugify;
use crate::vault::ignore::EntryKind;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Extracted {
    pub title: String,
    /// Plain text for full-text search.
    pub body: String,
    pub links: Vec<RawLink>,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    /// `(level, text, anchor, line)`
    pub headings: Vec<(u8, String, String, usize)>,
    pub frontmatter_json: String,
}

/// Extract index data from a file's text according to its kind.
pub fn extract(kind: EntryKind, path: &str, source: &str) -> Extracted {
    match kind {
        EntryKind::Markdown => extract_markdown(path, source),
        EntryKind::Html => extract_html(path, source),
        _ => Extracted {
            title: file_stem(path),
            body: source.chars().take(200_000).collect(),
            ..Default::default()
        },
    }
}

fn file_stem(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(0) | None => name.to_string(),
        Some(i) => name[..i].to_string(),
    }
}

fn extract_markdown(path: &str, source: &str) -> Extracted {
    let split = frontmatter::split(source);
    let fm = &split.front_matter;

    let mut links: Vec<RawLink> = links::extract_wikilinks(split.body);
    links.extend(markdown_inline_links(split.body, split.body_line_offset));
    for l in &mut links {
        if l.line <= split.body_line_offset {
            l.line += split.body_line_offset;
        }
    }

    let mut tags = fm.tags.clone();
    for t in links::extract_tags(split.body) {
        if !tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
            tags.push(t);
        }
    }

    let headings = markdown_headings(split.body, split.body_line_offset);
    let title = fm
        .title
        .clone()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| headings.iter().find(|h| h.0 == 1).map(|h| h.1.clone()))
        .unwrap_or_else(|| file_stem(path));

    Extracted {
        title,
        body: plain_text_from_markdown(split.body),
        links,
        tags,
        aliases: fm.aliases.clone(),
        headings,
        frontmatter_json: serde_json::to_string(fm).unwrap_or_else(|_| "{}".into()),
    }
}

fn extract_html(path: &str, source: &str) -> Extracted {
    let ex = html_rewrite::extract_for_index(source);
    let headings: Vec<(u8, String, String, usize)> = ex
        .headings
        .iter()
        .map(|(l, t)| (*l, t.clone(), slugify(t), 0usize))
        .collect();
    let links = ex
        .links
        .iter()
        .map(|target| RawLink {
            kind: LinkKind::Html,
            target: target.clone(),
            label: None,
            fragment: None,
            line: 0,
        })
        .collect();
    Extracted {
        title: ex
            .title
            .filter(|t| !t.trim().is_empty())
            .or_else(|| headings.first().map(|h| h.1.clone()))
            .unwrap_or_else(|| file_stem(path)),
        body: ex.text,
        links,
        tags: ex.tags,
        aliases: Vec::new(),
        headings,
        frontmatter_json: "{}".into(),
    }
}

/// ATX and setext headings with their source lines.
fn markdown_headings(body: &str, offset: usize) -> Vec<(u8, String, String, usize)> {
    let mut out = Vec::new();
    let mut in_fence = false;
    let mut fence = String::new();
    let lines: Vec<&str> = body.lines().collect();

    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            let marker = t[..3].to_string();
            if in_fence {
                if t.starts_with(&fence) {
                    in_fence = false;
                }
            } else {
                in_fence = true;
                fence = marker;
            }
            continue;
        }
        if in_fence {
            continue;
        }

        if let Some(rest) = t.strip_prefix('#') {
            let hashes = 1 + rest.chars().take_while(|c| *c == '#').count();
            // CommonMark requires whitespace (or end of line) after the run of
            // hashes. Without this check `#urgent` — a tag — parses as a
            // heading, and the tag text ends up in the outline.
            let after = t[hashes..].chars().next();
            if hashes <= 6 && matches!(after, None | Some(' ') | Some('\t')) {
                let text = t[hashes..].trim().trim_end_matches('#').trim();
                if !text.is_empty() {
                    out.push((
                        hashes as u8,
                        text.to_string(),
                        slugify(text),
                        i + 1 + offset,
                    ));
                }
                continue;
            }
        }
        // Setext: a line of === or --- underlining the previous line.
        if i > 0 && !t.is_empty() {
            let prev = lines[i - 1].trim();
            if !prev.is_empty() && !prev.starts_with('#') {
                if t.chars().all(|c| c == '=') {
                    out.push((1, prev.to_string(), slugify(prev), i + offset));
                } else if t.chars().all(|c| c == '-') && t.len() >= 2 {
                    out.push((2, prev.to_string(), slugify(prev), i + offset));
                }
            }
        }
    }
    out
}

/// `[text](target)` and `![alt](target)` links, outside code.
fn markdown_inline_links(body: &str, offset: usize) -> Vec<RawLink> {
    let mut out = Vec::new();
    let mut in_fence = false;
    for (idx, line) in body.lines().enumerate() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] != b'[' {
                i += 1;
                continue;
            }
            // Skip wikilinks; they are handled by the dedicated parser.
            if bytes.get(i + 1) == Some(&b'[') {
                i += 2;
                continue;
            }
            let is_embed = i > 0 && bytes[i - 1] == b'!';
            let Some(close) = find_matching(line, i, b'[', b']') else {
                i += 1;
                continue;
            };
            if bytes.get(close + 1) != Some(&b'(') {
                i = close + 1;
                continue;
            }
            let Some(paren) = find_matching(line, close + 1, b'(', b')') else {
                i = close + 1;
                continue;
            };
            let label = &line[i + 1..close];
            let target = line[close + 2..paren]
                .split_whitespace()
                .next()
                .unwrap_or("");
            if !target.is_empty() {
                out.push(RawLink {
                    kind: if is_embed {
                        LinkKind::Embed
                    } else {
                        LinkKind::Markdown
                    },
                    target: target.to_string(),
                    label: Some(label.to_string()).filter(|s| !s.is_empty()),
                    fragment: None,
                    line: idx + 1 + offset,
                });
            }
            i = paren + 1;
        }
    }
    out
}

fn find_matching(s: &str, start: usize, open: u8, close: u8) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0i32;
    for (i, ch) in b.iter().enumerate().skip(start) {
        if *ch == open {
            depth += 1;
        } else if *ch == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

/// Strip Markdown syntax down to searchable prose.
///
/// Intentionally simple and lossy: FTS wants words, not structure. Code fences
/// are kept, because searching for a snippet is a real workflow.
fn plain_text_from_markdown(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    for line in body.lines() {
        let mut t = line.trim();
        // Heading markers, quote markers, list bullets.
        t = t.trim_start_matches('#').trim_start_matches('>').trim();
        if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            t = rest;
        }
        if t.starts_with("- [ ] ") || t.starts_with("- [x] ") {
            t = &t[6..];
        }
        let mut cleaned = String::with_capacity(t.len());
        let mut chars = t.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '*' | '_' | '`' | '~' => {}
                '[' => {
                    if chars.peek() == Some(&'[') {
                        chars.next();
                    }
                }
                ']' => {
                    if chars.peek() == Some(&']') {
                        chars.next();
                    }
                }
                '|' => cleaned.push(' '),
                _ => cleaned.push(c),
            }
        }
        out.push_str(cleaned.trim());
        out.push('\n');
    }
    out
}
