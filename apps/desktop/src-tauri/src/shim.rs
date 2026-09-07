//! The preview shim, embedded at build time.
//!
//! The source lives in `packages/preview-shim` and is compiled to a single
//! classic script by `pnpm --filter @notebrowse/preview-shim build`. The built
//! file is checked in — like the generated TypeScript contracts — so that
//! `cargo build` works without a Node toolchain, and CI rebuilds it and fails on
//! a diff so the two cannot drift apart.

/// Served at `/__nb/shim.js` inside the preview origin.
pub const SHIM_JS: &str = include_str!("../../../../packages/preview-shim/dist/shim.js");

#[cfg(test)]
mod tests {
    use super::SHIM_JS;

    #[test]
    fn the_shim_is_a_classic_script_that_only_talks_to_its_parent() {
        assert!(!SHIM_JS.is_empty());
        // A module script cannot be loaded into an opaque origin document.
        assert!(
            !SHIM_JS.contains("export "),
            "the shim must not be a module"
        );
        // Its whole channel is postMessage; anything else would be a bridge.
        assert!(SHIM_JS.contains("postMessage"));
        assert!(
            !SHIM_JS.contains("__TAURI"),
            "the shim must not reference Tauri IPC"
        );
        assert!(!SHIM_JS.contains("XMLHttpRequest"));
    }
}
