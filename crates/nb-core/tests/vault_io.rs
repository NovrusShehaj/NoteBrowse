//! NB-011 — atomic write, versioned read, conflict detection, crash recovery.

use nb_core::vault::io::{
    cleanup_temp_files, encode_text, is_temp_artifact, read_text, stat_version, write_atomic,
    FileVersion, IoError, LineEnding, VaultWriteLock, WriteGuard, WriteJournal,
};
use nb_core::vault::VaultRoot;
use std::fs;
use std::sync::Arc;
use tempfile::TempDir;

fn vault() -> (TempDir, VaultRoot) {
    let td = TempDir::new().unwrap();
    let root = VaultRoot::open(td.path()).unwrap();
    (td, root)
}

#[test]
fn writes_and_reads_back_round_trip() {
    let (_td, root) = vault();
    let p = root.resolve("Notes/hello.md").unwrap();
    let v = write_atomic(&p, b"# Hello\n", &WriteGuard::MustNotExist).unwrap();
    assert_eq!(v.size, 8);

    let f = read_text(&p).unwrap();
    assert_eq!(f.content, "# Hello\n");
    assert_eq!(f.version.hash, v.hash);
    assert!(!f.read_only);
    assert_eq!(f.line_ending, LineEnding::Lf);
}

#[test]
fn creates_missing_parent_directories() {
    let (_td, root) = vault();
    let p = root.resolve("a/b/c/deep.md").unwrap();
    write_atomic(&p, b"deep", &WriteGuard::MustNotExist).unwrap();
    assert!(p.abs().exists());
}

#[test]
fn must_not_exist_guard_refuses_to_clobber() {
    let (_td, root) = vault();
    let p = root.resolve("n.md").unwrap();
    write_atomic(&p, b"first", &WriteGuard::MustNotExist).unwrap();
    let err = write_atomic(&p, b"second", &WriteGuard::MustNotExist).unwrap_err();
    assert!(matches!(err, IoError::AlreadyExists(_)));
    // The original content survives the refusal.
    assert_eq!(fs::read(p.abs()).unwrap(), b"first");
}

#[test]
fn expected_version_guard_detects_an_external_edit() {
    let (_td, root) = vault();
    let p = root.resolve("n.md").unwrap();
    let v1 = write_atomic(&p, b"original", &WriteGuard::MustNotExist).unwrap();

    // Another tool edits the file behind our back.
    fs::write(p.abs(), b"edited by vim").unwrap();

    let err = write_atomic(&p, b"our version", &WriteGuard::Expect(v1.clone())).unwrap_err();
    match err {
        IoError::Conflict {
            expected_hash,
            actual_hash,
            ..
        } => {
            assert_eq!(expected_hash, v1.hash);
            assert_ne!(actual_hash, v1.hash);
        }
        other => panic!("expected Conflict, got {other:?}"),
    }
    // The other tool's work is untouched.
    assert_eq!(fs::read(p.abs()).unwrap(), b"edited by vim");
}

#[test]
fn expected_version_guard_detects_deletion() {
    let (_td, root) = vault();
    let p = root.resolve("n.md").unwrap();
    let v1 = write_atomic(&p, b"original", &WriteGuard::MustNotExist).unwrap();
    fs::remove_file(p.abs()).unwrap();
    let err = write_atomic(&p, b"x", &WriteGuard::Expect(v1)).unwrap_err();
    assert!(matches!(err, IoError::Conflict { .. }));
}

#[test]
fn expected_version_guard_allows_an_unchanged_file() {
    let (_td, root) = vault();
    let p = root.resolve("n.md").unwrap();
    let v1 = write_atomic(&p, b"original", &WriteGuard::MustNotExist).unwrap();
    let v2 = write_atomic(&p, b"updated", &WriteGuard::Expect(v1)).unwrap();
    assert_eq!(fs::read(p.abs()).unwrap(), b"updated");
    assert_eq!(v2, stat_version(&p).unwrap());
}

#[test]
fn force_guard_overwrites_deliberately() {
    let (_td, root) = vault();
    let p = root.resolve("n.md").unwrap();
    write_atomic(&p, b"a", &WriteGuard::MustNotExist).unwrap();
    fs::write(p.abs(), b"changed").unwrap();
    write_atomic(&p, b"mine", &WriteGuard::Force).unwrap();
    assert_eq!(fs::read(p.abs()).unwrap(), b"mine");
}

#[test]
fn write_never_leaves_a_temp_file_behind() {
    let (_td, root) = vault();
    let p = root.resolve("Notes/n.md").unwrap();
    write_atomic(&p, b"content", &WriteGuard::MustNotExist).unwrap();
    let leftovers: Vec<_> = fs::read_dir(p.abs().parent().unwrap())
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_temp_artifact(n))
        .collect();
    assert!(leftovers.is_empty(), "temp files left: {leftovers:?}");
}

#[test]
fn a_crash_between_temp_write_and_rename_leaves_the_target_intact() {
    // Simulate the failure window directly: the temp file exists with the new
    // content, the rename never happened. This is exactly the state a power loss
    // during `write_atomic` produces.
    let (_td, root) = vault();
    let p = root.resolve("n.md").unwrap();
    write_atomic(&p, b"the original note", &WriteGuard::MustNotExist).unwrap();

    let stray = p.abs().parent().unwrap().join(".n.md.abcdef123456.nbtmp");
    fs::write(&stray, b"half-written replacement").unwrap();

    // The user's note is untouched...
    assert_eq!(fs::read(p.abs()).unwrap(), b"the original note");
    assert_eq!(read_text(&p).unwrap().content, "the original note");

    // ...and startup cleanup removes the debris without touching real files.
    let removed = cleanup_temp_files(&root);
    assert_eq!(removed, 1);
    assert!(!stray.exists());
    assert!(p.abs().exists());
    assert_eq!(fs::read(p.abs()).unwrap(), b"the original note");
}

#[test]
fn crlf_and_bom_are_preserved_across_a_round_trip() {
    let (_td, root) = vault();
    let p = root.resolve("win.md").unwrap();
    let original: Vec<u8> = [&[0xEF, 0xBB, 0xBF][..], b"line one\r\nline two\r\n"].concat();
    fs::write(p.abs(), &original).unwrap();

    let f = read_text(&p).unwrap();
    assert!(f.had_bom);
    assert_eq!(f.line_ending, LineEnding::Crlf);
    assert_eq!(f.content, "line one\nline two\n"); // normalised for the editor

    let bytes = encode_text(&f.content, f.line_ending, f.had_bom);
    assert_eq!(
        bytes, original,
        "re-encoding must reproduce the file byte for byte"
    );
}

#[test]
fn non_utf8_files_open_read_only() {
    let (_td, root) = vault();
    let p = root.resolve("latin1.md").unwrap();
    fs::write(p.abs(), [0x48, 0x65, 0x6C, 0x6C, 0x6F, 0xFF, 0xFE]).unwrap();
    let f = read_text(&p).unwrap();
    assert!(
        f.read_only,
        "invalid UTF-8 must be flagged read-only so saving cannot corrupt it"
    );
}

#[test]
fn oversized_files_are_refused_rather_than_loaded() {
    let (_td, root) = vault();
    let p = root.resolve("big.md").unwrap();
    let big = vec![b'x'; (nb_core::vault::io::MAX_TEXT_FILE_BYTES + 1) as usize];
    fs::write(p.abs(), &big).unwrap();
    assert!(matches!(
        read_text(&p).unwrap_err(),
        IoError::TooLarge { .. }
    ));
}

#[test]
fn reading_a_directory_is_an_error_not_a_panic() {
    let (_td, root) = vault();
    fs::create_dir(root.path().join("folder")).unwrap();
    let p = root.resolve("folder").unwrap();
    assert!(matches!(
        read_text(&p).unwrap_err(),
        IoError::IsDirectory(_)
    ));
}

#[test]
fn concurrent_writers_serialise_and_no_write_is_lost_or_torn() {
    let (_td, root) = vault();
    let p = root.resolve("counter.md").unwrap();
    write_atomic(&p, b"0", &WriteGuard::MustNotExist).unwrap();

    let lock = VaultWriteLock::new();
    let root = Arc::new(root);
    let mut handles = Vec::new();
    for _ in 0..8 {
        let lock = lock.clone();
        let root = Arc::clone(&root);
        handles.push(std::thread::spawn(move || {
            for _ in 0..25 {
                lock.with(|| {
                    let vp = root.resolve("counter.md").unwrap();
                    let cur = read_text(&vp).unwrap();
                    let n: u64 = cur.content.trim().parse().unwrap();
                    write_atomic(
                        &vp,
                        (n + 1).to_string().as_bytes(),
                        &WriteGuard::Expect(cur.version),
                    )
                    .unwrap();
                });
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }

    let vp = root.resolve("counter.md").unwrap();
    // Every increment landed: 8 threads x 25 iterations.
    assert_eq!(read_text(&vp).unwrap().content, "200");
}

#[test]
fn journal_recognises_our_own_write_for_every_event_the_os_reports() {
    let j = WriteJournal::new();
    let v = FileVersion::of_bytes(b"content", 0);
    j.record("Notes/a.md", &v.hash);

    // One save can surface as several filesystem events; all of them must be
    // recognised, not just the first.
    assert!(j.is_ours("Notes/a.md", &v.hash));
    assert!(j.is_ours("Notes/a.md", &v.hash));

    // Different file, or different content, is somebody else's work.
    assert!(!j.is_ours("Notes/other.md", &v.hash));
    let other = FileVersion::of_bytes(b"edited elsewhere", 0);
    assert!(!j.is_ours("Notes/a.md", &other.hash));

    j.forget("Notes/a.md");
    assert!(!j.is_ours("Notes/a.md", &v.hash));
}

#[test]
fn journaling_write_registers_the_content_it_wrote() {
    let (_td, root) = vault();
    let j = WriteJournal::new();
    let p = root.resolve("n.md").unwrap();
    let v = nb_core::vault::io::write_atomic_journaled(
        &p,
        b"hello",
        &WriteGuard::MustNotExist,
        Some(&j),
    )
    .unwrap();
    assert!(j.is_ours("n.md", &v.hash));
    assert_eq!(v.hash, stat_version(&p).unwrap().hash);
}

#[test]
fn cleanup_ignores_ordinary_dotfiles() {
    let (_td, root) = vault();
    fs::write(root.path().join(".gitignore"), b"x").unwrap();
    fs::write(root.path().join(".hidden.md"), b"x").unwrap();
    assert_eq!(cleanup_temp_files(&root), 0);
    assert!(root.path().join(".gitignore").exists());
    assert!(root.path().join(".hidden.md").exists());
}

#[cfg(unix)]
#[test]
fn file_permissions_survive_an_atomic_write() {
    use std::os::unix::fs::PermissionsExt;
    let (_td, root) = vault();
    let p = root.resolve("script.md").unwrap();
    write_atomic(&p, b"a", &WriteGuard::MustNotExist).unwrap();
    fs::set_permissions(p.abs(), fs::Permissions::from_mode(0o640)).unwrap();

    write_atomic(&p, b"b", &WriteGuard::Force).unwrap();
    let mode = fs::metadata(p.abs()).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        mode, 0o640,
        "atomic replacement must not widen file permissions"
    );
}
