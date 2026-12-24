//! NB-072 — the performance targets from §22, as assertions.
//!
//! A benchmark nobody reads does not stop a regression. These are tests: they
//! run on every `cargo test`, and they fail when an operation gets an order of
//! magnitude slower.
//!
//! The thresholds are deliberately loose — several times the §22 target — for
//! two reasons. Shared CI runners are slow and variable, and a timing test that
//! flakes gets deleted. What these catch is the failure that matters: a change
//! that turns an indexed lookup into a scan, or a render into a re-parse of the
//! whole vault. The precise numbers live in `benches/vault_perf.rs`.

use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use nb_core::index::{full_scan, Index};
use nb_core::notes::{LinkMap, VaultLinkResolver};
use nb_core::render::{render_markdown, RenderContext};
use nb_core::vault::{IgnoreConfig, IgnoreSet, VaultRoot};

/// Smaller than the plan's 5k so the suite stays quick; thresholds are scaled
/// against the §22 target rather than against this number, so they stay
/// conservative.
const NOTES: usize = 1_500;

fn note_body(i: usize) -> String {
    let topic = ["ferrets", "roadmap", "budget", "syntax", "gardening"][i % 5];
    format!(
        "---\ntitle: Note {i}\ntags: [{topic}]\n---\n\n# Note {i}\n\n\
         About {topic}. See [[Notes/note-{}]].\n\n{}\n",
        (i + 7) % NOTES,
        "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(8),
    )
}

struct Vault {
    _dir: tempfile::TempDir,
    _cache: tempfile::TempDir,
    #[allow(dead_code)] // Kept so a future test can re-scan without rebuilding.
    root: VaultRoot,
    index: Mutex<Index>,
    build_time: Duration,
}

fn build() -> Vault {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("Notes")).expect("mkdir");
    for i in 0..NOTES {
        std::fs::write(dir.path().join(format!("Notes/note-{i}.md")), note_body(i)).expect("write");
    }
    let root = VaultRoot::open(dir.path()).expect("root");
    let cache = tempfile::tempdir().expect("cache");
    let ignores = IgnoreSet::new(&IgnoreConfig {
        patterns: Vec::new(),
        show_ignored: false,
    });

    let (mut index, _) = Index::open(cache.path().join("index.sqlite")).expect("open");
    let started = Instant::now();
    full_scan(&mut index, &root, &ignores, |_| {}).expect("scan");
    let build_time = started.elapsed();

    Vault {
        _dir: dir,
        _cache: cache,
        root,
        index: Mutex::new(index),
        build_time,
    }
}

/// The fixture writes and indexes 1,500 files. Building it once and sharing it
/// keeps the tests from measuring each other's disk and CPU contention:
/// previously four tests ran four full scans at once, which made the full-scan
/// threshold flaky on slower shared runners. `OnceLock` also makes the
/// recorded `build_time` an isolated, single build.
fn vault() -> &'static Vault {
    static VAULT: OnceLock<Vault> = OnceLock::new();
    VAULT.get_or_init(build)
}

fn index(vault: &'static Vault) -> MutexGuard<'static, Index> {
    vault.index.lock().unwrap_or_else(|e| e.into_inner())
}

/// The median of several runs, so one scheduling hiccup does not fail a build.
fn median<F: FnMut()>(runs: usize, mut body: F) -> Duration {
    let mut times: Vec<Duration> = (0..runs)
        .map(|_| {
            let started = Instant::now();
            body();
            started.elapsed()
        })
        .collect();
    times.sort();
    times[times.len() / 2]
}

#[test]
fn a_full_scan_of_a_mid_sized_vault_is_not_pathological() {
    let vault = vault();
    // §22: 5k notes in under 15 s cold. 1.5k in under 30 s leaves enormous
    // headroom for a slow runner while still catching an accidental O(n²).
    // Shared Windows runners have slower disk and noisier CPU scheduling, so
    // they get a wider limit; an O(n²) indexer would still take minutes.
    let limit = if cfg!(windows) {
        Duration::from_secs(60)
    } else {
        Duration::from_secs(30)
    };
    assert!(
        vault.build_time < limit,
        "indexing {NOTES} notes took {:?} (limit {limit:?})",
        vault.build_time
    );
    assert_eq!(index(vault).all_files().expect("files").len(), NOTES);
}

#[test]
fn full_text_search_stays_indexed() {
    let vault = vault();
    // §22: under 100 ms. A term appearing in a fifth of the corpus is the
    // worst realistic case.
    let elapsed = median(5, || {
        index(vault).search("ferrets", 20).expect("search");
    });
    assert!(
        elapsed < Duration::from_millis(500),
        "search took {elapsed:?}"
    );

    // A phrase query goes through the same index; a regression here usually
    // means the query stopped using FTS and started scanning.
    let phrase = median(5, || {
        index(vault)
            .search("\"consectetur adipiscing\"", 20)
            .expect("search");
    });
    assert!(
        phrase < Duration::from_millis(500),
        "phrase search took {phrase:?}"
    );
}

#[test]
fn quick_open_stays_interactive() {
    let vault = vault();
    // §22: under 50 ms. This one walks every path and scores it, so it is the
    // most likely to degrade as a vault grows.
    let elapsed = median(5, || {
        index(vault).quick_open("nt99", 20).expect("quick open");
    });
    assert!(
        elapsed < Duration::from_millis(300),
        "quick open took {elapsed:?}"
    );
}

#[test]
fn backlinks_are_a_lookup_not_a_scan() {
    let vault = vault();
    let elapsed = median(5, || {
        index(vault)
            .backlinks("Notes/note-100.md")
            .expect("backlinks");
    });
    assert!(
        elapsed < Duration::from_millis(200),
        "backlinks took {elapsed:?}"
    );
}

#[test]
fn rendering_a_note_is_fast_enough_for_every_keystroke() {
    let map = LinkMap::from_paths((0..NOTES).map(|i| format!("Notes/note-{i}.md")));
    let resolver = VaultLinkResolver::new(map);
    let source = note_body(1);
    // §22: preview refresh under 200 ms end to end, of which the render is one
    // part. Under 100 ms here leaves room for IPC and paint.
    let elapsed = median(9, || {
        render_markdown(
            &source,
            &RenderContext {
                from_dir: "Notes",
                resolver: &resolver,
                highlight_code: true,
            },
        );
    });
    assert!(
        elapsed < Duration::from_millis(100),
        "render took {elapsed:?}"
    );
}

/// Link resolution consults a map, not the filesystem. If this ever became a
/// directory walk it would show up as a render that scales with vault size.
#[test]
fn link_resolution_does_not_scale_with_vault_size() {
    let small = VaultLinkResolver::new(LinkMap::from_paths(
        (0..50).map(|i| format!("Notes/note-{i}.md")),
    ));
    let large = VaultLinkResolver::new(LinkMap::from_paths(
        (0..20_000).map(|i| format!("Notes/note-{i}.md")),
    ));
    let source = note_body(1);
    let ctx = |r: &dyn nb_core::notes::LinkResolver| {
        let _ = render_markdown(
            &source,
            &RenderContext {
                from_dir: "Notes",
                resolver: r,
                highlight_code: false,
            },
        );
    };

    let small_time = median(9, || ctx(&small));
    let large_time = median(9, || ctx(&large));
    // A 400× bigger vault must not make one render measurably slower. The
    // allowance is generous because both numbers are tiny and noisy.
    assert!(
        large_time < small_time * 4 + Duration::from_millis(20),
        "render slowed from {small_time:?} to {large_time:?} as the vault grew 400×"
    );
}
