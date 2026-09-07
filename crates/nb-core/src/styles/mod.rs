pub mod cache;
pub mod cascade;
pub mod diagnostics;

pub use cache::StyleCache;
pub use cascade::{
    affected_by, concatenate_css, invalidates, resolve as resolve_cascade, StyleCascade,
    INHERIT_NONE,
};
pub use diagnostics::{check as check_css, check_all as check_all_css, Severity, StyleDiagnostic};
