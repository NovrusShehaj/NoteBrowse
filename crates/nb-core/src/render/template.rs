//! The preview document: the HTML shell a rendered Markdown note is served in,
//! the Content-Security-Policy for each trust level, and the error pages.

use crate::render::markdown::escape_html;
use crate::types::TrustLevel;

/// What a preview response needs to build its policy.
///
/// Both fields are chosen by the host per response, never by the note.
#[derive(Debug, Clone, Copy)]
pub struct CspContext<'a> {
    /// The absolute preview origin, e.g. `nbpreview://localhost`.
    ///
    /// Spelled out rather than written `'self'` because a preview frame is
    /// sandboxed without `allow-same-origin`, which gives its document an
    /// **opaque origin**. `'self'` matches nothing in an opaque origin, so a
    /// policy written with `'self'` would silently block the note's own images,
    /// its folder stylesheet, and NoteBrowse's shim. Naming the origin is what
    /// makes the vault's own files loadable while everything else stays denied.
    pub origin: &'a str,
    /// The origin of the *application* window, which is the only page allowed
    /// to frame a preview.
    ///
    /// It cannot be written `'self'`: the app and the preview are deliberately
    /// different origins, so `frame-ancestors 'self'` would refuse to let the
    /// application embed the preview at all — the browser blocks the frame and
    /// the feature simply does not work.
    pub app_origin: &'a str,
    /// A fresh random value per response. The shim's `<script>` tag carries it;
    /// nothing in the vault can guess it, so in Static mode the shim runs and
    /// no author script can, even if one somehow survived the rewriter.
    pub nonce: &'a str,
}

/// Content-Security-Policy served with preview documents.
///
/// This is the authoritative CSP: any `<meta http-equiv="Content-Security-Policy">`
/// found in a user's HTML note is stripped by the rewriter, because a note must
/// not be able to loosen its own policy.
///
/// `frame-ancestors 'self'` lets the app embed the preview while stopping the
/// preview from being framed by anything else.
pub fn csp_for(trust: TrustLevel, ctx: CspContext<'_>) -> String {
    csp_with_domains(trust, ctx, &[])
}

/// The policy, optionally narrowed to an explicit domain allowlist.
///
/// The allowlist only applies at `ScriptsAndNetwork`: at the lower levels there
/// is no network to narrow.
pub fn csp_with_domains(trust: TrustLevel, ctx: CspContext<'_>, domains: &[String]) -> String {
    let origin = if is_plausible_origin(ctx.origin) {
        ctx.origin
    } else {
        "'none'"
    };
    let app_origin = if is_plausible_origin(ctx.app_origin) {
        ctx.app_origin
    } else {
        "'none'"
    };
    let nonce = if is_plausible_nonce(ctx.nonce) {
        ctx.nonce
    } else {
        ""
    };

    let hosts: String = domains
        .iter()
        .filter(|d| is_plausible_host(d))
        .map(|d| format!("https://{d}"))
        .collect::<Vec<_>>()
        .join(" ");
    // An empty allowlist at network level means "any https host", which the UI
    // warns about. A list that was entirely rejected as malformed means the
    // user asked for specific hosts and none survived: deny rather than widen.
    let network: Option<String> = match trust {
        TrustLevel::ScriptsAndNetwork if domains.is_empty() => Some("https:".to_string()),
        TrustLevel::ScriptsAndNetwork if !hosts.is_empty() => Some(hosts),
        TrustLevel::ScriptsAndNetwork => None,
        _ => None,
    };
    let net = network.as_deref();
    let with_net = |base: &str| match net {
        Some(sources) => format!("{base} {sources}"),
        None => base.to_string(),
    };

    let script_src = match trust {
        // Only the shim, identified by a nonce the vault cannot know.
        TrustLevel::Static => format!("'nonce-{nonce}'"),
        // Author scripts are the point of this level. A nonce cannot appear
        // here: per CSP, a nonce makes 'unsafe-inline' inert, which would break
        // exactly the notes the user just granted permission to.
        TrustLevel::Scripts => format!("{origin} 'unsafe-inline'"),
        TrustLevel::ScriptsAndNetwork => with_net(&format!("{origin} 'unsafe-inline'")),
    };

    let connect_src = match net {
        Some(sources) => sources.to_string(),
        None => "'none'".to_string(),
    };

    format!(
        "default-src 'none'; \
         img-src {img}; \
         style-src {style}; \
         font-src {font}; \
         media-src {media}; \
         frame-src 'none'; \
         object-src 'none'; \
         child-src 'none'; \
         worker-src 'none'; \
         base-uri 'none'; \
         form-action 'none'; \
         frame-ancestors {app_origin}; \
         script-src {script_src}; \
         connect-src {connect_src}",
        app_origin = app_origin,
        img = with_net(&format!("{origin} data: blob:")),
        style = with_net(&format!("{origin} 'unsafe-inline'")),
        font = with_net(&format!("{origin} data:")),
        media = with_net(&format!("{origin} blob:")),
    )
}

/// Origins that can appear in a CSP source list without breaking out of it.
fn is_plausible_origin(origin: &str) -> bool {
    !origin.is_empty()
        && origin.len() <= 255
        && origin
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '/' | '_'))
}

fn is_plausible_nonce(nonce: &str) -> bool {
    !nonce.is_empty()
        && nonce.len() <= 128
        && nonce
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Reject anything that could break out of a CSP source expression.
fn is_plausible_host(d: &str) -> bool {
    !d.is_empty()
        && d.len() <= 253
        && d.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '*')
        && !d.contains("..")
}

/// Inputs for the preview document shell.
pub struct PreviewDocument<'a> {
    pub title: &'a str,
    /// Sanitised note body.
    pub body_html: &'a str,
    /// Absolute `<base>` href: the note's folder under the preview origin.
    pub base_href: &'a str,
    /// URL of the compiled folder stylesheet, if the note opted in.
    pub style_href: Option<&'a str>,
    /// Vault-relative path, exposed to the shim so it can report navigation.
    pub note_path: &'a str,
    pub trust: TrustLevel,
    /// Extra classes on the article element, e.g. front-matter driven.
    pub body_class: &'a str,
    /// The per-response nonce from [`CspContext`]. Only NoteBrowse's own shim
    /// tag carries it.
    pub nonce: &'a str,
}

/// Build the full HTML document served for a Markdown note.
///
/// The only script in this document is NoteBrowse's own shim. The note body has
/// already been through the sanitiser, so no other script can exist.
pub fn preview_document(doc: &PreviewDocument<'_>) -> String {
    let style_link = doc
        .style_href
        .map(|h| {
            format!(
                r#"<link rel="stylesheet" href="{}" data-nb-folder-styles />"#,
                escape_html(h)
            )
        })
        .unwrap_or_default();

    format!(
        r#"<!doctype html>
<html lang="en" data-nb-preview="markdown">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<meta name="referrer" content="no-referrer" />
<base href="{base}" />
<title>{title}</title>
<style data-nb-base>{base_css}</style>
{style_link}
</head>
<body class="nb-preview-body">
<article class="nb-note {body_class}" data-nb-path="{path}">
{body}
</article>
<script src="/__nb/shim.js" nonce="{nonce}" data-nb-shim data-nb-path="{path}" data-nb-trust="{trust}"></script>
</body>
</html>
"#,
        base = escape_html(doc.base_href),
        title = escape_html(doc.title),
        base_css = PREVIEW_BASE_CSS,
        style_link = style_link,
        body_class = escape_html(doc.body_class),
        path = escape_html(doc.note_path),
        nonce = escape_html(doc.nonce),
        body = doc.body_html,
        trust = doc.trust.label(),
    )
}

/// A NoteBrowse-styled error page rendered *inside* the iframe, so a bad link
/// never shows a raw browser error.
pub fn error_document(status: u16, heading: &str, detail: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en" data-nb-preview="error">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>{status} — {heading}</title>
<style>{base_css}
.nb-error {{ max-width: 34rem; margin: 12vh auto; padding: 0 1.5rem; text-align: center; }}
.nb-error .code {{ font: 600 0.75rem/1 var(--nb-font-mono); letter-spacing: .12em;
  text-transform: uppercase; color: var(--nb-p-subtle); }}
.nb-error h1 {{ font-size: 1.25rem; margin: .75rem 0 .5rem; border: 0; }}
.nb-error p {{ color: var(--nb-p-muted); margin: 0; }}
</style>
</head>
<body class="nb-preview-body">
<div class="nb-error">
<div class="code">{status}</div>
<h1>{heading}</h1>
<p>{detail}</p>
</div>
</body>
</html>
"#,
        status = status,
        heading = escape_html(heading),
        detail = escape_html(detail),
        base_css = PREVIEW_BASE_CSS,
    )
}

/// Typography and syntax-highlighting colours for rendered notes.
///
/// Deliberately low-specificity so a folder's `_note.css` can override anything
/// here without `!important`. Uses `light-dark()` so a note follows the app
/// theme without NoteBrowse re-rendering it.
pub const PREVIEW_BASE_CSS: &str = include_str!("preview_base.css");

/// A note as a single self-contained HTML file.
///
/// Everything is inlined: the base stylesheet, the folder styles, and nothing
/// else. The result opens in any browser with no server, no NoteBrowse, and no
/// network — which is the point of an export.
///
/// **No script survives an export.** The body has already been through the
/// sanitiser, and this function adds none of its own — not even the preview
/// shim, which exists to talk to an application that will not be there. An
/// exported file is a document, so it cannot do anything.
pub struct ExportDocument<'a> {
    pub title: &'a str,
    /// Sanitised note body.
    pub body_html: &'a str,
    /// The folder stylesheets, already compiled and concatenated.
    pub folder_css: &'a str,
    pub body_class: &'a str,
    /// Shown in a footer so a reader knows where the file came from.
    pub source_path: &'a str,
}

pub fn export_document(doc: &ExportDocument<'_>) -> String {
    let folder_styles = if doc.folder_css.trim().is_empty() {
        String::new()
    } else {
        format!("\n<style data-nb-folder-styles>{}</style>", doc.folder_css)
    };

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<meta name="referrer" content="no-referrer" />
<meta name="generator" content="NoteBrowse" />
<title>{title}</title>
<style data-nb-base>{base_css}</style>{folder_styles}
</head>
<body>
<article class="nb-note {body_class}">
{body}
</article>
<footer class="nb-export-footer">Exported from {source} with NoteBrowse.</footer>
</body>
</html>
"#,
        title = escape_html(doc.title),
        base_css = PREVIEW_BASE_CSS,
        folder_styles = folder_styles,
        body_class = escape_html(doc.body_class),
        body = doc.body_html,
        source = escape_html(doc.source_path),
    )
}

#[cfg(test)]
mod export_tests {
    use super::*;

    fn export(body: &str, css: &str) -> String {
        export_document(&ExportDocument {
            title: "A note",
            body_html: body,
            folder_css: css,
            body_class: "",
            source_path: "Notes/A.md",
        })
    }

    #[test]
    fn the_export_is_self_contained() {
        let html = export("<h1>Hi</h1>", ".nb-note { color: red }");
        assert!(html.contains("<style data-nb-base>"));
        assert!(html.contains(".nb-note { color: red }"));
        // Nothing to fetch: no link, no import, no src.
        assert!(!html.contains("<link"));
        assert!(!html.contains("<base"));
    }

    /// An exported file is a document. Adding the shim would make it a program,
    /// and one that talks to a parent window that is not there.
    #[test]
    fn no_script_is_added_by_the_exporter() {
        let html = export("<p>text</p>", "");
        assert!(!html.contains("<script"), "the export must add no script");
        assert!(
            !html.contains("nbpreview"),
            "the export must not reference the preview origin"
        );
    }

    #[test]
    fn a_hostile_title_cannot_break_out_of_the_head() {
        let html = export_document(&ExportDocument {
            title: "</title><script>alert(1)</script>",
            body_html: "<p>x</p>",
            folder_css: "",
            body_class: "\"><script>alert(2)</script>",
            source_path: "a.md",
        });
        assert!(!html.contains("<script"), "escaping failed: {html}");
        assert!(html.contains("&lt;/title&gt;") || html.contains("&lt;script&gt;"));
    }

    #[test]
    fn an_empty_stylesheet_adds_no_style_block() {
        let html = export("<p>x</p>", "   \n  ");
        assert!(!html.contains("data-nb-folder-styles"));
    }

    #[test]
    fn the_footer_names_the_source() {
        assert!(export("<p>x</p>", "").contains("Exported from Notes/A.md"));
    }
}
