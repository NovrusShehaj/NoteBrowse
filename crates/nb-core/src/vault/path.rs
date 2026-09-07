//! The single gate through which every user-, agent-, or protocol-supplied path
//! enters privileged NoteBrowse code.
//!
//! No other module may call `Path::join` on untrusted input. Everything goes
//! through [`VaultRoot::resolve`], which normalises the input, rejects the
//! hostile shapes enumerated in `PathError`, and then verifies against the real
//! filesystem that the result cannot escape the vault root (symlinks included).

use std::fmt;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// Reasons a path is refused. Every variant is a deliberate security decision;
/// none of them should be downgraded to a warning.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    #[error("path contains a NUL byte")]
    NulByte,
    #[error("path is absolute; only vault-relative paths are accepted")]
    Absolute,
    #[error("path contains a drive letter or volume prefix")]
    DrivePrefix,
    #[error("path contains a UNC or extended-length prefix")]
    UncPrefix,
    #[error("path escapes the vault root via `..`")]
    ParentEscape,
    #[error("path segment `{0}` is a reserved device name on Windows")]
    ReservedName(String),
    #[error("path segment `{0}` ends with a space or dot, which Windows cannot represent")]
    TrailingSpaceOrDot(String),
    #[error("path segment is empty")]
    EmptySegment,
    #[error("path contains a character that is not portable across filesystems: {0:?}")]
    IllegalCharacter(char),
    #[error("path is longer than the {limit} byte limit")]
    TooLong { limit: usize },
    #[error("path traverses a symlink, which this vault does not follow")]
    SymlinkNotFollowed,
    #[error("path resolves outside the vault root")]
    OutsideRoot,
    #[error("vault root is not a readable directory: {0}")]
    BadRoot(String),
    #[error("filesystem error while resolving path: {0}")]
    Io(String),
}

/// Maximum length of a vault-relative path, in bytes.
const MAX_REL_LEN: usize = 1024;

/// Characters that are illegal in a path segment on at least one supported
/// platform. Forward slash is handled separately as the segment separator.
const WINDOWS_ILLEGAL: &[char] = &['<', '>', ':', '"', '\\', '|', '?', '*'];

const WINDOWS_RESERVED: &[&str] = &[
    "CON",
    "PRN",
    "AUX",
    "NUL",
    "COM1",
    "COM2",
    "COM3",
    "COM4",
    "COM5",
    "COM6",
    "COM7",
    "COM8",
    "COM9",
    "COM\u{00B9}",
    "COM\u{00B2}",
    "COM\u{00B3}",
    "LPT1",
    "LPT2",
    "LPT3",
    "LPT4",
    "LPT5",
    "LPT6",
    "LPT7",
    "LPT8",
    "LPT9",
    "LPT\u{00B9}",
    "LPT\u{00B2}",
    "LPT\u{00B3}",
];

/// Path validation policy. Windows-specific rules are applied on every platform
/// by default so that vaults stay portable, and so the rules are testable on any
/// host. Set `windows_semantics` to `false` only for tests that assert the
/// permissive behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathPolicy {
    /// Apply Windows reserved-name / trailing-dot / illegal-character rules.
    pub windows_semantics: bool,
    /// Resolve symlinks and require the target to stay inside the vault.
    /// When `false` (the default), any symlinked component is refused outright.
    pub follow_symlinks: bool,
}

impl Default for PathPolicy {
    fn default() -> Self {
        Self {
            windows_semantics: true,
            follow_symlinks: false,
        }
    }
}

/// A validated vault root. Holds the canonical absolute path; all resolution is
/// performed relative to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultRoot {
    canonical: PathBuf,
    policy: PathPolicy,
}

impl VaultRoot {
    pub fn open(root: impl AsRef<Path>) -> Result<Self, PathError> {
        Self::open_with(root, PathPolicy::default())
    }

    pub fn open_with(root: impl AsRef<Path>, policy: PathPolicy) -> Result<Self, PathError> {
        let root = root.as_ref();
        let canonical = dunce_canonicalize(root)
            .map_err(|e| PathError::BadRoot(format!("{}: {e}", root.display())))?;
        if !canonical.is_dir() {
            return Err(PathError::BadRoot(format!(
                "{} is not a directory",
                root.display()
            )));
        }
        Ok(Self { canonical, policy })
    }

    pub fn path(&self) -> &Path {
        &self.canonical
    }

    pub fn policy(&self) -> PathPolicy {
        self.policy
    }

    /// The vault root itself, as a [`VaultPath`].
    pub fn root_path(&self) -> VaultPath {
        VaultPath {
            rel: String::new(),
            abs: self.canonical.clone(),
        }
    }

    /// Validate and resolve a vault-relative path.
    ///
    /// This is the only supported way to turn untrusted input into a filesystem
    /// path inside privileged code.
    pub fn resolve(&self, input: &str) -> Result<VaultPath, PathError> {
        let rel = normalize_relative(input, self.policy)?;
        let abs = if rel.is_empty() {
            self.canonical.clone()
        } else {
            let mut p = self.canonical.clone();
            for seg in rel.split('/') {
                p.push(seg);
            }
            p
        };
        self.verify_containment(&abs)?;
        Ok(VaultPath { rel, abs })
    }

    /// Resolve an absolute filesystem path (for example one reported by the file
    /// watcher) back into a [`VaultPath`], refusing anything outside the vault.
    pub fn resolve_absolute(&self, abs: impl AsRef<Path>) -> Result<VaultPath, PathError> {
        let abs = abs.as_ref();
        // Canonicalise the deepest existing ancestor so that a symlinked vault
        // root (common on macOS: /tmp -> /private/tmp) still matches.
        let anchored = canonical_prefix(abs).unwrap_or_else(|| abs.to_path_buf());
        let rel = anchored
            .strip_prefix(&self.canonical)
            .map_err(|_| PathError::OutsideRoot)?
            .to_string_lossy()
            .replace('\\', "/");
        self.resolve(&rel)
    }

    /// Verify on the real filesystem that `abs` cannot escape the root.
    ///
    /// `abs` need not exist (files are created through this path too). The
    /// deepest existing ancestor is canonicalised and checked, which defeats
    /// symlinked directories anywhere along the chain.
    fn verify_containment(&self, abs: &Path) -> Result<(), PathError> {
        if !self.policy.follow_symlinks {
            // Walk from the root down; refuse as soon as a component is a symlink.
            let mut probe = self.canonical.clone();
            let rest = abs
                .strip_prefix(&self.canonical)
                .map_err(|_| PathError::OutsideRoot)?;
            for comp in rest.components() {
                probe.push(comp);
                match std::fs::symlink_metadata(&probe) {
                    Ok(md) if md.file_type().is_symlink() => {
                        return Err(PathError::SymlinkNotFollowed)
                    }
                    Ok(_) => {}
                    // Does not exist yet: nothing below it can exist either.
                    Err(_) => break,
                }
            }
        }

        let Some(existing) = canonical_prefix(abs) else {
            return Err(PathError::Io(format!("cannot resolve {}", abs.display())));
        };
        if existing == self.canonical || existing.starts_with(&self.canonical) {
            Ok(())
        } else {
            Err(PathError::OutsideRoot)
        }
    }
}

/// A path that has been proven to live inside a specific vault root.
///
/// Construction is only possible through [`VaultRoot::resolve`], so holding one
/// is evidence that validation happened.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VaultPath {
    /// Normalised, vault-relative, forward-slash separated. Empty means the root.
    rel: String,
    /// Absolute path on this machine. Not necessarily existing.
    abs: PathBuf,
}

impl VaultPath {
    /// The vault-relative POSIX-style path. This is what crosses IPC, goes into
    /// the index, and appears in URLs.
    pub fn rel(&self) -> &str {
        &self.rel
    }

    /// The absolute path for filesystem operations. Never send this to the webview.
    pub fn abs(&self) -> &Path {
        &self.abs
    }

    pub fn is_root(&self) -> bool {
        self.rel.is_empty()
    }

    /// Case-folded, NFC-normalised key for duplicate detection on
    /// case-insensitive and normalisation-sensitive filesystems.
    pub fn ci_key(&self) -> String {
        self.rel.nfc().collect::<String>().to_lowercase()
    }

    /// Lowercase extension without the dot.
    pub fn ext(&self) -> Option<String> {
        let name = self.file_name()?;
        let idx = name.rfind('.')?;
        if idx == 0 {
            return None;
        }
        Some(name[idx + 1..].to_ascii_lowercase())
    }

    pub fn file_name(&self) -> Option<&str> {
        if self.rel.is_empty() {
            return None;
        }
        Some(self.rel.rsplit('/').next().unwrap_or(&self.rel))
    }

    /// File name with the extension removed.
    pub fn stem(&self) -> Option<&str> {
        let name = self.file_name()?;
        match name.rfind('.') {
            Some(0) | None => Some(name),
            Some(i) => Some(&name[..i]),
        }
    }

    /// Vault-relative parent directory. The root's parent is `None`.
    pub fn parent_rel(&self) -> Option<&str> {
        if self.rel.is_empty() {
            return None;
        }
        match self.rel.rfind('/') {
            Some(i) => Some(&self.rel[..i]),
            None => Some(""),
        }
    }

    /// The chain of ancestor directories from the root down to (and including)
    /// this path's own directory, as vault-relative strings. Used by the folder
    /// style cascade.
    pub fn ancestor_dirs(&self) -> Vec<String> {
        let dir = match self.parent_rel() {
            Some(d) => d,
            None => return vec![String::new()],
        };
        let mut out = vec![String::new()];
        let mut acc = String::new();
        for seg in dir.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            out.push(acc.clone());
        }
        out
    }
}

impl fmt::Display for VaultPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.rel.is_empty() { "." } else { &self.rel })
    }
}

/// Normalise and validate a vault-relative path string without touching the
/// filesystem. Split out so it can be property-tested cheaply.
pub fn normalize_relative(input: &str, policy: PathPolicy) -> Result<String, PathError> {
    if input.contains('\0') {
        return Err(PathError::NulByte);
    }
    if input.len() > MAX_REL_LEN {
        return Err(PathError::TooLong { limit: MAX_REL_LEN });
    }

    // Extended-length and UNC prefixes, before any separator rewriting.
    if input.starts_with(r"\\?\") || input.starts_with(r"\\.\") || input.starts_with(r"\\") {
        return Err(PathError::UncPrefix);
    }
    if input.starts_with("//") {
        return Err(PathError::UncPrefix);
    }

    // A drive-relative or drive-absolute path such as `C:` or `C:/x`.
    let bytes = input.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && (bytes[0] as char).is_ascii_alphabetic() {
        return Err(PathError::DrivePrefix);
    }

    let unified = input.replace('\\', "/");
    if unified.starts_with('/') {
        return Err(PathError::Absolute);
    }

    let mut segments: Vec<&str> = Vec::new();
    for raw in unified.split('/') {
        match raw {
            "" | "." => continue,
            ".." => return Err(PathError::ParentEscape),
            seg => {
                validate_segment(seg, policy)?;
                segments.push(seg);
            }
        }
    }

    Ok(segments.join("/"))
}

fn validate_segment(seg: &str, policy: PathPolicy) -> Result<(), PathError> {
    if seg.is_empty() {
        return Err(PathError::EmptySegment);
    }
    for ch in seg.chars() {
        // Control characters are never legitimate in a note file name and are a
        // classic way to disguise an extension.
        if ch.is_control() {
            return Err(PathError::IllegalCharacter(ch));
        }
        if policy.windows_semantics && WINDOWS_ILLEGAL.contains(&ch) {
            return Err(PathError::IllegalCharacter(ch));
        }
    }
    if policy.windows_semantics {
        if seg.ends_with(' ') || seg.ends_with('.') {
            return Err(PathError::TrailingSpaceOrDot(seg.to_string()));
        }
        // Reserved names apply with or without an extension: `NUL`, `nul.txt`.
        let base = seg.split('.').next().unwrap_or(seg);
        let upper = base.to_ascii_uppercase();
        if WINDOWS_RESERVED.contains(&upper.as_str()) {
            return Err(PathError::ReservedName(seg.to_string()));
        }
    }
    Ok(())
}

/// Canonicalise the deepest existing ancestor of `p`, re-appending the
/// non-existent tail. Returns `None` if not even the filesystem root resolves.
fn canonical_prefix(p: &Path) -> Option<PathBuf> {
    let mut tail: Vec<Component<'_>> = Vec::new();
    let mut cur = p;
    loop {
        if let Ok(c) = dunce_canonicalize(cur) {
            let mut out = c;
            for comp in tail.iter().rev() {
                out.push(comp.as_os_str());
            }
            return Some(out);
        }
        let parent = cur.parent()?;
        let name = cur.components().next_back()?;
        tail.push(name);
        cur = parent;
    }
}

/// `std::fs::canonicalize` returns `\\?\`-prefixed paths on Windows, which
/// breaks `starts_with` comparisons against non-prefixed roots. Strip the
/// prefix on Windows; elsewhere this is plain canonicalisation.
fn dunce_canonicalize(p: &Path) -> std::io::Result<PathBuf> {
    let c = std::fs::canonicalize(p)?;
    #[cfg(windows)]
    {
        let s = c.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            if !stripped.starts_with("UNC\\") {
                return Ok(PathBuf::from(stripped));
            }
        }
    }
    Ok(c)
}
