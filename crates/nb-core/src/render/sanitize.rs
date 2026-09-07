//! HTML sanitisation for rendered Markdown.
//!
//! Markdown may contain raw HTML. That is a formatting affordance, not a licence
//! to execute code, so everything comrak emits passes through this allowlist
//! before it reaches any webview. The preview iframe's CSP is a second, separate
//! line of defence; neither is allowed to be the only one.

use std::collections::{HashMap, HashSet};

use ammonia::Builder;

/// URL schemes a rendered link may use. Anything else — `javascript:`,
/// `data:`, `vbscript:`, `file:` — is stripped along with its element's href.
pub const ALLOWED_SCHEMES: &[&str] = &["http", "https", "mailto", "tel", "nbpreview"];

/// Build the sanitiser used for every Markdown render.
///
/// Deliberately *not* configurable from the vault: a note cannot widen its own
/// allowlist.
pub fn markdown_sanitizer() -> Builder<'static> {
    let mut b = Builder::default();

    let tags: HashSet<&str> = [
        // Block structure
        "p",
        "div",
        "section",
        "article",
        "aside",
        "header",
        "footer",
        "main",
        "nav",
        "blockquote",
        "pre",
        "hr",
        "br",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "ul",
        "ol",
        "li",
        "dl",
        "dt",
        "dd",
        "table",
        "thead",
        "tbody",
        "tfoot",
        "tr",
        "th",
        "td",
        "caption",
        "colgroup",
        "col",
        "figure",
        "figcaption",
        "details",
        "summary",
        // Inline
        "a",
        "em",
        "strong",
        "code",
        "kbd",
        "samp",
        "var",
        "sub",
        "sup",
        "small",
        "s",
        "del",
        "ins",
        "mark",
        "abbr",
        "cite",
        "q",
        "time",
        "span",
        "wbr",
        "bdi",
        "bdo",
        "ruby",
        "rt",
        "rp",
        "dfn",
        // Media
        "img",
        "picture",
        "source",
        "audio",
        "video",
        "track",
        // Task list checkboxes produced by comrak
        "input",
    ]
    .into_iter()
    .collect();
    b.tags(tags);

    // Never render these, and never render their text content either. Without
    // `clean_content_tags`, ammonia strips the `<script>` element but keeps the
    // JavaScript inside it as visible page text.
    b.clean_content_tags(
        [
            "script", "style", "iframe", "object", "embed", "applet", "form", "noscript",
            "template", "base", "link", "meta", "title", "head", "svg", "math", "canvas", "portal",
            "frame", "frameset", "textarea", "select", "button", "option", "dialog", "slot",
        ]
        .into_iter()
        .collect::<HashSet<&str>>(),
    );

    let mut attrs: HashMap<&str, HashSet<&str>> = HashMap::new();
    attrs.insert("a", ["href", "title", "id", "name"].into_iter().collect());
    attrs.insert(
        "img",
        [
            "src", "alt", "title", "width", "height", "loading", "decoding", "srcset", "sizes",
        ]
        .into_iter()
        .collect(),
    );
    attrs.insert(
        "source",
        ["src", "srcset", "type", "media", "sizes"]
            .into_iter()
            .collect(),
    );
    attrs.insert(
        "audio",
        ["src", "controls", "loop", "muted", "preload"]
            .into_iter()
            .collect(),
    );
    attrs.insert(
        "video",
        [
            "src", "controls", "loop", "muted", "preload", "width", "height", "poster",
        ]
        .into_iter()
        .collect(),
    );
    attrs.insert(
        "track",
        ["src", "kind", "srclang", "label", "default"]
            .into_iter()
            .collect(),
    );
    attrs.insert("td", ["colspan", "rowspan", "align"].into_iter().collect());
    attrs.insert(
        "th",
        ["colspan", "rowspan", "align", "scope"]
            .into_iter()
            .collect(),
    );
    attrs.insert("col", ["span"].into_iter().collect());
    attrs.insert("colgroup", ["span"].into_iter().collect());
    attrs.insert("ol", ["start", "reversed", "type"].into_iter().collect());
    attrs.insert("li", ["value"].into_iter().collect());
    attrs.insert("time", ["datetime"].into_iter().collect());
    attrs.insert("abbr", ["title"].into_iter().collect());
    attrs.insert("bdo", ["dir"].into_iter().collect());
    attrs.insert("details", ["open"].into_iter().collect());
    attrs.insert("q", ["cite"].into_iter().collect());
    attrs.insert("blockquote", ["cite"].into_iter().collect());
    // Task-list checkboxes only, always disabled; the shim toggles them by line
    // number through a validated command, never by submitting anything.
    attrs.insert(
        "input",
        ["type", "checked", "disabled", "data-nb-line"]
            .into_iter()
            .collect(),
    );
    b.tag_attributes(attrs);

    // Generic attributes allowed on every permitted tag.
    // `class` carries syntect's syntax highlighting and NoteBrowse's own markers;
    // `style` is *not* here, so a note cannot inline arbitrary CSS.
    b.generic_attributes(
        [
            "class",
            "id",
            "title",
            "lang",
            "dir",
            "role",
            "data-nb-line",
            "data-nb-unresolved",
            "data-nb-target",
            "data-nb-external",
            "data-nb-heading",
            "data-nb-ambiguous",
        ]
        .into_iter()
        .collect::<HashSet<&str>>(),
    );
    b.generic_attribute_prefixes(["aria-"].into_iter().collect::<HashSet<&str>>());

    b.url_schemes(ALLOWED_SCHEMES.iter().copied().collect::<HashSet<&str>>());
    // Relative URLs must survive: images and in-vault links depend on them, and
    // the document `<base>` scopes them to the note's folder inside the vault
    // origin.
    b.url_relative(ammonia::UrlRelative::PassThrough);
    // Outbound links get safe rel attributes even though the sandbox already
    // blocks new windows.
    b.link_rel(Some("noopener noreferrer nofollow"));
    // No comments: they are a classic way to smuggle conditional markup.
    b.strip_comments(true);
    b
}

/// Sanitise rendered Markdown HTML.
pub fn sanitize_markdown_html(html: &str) -> String {
    markdown_sanitizer().clean(html).to_string()
}
