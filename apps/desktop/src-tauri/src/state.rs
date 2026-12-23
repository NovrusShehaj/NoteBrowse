//! The host's view of what is open.
//!
//! A vault is opened once and shared; every command looks its vault up by id
//! and works through the [`VaultRoot`] stored here. Commands never take a
//! filesystem path from the UI except when opening a vault, and that one path
//! is turned into a `VaultRoot` immediately.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use nb_core::vault::io::{VaultWriteLock, WriteJournal};
use nb_core::vault::path::{PathPolicy, VaultRoot};
use nb_core::vault::snapshots::{SnapshotConfig, SnapshotStore};
use nb_core::vault::tree::LAZY_THRESHOLD;
use nb_core::vault::{walk_files, IgnoreConfig, IgnoreSet, VaultChange, VaultWatcher};

use crate::appdata::Paths;
use crate::error::{CommandError, CommandResult};
use crate::indexing::IndexService;
use crate::links::LinkMap;
use crate::trust::TrustRegistry;

pub const VAULT_DIR: &str = ".notebrowse";
pub const VAULT_MANIFEST: &str = ".notebrowse/vault.json";
pub const WORKSPACE_FILE: &str = ".notebrowse/workspace.json";

/// `<vault>/.notebrowse/vault.json`. The id is a stable key for everything the
/// app stores *outside* the vault; it grants nothing by itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultManifest {
    pub id: String,
    pub version: u32,
}

/// `<vault>/.notebrowse/workspace.json`: settings that travel with the vault.
///
/// Everything here is a *preference*. Nothing in this file can widen what
/// NoteBrowse is allowed to do, which is why it is safe for a vault to carry it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct WorkspaceConfig {
    /// User ignore globs, layered on top of the built-in ones.
    pub ignore: Vec<String>,
    /// Notes pinned in the explorer.
    pub pinned: Vec<String>,
    /// Extension → default view mode ("source" | "preview" | "split").
    pub default_view: HashMap<String, String>,
    pub show_ignored: bool,
}

/// A vault that is open right now.
pub struct OpenVault {
    pub id: String,
    pub root: VaultRoot,
    pub name: String,
    /// Absolute path, for display in the title bar and recent list only.
    pub display_path: String,
    pub ignores: RwLock<Arc<IgnoreSet>>,
    pub workspace: RwLock<WorkspaceConfig>,
    pub journal: Arc<WriteJournal>,
    pub write_lock: VaultWriteLock,
    pub snapshots: SnapshotStore,
    /// Undo records for change sets applied in this session, newest last.
    /// Session-scoped on purpose: an undo restores from snapshots, and the
    /// snapshot store has its own retention.
    pub undos: RwLock<Vec<nb_core::changeset::UndoRecord>>,
    /// Unsaved editor buffers, so the preview can render what the user is
    /// looking at rather than what is on disk.
    pub drafts: RwLock<HashMap<String, String>>,
    /// Vault paths indexed for link resolution, rebuilt after any change.
    link_map: RwLock<Option<Arc<LinkMap>>>,
    /// The search index and its worker thread.
    pub index: IndexService,
    /// True for vaults large enough that the explorer fetches directories on
    /// demand instead of walking the tree.
    pub lazy: bool,
    pub file_count: usize,
    watcher: Mutex<Option<VaultWatcher>>,
    pub trash_dir: PathBuf,
}

impl OpenVault {
    pub fn ignores(&self) -> Arc<IgnoreSet> {
        Arc::clone(&self.ignores.read().expect("ignores poisoned"))
    }

    pub fn workspace(&self) -> WorkspaceConfig {
        self.workspace.read().expect("workspace poisoned").clone()
    }

    /// The link map, built on first use and dropped whenever the vault changes.
    pub fn link_map(self: &Arc<Self>) -> Arc<LinkMap> {
        if let Some(map) = self.link_map.read().expect("link map poisoned").as_ref() {
            return Arc::clone(map);
        }
        let map = Arc::new(crate::links::build_link_map(self));
        *self.link_map.write().expect("link map poisoned") = Some(Arc::clone(&map));
        map
    }

    pub fn invalidate_link_map(&self) {
        *self.link_map.write().expect("link map poisoned") = None;
    }

    pub fn draft(&self, rel: &str) -> Option<String> {
        self.drafts
            .read()
            .expect("drafts poisoned")
            .get(rel)
            .cloned()
    }

    pub fn set_draft(&self, rel: &str, content: Option<String>) {
        let mut g = self.drafts.write().expect("drafts poisoned");
        match content {
            Some(c) => {
                g.insert(rel.to_string(), c);
            }
            None => {
                g.remove(rel);
            }
        }
    }

    /// Drop a draft only if it still matches what was just saved. A keystroke
    /// that arrived while the write was running stays in the draft until the
    /// next save instead of being cleared by the older write.
    pub fn clear_draft_if(&self, rel: &str, saved: &str) {
        let mut g = self.drafts.write().expect("drafts poisoned");
        if g.get(rel).map(String::as_str) == Some(saved) {
            g.remove(rel);
        }
    }

    /// Rebuild the ignore matcher and restart the watcher so both agree.
    pub fn set_workspace(&self, app: &AppHandle, config: WorkspaceConfig) -> CommandResult<()> {
        let ignores = Arc::new(IgnoreSet::new(&IgnoreConfig {
            patterns: config.ignore.clone(),
            show_ignored: config.show_ignored,
        }));
        *self.workspace.write().expect("workspace poisoned") = config.clone();
        *self.ignores.write().expect("ignores poisoned") = Arc::clone(&ignores);
        self.write_workspace(&config)?;
        self.start_watcher(app)?;
        Ok(())
    }

    pub fn write_workspace(&self, config: &WorkspaceConfig) -> CommandResult<()> {
        let path = self.root.resolve(WORKSPACE_FILE)?;
        if let Some(parent) = path.abs().parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(config)?;
        nb_core::vault::io::write_atomic_journaled(
            &path,
            &bytes,
            &nb_core::vault::WriteGuard::Force,
            Some(&self.journal),
        )?;
        Ok(())
    }

    /// (Re)start the filesystem watcher. Replacing the old watcher drops it,
    /// which stops its thread.
    pub fn start_watcher(&self, app: &AppHandle) -> CommandResult<()> {
        let handle = app.clone();
        let vault_id = self.id.clone();
        let watcher = VaultWatcher::start(
            VaultRoot::open_with(self.root.path(), self.root.policy())?,
            self.ignores(),
            Arc::clone(&self.journal),
            move |changes: Vec<VaultChange>| {
                if changes.is_empty() {
                    return;
                }
                // A moved or renamed note changes what a wikilink resolves to,
                // and what the index should contain.
                if let Some(state) = handle.try_state::<AppState>() {
                    if let Ok(vault) = state.vault(&vault_id) {
                        vault.invalidate_link_map();
                        vault.index.apply(changes.clone());
                    }
                }
                let payload = VaultChangedEvent {
                    vault_id: vault_id.clone(),
                    changes,
                };
                if let Err(e) = handle.emit("vault:changed", payload) {
                    tracing::warn!(error = %e, "could not deliver vault:changed");
                }
            },
        )
        .map_err(|e| CommandError::internal(format!("could not watch the vault folder: {e}")))?;
        *self.watcher.lock().expect("watcher poisoned") = Some(watcher);
        Ok(())
    }

    pub fn stop_watcher(&self) {
        *self.watcher.lock().expect("watcher poisoned") = None;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct VaultChangedEvent {
    pub vault_id: String,
    pub changes: Vec<VaultChange>,
}

/// Everything the host owns, shared by all commands.
pub struct AppState {
    pub paths: Paths,
    /// Trust decisions, per vault, read from the app data directory.
    pub trust: TrustRegistry,
    /// Compiled folder stylesheets, addressed by the hash of their inputs.
    /// Content-addressed, so one cache serves every open vault safely.
    pub styles: nb_core::styles::StyleCache,
    /// In-flight provider requests, so the user can cancel a turn.
    pub net: crate::commands::net::NetRegistry,
    vaults: RwLock<HashMap<String, Arc<OpenVault>>>,
}

impl AppState {
    pub fn new(paths: Paths) -> CommandResult<Self> {
        let styles = nb_core::styles::StyleCache::new(paths.cache_dir().join("styles"))?;
        Ok(Self {
            paths,
            trust: TrustRegistry::default(),
            styles,
            net: crate::commands::net::NetRegistry::default(),
            vaults: RwLock::new(HashMap::new()),
        })
    }

    pub fn vault(&self, id: &str) -> CommandResult<Arc<OpenVault>> {
        self.vaults
            .read()
            .expect("vaults poisoned")
            .get(id)
            .cloned()
            .ok_or_else(|| CommandError::unknown_vault(id))
    }

    pub fn insert(&self, vault: Arc<OpenVault>) {
        self.vaults
            .write()
            .expect("vaults poisoned")
            .insert(vault.id.clone(), vault);
    }

    pub fn remove(&self, id: &str) -> Option<Arc<OpenVault>> {
        self.vaults.write().expect("vaults poisoned").remove(id)
    }

    pub fn find_by_path(&self, path: &Path) -> Option<Arc<OpenVault>> {
        self.vaults
            .read()
            .expect("vaults poisoned")
            .values()
            .find(|v| Path::new(&v.display_path) == path)
            .cloned()
    }
}

/// Read `.notebrowse/vault.json`, or create it when `initialize` is set.
///
/// The boolean is true when the manifest was created just now, which is what
/// decides whether an empty folder gets starter content.
pub fn load_or_init_manifest(
    root: &VaultRoot,
    initialize: bool,
) -> CommandResult<(VaultManifest, bool)> {
    let manifest_path = root.resolve(VAULT_MANIFEST)?;
    if manifest_path.abs().is_file() {
        if let Ok(text) = fs::read_to_string(manifest_path.abs()) {
            if let Ok(m) = serde_json::from_str::<VaultManifest>(&text) {
                if !m.id.trim().is_empty() {
                    return Ok((m, false));
                }
            }
        }
        // A damaged manifest costs the vault its external metadata, not its
        // notes. Regenerate rather than refusing to open the folder.
        tracing::warn!("vault.json is unreadable; generating a new vault id");
    } else if !initialize {
        return Err(CommandError::new(
            "needs_init",
            "This folder is not a NoteBrowse vault yet.",
        ));
    }

    let manifest = VaultManifest {
        id: uuid::Uuid::new_v4().to_string(),
        version: 1,
    };
    let dir = root.resolve(VAULT_DIR)?;
    fs::create_dir_all(dir.abs())?;
    fs::write(manifest_path.abs(), serde_json::to_vec_pretty(&manifest)?)?;
    Ok((manifest, true))
}

/// A new, empty vault gets one note and one stylesheet, so the first thing the
/// user sees is a working example of both halves of NoteBrowse rather than an
/// empty pane. An existing folder full of notes gets nothing added to it.
pub fn write_starter_content(root: &VaultRoot) -> CommandResult<()> {
    write_starter_file(root, "Welcome.md", include_str!("../starter/Welcome.md"))?;
    write_starter_file(
        root,
        nb_core::vault::NOTE_CSS,
        include_str!("../starter/_note.css"),
    )?;
    write_starter_file(
        root,
        "Gallery.html",
        include_str!("../starter/Gallery.html"),
    )?;
    write_starter_file(
        root,
        "Dramatic/_note.tailwind.css",
        include_str!("../starter/Dramatic/_note.tailwind.css"),
    )?;
    write_starter_file(
        root,
        "Dramatic/Poster.md",
        include_str!("../starter/Dramatic/Poster.md"),
    )?;
    Ok(())
}

fn write_starter_file(root: &VaultRoot, rel: &str, contents: &str) -> CommandResult<()> {
    let path = root.resolve(rel)?;
    if path.abs().exists() {
        return Ok(());
    }
    if let Some(parent) = path.abs().parent() {
        fs::create_dir_all(parent)?;
    }
    nb_core::vault::io::write_atomic(
        &path,
        contents.as_bytes(),
        &nb_core::vault::WriteGuard::MustNotExist,
    )?;
    Ok(())
}

/// True when the folder holds nothing but the `.notebrowse` directory we just
/// made. Deliberately shallow: a folder with any content of its own is the
/// user's, and NoteBrowse does not add files to it.
fn is_effectively_empty(folder: &Path) -> bool {
    let Ok(rd) = fs::read_dir(folder) else {
        return false;
    };
    for entry in rd.filter_map(Result::ok) {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == VAULT_DIR || name == ".DS_Store" {
            continue;
        }
        return false;
    }
    true
}

pub fn load_workspace(root: &VaultRoot) -> WorkspaceConfig {
    let Ok(path) = root.resolve(WORKSPACE_FILE) else {
        return WorkspaceConfig::default();
    };
    crate::appdata::read_json_lenient(path.abs()).unwrap_or_default()
}

/// Open a folder as a vault: validate it, read its manifest and workspace,
/// count it, and start watching it.
pub fn open_vault(
    app: &AppHandle,
    state: &AppState,
    folder: &Path,
    initialize: bool,
) -> CommandResult<Arc<OpenVault>> {
    if !folder.is_dir() {
        return Err(CommandError::not_found(format!(
            "{} is not a folder.",
            folder.display()
        )));
    }
    if let Some(existing) = state.find_by_path(folder) {
        return Ok(existing);
    }

    let root = VaultRoot::open_with(folder, PathPolicy::default())?;
    let (manifest, created) = load_or_init_manifest(&root, initialize)?;
    if created && is_effectively_empty(folder) {
        write_starter_content(&root)?;
    }
    let workspace = load_workspace(&root);

    let ignores = Arc::new(IgnoreSet::new(&IgnoreConfig {
        patterns: workspace.ignore.clone(),
        show_ignored: workspace.show_ignored,
    }));

    // Counting is bounded: past the lazy threshold the exact number stops
    // mattering and walking a huge vault would stall the open.
    let mut file_count = 0usize;
    walk_files(&root, &ignores, |_, _| {
        file_count += 1;
    });
    let lazy = file_count > LAZY_THRESHOLD;

    let paths = &state.paths;
    fs::create_dir_all(paths.vault_data(&manifest.id))?;
    fs::create_dir_all(paths.vault_cache(&manifest.id))?;
    let snapshots = SnapshotStore::new(paths.history_dir(&manifest.id), SnapshotConfig::default())
        .map_err(|e| CommandError::internal(e.to_string()))?;

    // Temp files from a previous run that ended abruptly.
    let removed = nb_core::vault::io::cleanup_temp_files(&root);
    if removed > 0 {
        tracing::info!(removed, "cleaned up interrupted writes");
    }

    let name = folder
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.display().to_string());

    let index = IndexService::start(
        app,
        manifest.id.clone(),
        paths.index_file(&manifest.id),
        VaultRoot::open_with(folder, PathPolicy::default())?,
        Arc::clone(&ignores),
    )?;

    let vault = Arc::new(OpenVault {
        id: manifest.id.clone(),
        root,
        name,
        display_path: folder.display().to_string(),
        ignores: RwLock::new(ignores),
        workspace: RwLock::new(workspace),
        journal: Arc::new(WriteJournal::new()),
        write_lock: VaultWriteLock::new(),
        snapshots,
        drafts: RwLock::new(HashMap::new()),
        link_map: RwLock::new(None),
        undos: RwLock::new(Vec::new()),
        index,
        lazy,
        file_count,
        watcher: Mutex::new(None),
        trash_dir: paths.trash_dir(&manifest.id),
    });

    if let Err(error) = vault.start_watcher(app) {
        // A vault you cannot watch is still a vault you can edit. Live reload
        // is missing; opening must not be.
        tracing::error!(error = %error, "could not watch the vault folder");
    }
    state.insert(Arc::clone(&vault));
    Ok(vault)
}
