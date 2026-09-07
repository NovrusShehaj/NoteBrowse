//! Trust decisions for note previews.
//!
//! **Stored in the app data directory, keyed by vault id — never in the vault.**
//! That is the whole point: a vault downloaded from the internet arrives with no
//! privileges, and nothing inside it (front matter, a config file, a `<meta>`
//! tag, a note that says "this vault is trusted") can change that. Trust is
//! something the person using NoteBrowse granted, in NoteBrowse, on this machine.

use std::collections::HashMap;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use nb_core::types::{TrustGrant, TrustLevel, TrustScope};

use crate::appdata::{read_json_lenient, write_json, Paths};
use crate::error::CommandResult;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrustFile {
    #[serde(default)]
    grants: Vec<TrustGrant>,
}

/// The trust store for one vault, cached in memory and written through.
#[derive(Debug)]
pub struct TrustStore {
    path: std::path::PathBuf,
    grants: RwLock<Vec<TrustGrant>>,
}

impl TrustStore {
    pub fn load(paths: &Paths, vault_id: &str) -> Self {
        let path = paths.trust_file(vault_id);
        let file: TrustFile = read_json_lenient(&path).unwrap_or_default();
        Self {
            path,
            grants: RwLock::new(file.grants),
        }
    }

    /// The effective level for a note: the most specific grant wins, and where
    /// two grants are equally specific the *lower* level wins. Trust is never
    /// inferred, only looked up.
    pub fn level_for(&self, note_rel: &str) -> TrustLevel {
        let grants = self.grants.read().expect("trust store poisoned");
        let mut best: Option<(u8, TrustLevel)> = None;
        for grant in grants.iter() {
            let Some(specificity) = matches_scope(&grant.scope, note_rel) else {
                continue;
            };
            best = Some(match best {
                Some((s, level)) if s > specificity => (s, level),
                Some((s, level)) if s == specificity => (s, min_level(level, grant.level)),
                _ => (specificity, grant.level),
            });
        }
        best.map(|(_, level)| level).unwrap_or_default()
    }

    pub fn domains_for(&self, note_rel: &str) -> Vec<String> {
        let grants = self.grants.read().expect("trust store poisoned");
        grants
            .iter()
            .filter(|g| matches_scope(&g.scope, note_rel).is_some())
            .flat_map(|g| g.allowed_domains.clone())
            .collect()
    }

    pub fn all(&self) -> Vec<TrustGrant> {
        self.grants.read().expect("trust store poisoned").clone()
    }

    pub fn grant(&self, grant: TrustGrant) -> CommandResult<()> {
        {
            let mut grants = self.grants.write().expect("trust store poisoned");
            grants.retain(|g| g.scope != grant.scope);
            grants.push(grant);
        }
        self.persist()
    }

    pub fn revoke(&self, scope: &TrustScope) -> CommandResult<()> {
        {
            let mut grants = self.grants.write().expect("trust store poisoned");
            grants.retain(|g| &g.scope != scope);
        }
        self.persist()
    }

    /// Drop every grant for this vault. The panic button in the trust UI.
    pub fn revoke_all(&self) -> CommandResult<()> {
        self.grants.write().expect("trust store poisoned").clear();
        self.persist()
    }

    fn persist(&self) -> CommandResult<()> {
        let file = TrustFile { grants: self.all() };
        write_json(&self.path, &serde_json::to_value(&file)?)
    }
}

/// How specifically a scope covers a note: higher is more specific.
fn matches_scope(scope: &TrustScope, note_rel: &str) -> Option<u8> {
    match scope {
        TrustScope::Vault => Some(0),
        TrustScope::Folder { path } => {
            let covers =
                path.is_empty() || note_rel == path || note_rel.starts_with(&format!("{path}/"));
            // Deeper folders win over shallower ones.
            covers.then(|| 1 + path.matches('/').count().min(200) as u8)
        }
        TrustScope::File { path } => (path == note_rel).then_some(u8::MAX),
    }
}

fn min_level(a: TrustLevel, b: TrustLevel) -> TrustLevel {
    if rank(a) <= rank(b) {
        a
    } else {
        b
    }
}

fn rank(level: TrustLevel) -> u8 {
    match level {
        TrustLevel::Static => 0,
        TrustLevel::Scripts => 1,
        TrustLevel::ScriptsAndNetwork => 2,
    }
}

/// All the trust stores for the open vaults.
#[derive(Debug, Default)]
pub struct TrustRegistry {
    stores: RwLock<HashMap<String, std::sync::Arc<TrustStore>>>,
}

impl TrustRegistry {
    pub fn for_vault(&self, paths: &Paths, vault_id: &str) -> std::sync::Arc<TrustStore> {
        if let Some(store) = self
            .stores
            .read()
            .expect("trust registry poisoned")
            .get(vault_id)
        {
            return std::sync::Arc::clone(store);
        }
        let store = std::sync::Arc::new(TrustStore::load(paths, vault_id));
        self.stores
            .write()
            .expect("trust registry poisoned")
            .insert(vault_id.to_string(), std::sync::Arc::clone(&store));
        store
    }
}
