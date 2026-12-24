//! Markdown → HTML, the single pipeline used by the preview, the export, and
//! the MCP `render_preview_html` tool.
//!
//! Order matters and is deliberate:
//! 1. split front matter,
//! 2. rewrite wikilinks into ordinary Markdown links (so comrak handles nesting,
//!    escaping and emphasis for us instead of a regex),
//! 3. parse with comrak, walk the AST to resolve links and collect headings,
//! 4. highlight code blocks with class-based syntect output,
//! 5. render to HTML with raw HTML *passed through*,
//! 6. **sanitise** — nothing skips this step.

use std::cell::RefCell;

use comrak::nodes::{AstNode, NodeValue};
use comrak::{Arena, Options};
use serde::{Deserialize, Serialize};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC};

use crate::notes::frontmatter::{self, FrontMatter};
use crate::notes::links::{
    self, is_dangerous_scheme, is_external, LinkKind, LinkResolver, RawLink, Resolution,
};

use super::sanitize::sanitize_markdown_html;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Heading {
    pub level: u8,
    pub text: String,
    /// Slug used for in-document anchors.
    pub anchor: String,
    /// 1-based source line, for scroll syncing between editor and preview.
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RenderedNote {
    /// Sanitised HTML fragment (the note body, not a whole document).
    pub html: String,
    pub title: String,
    pub headings: Vec<Heading>,
    pub links: Vec<ResolvedLink>,
    pub tags: Vec<String>,
    pub front_matter: FrontMatter,
    /// Front-matter parse error, surfaced without hiding the note.
    pub front_matter_error: Option<String>,
    /// Class names found in the output, for the Tailwind candidate set.
    pub classes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ResolvedLink {
    pub raw: RawLink,
    pub resolution: Resolution,
}

/// Percent-encoding set for URL path segments and query values.
///
/// `NON_ALPHANUMERIC` on its own also escapes the RFC 3986 "unreserved" marks,
/// turning `photo.png` into `photo%2Epng`. That still resolves, but it makes
/// every href in the preview unreadable and breaks extension matching in tests
/// and tooling. Keep the unreserved set literal.
const URL_ENCODE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

fn enc(s: &str) -> String {
    percent_encoding::utf8_percent_encode(s, URL_ENCODE).to_string()
}

/// Everything the renderer needs to know about *where* it is rendering.
pub struct RenderContext<'a> {
    /// Vault-relative directory of the note being rendered.
    pub from_dir: &'a str,
    pub resolver: &'a dyn LinkResolver,
    /// Whether to run syntax highlighting (off for fast draft renders).
    pub highlight_code: bool,
}

/// Comrak options. GFM plus the extensions the plan calls for.
pub fn comrak_options() -> Options<'static> {
    let mut o = Options::default();
    o.extension.strikethrough = true;
    o.extension.table = true;
    o.extension.autolink = true;
    o.extension.tasklist = true;
    o.extension.footnotes = true;
    o.extension.description_lists = true;
    o.extension.superscript = true;
    o.parse.smart = false;
    // Raw HTML is *emitted* here and removed by the sanitiser in the next step.
    // Dropping it at parse time would silently mangle legitimate markup such as
    // <details> blocks, and would tempt callers to skip sanitising.
    o.render.r#unsafe = true;
    o.render.hardbreaks = false;
    o.render.github_pre_lang = true;
    o
}

/// Render Markdown source to a sanitised HTML fragment plus its metadata.
pub fn render(source: &str, ctx: &RenderContext<'_>) -> RenderedNote {
    let split = frontmatter::split(source);
    let body = split.body;
    let line_offset = split.body_line_offset;

    // Wikilinks are rewritten to Markdown links before parsing, carrying their
    // original text in a data attribute-ish marker we resolve during the walk.
    let wikilinks = links::extract_wikilinks(body);
    let prepared = rewrite_wikilinks(body);

    let arena = Arena::new();
    let opts = comrak_options();
    let root = comrak::parse_document(&arena, &prepared, &opts);

    let headings = RefCell::new(Vec::<Heading>::new());
    let resolved = RefCell::new(Vec::<ResolvedLink>::new());
    let mut slugger = Slugger::default();

    walk(root, &mut |node| {
        let mut ast = node.data.borrow_mut();
        let line = ast.sourcepos.start.line + line_offset;
        match &mut ast.value {
            NodeValue::Heading(h) => {
                let level = h.level;
                drop(ast);
                let text = node_text(node);
                let anchor = slugger.slug(&text);
                headings.borrow_mut().push(Heading {
                    level,
                    text,
                    anchor,
                    line,
                });
            }
            NodeValue::Link(link) => {
                let (res, href) = resolve_href(&link.url, ctx, LinkKind::Markdown);
                link.url = href;
                resolved.borrow_mut().push(ResolvedLink {
                    raw: RawLink {
                        kind: LinkKind::Markdown,
                        target: link.title.clone(),
                        label: None,
                        fragment: None,
                        line,
                    },
                    resolution: res,
                });
            }
            NodeValue::Image(img) => {
                let (res, href) = resolve_href(&img.url, ctx, LinkKind::Embed);
                img.url = href;
                resolved.borrow_mut().push(ResolvedLink {
                    raw: RawLink {
                        kind: LinkKind::Embed,
                        target: img.title.clone(),
                        label: None,
                        fragment: None,
                        line,
                    },
                    resolution: res,
                });
            }
            _ => {}
        }
    });

    if ctx.highlight_code {
        highlight_code_blocks(root);
    }

    let mut raw_html = String::new();
    let _ = comrak::format_html(root, &opts, &mut raw_html);

    // Post-process the wikilink markers into real, resolved anchors before
    // sanitising, so the sanitiser sees ordinary HTML.
    let mut links_out = resolved.into_inner();
    let with_wikilinks = finish_wikilinks(&raw_html, &wikilinks, ctx, &mut links_out);

    // THE sanitisation step. Everything above produced untrusted markup.
    let html = sanitize_markdown_html(&with_wikilinks);

    let headings = headings.into_inner();
    let title = split
        .front_matter
        .title
        .clone()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| {
            headings
                .iter()
                .find(|h| h.level == 1)
                .map(|h| h.text.clone())
        })
        .unwrap_or_default();

    let mut tags = split.front_matter.tags.clone();
    for t in links::extract_tags(body) {
        if !tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
            tags.push(t);
        }
    }

    RenderedNote {
        classes: extract_classes(&html),
        html,
        title,
        headings,
        links: links_out,
        tags,
        front_matter: split.front_matter,
        front_matter_error: split.error,
    }
}

/// Resolve a link target to a URL usable inside the preview document.
///
/// Dangerous schemes are neutralised here as well as in the sanitiser: two
/// independent checks, because this one also has to decide what the *link index*
/// records.
fn resolve_href(url: &str, ctx: &RenderContext<'_>, kind: LinkKind) -> (Resolution, String) {
    if is_dangerous_scheme(url) {
        return (
            Resolution::External {
                url: url.to_string(),
            },
            "#".to_string(),
        );
    }
    if url.starts_with('#') {
        return (
            Resolution::External {
                url: url.to_string(),
            },
            url.to_string(),
        );
    }
    if is_external(url) {
        // Rewritten by the protocol handler so a click becomes a host-mediated
        // "open in your browser?" prompt instead of an iframe navigation.
        return (
            Resolution::External {
                url: url.to_string(),
            },
            format!("/__nb/external?u={}", enc(url)),
        );
    }
    let (path_part, fragment) = match url.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (url, None),
    };
    if path_part.is_empty() {
        return (
            Resolution::External {
                url: url.to_string(),
            },
            url.to_string(),
        );
    }
    let res = ctx.resolver.resolve(path_part, ctx.from_dir, kind);
    let href = match &res {
        Resolution::Internal { path } | Resolution::Ambiguous { path, .. } => {
            let mut h = encode_path(path);
            if let Some(f) = fragment {
                h.push('#');
                h.push_str(f);
            }
            format!("/{h}")
        }
        Resolution::Unresolved { target } => format!("/__nb/unresolved?t={}", enc(target)),
        Resolution::External { url } => url.clone(),
    };
    (res, href)
}

/// Percent-encode each path segment, keeping the separators.
pub fn encode_path(rel: &str) -> String {
    rel.split('/').map(enc).collect::<Vec<_>>().join("/")
}

/// A sentinel that cannot occur in user Markdown, used to carry wikilinks
/// through comrak untouched.
const WIKI_OPEN: &str = "\u{E000}NBWIKI";
const WIKI_CLOSE: &str = "\u{E001}";

/// Replace `[[...]]` with a sentinel-wrapped span so comrak treats it as plain
/// text, then restore it as a resolved anchor after rendering.
fn rewrite_wikilinks(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    let mut index = 0usize;
    while let Some(pos) = rest.find("[[") {
        let is_embed = pos > 0 && rest.as_bytes()[pos - 1] == b'!';
        let Some(end_rel) = rest[pos..].find("]]") else {
            break;
        };
        let end = pos + end_rel;
        let head_end = if is_embed { pos - 1 } else { pos };
        out.push_str(&rest[..head_end]);
        out.push_str(&format!("{WIKI_OPEN}{index}{WIKI_CLOSE}"));
        index += 1;
        rest = &rest[end + 2..];
    }
    out.push_str(rest);
    out
}

/// Turn the sentinels back into anchors, now that the surrounding Markdown has
/// been rendered.
fn finish_wikilinks(
    html: &str,
    wikilinks: &[RawLink],
    ctx: &RenderContext<'_>,
    out_links: &mut Vec<ResolvedLink>,
) -> String {
    if wikilinks.is_empty() && !html.contains(WIKI_OPEN) {
        return html.to_string();
    }
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(pos) = rest.find(WIKI_OPEN) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + WIKI_OPEN.len()..];
        let Some(close) = after.find(WIKI_CLOSE) else {
            rest = after;
            break;
        };
        let idx: usize = after[..close].parse().unwrap_or(usize::MAX);
        rest = &after[close + WIKI_CLOSE.len()..];

        let Some(link) = wikilinks.get(idx) else {
            continue;
        };
        let res = if link.target.is_empty() {
            Resolution::External {
                url: format!("#{}", link.fragment.clone().unwrap_or_default()),
            }
        } else {
            ctx.resolver.resolve(&link.target, ctx.from_dir, link.kind)
        };
        out.push_str(&render_wikilink(link, &res));
        out_links.push(ResolvedLink {
            raw: link.clone(),
            resolution: res,
        });
    }
    out.push_str(rest);
    out
}

fn render_wikilink(link: &RawLink, res: &Resolution) -> String {
    let label = link
        .label
        .clone()
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| match (&link.target, &link.fragment) {
            (t, Some(f)) if t.is_empty() => f.clone(),
            (t, Some(f)) => format!("{t} › {f}"),
            (t, None) => t.clone(),
        });
    let label = escape_html(&label);

    match res {
        Resolution::Internal { path } | Resolution::Ambiguous { path, .. } => {
            let mut href = format!("/{}", encode_path(path));
            if let Some(f) = &link.fragment {
                href.push('#');
                href.push_str(&slugify(f));
            }
            let ambiguous = matches!(res, Resolution::Ambiguous { .. });
            if link.kind == LinkKind::Embed && is_image_path(path) {
                return format!(r#"<img src="{href}" alt="{label}" class="nb-embed" />"#);
            }
            format!(
                r#"<a href="{href}" class="nb-wikilink"{amb} data-nb-target="{target}">{label}</a>"#,
                amb = if ambiguous {
                    r#" data-nb-ambiguous="true""#
                } else {
                    ""
                },
                target = escape_html(&link.target),
            )
        }
        Resolution::Unresolved { target } => format!(
            r#"<a href="/__nb/unresolved?t={enc}" class="nb-wikilink nb-unresolved" data-nb-unresolved="true" data-nb-target="{t}">{label}</a>"#,
            enc = enc(target),
            t = escape_html(target),
        ),
        Resolution::External { url } => {
            format!(
                r#"<a href="{}" class="nb-wikilink">{label}</a>"#,
                escape_html(url)
            )
        }
    }
}

fn is_image_path(p: &str) -> bool {
    matches!(
        p.rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default()
            .as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "bmp"
    )
}

pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Class-based syntax highlighting. Emits `<span class="...">` only; the colours
/// come from the preview base stylesheet so themes work without re-rendering.
fn highlight_code_blocks<'a>(root: &'a AstNode<'a>) {
    use syntect::html::{ClassStyle, ClassedHTMLGenerator};
    use syntect::parsing::SyntaxSet;
    use syntect::util::LinesWithEndings;

    thread_local! {
        static SYNTAXES: SyntaxSet = SyntaxSet::load_defaults_newlines();
    }

    walk(root, &mut |node| {
        let mut ast = node.data.borrow_mut();
        let NodeValue::CodeBlock(cb) = &ast.value else {
            return;
        };
        let lang = cb.info.split_whitespace().next().unwrap_or("").to_string();
        if lang.is_empty() {
            return;
        }
        let literal = cb.literal.clone();
        let highlighted = SYNTAXES.with(|ss| {
            let syntax = ss.find_syntax_by_token(&lang)?;
            let mut gen = ClassedHTMLGenerator::new_with_class_style(
                syntax,
                ss,
                ClassStyle::SpacedPrefixed { prefix: "nbhl-" },
            );
            for line in LinesWithEndings::from(&literal) {
                gen.parse_html_for_line_which_includes_newline(line).ok()?;
            }
            Some(gen.finalize())
        });
        let Some(inner) = highlighted else { return };
        // `NodeHtmlBlock` is `#[non_exhaustive]`, so build it and mutate its
        // public fields rather than using a struct expression.
        let mut block = comrak::nodes::NodeHtmlBlock::new(format!(
            "<pre class=\"nb-code\" data-lang=\"{lang}\"><code class=\"language-{lang}\">{inner}</code></pre>\n",
            lang = escape_html(&lang)
        ));
        block.block_type = 6;
        ast.value = NodeValue::HtmlBlock(block);
    });
}

fn walk<'a>(node: &'a AstNode<'a>, f: &mut impl FnMut(&'a AstNode<'a>)) {
    f(node);
    for child in node.children() {
        walk(child, f);
    }
}

fn node_text<'a>(node: &'a AstNode<'a>) -> String {
    let mut out = String::new();
    walk(node, &mut |n| {
        let ast = n.data.borrow();
        match &ast.value {
            NodeValue::Text(t) => out.push_str(t),
            NodeValue::Code(c) => out.push_str(&c.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => out.push(' '),
            _ => {}
        }
    });
    // Strip the wikilink sentinels from heading text.
    let mut cleaned = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(p) = rest.find(WIKI_OPEN) {
        cleaned.push_str(&rest[..p]);
        match rest[p..].find(WIKI_CLOSE) {
            Some(c) => rest = &rest[p + c + WIKI_CLOSE.len()..],
            None => {
                rest = "";
                break;
            }
        }
    }
    cleaned.push_str(rest);
    cleaned.trim().to_string()
}

/// GitHub-style heading slugs, deduplicated per document.
#[derive(Default)]
struct Slugger {
    seen: std::collections::HashMap<String, usize>,
}

impl Slugger {
    fn slug(&mut self, text: &str) -> String {
        let base = slugify(text);
        let n = self.seen.entry(base.clone()).or_insert(0);
        *n += 1;
        if *n == 1 {
            base
        } else {
            format!("{base}-{}", *n - 1)
        }
    }
}

pub fn slugify(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_dash = true;
    for c in text.chars() {
        if c.is_alphanumeric() {
            for lc in c.to_lowercase() {
                out.push(lc);
            }
            last_dash = false;
        } else if (c == ' ' || c == '-' || c == '_') && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let s = out.trim_matches('-').to_string();
    if s.is_empty() {
        "section".to_string()
    } else {
        s
    }
}

/// Collect class names from rendered HTML so the Tailwind compiler knows which
/// utilities to generate.
pub fn extract_classes(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let bytes = html.as_bytes();
    let mut i = 0usize;
    while let Some(pos) = html[i..].find("class=") {
        let start = i + pos + 6;
        if start >= bytes.len() {
            break;
        }
        let quote = bytes[start];
        if quote != b'"' && quote != b'\'' {
            i = start;
            continue;
        }
        let Some(end_rel) = html[start + 1..].find(quote as char) else {
            break;
        };
        let value = &html[start + 1..start + 1 + end_rel];
        for cls in value.split_whitespace() {
            if seen.insert(cls.to_string()) {
                out.push(cls.to_string());
            }
        }
        i = start + 1 + end_rel;
    }
    out
}
