//! NB-012/013 — listing, ignore rules, watcher behaviour, snapshots, and file
//! operations against real temporary vaults.

use nb_core::vault::ignore::{EntryKind, IgnoreConfig, IgnoreSet};
use nb_core::vault::io::{write_atomic, write_atomic_journaled, WriteGuard, WriteJournal};
use nb_core::vault::ops::{
    create_folder, create_note, move_to_trash, rename, OpError, TrashOutcome,
};
use nb_core::vault::snapshots::{SnapshotConfig, SnapshotStore};
use nb_core::vault::tree::{list_dir, natural_cmp, walk_files};
use nb_core::vault::watcher::{VaultChange, VaultWatcher};
use nb_core::vault::VaultRoot;
use std::fs;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;

fn sample_vault() -> (TempDir, VaultRoot) {
    let td = TempDir::new().unwrap();
    let p = td.path();
    fs::create_dir_all(p.join("Notes")).unwrap();
    fs::create_dir_all(p.join("Web Notes")).unwrap();
    fs::create_dir_all(p.join("node_modules/pkg")).unwrap();
    fs::create_dir_all(p.join(".git/objects")).unwrap();
    fs::write(p.join("Notes/Alpha.md"), "# Alpha").unwrap();
    fs::write(p.join("Notes/Beta 10.md"), "# Beta 10").unwrap();
    fs::write(p.join("Notes/Beta 2.md"), "# Beta 2").unwrap();
    fs::write(p.join("Web Notes/page.html"), "<h1>hi</h1>").unwrap();
    fs::write(p.join("Web Notes/_note.css"), ".x{}").unwrap();
    fs::write(p.join("logo.png"), [0x89, 0x50]).unwrap();
    fs::write(p.join("node_modules/pkg/index.js"), "x").unwrap();
    fs::write(p.join(".git/objects/blob"), "x").unwrap();
    fs::write(p.join(".DS_Store"), "x").unwrap();
    let root = VaultRoot::open(p).unwrap();
    (td, root)
}

#[test]
fn listing_hides_builtin_ignores_and_sorts_naturally() {
    let (_td, root) = sample_vault();
    let ign = IgnoreSet::empty();

    let top = list_dir(&root, "", &ign, false).unwrap();
    let names: Vec<_> = top.entries.iter().map(|e| e.name.as_str()).collect();
    // Directories first, then files; `.git`, `node_modules`, `.DS_Store` gone.
    assert_eq!(names, vec!["Notes", "Web Notes", "logo.png"]);

    let notes = list_dir(&root, "Notes", &ign, false).unwrap();
    let names: Vec<_> = notes.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["Alpha.md", "Beta 2.md", "Beta 10.md"],
        "numeric-aware ordering"
    );
}

#[test]
fn classifies_entry_kinds() {
    let (_td, root) = sample_vault();
    let ign = IgnoreSet::empty();
    let web = list_dir(&root, "Web Notes", &ign, false).unwrap();
    let kinds: Vec<_> = web
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.kind))
        .collect();
    assert!(kinds.contains(&("_note.css", EntryKind::StyleFile)));
    assert!(kinds.contains(&("page.html", EntryKind::Html)));

    assert_eq!(EntryKind::of_file("a.md"), EntryKind::Markdown);
    assert_eq!(EntryKind::of_file("a.HTM"), EntryKind::Html);
    assert_eq!(
        EntryKind::of_file("_note.tailwind.css"),
        EntryKind::StyleFile
    );
    assert_eq!(EntryKind::of_file("theme.css"), EntryKind::Text);
    assert_eq!(EntryKind::of_file("photo.jpg"), EntryKind::Asset);
    assert!(EntryKind::Markdown.is_note());
    assert!(!EntryKind::StyleFile.is_note());
}

#[test]
fn user_globs_extend_the_ignore_set_and_bad_globs_are_reported() {
    let (_td, root) = sample_vault();
    let ign = IgnoreSet::new(&IgnoreConfig {
        patterns: vec!["Notes/Beta*".into(), "**/*.png".into(), "[".into()],
        show_ignored: false,
    });
    assert_eq!(
        ign.invalid_patterns().len(),
        1,
        "invalid glob is reported, not silently dropped"
    );

    let notes = list_dir(&root, "Notes", &ign, false).unwrap();
    assert_eq!(notes.entries.len(), 1);
    assert_eq!(notes.entries[0].name, "Alpha.md");

    let top = list_dir(&root, "", &ign, false).unwrap();
    assert!(!top.entries.iter().any(|e| e.name == "logo.png"));

    // show_ignored surfaces them again, flagged.
    let top = list_dir(&root, "", &ign, true).unwrap();
    let png = top.entries.iter().find(|e| e.name == "logo.png").unwrap();
    assert!(png.ignored);
}

#[test]
fn ignoring_a_directory_ignores_everything_under_it() {
    let ign = IgnoreSet::empty();
    assert!(ign.is_ignored("node_modules/pkg/index.js"));
    assert!(ign.is_ignored(".git/objects/blob"));
    assert!(!ign.is_ignored("Notes/Alpha.md"));
    assert!(!ign.is_ignored(""));
}

#[test]
fn walk_files_visits_only_visible_files() {
    let (_td, root) = sample_vault();
    let ign = IgnoreSet::empty();
    let mut seen = Vec::new();
    walk_files(&root, &ign, |rel, _| seen.push(rel.to_string()));
    seen.sort();
    assert_eq!(
        seen,
        vec![
            "Notes/Alpha.md",
            "Notes/Beta 10.md",
            "Notes/Beta 2.md",
            "Web Notes/_note.css",
            "Web Notes/page.html",
            "logo.png",
        ]
    );
}

#[test]
fn natural_ordering_handles_numbers_and_case() {
    use std::cmp::Ordering;
    assert_eq!(natural_cmp("Note 2", "Note 10"), Ordering::Less);
    assert_eq!(natural_cmp("Note 10", "Note 2"), Ordering::Greater);
    assert_eq!(natural_cmp("a", "b"), Ordering::Less);
    // Case-insensitive primary ordering: raw byte order would put "Banana" first.
    assert_eq!(natural_cmp("apple", "Banana"), Ordering::Less);
    assert_eq!(natural_cmp("Banana", "apple"), Ordering::Greater);
    // Strings differing only by case get a stable, antisymmetric tiebreak so
    // sorting is deterministic rather than order-dependent.
    assert_ne!(natural_cmp("note", "Note"), Ordering::Equal);
    assert_eq!(
        natural_cmp("note", "Note").reverse(),
        natural_cmp("Note", "note")
    );
    assert_eq!(natural_cmp("same", "same"), Ordering::Equal);
}

#[test]
fn create_note_dedupes_and_uses_the_right_template() {
    let (_td, root) = sample_vault();
    let a = create_note(&root, "Notes", "Untitled", EntryKind::Markdown).unwrap();
    assert_eq!(a.rel(), "Notes/Untitled.md");
    let b = create_note(&root, "Notes", "Untitled", EntryKind::Markdown).unwrap();
    assert_eq!(b.rel(), "Notes/Untitled 2.md");

    let h = create_note(&root, "", "Page", EntryKind::Html).unwrap();
    let body = fs::read_to_string(h.abs()).unwrap();
    assert!(body.starts_with("<!doctype html>"));
    assert!(body.contains("<title>Page</title>"));
}

#[test]
fn rename_moves_files_and_refuses_collisions_and_self_nesting() {
    let (_td, root) = sample_vault();
    let moved = rename(&root, "Notes/Alpha.md", "Web Notes/Alpha.md").unwrap();
    assert_eq!(moved.rel(), "Web Notes/Alpha.md");
    assert!(!root.resolve("Notes/Alpha.md").unwrap().abs().exists());

    assert!(matches!(
        rename(&root, "Notes/Beta 2.md", "Web Notes/Alpha.md"),
        Err(OpError::AlreadyExists(_))
    ));
    assert!(matches!(
        rename(&root, "Notes", "Notes/Inner"),
        Err(OpError::IntoItself(_))
    ));
    assert!(matches!(rename(&root, "", "x"), Err(OpError::IsVaultRoot)));
    assert!(matches!(
        rename(&root, "nope.md", "x.md"),
        Err(OpError::NotFound(_))
    ));
    // Traversal in either argument is refused by the path gate.
    assert!(rename(&root, "Notes/Beta 2.md", "../escaped.md").is_err());
}

#[test]
fn create_folder_refuses_existing_and_root() {
    let (_td, root) = sample_vault();
    create_folder(&root, "New/Nested").unwrap();
    assert!(root.resolve("New/Nested").unwrap().abs().is_dir());
    assert!(matches!(
        create_folder(&root, "Notes"),
        Err(OpError::AlreadyExists(_))
    ));
    assert!(matches!(
        create_folder(&root, ""),
        Err(OpError::IsVaultRoot)
    ));
}

#[test]
fn deleted_items_go_to_a_trash_and_can_be_restored_from_the_app_trash() {
    let (_td, root) = sample_vault();
    let trash_dir = TempDir::new().unwrap();
    let outcome = move_to_trash(&root, "Notes/Alpha.md", trash_dir.path()).unwrap();
    assert!(!root.resolve("Notes/Alpha.md").unwrap().abs().exists());

    match outcome {
        TrashOutcome::SystemTrash { path } => {
            // The OS accepted it; nothing further to verify portably.
            assert_eq!(path, "Notes/Alpha.md");
        }
        TrashOutcome::AppTrash { token, .. } => {
            let restored =
                nb_core::vault::ops::restore_from_app_trash(&root, trash_dir.path(), &token)
                    .unwrap();
            assert_eq!(restored.rel(), "Notes/Alpha.md");
            assert_eq!(fs::read_to_string(restored.abs()).unwrap(), "# Alpha");
        }
    }
    assert!(matches!(
        move_to_trash(&root, "", trash_dir.path()),
        Err(OpError::IsVaultRoot)
    ));
}

#[test]
fn app_trash_restore_refuses_a_traversing_token() {
    let (_td, root) = sample_vault();
    let trash_dir = TempDir::new().unwrap();
    for bad in ["../../etc", "a/b", "..", "a\0b"] {
        assert!(
            nb_core::vault::ops::restore_from_app_trash(&root, trash_dir.path(), bad).is_err(),
            "token {bad:?} must be refused"
        );
    }
}

#[test]
fn snapshots_capture_restore_and_prune() {
    let (_td, root) = sample_vault();
    let store_dir = TempDir::new().unwrap();
    let store = SnapshotStore::new(
        store_dir.path(),
        SnapshotConfig {
            keep_per_file: 3,
            retention_days: 7,
            max_total_bytes: 1024 * 1024,
        },
    )
    .unwrap();

    let vp = root.resolve("Notes/Alpha.md").unwrap();
    let first = store.capture(&vp, Some("cs-1")).unwrap();
    assert_eq!(first.change_set_id.as_deref(), Some("cs-1"));
    assert_eq!(
        store.read("Notes/Alpha.md", &first.id).unwrap().unwrap(),
        b"# Alpha"
    );

    for i in 0..5 {
        write_atomic(&vp, format!("v{i}").as_bytes(), &WriteGuard::Force).unwrap();
        store.capture(&vp, None).unwrap();
    }
    assert_eq!(
        store.list("Notes/Alpha.md").len(),
        3,
        "keep_per_file is enforced"
    );

    // A snapshot of a file that does not exist records absence, so undoing a
    // create can delete the file again.
    let missing = root.resolve("Notes/DoesNotExist.md").unwrap();
    let snap = store.capture(&missing, None).unwrap();
    assert!(store
        .read("Notes/DoesNotExist.md", &snap.id)
        .unwrap()
        .is_none());
}

fn wait_for(
    rx: &mpsc::Receiver<Vec<VaultChange>>,
    mut pred: impl FnMut(&VaultChange) -> bool,
) -> Option<VaultChange> {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        if let Ok(batch) = rx.recv_timeout(Duration::from_millis(500)) {
            if let Some(c) = batch.into_iter().find(&mut pred) {
                return Some(c);
            }
        }
    }
    None
}

/// FSEvents (and some CI sandboxes) can miss the first events after `watch()`.
/// A warmup write plus a retry makes the assertions about *later* events real.
fn settle_watcher(root: &std::path::Path, rx: &mpsc::Receiver<Vec<VaultChange>>) {
    std::thread::sleep(Duration::from_millis(800));
    let warmup = root.join("Notes/NbWatchWarmup.md");
    let _ = fs::write(&warmup, "warmup");
    let _ = wait_for(rx, |c| c.paths().contains(&"Notes/NbWatchWarmup.md"));
    let _ = fs::remove_file(&warmup);
    std::thread::sleep(Duration::from_millis(250));
    while rx.try_recv().is_ok() {}
}

#[test]
fn watcher_reports_external_changes_and_ignores_our_own_writes() {
    let (_td, root) = sample_vault();
    let journal = Arc::new(WriteJournal::new());
    let (tx, rx) = mpsc::channel();
    let _w = VaultWatcher::start(
        VaultRoot::open(root.path()).unwrap(),
        Arc::new(IgnoreSet::empty()),
        Arc::clone(&journal),
        move |batch| {
            let _ = tx.send(batch);
        },
    )
    .unwrap();
    settle_watcher(root.path(), &rx);

    // 1. An external tool creates a file: we must hear about it.
    let external = root.path().join("Notes/External.md");
    let mut seen = None;
    for attempt in 0..3 {
        fs::write(&external, format!("from vim {attempt}")).unwrap();
        seen = wait_for(&rx, |c| {
            matches!(c, VaultChange::Created { path, .. } | VaultChange::Modified { path }
                if path == "Notes/External.md")
        });
        if seen.is_some() {
            break;
        }
    }
    assert!(seen.is_some(), "external create must be reported");

    // 2. Ignored paths stay silent.
    fs::write(root.path().join("node_modules/pkg/new.js"), "x").unwrap();
    fs::write(root.path().join(".DS_Store"), "y").unwrap();
    std::thread::sleep(Duration::from_millis(600));
    while let Ok(batch) = rx.try_recv() {
        for c in batch {
            for p in c.paths() {
                assert!(
                    !p.starts_with("node_modules") && !p.ends_with(".DS_Store"),
                    "ignored path leaked through the watcher: {p}"
                );
            }
        }
    }

    // 3. Our own write is recorded in the journal and must not echo back.
    let vp = root.resolve("Notes/Beta 2.md").unwrap();
    write_atomic_journaled(
        &vp,
        b"saved by NoteBrowse",
        &WriteGuard::Force,
        Some(&journal),
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(900));
    while let Ok(batch) = rx.try_recv() {
        for c in batch {
            for p in c.paths() {
                assert_ne!(p, "Notes/Beta 2.md", "our own save echoed back to the UI");
            }
        }
    }
}

#[test]
fn watcher_reports_deletions_and_renames() {
    let (_td, root) = sample_vault();
    let (tx, rx) = mpsc::channel();
    let _w = VaultWatcher::start(
        VaultRoot::open(root.path()).unwrap(),
        Arc::new(IgnoreSet::empty()),
        Arc::new(WriteJournal::new()),
        move |batch| {
            let _ = tx.send(batch);
        },
    )
    .unwrap();
    settle_watcher(root.path(), &rx);

    let mut seen = None;
    for _ in 0..3 {
        let from = root.path().join("Notes/Alpha.md");
        let to = root.path().join("Notes/Renamed.md");
        if from.exists() {
            fs::rename(&from, &to).unwrap();
        } else if to.exists() {
            fs::rename(&to, &from).unwrap();
            fs::rename(&from, &to).unwrap();
        }
        seen = wait_for(&rx, |c| match c {
            VaultChange::Renamed { to, .. } => to == "Notes/Renamed.md",
            VaultChange::Created { path, .. } => path == "Notes/Renamed.md",
            _ => false,
        });
        if seen.is_some() {
            break;
        }
    }
    assert!(
        seen.is_some(),
        "rename must surface as a rename or a create of the new name"
    );

    fs::remove_file(root.path().join("Notes/Beta 2.md")).unwrap();
    let seen = wait_for(
        &rx,
        |c| matches!(c, VaultChange::Removed { path } if path == "Notes/Beta 2.md"),
    );
    assert!(seen.is_some(), "deletion must be reported");
}
