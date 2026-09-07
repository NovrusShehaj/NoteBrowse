pub mod db;
pub mod extract;
pub mod fuzzy;
pub mod indexer;

pub use db::{
    Backlink, FileRow, Index, IndexError, IndexStats, OutgoingLink, QuickOpenHit, SearchFilters,
    SearchHit, SCHEMA_VERSION,
};
pub use extract::{extract, Extracted};
pub use fuzzy::{match_score, FuzzyMatch};
pub use indexer::{apply_changes, full_scan, index_one, resolve_links, IndexProgress, ScanSummary};
