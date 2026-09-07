//! NB-031/033/034 — folder style cascade, diagnostics, cache, and isolation.

use nb_core::styles::cache::StyleCache;
use nb_core::styles::cascade::{concatenate_css, invalidates, resolve, StyleCascade};
use nb_core::styles::diagnostics::{check, Severity};
use nb_core::vault::VaultRoot;
use std::fs;
use tempfile::TempDir;

fn vault_with_styles() -> (TempDir, VaultRoot) {
    let td = TempDir::new().unwrap();
    let p = td.path();
    fs::create_dir_all(p.join("a/b/c")).unwrap();
    fs::create_dir_all(p.join("Plain")).unwrap();
    fs::write(p.join("_note.css"), "body { --level: root; }").unwrap();
    fs::write(p.join("a/_note.css"), "body { --level: a; }").unwrap();
    fs::write(p.join("a/b/_note.css"), "body { --level: ab; }").unwrap();
    fs::write(p.join("a/b/c/note.md"), "# note").unwrap();
    fs::write(p.join("Plain/note.md"), "# plain").unwrap();
    let root = VaultRoot::open(p).unwrap();
    (td, root)
}

#[test]
fn css_files_apply_root_first_so_descendants_override() {
    let (_td, root) = vault_with_styles();
    let note = root.resolve("a/b/c/note.md").unwrap();
    let c = resolve(&root, &note, false, &[]);
    assert_eq!(
        c.css_files,
        vec!["_note.css", "a/_note.css", "a/b/_note.css"]
    );

    let concatenated = concatenate_css(&root, &c);
    let root_at = concatenated.find("--level: root").unwrap();
    let ab_at = concatenated.find("--level: ab").unwrap();
    assert!(
        root_at < ab_at,
        "root CSS must come first so the deepest folder wins"
    );
}

#[test]
fn a_note_outside_the_styled_tree_only_gets_the_root_stylesheet() {
    let (_td, root) = vault_with_styles();
    let note = root.resolve("Plain/note.md").unwrap();
    assert_eq!(
        resolve(&root, &note, false, &[]).css_files,
        vec!["_note.css"]
    );
}

#[test]
fn nearest_tailwind_entry_wins_and_entries_are_never_concatenated() {
    let (_td, root) = vault_with_styles();
    fs::write(
        root.path().join("_note.tailwind.css"),
        "@import 'tailwindcss';",
    )
    .unwrap();
    fs::write(
        root.path().join("a/b/_note.tailwind.css"),
        "@import 'tailwindcss'; /* ab */",
    )
    .unwrap();

    let note = root.resolve("a/b/c/note.md").unwrap();
    let c = resolve(&root, &note, false, &[]);
    assert_eq!(
        c.tailwind_entry.as_deref(),
        Some("a/b/_note.tailwind.css"),
        "the nearest entry must win; two Tailwind bases cannot be combined"
    );

    // A note above the nested entry falls back to the root one.
    let other = root.resolve("Plain/note.md").unwrap();
    assert_eq!(
        resolve(&root, &other, false, &[]).tailwind_entry.as_deref(),
        Some("_note.tailwind.css")
    );
}

#[test]
fn inherit_none_stops_the_ancestor_chain() {
    let (_td, root) = vault_with_styles();
    fs::write(
        root.path().join("a/b/_note.css"),
        "/* @nb-inherit: none */\nbody { --level: ab; }",
    )
    .unwrap();

    let note = root.resolve("a/b/c/note.md").unwrap();
    let c = resolve(&root, &note, false, &[]);
    assert_eq!(
        c.css_files,
        vec!["a/b/_note.css"],
        "ancestors above the cut must be dropped"
    );
}

#[test]
fn inherit_none_is_recognised_with_flexible_spacing_and_case() {
    let (_td, root) = vault_with_styles();
    for directive in [
        "/* @nb-inherit: none */",
        "/*@nb-inherit:none*/",
        "/* @NB-Inherit:  None */",
        "/* header comment */\n/* @nb-inherit: none */",
    ] {
        fs::write(
            root.path().join("a/_note.css"),
            format!("{directive}\nbody{{}}"),
        )
        .unwrap();
        let note = root.resolve("a/b/c/note.md").unwrap();
        let c = resolve(&root, &note, false, &[]);
        assert!(
            !c.css_files.contains(&"_note.css".to_string()),
            "directive {directive:?} did not stop inheritance: {:?}",
            c.css_files
        );
    }
}

#[test]
fn inherit_none_deep_in_a_file_is_not_a_directive() {
    let (_td, root) = vault_with_styles();
    let mut body = "body{}\n".repeat(20);
    body.push_str("/* @nb-inherit: none */\n");
    fs::write(root.path().join("a/_note.css"), body).unwrap();
    let note = root.resolve("a/b/c/note.md").unwrap();
    assert!(
        resolve(&root, &note, false, &[])
            .css_files
            .contains(&"_note.css".to_string()),
        "the directive must only count near the top of the file"
    );
}

#[test]
fn opting_out_disables_styling_entirely() {
    let (_td, root) = vault_with_styles();
    let note = root.resolve("a/b/c/note.md").unwrap();
    let c = resolve(&root, &note, true, &[]);
    assert!(c.opted_out);
    assert!(c.is_empty());
    assert_eq!(
        c.style_href(),
        None,
        "an opted-out note must link no stylesheet"
    );
}

#[test]
fn the_hash_changes_when_any_contributing_file_changes() {
    let (_td, root) = vault_with_styles();
    let note = root.resolve("a/b/c/note.md").unwrap();
    let h1 = resolve(&root, &note, false, &[]).hash;

    // Same inputs, same hash.
    assert_eq!(resolve(&root, &note, false, &[]).hash, h1);

    // Editing an ancestor stylesheet changes it.
    fs::write(root.path().join("a/_note.css"), "body { --level: a2; }").unwrap();
    let h2 = resolve(&root, &note, false, &[]).hash;
    assert_ne!(
        h1, h2,
        "editing an ancestor _note.css must invalidate the cache key"
    );

    // So does the note's class set, because it changes the Tailwind output.
    let h3 = resolve(&root, &note, false, &["text-xl".into()]).hash;
    assert_ne!(h2, h3, "a new utility class must invalidate the cache key");

    // And the hash is a safe cache-key/URL shape.
    assert!(
        h3.chars().all(|c| c.is_ascii_hexdigit()),
        "hash must be plain hex: {h3}"
    );
}

#[test]
fn style_href_is_none_when_there_is_nothing_to_serve() {
    let td = TempDir::new().unwrap();
    fs::write(td.path().join("note.md"), "# x").unwrap();
    let root = VaultRoot::open(td.path()).unwrap();
    let note = root.resolve("note.md").unwrap();
    let c = resolve(&root, &note, false, &[]);
    assert!(c.is_empty());
    assert_eq!(c.style_href(), None);
}

#[test]
fn invalidation_covers_a_folder_and_its_descendants_only() {
    assert!(
        invalidates("", "anything/at/all"),
        "root styles affect every note"
    );
    assert!(invalidates("a", "a"));
    assert!(invalidates("a", "a/b/c"));
    assert!(
        !invalidates("a", "ab"),
        "prefix match must respect folder boundaries"
    );
    assert!(!invalidates("a/b", "a"));
    assert!(!invalidates("Other", "a/b"));
}

// ------------------------------------------------------------ diagnostics ---

#[test]
fn valid_css_produces_no_diagnostics() {
    assert!(check(
        "_note.css",
        ".a { color: red; }\n@media (width > 40rem) { .b { gap: 1rem } }"
    )
    .is_empty());
}

#[test]
fn invalid_css_is_reported_with_a_location_but_never_blocks() {
    let d = check("_note.css", ".a { color: red; \n\n @@@ bad");
    assert!(!d.is_empty(), "malformed CSS must produce a diagnostic");
    assert_eq!(d[0].severity, Severity::Error);
    assert_eq!(d[0].file, "_note.css");
}

#[test]
fn plugin_and_config_directives_are_refused_with_an_explanation() {
    let d = check(
        "_note.tailwind.css",
        "@import 'tailwindcss';\n@plugin \"./evil.js\";\n",
    );
    let plugin = d
        .iter()
        .find(|x| x.message.contains("@plugin"))
        .expect("no @plugin diagnostic");
    assert_eq!(plugin.severity, Severity::Error);
    assert_eq!(plugin.line, Some(2));
    assert!(
        plugin.message.contains("JavaScript"),
        "the message must explain why: {}",
        plugin.message
    );

    let d = check("_note.tailwind.css", "@config \"./tailwind.config.js\";");
    assert!(d.iter().any(|x| x.message.contains("@config")));
}

// ------------------------------------------------------------------ cache ---

#[test]
fn cache_round_trips_and_rejects_hostile_keys() {
    let td = TempDir::new().unwrap();
    let cache = StyleCache::new(td.path()).unwrap();

    cache.put("abc123def456", ".a{}").unwrap();
    assert_eq!(cache.get("abc123def456").as_deref(), Some(".a{}"));
    assert!(cache.contains("abc123def456"));

    // Keys arrive from URLs, so anything that is not plain hex is refused
    // before it can touch the filesystem.
    for hostile in [
        "../../etc/passwd",
        "a/b",
        "..",
        "",
        "abc;rm -rf",
        "abc.css",
        "zzz",
    ] {
        assert!(
            cache.get(hostile).is_none(),
            "read accepted hostile key {hostile:?}"
        );
        assert!(
            cache.put(hostile, "x").is_err(),
            "write accepted hostile key {hostile:?}"
        );
    }

    cache.clear();
    assert!(!cache.contains("abc123def456"));
}

// -------------------------------------------------------------- isolation ---

#[test]
fn a_hostile_stylesheet_is_only_ever_referenced_from_the_preview_document() {
    // This is the isolation contract in code: the cascade produces a URL under
    // the preview origin's own `/__nb/style/` path and nothing else. The
    // application webview never resolves or loads it, and the iframe is a
    // separate browsing context, so these rules cannot reach the NoteBrowse UI.
    let (_td, root) = vault_with_styles();
    fs::write(
        root.path().join("a/b/_note.css"),
        "html, body, * { display: none !important; }\n\
         :root { --nb-bg: red !important; }\n\
         .nb-sidebar, .nb-titlebar { visibility: hidden !important; }",
    )
    .unwrap();

    let note = root.resolve("a/b/c/note.md").unwrap();
    let c: StyleCascade = resolve(&root, &note, false, &[]);
    let href = c
        .style_href()
        .expect("hostile stylesheet still participates in the cascade");

    assert!(
        href.starts_with("/__nb/style/"),
        "href must stay under the preview namespace: {href}"
    );
    assert!(href.ends_with(".css"));
    assert!(
        !href.contains(".."),
        "href must not be able to traverse: {href}"
    );
    // The stylesheet text is served verbatim — it is the *scope* that contains
    // it, not filtering. Confirm we are not tempted to sanitise and thereby
    // create a false sense of safety.
    let css = concatenate_css(&root, &c);
    assert!(css.contains("display: none !important"));
}
