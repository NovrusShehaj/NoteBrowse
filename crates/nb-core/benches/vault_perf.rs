//! NB-072 — benchmarks for the numbers in §22 of the plan.
//!
//! These measure the operations a user waits on: search, quick open, and the
//! Markdown render that runs on every keystroke in split view. The vault is
//! synthetic but the shape is realistic — a few thousand notes, a mix of sizes,
//! links between them — because FTS behaviour depends on corpus size and a
//! benchmark over ten notes measures nothing.
//!
//! Run with `cargo bench -p nb-core`. The assertions live in
//! `tests/performance.rs`; this file only measures.

use std::hint::black_box;

use criterion::{criterion_group, criterion_main, BatchSize, Criterion};
use nb_core::index::{full_scan, Index};
use nb_core::notes::{LinkMap, VaultLinkResolver};
use nb_core::render::{render_markdown, RenderContext};
use nb_core::vault::{IgnoreConfig, IgnoreSet, VaultRoot};

/// Notes in the synthetic vault. The plan's target is 5k; 2k keeps a full
/// `cargo bench` run tolerable while staying well past the point where FTS
/// stops being trivially fast.
const NOTES: usize = 2_000;

fn note_body(i: usize) -> String {
    let topic = ["ferrets", "roadmap", "budget", "syntax", "gardening"][i % 5];
    let neighbour = (i + 7) % NOTES;
    format!(
        "---\ntitle: Note {i}\ntags: [{topic}, batch{}]\n---\n\n\
         # Note {i}\n\n\
         This note is about {topic}. It links to [[Notes/note-{neighbour}]] and to \
         [a relative one](./note-{neighbour}.md).\n\n\
         ## Detail\n\n\
         {filler}\n\n\
         ```rust\nfn main() {{ println!(\"{topic}\"); }}\n```\n\n\
         | column | value |\n|---|---|\n| {topic} | {i} |\n",
        i % 20,
        filler = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(8),
    )
}

fn build_vault() -> (tempfile::TempDir, VaultRoot) {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("Notes")).expect("mkdir");
    for i in 0..NOTES {
        std::fs::write(dir.path().join(format!("Notes/note-{i}.md")), note_body(i))
            .expect("write note");
    }
    let root = VaultRoot::open(dir.path()).expect("vault root");
    (dir, root)
}

fn indexed(root: &VaultRoot, at: &std::path::Path) -> Index {
    let ignores = IgnoreSet::new(&IgnoreConfig {
        patterns: Vec::new(),
        show_ignored: false,
    });
    let (mut index, _) = Index::open(at).expect("open index");
    full_scan(&mut index, root, &ignores, |_| {}).expect("scan");
    index
}

fn bench_index(c: &mut Criterion) {
    let (dir, root) = build_vault();
    let cache = tempfile::tempdir().expect("cache");
    let index = indexed(&root, &cache.path().join("bench.sqlite"));

    let mut group = c.benchmark_group("index");
    // Target: full-text search over 5k notes in under 100 ms.
    group.bench_function("search/common term", |b| {
        b.iter(|| black_box(index.search("ferrets", 20).expect("search")))
    });
    group.bench_function("search/phrase", |b| {
        b.iter(|| {
            black_box(
                index
                    .search("\"consectetur adipiscing\"", 20)
                    .expect("search"),
            )
        })
    });
    group.bench_function("search/rare term", |b| {
        b.iter(|| black_box(index.search("note-1999", 20).expect("search")))
    });
    // Target: quick open in under 50 ms.
    group.bench_function("quick_open/fuzzy", |b| {
        b.iter(|| black_box(index.quick_open("nt19", 20).expect("quick open")))
    });
    group.bench_function("backlinks", |b| {
        b.iter(|| black_box(index.backlinks("Notes/note-100.md").expect("backlinks")))
    });
    group.finish();

    // Cold index build. Its own group because it is orders of magnitude slower
    // and would otherwise drag the sampling configuration for everything else.
    let mut build = c.benchmark_group("index-build");
    build.sample_size(10);
    build.bench_function("full scan", |b| {
        b.iter_batched(
            || tempfile::tempdir().expect("tempdir"),
            |cache| black_box(indexed(&root, &cache.path().join("i.sqlite"))),
            BatchSize::PerIteration,
        )
    });
    build.finish();
    drop(dir);
}

fn bench_render(c: &mut Criterion) {
    let map = LinkMap::from_paths((0..NOTES).map(|i| format!("Notes/note-{i}.md")));
    let resolver = VaultLinkResolver::new(map);
    let small = note_body(1);
    let large = note_body(1).repeat(40);

    let mut group = c.benchmark_group("render");
    // Target: preview refresh under 200 ms end to end, of which this is the
    // part that runs on every keystroke.
    for (name, source) in [("typical note", &small), ("large note", &large)] {
        group.bench_function(name, |b| {
            b.iter(|| {
                black_box(render_markdown(
                    source,
                    &RenderContext {
                        from_dir: "Notes",
                        resolver: &resolver,
                        highlight_code: true,
                    },
                ))
            })
        });
    }
    // Highlighting is the expensive half; measured separately so a regression
    // can be attributed.
    group.bench_function("typical note, no highlighting", |b| {
        b.iter(|| {
            black_box(render_markdown(
                &small,
                &RenderContext {
                    from_dir: "Notes",
                    resolver: &resolver,
                    highlight_code: false,
                },
            ))
        })
    });
    group.finish();
}

criterion_group!(benches, bench_index, bench_render);
criterion_main!(benches);
