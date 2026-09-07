//! Streaming rewriter for user-authored HTML notes.
//!
//! Unlike Markdown, an HTML note is meant to *be* a web page, so it is not
//! sanitised down to a fragment allowlist. It is instead served into a sandboxed,
//! opaque-origin iframe under a CSP the note cannot influence. This rewriter
//! enforces the parts of that boundary that live in the markup:
//!
//! - a `<base>` scoped to the note's folder, so relative URLs stay in the vault,
//!   and any author-supplied `<base>` pointing elsewhere is removed;
//! - the folder stylesheet injected as the *first* stylesheet so author rules win;
//! - external links rewritten to a host-mediated endpoint;
//! - author `<meta http-equiv="Content-Security-Policy">` removed, because the
//!   header we serve is authoritative and a note must not relax it;
//! - script detection reported to the host so a trust prompt appears only for
//!   notes that actually contain scripts;
//! - in Static mode, scripts and event handlers neutralised in the markup as
//!   well as by the CSP.

use lol_html::html_content::{ContentType, EndTag};
use lol_html::{element, rewrite_str, RewriteStrSettings, Settings};

/// lol_html's end-tag handler type. Spelled out so the boxed closures below
/// coerce to the trait object the API expects.
type EndTagHandler = Box<
    dyn for<'a, 'b> FnOnce(
        &'a mut EndTag<'b>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>>,
>;

use crate::types::TrustLevel;

use super::markdown::{encode_path, escape_html};

/// What the rewriter observed while streaming, reported back to the host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HtmlScanResult {
    /// The note contains `<script>` or an inline event handler.
    pub has_scripts: bool,
    /// The note references at least one external origin.
    pub has_external_refs: bool,
    /// An author `<base>` was removed.
    pub stripped_base: bool,
    /// An author CSP `<meta>` was removed.
    pub stripped_csp_meta: bool,
    /// `<meta name="notebrowse-styles" content="off">` was present.
    pub styles_off: bool,
    pub title: Option<String>,
}

pub struct HtmlRewriteOptions<'a> {
    /// Absolute base href for this note's folder under the preview origin.
    pub base_href: &'a str,
    /// URL of the compiled folder stylesheet, or `None` to inject nothing.
    pub style_href: Option<&'a str>,
    pub trust: TrustLevel,
    pub note_path: &'a str,
    /// The per-response CSP nonce, so the shim runs even at Static, where the
    /// policy admits no other script.
    pub nonce: &'a str,
}

/// Scan an HTML note without rewriting it. Used to decide whether to show a
/// trust prompt, and by the indexer.
pub fn scan(html: &str) -> HtmlScanResult {
    let mut result = HtmlScanResult::default();
    // A first cheap pass over the raw text catches scripts even in markup so
    // malformed that the parser recovers differently than a browser would.
    let lower = html.to_lowercase();
    if lower.contains("<script") || lower.contains("javascript:") {
        result.has_scripts = true;
    }
    let found_scripts = std::cell::Cell::new(result.has_scripts);
    let found_external = std::cell::Cell::new(false);
    let styles_off = std::cell::Cell::new(false);

    let _ = rewrite_str(
        html,
        RewriteStrSettings {
            element_content_handlers: vec![
                element!("script", |_| {
                    found_scripts.set(true);
                    Ok(())
                }),
                element!("*", |el| {
                    for attr in el.attributes() {
                        let name = attr.name();
                        if name.starts_with("on") && name.len() > 2 {
                            found_scripts.set(true);
                        }
                        let v = attr.value();
                        let vl = v.trim().to_ascii_lowercase();
                        if vl.starts_with("http://") || vl.starts_with("https://") {
                            found_external.set(true);
                        }
                        if vl.starts_with("javascript:") {
                            found_scripts.set(true);
                        }
                    }
                    Ok(())
                }),
                element!("meta[name='notebrowse-styles']", |el| {
                    if el
                        .get_attribute("content")
                        .is_some_and(|c| c.trim().eq_ignore_ascii_case("off"))
                    {
                        styles_off.set(true);
                    }
                    Ok(())
                }),
            ],
            ..RewriteStrSettings::new()
        },
    );

    result.has_scripts = found_scripts.get();
    result.has_external_refs = found_external.get();
    result.styles_off = styles_off.get();
    result.title = extract_title(html);
    result
}

/// Cheap `<title>` extraction; lol_html text handlers are awkward for this and
/// the title is only used for tab labels and the index.
fn extract_title(html: &str) -> Option<String> {
    let lower = html.to_lowercase();
    let start = lower.find("<title")?;
    let open_end = lower[start..].find('>')? + start + 1;
    let end = lower[open_end..].find("</title>")? + open_end;
    let raw = html[open_end..end].trim();
    if raw.is_empty() {
        None
    } else {
        Some(decode_entities(raw))
    }
}

fn decode_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// Rewrite an HTML note for preview.
pub fn rewrite(html: &str, opts: &HtmlRewriteOptions<'_>) -> (String, HtmlScanResult) {
    let scan_result = scan(html);
    let static_mode = !opts.trust.allows_scripts();

    let injected_head = {
        let mut s = format!(r#"<base href="{}">"#, escape_html(opts.base_href));
        s.push_str(r#"<meta name="referrer" content="no-referrer">"#);
        if let (Some(href), false) = (opts.style_href, scan_result.styles_off) {
            // First stylesheet in the document so author rules later in the head
            // still win by source order.
            s.push_str(&format!(
                r#"<link rel="stylesheet" href="{}" data-nb-folder-styles>"#,
                escape_html(href)
            ));
        }
        s
    };

    let head_injected = std::cell::Cell::new(false);
    let base_stripped = std::cell::Cell::new(false);
    let csp_stripped = std::cell::Cell::new(false);

    let settings = Settings {
        element_content_handlers: vec![
            // Inject into <head> as early as possible.
            element!("head", |el| {
                if !head_injected.get() {
                    el.prepend(&injected_head, ContentType::Html);
                    head_injected.set(true);
                }
                Ok(())
            }),
            // Fallback for documents with no <head>: inject before <body>.
            element!("body", |el| {
                if !head_injected.get() {
                    el.before(&injected_head, ContentType::Html);
                    head_injected.set(true);
                }
                Ok(())
            }),
            // Author <base> is always removed: ours is the only one, and an
            // author base could point at file:// or an external origin.
            element!("base", |el| {
                el.remove();
                base_stripped.set(true);
                Ok(())
            }),
            // Author CSP meta is removed; the served header is authoritative.
            element!("meta", |el| {
                if el
                    .get_attribute("http-equiv")
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("content-security-policy"))
                {
                    el.remove();
                    csp_stripped.set(true);
                }
                // A refresh meta is a navigation primitive; drop it.
                if el
                    .get_attribute("http-equiv")
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("refresh"))
                {
                    el.remove();
                }
                Ok(())
            }),
            // External links become host-mediated. Anchors that target a new
            // browsing context lose the target, since popups are blocked anyway
            // and a dead click is worse than an in-place one.
            element!("a[href]", |el| {
                if let Some(href) = el.get_attribute("href") {
                    if crate::notes::links::is_dangerous_scheme(&href) {
                        el.set_attribute("href", "#")?;
                        el.set_attribute("data-nb-blocked", "dangerous-scheme")?;
                    } else if crate::notes::links::is_external(&href) {
                        el.set_attribute("href", &external_url(&href))?;
                        el.set_attribute("data-nb-external", "true")?;
                        el.set_attribute("rel", "noopener noreferrer nofollow")?;
                    }
                }
                if el.has_attribute("target") {
                    el.remove_attribute("target");
                }
                if el.has_attribute("download") {
                    el.remove_attribute("download");
                }
                Ok(())
            }),
            // Forms may only post back into the vault; the CSP `form-action`
            // covers this too, but removing the target is clearer to the author.
            element!("form", |el| {
                if let Some(action) = el.get_attribute("action") {
                    if crate::notes::links::is_external(&action) {
                        el.set_attribute("action", "/__nb/blocked")?;
                        el.set_attribute("data-nb-blocked", "external-form")?;
                    }
                }
                if el.has_attribute("target") {
                    el.remove_attribute("target");
                }
                Ok(())
            }),
            // Nested frames are denied by CSP; remove them so the note does not
            // silently show an empty box.
            element!("iframe, frame, frameset, object, embed, portal", |el| {
                el.remove();
                Ok(())
            }),
            // In Static mode, neutralise scripting in the markup as well. The
            // CSP already blocks execution; this makes the intent visible in
            // devtools and protects against a CSP that fails to apply.
            element!("script", |el| {
                if static_mode {
                    el.remove();
                }
                Ok(())
            }),
            element!("*", |el| {
                if static_mode {
                    let handlers: Vec<String> = el
                        .attributes()
                        .iter()
                        .map(|a| a.name())
                        .filter(|n| n.starts_with("on") && n.len() > 2)
                        .collect();
                    for name in handlers {
                        el.remove_attribute(&name);
                    }
                }
                Ok(())
            }),
        ],
        ..Settings::new()
    };

    let out = match rewrite_str(html, settings) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(error = %e, path = %opts.note_path, "html rewrite failed; serving an error page");
            return (
                super::template::error_document(
                    500,
                    "This HTML note could not be prepared",
                    &format!("The document could not be parsed: {e}"),
                ),
                scan_result,
            );
        }
    };

    // If the document had neither <head> nor <body>, prepend our head content.
    let out = if head_injected.get() {
        out
    } else {
        format!("{injected_head}\n{out}")
    };

    // The shim is appended last so it observes the finished document. It is the
    // only script NoteBrowse adds, and in Static mode it is the only script at all.
    let out = format!(
        "{out}\n<script src=\"/__nb/shim.js\" nonce=\"{}\" data-nb-shim data-nb-path=\"{}\" \
         data-nb-trust=\"{}\"></script>\n",
        escape_html(opts.nonce),
        escape_html(opts.note_path),
        opts.trust.label()
    );

    let mut result = scan_result;
    result.stripped_base = base_stripped.get();
    result.stripped_csp_meta = csp_stripped.get();
    (out, result)
}

fn external_url(href: &str) -> String {
    format!(
        "/__nb/external?u={}",
        percent_encoding::utf8_percent_encode(href, percent_encoding::NON_ALPHANUMERIC)
    )
}

/// Extract visible text and links from an HTML note for the index.
pub fn extract_for_index(html: &str) -> HtmlExtract {
    let text = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let links = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let headings = std::rc::Rc::new(std::cell::RefCell::new(Vec::<(u8, String)>::new()));
    let tags = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let skip_depth = std::rc::Rc::new(std::cell::Cell::new(0usize));

    let t = std::rc::Rc::clone(&text);
    let l = std::rc::Rc::clone(&links);
    let h = std::rc::Rc::clone(&headings);
    let g = std::rc::Rc::clone(&tags);
    let sd = std::rc::Rc::clone(&skip_depth);
    let sd2 = std::rc::Rc::clone(&skip_depth);
    let heading_buf = std::rc::Rc::new(std::cell::RefCell::new(None::<(u8, String)>));
    let hb = std::rc::Rc::clone(&heading_buf);
    let hb2 = std::rc::Rc::clone(&heading_buf);

    let _ = rewrite_str(
        html,
        RewriteStrSettings {
            element_content_handlers: vec![
                element!("script, style, noscript, template", move |el| {
                    sd.set(sd.get() + 1);
                    let sd_inner = std::rc::Rc::clone(&sd);
                    let handler: EndTagHandler = Box::new(move |_| {
                        sd_inner.set(sd_inner.get().saturating_sub(1));
                        Ok(())
                    });
                    let _ = el.on_end_tag(handler);
                    Ok(())
                }),
                element!("a[href], img[src], link[href]", move |el| {
                    if let Some(href) = el.get_attribute("href").or_else(|| el.get_attribute("src"))
                    {
                        l.borrow_mut().push(href);
                    }
                    Ok(())
                }),
                element!("meta[name='tags'], meta[name='keywords']", move |el| {
                    if let Some(c) = el.get_attribute("content") {
                        for t in c.split([',', ' ']).map(str::trim).filter(|s| !s.is_empty()) {
                            g.borrow_mut().push(t.trim_start_matches('#').to_string());
                        }
                    }
                    Ok(())
                }),
                element!("h1, h2, h3, h4, h5, h6", move |el| {
                    let level = el
                        .tag_name()
                        .chars()
                        .nth(1)
                        .and_then(|c| c.to_digit(10))
                        .unwrap_or(1) as u8;
                    *hb.borrow_mut() = Some((level, String::new()));
                    let hb_inner = std::rc::Rc::clone(&hb);
                    let h_inner = std::rc::Rc::clone(&h);
                    let handler: EndTagHandler = Box::new(move |_| {
                        if let Some((lvl, txt)) = hb_inner.borrow_mut().take() {
                            let txt = txt.split_whitespace().collect::<Vec<_>>().join(" ");
                            if !txt.is_empty() {
                                h_inner.borrow_mut().push((lvl, txt));
                            }
                        }
                        Ok(())
                    });
                    let _ = el.on_end_tag(handler);
                    Ok(())
                }),
            ],
            document_content_handlers: vec![lol_html::doc_text!(move |chunk| {
                if sd2.get() == 0 {
                    let s = chunk.as_str();
                    t.borrow_mut().push_str(s);
                    if let Some(entry) = hb2.borrow_mut().as_mut() {
                        entry.1.push_str(s);
                    }
                }
                Ok(())
            })],
            ..RewriteStrSettings::new()
        },
    );

    let raw_text = text.borrow().clone();
    let links_out = links.borrow().clone();
    let headings_out = headings.borrow().clone();
    let tags_out = tags.borrow().clone();
    HtmlExtract {
        title: extract_title(html),
        text: raw_text.split_whitespace().collect::<Vec<_>>().join(" "),
        links: links_out,
        headings: headings_out,
        tags: tags_out,
    }
}

#[derive(Debug, Clone, Default)]
pub struct HtmlExtract {
    pub title: Option<String>,
    pub text: String,
    pub links: Vec<String>,
    pub headings: Vec<(u8, String)>,
    pub tags: Vec<String>,
}

/// Build the absolute base href for a note's folder under the preview origin.
pub fn base_href_for(origin: &str, vault_id: &str, note_rel: &str) -> String {
    let dir = match note_rel.rfind('/') {
        Some(i) => &note_rel[..i],
        None => "",
    };
    if dir.is_empty() {
        format!("{origin}/{vault_id}/")
    } else {
        format!("{origin}/{vault_id}/{}/", encode_path(dir))
    }
}
