//! The IPC surface.
//!
//! Every command here is reachable from the app webview and from nowhere else:
//! the preview iframe has no IPC at all, and no filesystem plugin is exposed in
//! `capabilities/main.json`. Each command that names a file takes a vault id and
//! a vault-relative path, which the host resolves through `VaultRoot::resolve`
//! before anything touches the disk.

pub mod agent;
pub mod app;
pub mod export;
pub mod index;
pub mod net;
pub mod preview;
pub mod secrets;
pub mod styles;
pub mod vault;
