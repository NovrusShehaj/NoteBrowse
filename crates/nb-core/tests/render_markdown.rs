//! NB-021 — Markdown rendering, and the hostile-content cases the sanitiser
//! exists to defeat.
//!
//! Every `assert!(!html.contains(...))` here is a security property, not a
//! formatting preference.

use nb_core::notes::links::{LinkKind, LinkResolver, Resolution};
use nb_core::render::markdown::{render, RenderContext};

/// Resolver that knows about a small fixed vault.
struct TestResolver;

impl LinkResolver for TestResolver {
    fn resolve(&self, target: &str, from_dir: &str, _kind: LinkKind) -> Resolution {
        let known = [
            "Notes/Plan.md",
            "Notes/Ideas.md",
            "images/photo.png",
            "Index.md",
        ];
        let joined = nb_core::notes::links::join_relative(from_dir, target);
        if let Some(hit) = known.iter().find(|k| **k == joined || **k == target) {
            return Resolution::Internal {
                path: hit.to_string(),
            };
        }
        // Basename match, the way the real index resolves wikilinks.
        let stem = target.trim_end_matches(".md");
        if let Some(hit) = known
            .iter()
            .find(|k| k.rsplit('/').next().map(|f| f.trim_end_matches(".md")) == Some(stem))
        {
            return Resolution::Internal {
                path: hit.to_string(),
            };
        }
        Resolution::Unresolved {
            target: target.to_string(),
        }
    }
}

fn md(source: &str) -> nb_core::render::markdown::RenderedNote {
    render(
        source,
        &RenderContext {
            from_dir: "Notes",
            resolver: &TestResolver,
            highlight_code: true,
        },
    )
}

// ---------------------------------------------------------------- hostile ---

#[test]
fn script_tags_are_removed_along_with_their_contents() {
    let out = md("Before\n\n<script>alert(document.cookie)</script>\n\nAfter");
    assert!(
        !out.html.contains("<script"),
        "script element survived: {}",
        out.html
    );
    assert!(
        !out.html.contains("alert(document.cookie)"),
        "script *body* survived as text, which becomes live code if the fragment is ever \
         re-parsed: {}",
        out.html
    );
    assert!(out.html.contains("Before") && out.html.contains("After"));
}

#[test]
fn event_handler_attributes_are_stripped() {
    for source in [
        r#"<img src="x" onerror="alert(1)">"#,
        r#"<div onclick="alert(1)">click</div>"#,
        r#"<a href="https://example.com" onmouseover="steal()">hover</a>"#,
        r#"<body onload="alert(1)">"#,
        r#"<svg onload="alert(1)"></svg>"#,
        r#"<img src=x onerror=alert(1)>"#,
    ] {
        let out = md(source);
        let lower = out.html.to_lowercase();
        assert!(
            !lower.contains("onerror"),
            "onerror survived in {source:?}: {}",
            out.html
        );
        assert!(
            !lower.contains("onclick"),
            "onclick survived in {source:?}: {}",
            out.html
        );
        assert!(
            !lower.contains("onload"),
            "onload survived in {source:?}: {}",
            out.html
        );
        assert!(
            !lower.contains("onmouseover"),
            "onmouseover survived in {source:?}"
        );
        assert!(
            !lower.contains("alert(1)"),
            "handler body survived in {source:?}: {}",
            out.html
        );
    }
}

#[test]
fn javascript_and_data_urls_never_become_live_links() {
    for source in [
        "[click](javascript:alert(1))",
        "[click](JavaScript:alert(1))",
        "[click](java\tscript:alert(1))",
        "[click](data:text/html,<script>alert(1)</script>)",
        "[click](vbscript:msgbox(1))",
        r#"<a href="javascript:alert(1)">click</a>"#,
        r#"<a href="&#106;avascript:alert(1)">click</a>"#,
    ] {
        let out = md(source);
        let lower = out.html.to_lowercase();
        assert!(
            !lower.contains("javascript:") && !lower.contains("vbscript:"),
            "dangerous scheme survived in {source:?}: {}",
            out.html
        );
        assert!(
            !lower.contains("data:text/html"),
            "data: HTML url survived in {source:?}: {}",
            out.html
        );
    }
}

#[test]
fn style_elements_and_inline_style_attributes_are_removed() {
    // A note must not be able to restyle anything, even inside the preview:
    // folder CSS is the supported mechanism and it is scoped.
    let out = md("<style>body{display:none}</style>\n\n<p style=\"position:fixed;inset:0\">x</p>");
    assert!(!out.html.contains("<style"), "style element survived");
    assert!(
        !out.html.contains("display:none"),
        "style body survived as text"
    );
    assert!(
        !out.html.contains("style="),
        "inline style survived: {}",
        out.html
    );
}

#[test]
fn frames_objects_forms_and_embeds_are_removed() {
    let out = md(r#"<iframe src="https://evil.example"></iframe>
<object data="x.swf"></object>
<embed src="x.swf">
<form action="https://evil.example"><input name="a"></form>
<base href="file:///">
<meta http-equiv="Content-Security-Policy" content="default-src *">
<link rel="stylesheet" href="https://evil.example/x.css">"#);
    let lower = out.html.to_lowercase();
    for forbidden in [
        "<iframe", "<object", "<embed", "<form", "<base", "<meta", "<link",
    ] {
        assert!(
            !lower.contains(forbidden),
            "{forbidden} survived: {}",
            out.html
        );
    }
    assert!(
        !lower.contains("evil.example"),
        "hostile URL survived: {}",
        out.html
    );
}

#[test]
fn html_comments_are_stripped() {
    let out = md("a\n\n<!--[if IE]><script>alert(1)</script><![endif]-->\n\nb");
    assert!(!out.html.contains("<!--"), "comment survived: {}", out.html);
    assert!(!out.html.contains("alert(1)"));
}

#[test]
fn external_links_are_routed_through_the_host_and_get_safe_rel() {
    let out = md("[docs](https://example.com/page)");
    assert!(
        out.html.contains("/__nb/external?u="),
        "external link not routed: {}",
        out.html
    );
    assert!(
        out.html.contains("noopener"),
        "missing rel=noopener: {}",
        out.html
    );
    assert!(out.html.contains("noreferrer"));
    assert!(!out.html.contains(r#"href="https://example.com/page""#));
}

#[test]
fn task_list_checkboxes_render_disabled() {
    let out = md("- [ ] todo\n- [x] done\n");
    assert!(out.html.contains("type=\"checkbox\""));
    assert!(
        out.html.contains("disabled"),
        "checkboxes must be disabled: {}",
        out.html
    );
}

// ------------------------------------------------------------- behaviour ---

#[test]
fn front_matter_is_parsed_and_removed_from_the_body() {
    let out =
        md("---\ntitle: My Note\ntags: [alpha, beta]\naliases:\n  - MN\n---\n\n# Heading\n\nBody");
    assert_eq!(out.title, "My Note");
    assert_eq!(out.front_matter.tags, vec!["alpha", "beta"]);
    assert_eq!(out.front_matter.aliases, vec!["MN"]);
    assert!(
        !out.html.contains("title: My Note"),
        "front matter leaked into the body"
    );
    assert!(out.html.contains("Body"));
    assert!(out.front_matter_error.is_none());
}

#[test]
fn malformed_front_matter_reports_an_error_without_hiding_the_note() {
    let out = md("---\ntitle: [unclosed\n---\n\nThe body is still here.");
    assert!(out.front_matter_error.is_some(), "expected a parse error");
    assert!(out.html.contains("The body is still here."));
}

#[test]
fn headings_are_collected_with_anchors_and_source_lines() {
    let out = md("---\ntitle: T\n---\n\n# One\n\ntext\n\n## Two Words\n\n## Two Words\n");
    let h: Vec<_> = out
        .headings
        .iter()
        .map(|h| (h.level, h.text.as_str(), h.anchor.as_str()))
        .collect();
    assert_eq!(
        h,
        vec![
            (1, "One", "one"),
            (2, "Two Words", "two-words"),
            (2, "Two Words", "two-words-1")
        ],
        "duplicate headings must get distinct anchors"
    );
    // Line numbers account for the front-matter block.
    assert_eq!(out.headings[0].line, 5);
}

#[test]
fn wikilinks_resolve_relative_to_the_vault() {
    let out = md("See [[Plan]] and [[Ideas|my ideas]] and [[Plan#Next Steps]].");
    assert!(
        out.html.contains(r#"href="/Notes/Plan.md""#),
        "{}",
        out.html
    );
    assert!(out.html.contains("my ideas"));
    assert!(
        out.html.contains("#next-steps"),
        "heading fragment slug missing: {}",
        out.html
    );
    assert_eq!(
        out.links
            .iter()
            .filter(|l| l.raw.kind == LinkKind::Wiki)
            .count(),
        3
    );
}

#[test]
fn unresolved_wikilinks_are_marked_so_the_user_can_create_them() {
    let out = md("[[Nothing Here]]");
    assert!(
        out.html.contains(r#"data-nb-unresolved="true""#),
        "{}",
        out.html
    );
    assert!(out.html.contains("nb-unresolved"));
    assert!(matches!(
        out.links[0].resolution,
        Resolution::Unresolved { .. }
    ));
}

#[test]
fn wikilinks_inside_code_are_not_links() {
    let out = md("Use `[[Plan]]` in text.\n\n```\n[[Plan]]\n```\n");
    assert_eq!(
        out.links
            .iter()
            .filter(|l| l.raw.kind == LinkKind::Wiki)
            .count(),
        0
    );
    assert!(
        !out.html.contains("nb-wikilink"),
        "code sample became a link: {}",
        out.html
    );
}

#[test]
fn embedded_images_render_as_images() {
    let out = md("![[photo.png]]");
    assert!(out.html.contains("<img"), "{}", out.html);
    assert!(out.html.contains("nb-embed"));
}

#[test]
fn relative_image_paths_are_preserved_for_the_base_url() {
    let out = md("![a](../images/photo.png)");
    assert!(
        out.html.contains(r#"src="/images/photo.png""#),
        "{}",
        out.html
    );
}

#[test]
fn tags_are_extracted_from_body_and_front_matter_without_duplicates() {
    let out = md("---\ntags: [alpha]\n---\n\n# Title\n\nSome #alpha and #beta/nested text.\n\n`#notatag` and ```\n#alsonot\n```\n");
    assert!(out.tags.contains(&"alpha".to_string()));
    assert!(out.tags.contains(&"beta/nested".to_string()));
    assert_eq!(
        out.tags
            .iter()
            .filter(|t| t.eq_ignore_ascii_case("alpha"))
            .count(),
        1
    );
    assert!(
        !out.tags.iter().any(|t| t == "notatag"),
        "inline code became a tag"
    );
    assert!(
        !out.tags.iter().any(|t| t == "Title"),
        "ATX heading became a tag"
    );
}

#[test]
fn gfm_tables_strikethrough_and_footnotes_render() {
    let out = md("| a | b |\n|---|---|\n| 1 | 2 |\n\n~~gone~~\n\nnote[^1]\n\n[^1]: the footnote\n");
    assert!(out.html.contains("<table"));
    assert!(out.html.contains("<del>"));
    assert!(out.html.contains("the footnote"));
}

#[test]
fn code_blocks_are_highlighted_with_classes_not_inline_styles() {
    let out = md("```rust\nfn main() { let x = 1; }\n```\n");
    assert!(
        out.html.contains("nbhl-"),
        "syntect classes missing: {}",
        out.html
    );
    assert!(
        !out.html.contains("style="),
        "highlighting must not emit inline styles"
    );
    assert!(out.html.contains("language-rust"));
}

#[test]
fn class_names_are_collected_for_the_tailwind_candidate_set() {
    let out = md("<div class=\"prose text-lg\">x</div>\n\n[[Plan]]");
    assert!(out.classes.contains(&"prose".to_string()));
    assert!(out.classes.contains(&"text-lg".to_string()));
    assert!(out.classes.contains(&"nb-wikilink".to_string()));
}

#[test]
fn rendering_is_deterministic() {
    let src = "# Title\n\n[[Plan]] and ![a](x.png)\n\n```js\nlet a = 1;\n```\n";
    assert_eq!(md(src).html, md(src).html);
}

#[test]
fn a_note_cannot_smuggle_markup_through_a_wikilink_label() {
    let out = md(r#"[[Plan|<img src=x onerror=alert(1)>]]"#);
    // The label is escaped to inert text. The characters may appear as visible
    // content; what must not happen is markup being created from them. Assert on
    // structure rather than substrings: everything between the anchor's tags is
    // text, so it contains no raw `<` or `>`.
    assert!(
        !out.html.contains("<img"),
        "label became a real element: {}",
        out.html
    );
    assert!(
        out.html.contains("&lt;img"),
        "label was not escaped: {}",
        out.html
    );

    let open_end = out
        .html
        .find("nb-wikilink")
        .and_then(|i| out.html[i..].find('>'))
        .unwrap()
        + out.html.find("nb-wikilink").unwrap()
        + 1;
    let close = out.html.find("</a>").unwrap();
    let link_text = &out.html[open_end..close];
    assert!(
        !link_text.contains('<') && !link_text.contains('>'),
        "the label produced raw markup inside the link: {link_text:?}"
    );
}

#[test]
fn deeply_nested_input_does_not_panic_or_hang() {
    // Pathological but legal Markdown; the renderer must return, not blow the
    // stack or spin.
    let src = "> ".repeat(200) + "text\n\n" + &"*".repeat(500);
    let out = render(
        &src,
        &RenderContext {
            from_dir: "",
            resolver: &TestResolver,
            highlight_code: false,
        },
    );
    assert!(!out.html.is_empty());
}
