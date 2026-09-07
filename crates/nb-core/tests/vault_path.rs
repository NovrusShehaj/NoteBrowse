//! NB-010 — path traversal, symlink escape, and Windows-name matrix.
//!
//! These tests describe the security boundary. If one of them fails, the
//! boundary is broken; do not relax the test.

use nb_core::vault::path::{normalize_relative, PathError, PathPolicy, VaultRoot};
use std::fs;
use tempfile::TempDir;

fn vault() -> (TempDir, VaultRoot) {
    let td = TempDir::new().unwrap();
    fs::create_dir_all(td.path().join("Notes/Sub")).unwrap();
    fs::write(td.path().join("Notes/a.md"), "a").unwrap();
    let root = VaultRoot::open(td.path()).unwrap();
    (td, root)
}

#[test]
fn accepts_ordinary_relative_paths() {
    let (_td, root) = vault();
    let p = root.resolve("Notes/a.md").unwrap();
    assert_eq!(p.rel(), "Notes/a.md");
    assert_eq!(p.ext().as_deref(), Some("md"));
    assert_eq!(p.file_name(), Some("a.md"));
    assert_eq!(p.stem(), Some("a"));
    assert_eq!(p.parent_rel(), Some("Notes"));
    assert!(p.abs().starts_with(root.path()));
}

#[test]
fn normalises_redundant_segments() {
    let (_td, root) = vault();
    assert_eq!(root.resolve("./Notes//./a.md").unwrap().rel(), "Notes/a.md");
    assert_eq!(root.resolve("Notes\\a.md").unwrap().rel(), "Notes/a.md");
    assert_eq!(root.resolve("").unwrap().rel(), "");
    assert_eq!(root.resolve(".").unwrap().rel(), "");
}

#[test]
fn rejects_parent_traversal_in_every_shape() {
    let (_td, root) = vault();
    for bad in [
        "..",
        "../",
        "../../etc/passwd",
        "Notes/../../escape.md",
        "Notes/../../../../../../../../etc/passwd",
        "..\\..\\windows\\system32",
        "Notes/./../../out.md",
        "a/b/../../../c",
    ] {
        let err = root.resolve(bad).unwrap_err();
        assert_eq!(
            err,
            PathError::ParentEscape,
            "expected ParentEscape for {bad:?}"
        );
    }
}

#[test]
fn percent_encoded_traversal_is_a_literal_name_not_an_escape() {
    // VaultPath must never decode. Decoding is the protocol layer's job, and it
    // decodes exactly once before calling in. `%2e%2e` is therefore an ordinary
    // (if odd) file name that stays inside the vault.
    let (_td, root) = vault();
    let p = root.resolve("%2e%2e/%2e%2e/passwd").unwrap();
    assert_eq!(p.rel(), "%2e%2e/%2e%2e/passwd");
    assert!(p.abs().starts_with(root.path()));
}

#[test]
fn rejects_absolute_and_volume_paths() {
    let (_td, root) = vault();
    assert_eq!(
        root.resolve("/etc/passwd").unwrap_err(),
        PathError::Absolute
    );
    assert_eq!(root.resolve("/").unwrap_err(), PathError::Absolute);
    assert_eq!(
        root.resolve("C:/Windows").unwrap_err(),
        PathError::DrivePrefix
    );
    assert_eq!(root.resolve("c:").unwrap_err(), PathError::DrivePrefix);
    assert_eq!(
        root.resolve(r"C:\Windows\win.ini").unwrap_err(),
        PathError::DrivePrefix
    );
    assert_eq!(
        root.resolve(r"\\server\share\x").unwrap_err(),
        PathError::UncPrefix
    );
    assert_eq!(root.resolve(r"\\?\C:\x").unwrap_err(), PathError::UncPrefix);
    assert_eq!(
        root.resolve("//server/share").unwrap_err(),
        PathError::UncPrefix
    );
}

#[test]
fn rejects_nul_and_control_characters() {
    let (_td, root) = vault();
    assert_eq!(root.resolve("a\0b.md").unwrap_err(), PathError::NulByte);
    assert!(matches!(
        root.resolve("a\nb.md").unwrap_err(),
        PathError::IllegalCharacter('\n')
    ));
    assert!(matches!(
        root.resolve("a\rb.md").unwrap_err(),
        PathError::IllegalCharacter('\r')
    ));
}

#[test]
fn rejects_windows_reserved_names_and_trailing_punctuation() {
    let p = PathPolicy {
        windows_semantics: true,
        follow_symlinks: false,
    };
    for bad in [
        "CON",
        "con",
        "NUL.md",
        "aux.txt",
        "COM1",
        "lpt9.html",
        "Notes/PRN.md",
    ] {
        assert!(
            matches!(normalize_relative(bad, p), Err(PathError::ReservedName(_))),
            "expected ReservedName for {bad:?}, got {:?}",
            normalize_relative(bad, p)
        );
    }
    for bad in ["trailing ", "trailing.", "Notes/space /x.md"] {
        assert!(
            matches!(
                normalize_relative(bad, p),
                Err(PathError::TrailingSpaceOrDot(_))
            ),
            "expected TrailingSpaceOrDot for {bad:?}"
        );
    }
    for bad in [
        "a<b.md",
        "a>b.md",
        "a\"b.md",
        "a|b.md",
        "a?b.md",
        "a*b.md",
        "Notes/a:b.md",
    ] {
        assert!(
            matches!(
                normalize_relative(bad, p),
                Err(PathError::IllegalCharacter(_))
            ),
            "expected IllegalCharacter for {bad:?}, got {:?}",
            normalize_relative(bad, p)
        );
    }
    // A leading `X:` is indistinguishable from a Windows drive specifier and is
    // refused as one, before the per-character rules run.
    assert_eq!(
        normalize_relative("a:b.md", p).unwrap_err(),
        PathError::DrivePrefix
    );
    // `CONtact.md` only *starts* with a reserved name; it is legal.
    assert!(normalize_relative("CONtact.md", p).is_ok());
    assert!(normalize_relative("nullable.md", p).is_ok());
}

#[test]
fn posix_policy_allows_names_windows_forbids() {
    let p = PathPolicy {
        windows_semantics: false,
        follow_symlinks: false,
    };
    assert_eq!(normalize_relative("CON", p).unwrap(), "CON");
    assert_eq!(
        normalize_relative("Notes/a:b.md", p).unwrap(),
        "Notes/a:b.md"
    );
    assert_eq!(normalize_relative("trailing.", p).unwrap(), "trailing.");
    // The drive-prefix rule is platform-independent: `a:` still looks like a volume.
    assert_eq!(
        normalize_relative("a:b.md", p).unwrap_err(),
        PathError::DrivePrefix
    );
    // Traversal is still refused regardless of platform policy.
    assert_eq!(
        normalize_relative("../x", p).unwrap_err(),
        PathError::ParentEscape
    );
}

#[test]
fn rejects_overlong_paths() {
    let (_td, root) = vault();
    let long = "a/".repeat(600) + "x.md";
    assert!(matches!(
        root.resolve(&long).unwrap_err(),
        PathError::TooLong { .. }
    ));
}

#[cfg(unix)]
#[test]
fn rejects_symlinked_file_pointing_outside_the_vault() {
    use std::os::unix::fs::symlink;
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("secret.txt"), "TOP SECRET").unwrap();

    let td = TempDir::new().unwrap();
    symlink(outside.path().join("secret.txt"), td.path().join("leak.md")).unwrap();
    let root = VaultRoot::open(td.path()).unwrap();

    assert_eq!(
        root.resolve("leak.md").unwrap_err(),
        PathError::SymlinkNotFollowed
    );
}

#[cfg(unix)]
#[test]
fn rejects_path_through_symlinked_directory() {
    use std::os::unix::fs::symlink;
    let outside = TempDir::new().unwrap();
    fs::create_dir_all(outside.path().join("etc")).unwrap();
    fs::write(outside.path().join("etc/passwd"), "root:x:0:0").unwrap();

    let td = TempDir::new().unwrap();
    symlink(outside.path(), td.path().join("escape")).unwrap();
    let root = VaultRoot::open(td.path()).unwrap();

    assert_eq!(
        root.resolve("escape/etc/passwd").unwrap_err(),
        PathError::SymlinkNotFollowed
    );
}

#[cfg(unix)]
#[test]
fn following_symlinks_still_requires_the_target_to_be_inside_the_vault() {
    use std::os::unix::fs::symlink;
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("secret.txt"), "TOP SECRET").unwrap();

    let td = TempDir::new().unwrap();
    fs::write(td.path().join("real.md"), "inside").unwrap();
    symlink(outside.path().join("secret.txt"), td.path().join("leak.md")).unwrap();
    symlink(td.path().join("real.md"), td.path().join("ok.md")).unwrap();

    let root = VaultRoot::open_with(
        td.path(),
        PathPolicy {
            windows_semantics: true,
            follow_symlinks: true,
        },
    )
    .unwrap();

    // Escaping symlink is refused even in follow mode.
    assert_eq!(root.resolve("leak.md").unwrap_err(), PathError::OutsideRoot);
    // In-vault symlink is fine.
    assert!(root.resolve("ok.md").is_ok());
}

#[test]
fn resolve_absolute_refuses_paths_outside_the_vault() {
    let (_td, root) = vault();
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("x.md"), "x").unwrap();
    assert_eq!(
        root.resolve_absolute(outside.path().join("x.md"))
            .unwrap_err(),
        PathError::OutsideRoot
    );
    assert_eq!(
        root.resolve_absolute(root.path().join("Notes/a.md"))
            .unwrap()
            .rel(),
        "Notes/a.md"
    );
}

#[test]
fn sibling_directory_with_shared_prefix_is_not_inside_the_vault() {
    // Guards against a `starts_with` on raw strings: `/tmp/vault-evil` must not
    // be considered inside `/tmp/vault`.
    let base = TempDir::new().unwrap();
    fs::create_dir_all(base.path().join("vault")).unwrap();
    fs::create_dir_all(base.path().join("vault-evil")).unwrap();
    fs::write(base.path().join("vault-evil/x.md"), "x").unwrap();
    let root = VaultRoot::open(base.path().join("vault")).unwrap();
    assert_eq!(
        root.resolve_absolute(base.path().join("vault-evil/x.md"))
            .unwrap_err(),
        PathError::OutsideRoot
    );
}

#[test]
fn ancestor_dirs_walks_root_first() {
    let (_td, root) = vault();
    let p = root.resolve("Notes/Sub/deep.md").unwrap();
    assert_eq!(
        p.ancestor_dirs(),
        vec!["".to_string(), "Notes".into(), "Notes/Sub".into()]
    );
    let top = root.resolve("top.md").unwrap();
    assert_eq!(top.ancestor_dirs(), vec!["".to_string()]);
}

#[test]
fn ci_key_folds_case_and_normalises_unicode() {
    let (_td, root) = vault();
    // U+00E9 (precomposed) and e + U+0301 (decomposed) must collide.
    let a = root.resolve("Caf\u{00E9}.md").unwrap();
    let b = root.resolve("cafe\u{0301}.md").unwrap();
    assert_eq!(a.ci_key(), b.ci_key());
}

mod props {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// Whatever the input, the output is either an error or a path that
        /// contains no `..`, is not absolute, and stays under the root.
        #[test]
        fn resolution_never_escapes(input in r#"[a-zA-Z0-9._/\\:%\-\u{00e9} ]{0,80}"#) {
            let td = TempDir::new().unwrap();
            let root = VaultRoot::open(td.path()).unwrap();
            if let Ok(p) = root.resolve(&input) {
                // No `..` *segment*; `a..b` is a perfectly ordinary file name.
                prop_assert!(
                    !p.rel().split('/').any(|s| s == ".."),
                    "rel contained a .. segment: {}", p.rel()
                );
                prop_assert!(!p.rel().starts_with('/'));
                prop_assert!(!p.rel().contains('\\'));
                prop_assert!(p.abs().starts_with(root.path()), "escaped: {}", p.abs().display());
                // Round-tripping the absolute path must recover the same relative path.
                let back = root.resolve_absolute(p.abs()).unwrap();
                prop_assert_eq!(back.rel(), p.rel());
            }
        }

        /// Traversal is refused no matter how it is padded or interleaved.
        #[test]
        fn dotdot_is_always_refused(
            pre in "[a-z/]{0,20}",
            post in "[a-z/]{0,20}",
        ) {
            let td = TempDir::new().unwrap();
            let root = VaultRoot::open(td.path()).unwrap();
            let candidate = format!("{pre}/../{post}");
            prop_assert!(root.resolve(&candidate).is_err());
        }

        /// Normalisation is idempotent: re-resolving a resolved path is a no-op.
        #[test]
        fn normalisation_is_idempotent(input in "[a-zA-Z0-9._/]{0,60}") {
            let policy = PathPolicy::default();
            if let Ok(once) = normalize_relative(&input, policy) {
                let twice = normalize_relative(&once, policy).unwrap();
                prop_assert_eq!(once, twice);
            }
        }
    }
}
