//! The scan library: SQLite metadata plus full-text search, with files on disk.
//!
//! Layout under the library root:
//! ```text
//! library.db
//! scans/<scan-id>/original/   immutable inputs
//!                 pages/      cleaned page images
//!                 exports/    generated files
//!                 doc.json    the ChartedDoc
//!                 thumb.webp  (written by the app when it has one)
//! ```
//! Deleting moves a scan to the trash; it is purged for good after the
//! retention period (30 days by default) or when the trash is emptied.

mod error;
mod files;
mod search;
mod store;
mod vault;

pub use error::{Error, Result};
pub use search::{SearchHit, SNIPPET_END, SNIPPET_START};
pub use vault::{convert, is_encrypted, Key};
pub use store::{
    Clock, FileKind, IdGenerator, Library, ListFilter, NewFile, NewScan, Options, ScanId, ScanInfo,
    DEFAULT_RETENTION_DAYS,
};

#[cfg(test)]
mod tests;
