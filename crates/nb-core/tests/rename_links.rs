//! NB-046 — rewriting links when a note is renamed.
//!
//! The risk here is not missing a link; it is rewriting something that was
//! never a link. Most of these tests are about text that must survive
//! untouched.

use std::collections::HashSet;

use nb_core::notes::rename::{relative_url, update_links, wiki_target_for};

fn targets(list: &[&str]) -> HashSet<String> {
    list.iter().map(|s| (*s).to_string()).collect()
}

#[test]
fn wikilinks_keep_their_alias_and_heading() {
    let source = "See [[Old Note]], [[Old Note|the old one]] and [[Old Note#Section]].";
    let out = update_links(
        source,
        "",
        "Old Note.md",
        "New Note.md",
        &targets(&["Old Note"]),
    );
    assert_eq!(
        out.content,
        "See [[New Note]], [[New Note|the old one]] and [[New Note#Section]]."
    );
    assert_eq!(out.changed, 3);
}

#[test]
fn a_wikilink_written_as_a_path_stays_a_path() {
    let out = update_links(
        "[[Notes/Old Note]]",
        "",
        "Notes/Old Note.md",
        "Archive/New Note.md",
        &targets(&["Notes/Old Note"]),
    );
    assert_eq!(out.content, "[[Archive/New Note]]");
}

#[test]
fn markdown_links_are_rewritten_relative_to_the_referencing_note() {
    let out = update_links(
        "See [the note](../Notes/Old%20Note.md) for details.",
        "Projects",
        "Notes/Old Note.md",
        "Archive/2026/New Note.md",
        &targets(&["../Notes/Old%20Note.md"]),
    );
    assert_eq!(
        out.content,
        "See [the note](../Archive/2026/New%20Note.md) for details."
    );
}

#[test]
fn a_sibling_link_reads_as_a_sibling() {
    let out = update_links(
        "[a](./Old.md)",
        "Notes",
        "Notes/Old.md",
        "Notes/New.md",
        &targets(&["./Old.md"]),
    );
    assert_eq!(out.content, "[a](./New.md)");
}

#[test]
fn html_href_and_src_attributes_are_rewritten() {
    let out = update_links(
        r#"<a href="old.html">x</a> <img src="old.html" />"#,
        "",
        "old.html",
        "pages/new.html",
        &targets(&["old.html"]),
    );
    assert_eq!(
        out.content,
        r#"<a href="./pages/new.html">x</a> <img src="./pages/new.html" />"#
    );
}

#[test]
fn prose_that_merely_looks_like_the_filename_is_left_alone() {
    let source = "Old Note is a phrase, `[[Old Note]]` appears in code, and Old Note.md too.";
    let out = update_links(source, "", "Old Note.md", "New.md", &targets(&["Nothing"]));
    assert_eq!(out.content, source, "nothing resolved, so nothing changes");
    assert_eq!(out.changed, 0);
}

#[test]
fn links_to_other_notes_are_not_touched() {
    let source = "[[Keep This]] and [[Old Note]] and [other](./Keep.md)";
    let out = update_links(
        source,
        "",
        "Old Note.md",
        "New Note.md",
        &targets(&["Old Note"]),
    );
    assert_eq!(
        out.content,
        "[[Keep This]] and [[New Note]] and [other](./Keep.md)"
    );
    assert_eq!(out.changed, 1);
}

#[test]
fn an_external_link_is_never_rewritten() {
    let source = "[site](https://example.com/Old%20Note.md)";
    let out = update_links(
        source,
        "",
        "Old Note.md",
        "New.md",
        &targets(&["Old Note.md"]),
    );
    assert_eq!(out.content, source);
}

#[test]
fn a_title_after_the_url_survives() {
    let out = update_links(
        r#"[a](./Old.md "The title")"#,
        "",
        "Old.md",
        "New.md",
        &targets(&["./Old.md"]),
    );
    assert_eq!(out.content, r#"[a](./New.md "The title")"#);
}

#[test]
fn relative_urls_walk_up_and_down_correctly() {
    assert_eq!(relative_url("", "a.md"), "./a.md");
    assert_eq!(relative_url("", "notes/a.md"), "./notes/a.md");
    assert_eq!(relative_url("notes", "notes/a.md"), "./a.md");
    assert_eq!(relative_url("notes/deep", "a.md"), "../../a.md");
    assert_eq!(relative_url("a/b", "a/c/d.md"), "../c/d.md");
    // Spaces and other characters are encoded, dots and dashes are not.
    assert_eq!(relative_url("", "my note-1.md"), "./my%20note-1.md");
}

#[test]
fn wiki_targets_follow_the_shape_the_author_used() {
    assert_eq!(wiki_target_for("Old", "Archive/New.md"), "New");
    assert_eq!(
        wiki_target_for("Notes/Old", "Archive/New.md"),
        "Archive/New"
    );
    assert_eq!(wiki_target_for("Old", "New.html"), "New");
}

#[test]
fn unicode_content_is_preserved_byte_for_byte() {
    let source = "Café ☕ — see [[Old]] — 日本語のテキスト";
    let out = update_links(source, "", "Old.md", "New.md", &targets(&["Old"]));
    assert_eq!(out.content, "Café ☕ — see [[New]] — 日本語のテキスト");
}
