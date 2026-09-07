//! Resolving wikilinks and relative links.
//!
//! The rules are the plan's: exact vault-relative path, then a unique basename
//! match for wikilinks and embeds. Shared by the desktop host and the MCP
//! server so an external agent resolves a link to the same file NoteBrowse
//! would open — two implementations of this would be two sets of link rules.
//!
//! Resolution is *not* a permission check. A resolved link is still just a
//! path, and every caller validates it through `VaultRoot::resolve` before
//! reading anything.

use std::collections::HashMap;

use super::links::{
    is_external, join_relative, normalize_target, LinkKind, LinkResolver, Resolution,
};

/// Vault paths indexed the ways a link can name them.
#[derive(Debug, Default, Clone)]
pub struct LinkMap {
    /// Lowercased vault-relative path → real path.
    by_path: HashMap<String, String>,
    /// Lowercased file stem → every path with that stem, in vault order.
    by_stem: HashMap<String, Vec<String>>,
}

impl LinkMap {
    /// Build from a list of vault-relative paths.
    pub fn from_paths(paths: impl IntoIterator<Item = String>) -> Self {
        let mut map = LinkMap::default();
        for rel in paths {
            map.add(&rel);
        }
        for paths in map.by_stem.values_mut() {
            paths.sort();
        }
        map
    }

    pub fn add(&mut self, rel: &str) {
        self.by_path.insert(rel.to_lowercase(), rel.to_string());
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
        self.by_stem
            .entry(stem.to_lowercase())
            .or_default()
            .push(rel.to_string());
    }

    /// Sort each stem bucket so an ambiguous match is resolved deterministically.
    pub fn finish(&mut self) {
        for paths in self.by_stem.values_mut() {
            paths.sort();
        }
    }

    pub fn exact(&self, candidate: &str) -> Option<&String> {
        self.by_path.get(&candidate.to_lowercase())
    }

    pub fn by_stem(&self, stem: &str) -> Option<&Vec<String>> {
        self.by_stem.get(&stem.to_lowercase())
    }

    pub fn len(&self) -> usize {
        self.by_path.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_path.is_empty()
    }
}

/// The resolver both hosts use.
#[derive(Debug, Clone)]
pub struct VaultLinkResolver<M> {
    map: M,
}

impl<M: AsRef<LinkMap>> VaultLinkResolver<M> {
    pub fn new(map: M) -> Self {
        Self { map }
    }
}

impl AsRef<LinkMap> for LinkMap {
    fn as_ref(&self) -> &LinkMap {
        self
    }
}

impl<M: AsRef<LinkMap>> LinkResolver for VaultLinkResolver<M> {
    fn resolve(&self, target: &str, from_dir: &str, kind: LinkKind) -> Resolution {
        let map = self.map.as_ref();
        if is_external(target) {
            return Resolution::External {
                url: target.to_string(),
            };
        }
        let normalized = normalize_target(target);
        if normalized.is_empty() {
            return Resolution::Unresolved {
                target: target.to_string(),
            };
        }
        let joined = join_relative(from_dir, &normalized);

        // 1. An exact path, with and without the implied Markdown extension.
        for candidate in [
            joined.clone(),
            format!("{joined}.md"),
            normalized.clone(),
            format!("{normalized}.md"),
        ] {
            if let Some(found) = map.exact(&candidate) {
                return Resolution::Internal {
                    path: found.clone(),
                };
            }
        }

        // 2. A basename match. Only wikilinks and embeds get this: a relative
        //    Markdown link that misses is a broken relative link, not an
        //    invitation to search the vault for something similarly named.
        if matches!(kind, LinkKind::Wiki | LinkKind::Embed) {
            let name = normalized.rsplit('/').next().unwrap_or(&normalized);
            let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
            if let Some(paths) = map.by_stem(stem) {
                if let Some(first) = paths.first() {
                    return if paths.len() > 1 {
                        Resolution::Ambiguous {
                            path: first.clone(),
                            candidates: paths.clone(),
                        }
                    } else {
                        Resolution::Internal {
                            path: first.clone(),
                        }
                    };
                }
            }
        }

        Resolution::Unresolved {
            target: target.to_string(),
        }
    }
}
