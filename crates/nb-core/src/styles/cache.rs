//! On-disk cache of compiled folder stylesheets.
//!
//! Keyed by the cascade hash, which already covers every input, so a hit is
//! always valid and invalidation is just "compute a new hash".

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct StyleCache {
    dir: PathBuf,
}

impl StyleCache {
    pub fn new(dir: impl Into<PathBuf>) -> std::io::Result<Self> {
        let dir = dir.into();
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path_for(&self, hash: &str) -> Option<PathBuf> {
        // The hash is generated internally, but it also arrives from URLs, so
        // it is validated as a bare hex string before touching the filesystem.
        if hash.is_empty() || hash.len() > 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        Some(self.dir.join(format!("{hash}.css")))
    }

    pub fn get(&self, hash: &str) -> Option<String> {
        std::fs::read_to_string(self.path_for(hash)?).ok()
    }

    pub fn put(&self, hash: &str, css: &str) -> std::io::Result<()> {
        let Some(p) = self.path_for(hash) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid style cache key",
            ));
        };
        // Same atomic discipline as vault writes: a half-written stylesheet
        // served to a preview would look like a styling bug.
        let tmp = p.with_extension("css.tmp");
        std::fs::write(&tmp, css)?;
        std::fs::rename(&tmp, &p)
    }

    pub fn contains(&self, hash: &str) -> bool {
        self.path_for(hash).is_some_and(|p| p.is_file())
    }

    /// Drop everything. Used by "hard reload" and when the vault's style files
    /// change in ways the hash cannot see (a deleted file, say).
    pub fn clear(&self) {
        if let Ok(rd) = std::fs::read_dir(&self.dir) {
            for e in rd.filter_map(Result::ok) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}
