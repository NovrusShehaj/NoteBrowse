//! Building the link map for an open vault.
//!
//! The resolution *rules* live in `nb_core::notes::resolver`, shared with the
//! MCP server so an external agent follows a link to the same file NoteBrowse
//! would open. What is host-specific is where the list of paths comes from:
//! the search index once it has scanned, and a tree walk before that.

use std::sync::Arc;

pub use nb_core::notes::{LinkMap, VaultLinkResolver as CoreResolver};
use nb_core::vault::walk_files;

use crate::state::OpenVault;

/// The map, built from whichever source is ready.
pub fn build_link_map(vault: &OpenVault) -> LinkMap {
    let mut map = LinkMap::default();

    // Once the index has scanned the vault it already knows every file, so
    // there is no reason to walk the tree a second time. Before that, walk.
    let from_index = vault.index.is_ready()
        && vault
            .index
            .with(|index| index.all_files())
            .map(|files| {
                for file in files {
                    map.add(&file.path);
                }
            })
            .is_ok();

    if !from_index {
        let ignores = vault.ignores();
        walk_files(&vault.root, &ignores, |rel, _meta| map.add(rel));
    }
    map.finish();
    map
}

/// The resolver for an open vault, holding the shared map alive.
pub struct VaultLinkResolver(CoreResolver<Arc<LinkMap>>);

impl VaultLinkResolver {
    pub fn new(vault: &Arc<OpenVault>) -> Self {
        Self(CoreResolver::new(vault.link_map()))
    }
}

impl nb_core::notes::LinkResolver for VaultLinkResolver {
    fn resolve(
        &self,
        target: &str,
        from_dir: &str,
        kind: nb_core::notes::LinkKind,
    ) -> nb_core::notes::Resolution {
        self.0.resolve(target, from_dir, kind)
    }
}
