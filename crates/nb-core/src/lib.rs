//! NoteBrowse core.
//!
//! Everything privileged that both the desktop host and the MCP server need:
//! the vault path boundary, atomic file IO, note parsing and rendering, the
//! search index, the folder style cascade, the permission policy engine, and
//! the change-set model.
//!
//! The invariant that holds this crate together: **no untrusted path reaches
//! the filesystem except through [`vault::VaultRoot::resolve`]**.

pub mod changeset;
pub mod index;
pub mod notes;
pub mod policy;
pub mod render;
pub mod styles;
pub mod types;
pub mod vault;
