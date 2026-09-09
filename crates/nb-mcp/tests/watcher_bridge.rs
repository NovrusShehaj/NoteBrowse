//! NB-061 — an MCP write is a normal filesystem write the app watcher can see.
//!
//! The running desktop app is not launched here. The watcher is the same
//! `VaultWatcher` the host uses, and `write_note` is the same tool an MCP
//! client calls. If this passes, an external agent writing through
//! `notebrowse-mcp` is indistinguishable from Vim as far as the UI is concerned.

use std::sync::{mpsc, Arc};
use std::time::Duration;

use nb_core::vault::{IgnoreSet, VaultRoot, VaultWatcher, WriteJournal};
use nb_mcp::audit::AuditSink;
use nb_mcp::policy::{Mode, Policy, PolicyFile};
use nb_mcp::vault::VaultSession;

fn wait_for(
    rx: &mpsc::Receiver<Vec<nb_core::vault::VaultChange>>,
    mut pred: impl FnMut(&nb_core::vault::VaultChange) -> bool,
) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        if let Ok(batch) = rx.recv_timeout(Duration::from_millis(400)) {
            if batch.iter().any(&mut pred) {
                return true;
            }
        }
    }
    false
}

#[test]
fn an_mcp_write_is_reported_by_the_vault_watcher() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("Seed.md"), "# seed\n").unwrap();
    let cache = tempfile::tempdir().expect("cache");

    let session = VaultSession::open(
        dir.path(),
        Policy::with_file(Mode::Write, PolicyFile::default()),
        cache.path(),
        AuditSink::disabled(),
    )
    .expect("open MCP session");

    let (tx, rx) = mpsc::channel();
    let _watcher = VaultWatcher::start(
        VaultRoot::open(dir.path()).expect("root"),
        Arc::new(IgnoreSet::empty()),
        Arc::new(WriteJournal::new()),
        move |batch| {
            let _ = tx.send(batch);
        },
    )
    .expect("start watcher");

    std::thread::sleep(Duration::from_millis(800));
    std::fs::write(dir.path().join("Warmup.md"), "w").unwrap();
    let _ = wait_for(&rx, |c| c.paths().contains(&"Warmup.md"));
    while rx.try_recv().is_ok() {}

    session
        .write_note("FromMcp.md", "# written by MCP\n", None)
        .expect("MCP write");

    let seen = wait_for(&rx, |c| c.paths().contains(&"FromMcp.md"));
    assert!(
        seen,
        "the vault watcher must see a file written through write_note"
    );
    assert!(dir.path().join("FromMcp.md").is_file());
}
