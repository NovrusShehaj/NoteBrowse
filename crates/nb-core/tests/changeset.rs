//! Change sets are where model output becomes bytes on disk. The tests below
//! are mostly about the two ways that can go wrong: writing something the user
//! did not agree to, and leaving the vault half-changed.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use nb_core::changeset::{
    apply, undo, ApplyContext, ChangeError, ChangeOp, ChangeSet, Edit, Hunk, MAX_OPS,
};
use nb_core::vault::io::{hash_bytes, VaultWriteLock, WriteJournal};
use nb_core::vault::path::VaultRoot;
use nb_core::vault::snapshots::{SnapshotConfig, SnapshotStore};
use nb_core::vault::FileVersion;

struct Fixture {
    _vault_dir: tempfile::TempDir,
    _cache_dir: tempfile::TempDir,
    root: VaultRoot,
    snapshots: SnapshotStore,
    journal: WriteJournal,
    lock: VaultWriteLock,
}

impl Fixture {
    fn new() -> Self {
        let vault_dir = tempfile::tempdir().unwrap();
        let cache_dir = tempfile::tempdir().unwrap();
        let root = VaultRoot::open(vault_dir.path()).unwrap();
        let snapshots =
            SnapshotStore::new(cache_dir.path().join("history"), SnapshotConfig::default())
                .unwrap();
        Self {
            _vault_dir: vault_dir,
            _cache_dir: cache_dir,
            root,
            snapshots,
            journal: WriteJournal::new(),
            lock: VaultWriteLock::new(),
        }
    }

    fn ctx(&self) -> ApplyContext<'_> {
        ApplyContext {
            root: &self.root,
            snapshots: &self.snapshots,
            journal: Some(&self.journal),
            lock: &self.lock,
        }
    }

    fn write(&self, rel: &str, content: &str) {
        let p = self.root.path().join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.root.path().join(rel)).unwrap()
    }

    fn exists(&self, rel: &str) -> bool {
        self.root.path().join(rel).exists()
    }

    fn version(&self, rel: &str) -> FileVersion {
        nb_core::vault::io::stat_version(&self.root.resolve(rel).unwrap()).unwrap()
    }

    /// Every file in the vault, for identity comparisons.
    fn tree(&self) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        collect(self.root.path(), self.root.path(), &mut out);
        out
    }
}

fn collect(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.filter_map(Result::ok) {
        let p = e.path();
        let rel = p
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if p.is_dir() {
            out.insert(format!("{rel}/"), Vec::new());
            collect(root, &p, out);
        } else {
            out.insert(rel, fs::read(&p).unwrap_or_default());
        }
    }
}

fn cs(ops: Vec<ChangeOp>) -> ChangeSet {
    ChangeSet::new("test change", ops)
}

fn create(path: &str, content: &str) -> ChangeOp {
    ChangeOp::Create {
        path: path.into(),
        content: content.into(),
    }
}

fn full(path: &str, content: &str) -> ChangeOp {
    ChangeOp::Edit {
        path: path.into(),
        edit: Edit::Full {
            content: content.into(),
        },
    }
}

fn hunk(path: &str, start_line: usize, before: &str, after: &str) -> ChangeOp {
    ChangeOp::Edit {
        path: path.into(),
        edit: Edit::Hunks {
            hunks: vec![Hunk {
                start_line,
                before: before.into(),
                after: after.into(),
            }],
        },
    }
}

// ---------------------------------------------------------------------------
// The boundary
// ---------------------------------------------------------------------------

#[test]
fn a_change_set_cannot_escape_the_vault() {
    let f = Fixture::new();
    let outside = f._vault_dir.path().parent().unwrap().join("stolen.md");
    for path in [
        "../stolen.md",
        "Notes/../../stolen.md",
        "/etc/passwd",
        "C:\\Windows\\System32\\drivers\\etc\\hosts",
        "\\\\server\\share\\x.md",
        "Notes/\u{0}.md",
    ] {
        let err = apply(&f.ctx(), &cs(vec![create(path, "pwned")])).unwrap_err();
        assert!(
            matches!(err, ChangeError::Path { .. }),
            "{path} produced {err:?} rather than a path refusal"
        );
    }
    assert!(!outside.exists(), "a change set wrote outside the vault");
    assert!(
        f.tree().is_empty(),
        "a refused change set still touched the vault"
    );
}

#[test]
fn a_rename_target_outside_the_vault_is_refused() {
    let f = Fixture::new();
    f.write("Notes/a.md", "body\n");
    let err = apply(
        &f.ctx(),
        &cs(vec![ChangeOp::Rename {
            from: "Notes/a.md".into(),
            to: "../a.md".into(),
        }]),
    )
    .unwrap_err();
    assert!(matches!(err, ChangeError::Path { .. }), "{err:?}");
    assert_eq!(f.read("Notes/a.md"), "body\n");
}

#[test]
fn the_vault_root_itself_is_never_a_target() {
    let f = Fixture::new();
    for op in [create("", "x"), ChangeOp::Mkdir { path: "".into() }] {
        let err = apply(&f.ctx(), &cs(vec![op])).unwrap_err();
        assert!(matches!(err, ChangeError::IsVaultRoot { .. }), "{err:?}");
    }
}

// ---------------------------------------------------------------------------
// Conflict detection
// ---------------------------------------------------------------------------

#[test]
fn an_edit_against_stale_content_is_refused_not_overwritten() {
    let f = Fixture::new();
    f.write("a.md", "original\n");
    let seen = f.version("a.md");

    // The user saves while the model is thinking.
    f.write("a.md", "the user's work\n");

    let mut change = cs(vec![full("a.md", "the model's rewrite\n")]);
    change.base_versions.insert("a.md".into(), seen);

    let err = apply(&f.ctx(), &change).unwrap_err();
    match err {
        ChangeError::Conflict { path, .. } => assert_eq!(path, "a.md"),
        other => panic!("expected a conflict, got {other:?}"),
    }
    assert_eq!(
        f.read("a.md"),
        "the user's work\n",
        "the user's edit was lost"
    );
}

#[test]
fn an_edit_against_current_content_applies() {
    let f = Fixture::new();
    f.write("a.md", "original\n");
    let mut change = cs(vec![full("a.md", "rewritten\n")]);
    change
        .base_versions
        .insert("a.md".into(), f.version("a.md"));
    apply(&f.ctx(), &change).unwrap();
    assert_eq!(f.read("a.md"), "rewritten\n");
}

#[test]
fn a_rename_of_a_file_that_changed_underneath_is_refused() {
    let f = Fixture::new();
    f.write("a.md", "original\n");
    let seen = f.version("a.md");
    f.write("a.md", "changed\n");
    let mut change = cs(vec![ChangeOp::Rename {
        from: "a.md".into(),
        to: "b.md".into(),
    }]);
    change.base_versions.insert("a.md".into(), seen);
    assert!(matches!(
        apply(&f.ctx(), &change),
        Err(ChangeError::Conflict { .. })
    ));
    assert!(f.exists("a.md") && !f.exists("b.md"));
}

// ---------------------------------------------------------------------------
// Hunks
// ---------------------------------------------------------------------------

#[test]
fn a_hunk_replaces_exactly_the_lines_it_names() {
    let f = Fixture::new();
    f.write("a.md", "one\ntwo\nthree\n");
    apply(&f.ctx(), &cs(vec![hunk("a.md", 2, "two", "TWO")])).unwrap();
    assert_eq!(f.read("a.md"), "one\nTWO\nthree\n");
}

#[test]
fn an_empty_before_inserts_and_an_empty_after_deletes() {
    let f = Fixture::new();
    f.write("a.md", "one\ntwo\n");
    apply(&f.ctx(), &cs(vec![hunk("a.md", 2, "", "inserted")])).unwrap();
    assert_eq!(f.read("a.md"), "one\ninserted\ntwo\n");

    apply(&f.ctx(), &cs(vec![hunk("a.md", 2, "inserted", "")])).unwrap();
    assert_eq!(f.read("a.md"), "one\ntwo\n");
}

#[test]
fn a_multi_line_hunk_matches_across_lines() {
    let f = Fixture::new();
    f.write("a.md", "a\nb\nc\nd\n");
    apply(&f.ctx(), &cs(vec![hunk("a.md", 2, "b\nc", "B\nC\nC2")])).unwrap();
    assert_eq!(f.read("a.md"), "a\nB\nC\nC2\nd\n");
}

#[test]
fn several_hunks_in_one_edit_all_land_at_their_original_line_numbers() {
    let f = Fixture::new();
    f.write("a.md", "1\n2\n3\n4\n5\n");
    let op = ChangeOp::Edit {
        path: "a.md".into(),
        edit: Edit::Hunks {
            hunks: vec![
                Hunk {
                    start_line: 1,
                    before: "1".into(),
                    after: "one\nuno".into(),
                },
                Hunk {
                    start_line: 4,
                    before: "4".into(),
                    after: "four".into(),
                },
            ],
        },
    };
    apply(&f.ctx(), &cs(vec![op])).unwrap();
    // The second hunk's line number refers to the original file, not to the
    // file as the first hunk left it.
    assert_eq!(f.read("a.md"), "one\nuno\n2\n3\nfour\n5\n");
}

#[test]
fn a_hunk_whose_text_is_no_longer_there_is_refused_and_nothing_is_written() {
    let f = Fixture::new();
    f.write("a.md", "one\ntwo\nthree\n");
    let before = f.tree();
    let err = apply(&f.ctx(), &cs(vec![hunk("a.md", 2, "TWO", "changed")])).unwrap_err();
    assert!(matches!(err, ChangeError::HunkMismatch { .. }), "{err:?}");
    assert_eq!(f.tree(), before);
}

#[test]
fn a_hunk_past_the_end_of_the_file_is_refused() {
    let f = Fixture::new();
    f.write("a.md", "one\n");
    let err = apply(&f.ctx(), &cs(vec![hunk("a.md", 40, "x", "y")])).unwrap_err();
    assert!(matches!(err, ChangeError::HunkMismatch { .. }), "{err:?}");
}

#[test]
fn line_numbers_are_one_based_and_zero_is_an_error() {
    let f = Fixture::new();
    f.write("a.md", "one\n");
    let err = apply(&f.ctx(), &cs(vec![hunk("a.md", 0, "one", "1")])).unwrap_err();
    assert!(
        matches!(err, ChangeError::HunkMismatch { start_line: 0, .. }),
        "{err:?}"
    );
}

#[test]
fn overlapping_hunks_are_refused_rather_than_silently_reconciled() {
    let f = Fixture::new();
    f.write("a.md", "a\nb\nc\nd\n");
    let op = ChangeOp::Edit {
        path: "a.md".into(),
        edit: Edit::Hunks {
            hunks: vec![
                Hunk {
                    start_line: 1,
                    before: "a\nb".into(),
                    after: "X".into(),
                },
                Hunk {
                    start_line: 2,
                    before: "b\nc".into(),
                    after: "Y".into(),
                },
            ],
        },
    };
    let err = apply(&f.ctx(), &cs(vec![op])).unwrap_err();
    assert!(
        matches!(err, ChangeError::OverlappingHunks { .. }),
        "{err:?}"
    );
    assert_eq!(f.read("a.md"), "a\nb\nc\nd\n");
}

// ---------------------------------------------------------------------------
// Encoding is preserved
// ---------------------------------------------------------------------------

#[test]
fn crlf_and_a_bom_survive_an_edit() {
    let f = Fixture::new();
    let original: Vec<u8> = {
        let mut v = vec![0xEF, 0xBB, 0xBF];
        v.extend_from_slice(b"one\r\ntwo\r\n");
        v
    };
    fs::write(f.root.path().join("w.md"), &original).unwrap();

    apply(&f.ctx(), &cs(vec![hunk("w.md", 2, "two", "TWO")])).unwrap();

    let after = fs::read(f.root.path().join("w.md")).unwrap();
    assert_eq!(after, {
        let mut v = vec![0xEF, 0xBB, 0xBF];
        v.extend_from_slice(b"one\r\nTWO\r\n");
        v
    });
}

#[test]
fn a_new_file_is_written_with_lf_and_no_bom() {
    let f = Fixture::new();
    apply(&f.ctx(), &cs(vec![create("n.md", "a\nb\n")])).unwrap();
    assert_eq!(fs::read(f.root.path().join("n.md")).unwrap(), b"a\nb\n");
}

#[test]
fn a_file_that_is_not_text_cannot_be_edited() {
    let f = Fixture::new();
    fs::write(f.root.path().join("bin.md"), [0xFF, 0xFE, 0x00, 0x01]).unwrap();
    let err = apply(&f.ctx(), &cs(vec![full("bin.md", "text")])).unwrap_err();
    assert!(matches!(err, ChangeError::NotText { .. }), "{err:?}");
}

// ---------------------------------------------------------------------------
// Structure
// ---------------------------------------------------------------------------

#[test]
fn creating_a_file_that_exists_is_refused() {
    let f = Fixture::new();
    f.write("a.md", "mine\n");
    let err = apply(&f.ctx(), &cs(vec![create("a.md", "theirs\n")])).unwrap_err();
    assert!(matches!(err, ChangeError::AlreadyExists { .. }), "{err:?}");
    assert_eq!(f.read("a.md"), "mine\n");
}

#[test]
fn editing_a_file_that_does_not_exist_is_refused() {
    let f = Fixture::new();
    let err = apply(&f.ctx(), &cs(vec![full("nope.md", "x")])).unwrap_err();
    assert!(matches!(err, ChangeError::NotFound { .. }), "{err:?}");
}

#[test]
fn editing_a_directory_is_refused() {
    let f = Fixture::new();
    fs::create_dir(f.root.path().join("Notes")).unwrap();
    let err = apply(&f.ctx(), &cs(vec![full("Notes", "x")])).unwrap_err();
    assert!(matches!(err, ChangeError::IsDirectory { .. }), "{err:?}");
}

#[test]
fn renaming_a_folder_is_refused_in_a_change_set() {
    let f = Fixture::new();
    f.write("Notes/a.md", "x\n");
    let err = apply(
        &f.ctx(),
        &cs(vec![ChangeOp::Rename {
            from: "Notes".into(),
            to: "Renamed".into(),
        }]),
    )
    .unwrap_err();
    assert!(
        matches!(err, ChangeError::RenameDirectory { .. }),
        "{err:?}"
    );
    assert!(f.exists("Notes/a.md"));
}

#[test]
fn an_empty_or_oversized_change_set_is_refused() {
    let f = Fixture::new();
    assert!(matches!(
        apply(&f.ctx(), &cs(vec![])),
        Err(ChangeError::Empty)
    ));
    let many: Vec<ChangeOp> = (0..=MAX_OPS)
        .map(|i| create(&format!("n{i}.md"), "x"))
        .collect();
    assert!(matches!(
        apply(&f.ctx(), &cs(many)),
        Err(ChangeError::TooManyOps { .. })
    ));
    assert!(f.tree().is_empty());
}

#[test]
fn creating_a_file_creates_the_folders_it_needs() {
    let f = Fixture::new();
    apply(&f.ctx(), &cs(vec![create("a/b/c/note.md", "deep\n")])).unwrap();
    assert_eq!(f.read("a/b/c/note.md"), "deep\n");
}

#[test]
fn later_operations_see_what_earlier_ones_did() {
    let f = Fixture::new();
    let change = cs(vec![
        ChangeOp::Mkdir {
            path: "Project".into(),
        },
        create("Project/note.md", "draft\n"),
        hunk("Project/note.md", 1, "draft", "final"),
        ChangeOp::Rename {
            from: "Project/note.md".into(),
            to: "Project/final.md".into(),
        },
    ]);
    apply(&f.ctx(), &change).unwrap();
    assert!(!f.exists("Project/note.md"));
    assert_eq!(f.read("Project/final.md"), "final\n");
}

#[test]
fn touched_paths_are_what_the_policy_engine_is_asked_about() {
    let change = cs(vec![
        create("a.md", "x"),
        full("a.md", "y"),
        ChangeOp::Rename {
            from: "a.md".into(),
            to: "b.md".into(),
        },
        ChangeOp::Mkdir { path: "d".into() },
    ]);
    assert_eq!(change.touched_paths(), vec!["a.md", "b.md", "d"]);
}

// ---------------------------------------------------------------------------
// Previews
// ---------------------------------------------------------------------------

#[test]
fn a_preview_shows_the_diff_the_user_will_be_asked_to_approve() {
    let f = Fixture::new();
    f.write("a.md", "one\ntwo\n");
    let plan =
        nb_core::changeset::validate(&f.root, &cs(vec![full("a.md", "one\nTWO\n")])).unwrap();
    assert_eq!(plan.previews.len(), 1);
    let p = &plan.previews[0];
    assert_eq!(p.kind, "edit");
    assert_eq!((p.lines_added, p.lines_removed), (1, 1));
    assert!(p.diff.contains("-two"), "{}", p.diff);
    assert!(p.diff.contains("+TWO"), "{}", p.diff);
    assert!(!p.diff_truncated);
    // Validation is a read: nothing was written.
    assert_eq!(f.read("a.md"), "one\ntwo\n");
}

#[test]
fn an_enormous_diff_is_truncated_rather_than_sent_whole() {
    let f = Fixture::new();
    let line = "x".repeat(120);
    let big: String = (0..2_000).map(|i| format!("line {i} {line}\n")).collect();
    f.write("big.md", &big);
    let replaced: String = (0..2_000).map(|i| format!("LINE {i} {line}\n")).collect();
    let plan = nb_core::changeset::validate(&f.root, &cs(vec![full("big.md", &replaced)])).unwrap();
    let p = &plan.previews[0];
    assert!(p.diff_truncated);
    assert!(p.diff.len() <= nb_core::changeset::MAX_DIFF_BYTES + 64);
}

#[test]
fn a_file_too_large_to_diff_is_previewed_as_a_whole_file_replacement() {
    let f = Fixture::new();
    let line = "y".repeat(200);
    let huge: String = (0..8_000).map(|i| format!("{i} {line}\n")).collect();
    f.write("huge.md", &huge);
    let plan =
        nb_core::changeset::validate(&f.root, &cs(vec![full("huge.md", "replaced\n")])).unwrap();
    let p = &plan.previews[0];
    assert!(p.diff.is_empty());
    assert!(p.diff_truncated);
    assert_eq!(p.lines_removed, 8_000);
    assert_eq!(p.lines_added, 1);
}

// ---------------------------------------------------------------------------
// Rollback and undo
// ---------------------------------------------------------------------------

#[test]
fn undoing_a_change_set_restores_the_vault_exactly() {
    let f = Fixture::new();
    f.write("keep.md", "untouched\n");
    f.write("edit.md", "before\n");
    f.write("move.md", "moved content\n");
    let before = f.tree();

    let result = apply(
        &f.ctx(),
        &cs(vec![
            create("new.md", "new file\n"),
            full("edit.md", "after\n"),
            ChangeOp::Rename {
                from: "move.md".into(),
                to: "sub/moved.md".into(),
            },
            ChangeOp::Mkdir {
                path: "fresh/dir".into(),
            },
        ]),
    )
    .unwrap();

    assert_eq!(f.read("new.md"), "new file\n");
    assert_eq!(f.read("edit.md"), "after\n");
    assert_eq!(f.read("sub/moved.md"), "moved content\n");
    assert!(f.root.path().join("fresh/dir").is_dir());

    undo(&f.ctx(), &result.undo).unwrap();
    assert_eq!(f.tree(), before, "undo did not restore the vault");
}

#[test]
fn undo_is_safe_to_run_twice() {
    let f = Fixture::new();
    f.write("a.md", "before\n");
    let before = f.tree();
    let r = apply(
        &f.ctx(),
        &cs(vec![full("a.md", "after\n"), create("b.md", "b\n")]),
    )
    .unwrap();
    undo(&f.ctx(), &r.undo).unwrap();
    undo(&f.ctx(), &r.undo).unwrap();
    assert_eq!(f.tree(), before);
}

#[test]
fn a_failure_part_way_through_leaves_the_vault_as_it_was() {
    // A change set that validates but cannot be written: the second file's
    // folder is made read-only after validation would have passed.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let f = Fixture::new();
        f.write("ok.md", "first\n");
        f.write("locked/b.md", "second\n");
        let before = f.tree();

        let locked = f.root.path().join("locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();

        let err = apply(
            &f.ctx(),
            &cs(vec![
                full("ok.md", "changed\n"),
                full("locked/b.md", "also changed\n"),
            ]),
        )
        .unwrap_err();

        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();

        assert!(
            matches!(err, ChangeError::RolledBack { .. }),
            "expected a rollback, got {err:?}"
        );
        assert_eq!(f.tree(), before, "the vault was left half-changed");
    }
}

#[test]
fn a_failed_change_set_does_not_leave_new_files_behind() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let f = Fixture::new();
        f.write("locked/existing.md", "x\n");
        let before = f.tree();
        let locked = f.root.path().join("locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();

        let err = apply(
            &f.ctx(),
            &cs(vec![
                create("fresh.md", "created\n"),
                full("locked/existing.md", "y\n"),
            ]),
        )
        .unwrap_err();

        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(matches!(err, ChangeError::RolledBack { .. }), "{err:?}");
        assert!(
            !f.exists("fresh.md"),
            "a rolled-back create left its file behind"
        );
        assert_eq!(f.tree(), before);
    }
}

#[test]
fn applying_records_the_writes_so_the_watcher_ignores_its_own_echo() {
    let f = Fixture::new();
    f.write("a.md", "before\n");
    apply(&f.ctx(), &cs(vec![full("a.md", "after\n")])).unwrap();
    assert!(f.journal.is_ours("a.md", &hash_bytes(b"after\n")));
    assert!(!f.journal.is_ours("a.md", &hash_bytes(b"someone else\n")));
}

#[test]
fn undoing_a_create_removes_the_file_it_made() {
    let f = Fixture::new();
    let r = apply(&f.ctx(), &cs(vec![create("Deep/Nested/new.md", "x\n")])).unwrap();
    assert!(f.exists("Deep/Nested/new.md"));
    undo(&f.ctx(), &r.undo).unwrap();
    assert!(!f.exists("Deep/Nested/new.md"));
    assert!(
        !f.exists("Deep"),
        "the folders created for the file were left behind"
    );
}

#[test]
fn undo_leaves_a_folder_the_user_has_since_used() {
    let f = Fixture::new();
    let r = apply(
        &f.ctx(),
        &cs(vec![ChangeOp::Mkdir {
            path: "Shared".into(),
        }]),
    )
    .unwrap();
    f.write("Shared/mine.md", "the user's note\n");
    undo(&f.ctx(), &r.undo).unwrap();
    assert_eq!(f.read("Shared/mine.md"), "the user's note\n");
}

// ---------------------------------------------------------------------------
// Property: apply then undo is the identity
// ---------------------------------------------------------------------------

mod undo_identity {
    use super::*;
    use proptest::prelude::*;

    fn op_strategy() -> impl Strategy<Value = ChangeOp> {
        let names = prop::sample::select(vec!["a.md", "b.md", "sub/c.md", "sub/d.md", "e.md"]);
        let dirs = prop::sample::select(vec!["sub", "new", "new/deep"]);
        prop_oneof![
            (names.clone(), "[a-z\n]{0,40}").prop_map(|(p, c)| ChangeOp::Create {
                path: p.into(),
                content: c
            }),
            (names.clone(), "[a-z\n]{0,40}").prop_map(|(p, c)| ChangeOp::Edit {
                path: p.into(),
                edit: Edit::Full { content: c }
            }),
            (names.clone(), 1usize..6, "[a-z]{0,10}").prop_map(|(p, line, after)| {
                ChangeOp::Edit {
                    path: p.into(),
                    edit: Edit::Hunks {
                        hunks: vec![Hunk {
                            start_line: line,
                            before: String::new(),
                            after,
                        }],
                    },
                }
            }),
            (names.clone(), names.clone()).prop_map(|(a, b)| ChangeOp::Rename {
                from: a.into(),
                to: b.into()
            }),
            dirs.prop_map(|d| ChangeOp::Mkdir { path: d.into() }),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(96))]

        /// Whatever a change set does, undoing it puts every byte back.
        #[test]
        fn apply_then_undo_is_the_identity(ops in prop::collection::vec(op_strategy(), 1..7)) {
            let f = Fixture::new();
            f.write("a.md", "one\ntwo\nthree\n");
            f.write("sub/c.md", "alpha\nbeta\n");
            let before = f.tree();

            match apply(&f.ctx(), &cs(ops)) {
                Ok(result) => {
                    undo(&f.ctx(), &result.undo).unwrap();
                    prop_assert_eq!(f.tree(), before);
                }
                Err(ChangeError::RollbackFailed { detail, .. }) => {
                    prop_assert!(false, "rollback failed: {}", detail);
                }
                Err(_) => {
                    // A refused change set must not have touched anything.
                    prop_assert_eq!(f.tree(), before);
                }
            }
        }
    }
}
