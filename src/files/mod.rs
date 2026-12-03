//! File explorer, code viewer and diff back end (SPEC 13).
//!
//! Everything here runs off the UI thread: directory listing and the path
//! index (`fs-worker`), syntax highlighting (`highlight-worker`), diffs
//! (`diff-worker`), the folder watcher and editor detection
//! (`editor-detect`). The UI thread only paints what these workers send back.

pub mod tree;
pub mod watch;
pub mod worker;

/// Entries shown per folder; the rest become a «N more — filter to find»
/// row.
pub const MAX_DIR_ENTRIES: usize = 5_000;

/// Folders watched at once: the root and the most recently expanded ones.
pub const MAX_WATCHED_DIRS: usize = 256;
