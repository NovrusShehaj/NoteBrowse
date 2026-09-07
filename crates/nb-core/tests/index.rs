//! NB-040..043 — index schema, extraction, incremental correctness, queries.

use nb_core::index::db::{Index, SearchFilters};
use nb_core::index::indexer::{apply_changes, full_scan, IndexProgress};
use nb_core::index::{extract, fuzzy};
use nb_core::vault::ignore::{EntryKind, IgnoreSet};
use nb_core::vault::watcher::VaultChange;
use nb_core::vault::VaultRoot;
use std::fs;
use tempfile::TempDir;

/// Returns (vault dir, cache dir, root). They are separate directories.
fn build_vault() -> (TempDir, TempDir, VaultRoot) {
    let td = TempDir::new().unwrap();
    let p = td.path();
    fs::create_dir_all(p.join("Notes")).unwrap();
    fs::create_dir_all(p.join("Web")).unwrap();
    fs::write(
        p.join("Notes/Plan.md"),
        "---\ntitle: The Big Plan\ntags: [project, active]\naliases: [Roadmap]\n---\n\n\
         # The Big Plan\n\nWe will ship [[Ideas]] and read [notes](./Ideas.md).\n\n\
         ## Next Steps\n\nSomething about #urgent widgets.\n",
    )
    .unwrap();
    fs::write(
        p.join("Notes/Ideas.md"),
        "# Ideas\n\nBack to [[Plan]] and [[Plan#Next Steps]].\n\nWidgets and sprockets. #urgent\n",
    )
    .unwrap();
    fs::write(
        p.join("Web/page.html"),
        "<html><head><title>A Web Page</title><meta name=\"tags\" content=\"web\"></head>\
         <body><h1>Hello Web</h1><p>Sprockets in HTML.</p>\
         <a href=\"../Notes/Plan.md\">plan</a>\
         <script>var hidden='not indexed';</script></body></html>",
    )
    .unwrap();
    fs::write(p.join("Notes/_note.css"), ".a{}").unwrap();
    fs::write(p.join("logo.png"), [0x89u8, 0x50]).unwrap();
    let root = VaultRoot::open(p).unwrap();
    (td, TempDir::new().unwrap(), root)
}

/// The index lives in the app cache directory, never inside the vault: an
/// index stored in the vault would index itself, and would pollute the user's
/// git history.
fn open_index(cache: &TempDir) -> Index {
    let (idx, rebuilt) = Index::open(cache.path().join("index.sqlite")).unwrap();
    assert!(
        rebuilt,
        "a fresh database always reports that a scan is needed"
    );
    idx
}

fn scan(idx: &mut Index, root: &VaultRoot) {
    full_scan(idx, root, &IgnoreSet::empty(), |_| {}).unwrap();
}

// ------------------------------------------------------------- extraction ---

#[test]
fn markdown_extraction_captures_title_tags_links_and_headings() {
    let src = "---\ntitle: T\ntags: [a]\naliases: [Alt]\n---\n\n# Heading\n\n\
               [[Wiki]] and [md](./x.md) and ![img](p.png)\n\n## Sub\n\n#bodytag\n";
    let ex = extract::extract(EntryKind::Markdown, "Notes/n.md", src);
    assert_eq!(ex.title, "T");
    assert!(ex.tags.contains(&"a".into()) && ex.tags.contains(&"bodytag".into()));
    assert_eq!(ex.aliases, vec!["Alt"]);
    assert_eq!(ex.headings.len(), 2);
    assert_eq!(ex.headings[0], (1, "Heading".into(), "heading".into(), 7));
    let targets: Vec<&str> = ex.links.iter().map(|l| l.target.as_str()).collect();
    assert!(targets.contains(&"Wiki"));
    assert!(targets.contains(&"./x.md"));
    assert!(targets.contains(&"p.png"));
}

#[test]
fn markdown_extraction_falls_back_to_the_h1_then_the_filename() {
    assert_eq!(
        extract::extract(EntryKind::Markdown, "a/Title Here.md", "# From H1\n").title,
        "From H1"
    );
    assert_eq!(
        extract::extract(EntryKind::Markdown, "a/Title Here.md", "no heading\n").title,
        "Title Here"
    );
}

#[test]
fn setext_headings_are_recognised() {
    let ex = extract::extract(EntryKind::Markdown, "n.md", "Title\n=====\n\nSub\n---\n");
    assert_eq!(ex.headings.len(), 2);
    assert_eq!(ex.headings[0].0, 1);
    assert_eq!(ex.headings[1].0, 2);
}

#[test]
fn html_extraction_ignores_script_and_style_bodies() {
    let ex = extract::extract(
        EntryKind::Html,
        "p.html",
        "<title>T</title><h2>H</h2><p>visible</p><script>secret()</script><style>.a{}</style>",
    );
    assert_eq!(ex.title, "T");
    assert!(ex.body.contains("visible"));
    assert!(
        !ex.body.contains("secret()"),
        "script body indexed: {}",
        ex.body
    );
    assert_eq!(ex.headings[0].0, 2);
}

// ------------------------------------------------------------------ scan ---

#[test]
fn full_scan_indexes_every_visible_file() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    let summary = full_scan(&mut idx, &root, &IgnoreSet::empty(), |_| {}).unwrap();
    assert_eq!(summary.indexed, 5, "3 notes + 1 style + 1 asset");
    assert_eq!(summary.errors, 0);

    let stats = idx.stats().unwrap();
    assert_eq!(stats.files, 5);
    assert_eq!(stats.notes, 3);
    assert!(stats.links >= 4);
}

#[test]
fn a_second_scan_skips_unchanged_files() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    scan(&mut idx, &root);
    let again = full_scan(&mut idx, &root, &IgnoreSet::empty(), |_| {}).unwrap();
    assert_eq!(again.indexed, 0, "nothing changed, nothing re-indexed");
    assert_eq!(again.skipped_unchanged, 5);
}

#[test]
fn progress_is_reported_and_ends_complete() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    let mut events: Vec<IndexProgress> = Vec::new();
    full_scan(&mut idx, &root, &IgnoreSet::empty(), |p| events.push(p)).unwrap();
    assert!(!events.is_empty());
    let last = events.last().unwrap();
    assert!(last.complete);
    assert_eq!(last.done, last.total);
}

// ------------------------------------------------------------- resolution ---

#[test]
fn wikilinks_and_relative_links_resolve_to_real_files() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    scan(&mut idx, &root);

    let out = idx.outgoing_links("Notes/Plan.md").unwrap();
    let resolved: Vec<_> = out.iter().filter_map(|l| l.target_file.clone()).collect();
    assert!(
        resolved.contains(&"Notes/Ideas.md".to_string()),
        "links: {out:?}"
    );

    // The HTML note's relative link resolves too.
    let out = idx.outgoing_links("Web/page.html").unwrap();
    assert!(
        out.iter()
            .any(|l| l.target_file.as_deref() == Some("Notes/Plan.md")),
        "{out:?}"
    );
}

#[test]
fn backlinks_are_symmetric_with_outgoing_links() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    scan(&mut idx, &root);

    let back = idx.backlinks("Notes/Plan.md").unwrap();
    let sources: Vec<&str> = back.iter().map(|b| b.from_path.as_str()).collect();
    assert!(sources.contains(&"Notes/Ideas.md"));
    assert!(sources.contains(&"Web/page.html"));
    // A note never backlinks itself.
    assert!(!sources.contains(&"Notes/Plan.md"));
}

#[test]
fn unresolved_links_are_listed_and_resolve_when_the_target_appears() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    fs::write(
        root.path().join("Notes/Ideas.md"),
        "# Ideas\n\nSee [[Future Note]].\n",
    )
    .unwrap();
    scan(&mut idx, &root);

    let unresolved = idx.unresolved_links(50).unwrap();
    assert!(
        unresolved.iter().any(|(_, t, _)| t == "Future Note"),
        "{unresolved:?}"
    );

    // Create the target; the link must resolve after reindexing.
    fs::write(root.path().join("Notes/Future Note.md"), "# Future Note\n").unwrap();
    apply_changes(
        &mut idx,
        &root,
        &IgnoreSet::empty(),
        &[VaultChange::Created {
            path: "Notes/Future Note.md".into(),
            is_dir: false,
        }],
    )
    .unwrap();

    let out = idx.outgoing_links("Notes/Ideas.md").unwrap();
    assert!(
        out.iter()
            .any(|l| l.target_file.as_deref() == Some("Notes/Future Note.md")),
        "creating the target must resolve the link: {out:?}"
    );
}

#[test]
fn resolve_note_prefers_exact_path_then_basename_then_alias() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    scan(&mut idx, &root);

    assert_eq!(
        idx.resolve_note("Notes/Plan.md", "").unwrap().0,
        "Notes/Plan.md"
    );
    assert_eq!(
        idx.resolve_note("Plan", "Notes").unwrap().0,
        "Notes/Plan.md"
    );
    assert_eq!(
        idx.resolve_note("Roadmap", "").unwrap().0,
        "Notes/Plan.md",
        "alias lookup"
    );
    assert!(idx.resolve_note("Nothing At All", "").is_none());
}

// ------------------------------------------------------------ incremental ---

/// The property that keeps search trustworthy: whatever sequence of file
/// operations happens, the incrementally maintained index must equal a fresh
/// full scan of the same tree.
#[test]
fn incremental_updates_converge_on_the_full_scan_result() {
    let (_vault, td, root) = build_vault();
    let mut incremental = open_index(&td);
    scan(&mut incremental, &root);

    let ops: Vec<(&str, &str)> = vec![
        ("write", "Notes/New One.md"),
        ("write", "Notes/Plan.md"),
        ("delete", "Notes/Ideas.md"),
        ("write", "Web/second.html"),
        ("rename", "Notes/New One.md"),
        ("delete", "Web/second.html"),
        ("write", "Notes/Third.md"),
    ];

    for (op, path) in ops {
        match op {
            "write" => {
                fs::write(
                    root.path().join(path),
                    format!("# {path}\n\nLinking to [[Plan]].\n#gen\n"),
                )
                .unwrap();
                apply_changes(
                    &mut incremental,
                    &root,
                    &IgnoreSet::empty(),
                    &[VaultChange::Modified { path: path.into() }],
                )
                .unwrap();
            }
            "delete" => {
                fs::remove_file(root.path().join(path)).unwrap();
                apply_changes(
                    &mut incremental,
                    &root,
                    &IgnoreSet::empty(),
                    &[VaultChange::Removed { path: path.into() }],
                )
                .unwrap();
            }
            "rename" => {
                let to = "Notes/Renamed.md";
                fs::rename(root.path().join(path), root.path().join(to)).unwrap();
                apply_changes(
                    &mut incremental,
                    &root,
                    &IgnoreSet::empty(),
                    &[VaultChange::Renamed {
                        from: path.into(),
                        to: to.into(),
                    }],
                )
                .unwrap();
            }
            _ => unreachable!(),
        }
    }

    let fresh_dir = TempDir::new().unwrap();
    let (mut fresh, _) = Index::open(fresh_dir.path().join("index.sqlite")).unwrap();
    scan(&mut fresh, &root);

    let a = incremental.all_files().unwrap();
    let b = fresh.all_files().unwrap();
    assert_eq!(
        a.iter().map(|f| &f.path).collect::<Vec<_>>(),
        b.iter().map(|f| &f.path).collect::<Vec<_>>(),
        "file set diverged"
    );
    assert_eq!(
        incremental.stats().unwrap(),
        fresh.stats().unwrap(),
        "stats diverged"
    );

    for f in &b {
        assert_eq!(
            incremental.backlinks(&f.path).unwrap(),
            fresh.backlinks(&f.path).unwrap(),
            "backlinks diverged for {}",
            f.path
        );
        assert_eq!(
            incremental.outgoing_links(&f.path).unwrap(),
            fresh.outgoing_links(&f.path).unwrap(),
            "outgoing links diverged for {}",
            f.path
        );
    }
}

#[test]
fn deleting_a_folder_removes_everything_under_it() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    scan(&mut idx, &root);
    assert!(idx
        .all_files()
        .unwrap()
        .iter()
        .any(|f| f.path.starts_with("Notes/")));

    fs::remove_dir_all(root.path().join("Notes")).unwrap();
    apply_changes(
        &mut idx,
        &root,
        &IgnoreSet::empty(),
        &[VaultChange::Removed {
            path: "Notes".into(),
        }],
    )
    .unwrap();
    assert!(
        !idx.all_files()
            .unwrap()
            .iter()
            .any(|f| f.path.starts_with("Notes/")),
        "children of a removed folder were left behind"
    );
}

// ---------------------------------------------------------------- queries ---

#[test]
fn full_text_search_ranks_and_highlights() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    scan(&mut idx, &root);

    let hits = idx.search("sprockets", 10).unwrap();
    assert!(
        !hits.is_empty(),
        "no hits for a word that appears in two notes"
    );
    assert!(hits.iter().any(|h| h.path == "Notes/Ideas.md"));
    assert!(
        hits.iter().any(|h| h.snippet.contains("<mark>")),
        "no highlight: {hits:?}"
    );

    // Script bodies were never indexed, so they are unfindable.
    assert!(idx.search("not indexed", 10).unwrap().is_empty());
}

#[test]
fn search_filters_narrow_results() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    scan(&mut idx, &root);

    let hits = idx.search("widgets tag:urgent", 10).unwrap();
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|h| h.path.starts_with("Notes/")));

    let hits = idx.search("ext:html", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, "Web/page.html");

    let hits = idx.search("path:Web", 10).unwrap();
    assert!(hits.iter().all(|h| h.path.to_lowercase().contains("web")));
}

#[test]
fn search_filter_parsing() {
    let f = SearchFilters::parse("hello tag:#Work path:notes ext:.md world");
    assert_eq!(f.terms, "hello world");
    assert_eq!(f.tags, vec!["work"]);
    assert_eq!(f.paths, vec!["notes"]);
    assert_eq!(f.exts, vec!["md"]);
}

#[test]
fn fts_special_characters_cannot_break_the_query() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    scan(&mut idx, &root);
    // None of these may error; user input is quoted, not interpolated as syntax.
    for q in [
        "\"",
        "a OR b",
        "NEAR(a b)",
        "*",
        "^",
        "a AND",
        "(((",
        "col:x",
        "\"\"\"",
    ] {
        let r = idx.search(q, 10);
        assert!(r.is_ok(), "query {q:?} produced an error: {:?}", r.err());
    }
}

#[test]
fn quick_open_finds_notes_by_fuzzy_path() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    scan(&mut idx, &root);

    let hits = idx.quick_open("plan", 10).unwrap();
    assert_eq!(hits[0].path, "Notes/Plan.md", "{hits:?}");
    assert!(
        !hits[0].positions.is_empty(),
        "positions are needed for highlighting"
    );

    let hits = idx.quick_open("wpage", 10).unwrap();
    assert_eq!(
        hits[0].path, "Web/page.html",
        "cross-segment fuzzy match: {hits:?}"
    );

    assert!(idx.quick_open("zzzzqqq", 10).unwrap().is_empty());
}

#[test]
fn fuzzy_prefers_filename_matches_and_word_boundaries() {
    let name = fuzzy::match_score("btn", "src/components/Button.tsx").unwrap();
    let deep = fuzzy::match_score("btn", "b/t/n/other.md").unwrap();
    assert!(
        name.score > deep.score,
        "filename match should win: {name:?} vs {deep:?}"
    );

    assert!(fuzzy::match_score("xyz", "abc").is_none());
    assert_eq!(fuzzy::match_score("", "anything").unwrap().score, 0);

    let exact = fuzzy::match_score("plan", "Plan.md").unwrap();
    let scattered = fuzzy::match_score("plan", "Prepare Later Any Notes.md").unwrap();
    assert!(exact.score > scattered.score);
}

#[test]
fn tags_are_aggregated_with_counts() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    scan(&mut idx, &root);

    let tags = idx.tags().unwrap();
    let urgent = tags
        .iter()
        .find(|(t, _)| t.eq_ignore_ascii_case("urgent"))
        .unwrap();
    assert_eq!(urgent.1, 2, "both notes carry #urgent");

    let files = idx.files_with_tag("urgent").unwrap();
    assert_eq!(files.len(), 2);
}

#[test]
fn headings_are_queryable_for_the_outline_and_link_fragments() {
    let (_vault, td, root) = build_vault();
    let mut idx = open_index(&td);
    scan(&mut idx, &root);
    let h = idx.headings("Notes/Plan.md").unwrap();
    assert!(
        h.iter()
            .any(|(l, t, a, _)| *l == 2 && t == "Next Steps" && a == "next-steps"),
        "{h:?}"
    );
}

// -------------------------------------------------------------- integrity ---

#[test]
fn a_corrupt_database_is_rebuilt_rather_than_repaired() {
    let td = TempDir::new().unwrap();
    let db = td.path().join("index.sqlite");
    fs::write(&db, b"this is not a database, it is a cat picture").unwrap();

    let (idx, rebuilt) = Index::open(&db).unwrap();
    assert!(
        rebuilt,
        "a corrupt database must report that a rescan is needed"
    );
    assert_eq!(idx.stats().unwrap().files, 0);
}

#[test]
fn an_old_schema_version_triggers_a_rebuild() {
    let td = TempDir::new().unwrap();
    let db = td.path().join("index.sqlite");
    {
        let (mut idx, _) = Index::open(&db).unwrap();
        idx.reset().unwrap();
    }
    // Simulate an index written by an older NoteBrowse.
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute(
        "UPDATE meta SET value = '0' WHERE key = 'schema_version'",
        [],
    )
    .unwrap();
    drop(conn);

    let (_idx, rebuilt) = Index::open(&db).unwrap();
    assert!(rebuilt);
}

#[test]
fn read_only_open_refuses_a_missing_or_mismatched_index() {
    let td = TempDir::new().unwrap();
    assert!(Index::open_read_only(td.path().join("nope.sqlite")).is_none());

    let db = td.path().join("index.sqlite");
    let (_i, _) = Index::open(&db).unwrap();
    assert!(
        Index::open_read_only(&db).is_some(),
        "a current index opens read-only"
    );
}
