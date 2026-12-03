//! File explorer, code viewer and diff back end (SPEC 13).
//!
//! Everything here runs off the UI thread: directory listing and the path
//! index (`fs-worker`), syntax highlighting (`highlight-worker`), diffs
//! (`diff-worker`), the folder watcher and editor detection
//! (`editor-detect`). The UI thread only paints what these workers send back.

// Wired to the sidebar's Files section in step 5 of SPEC 13.
#[allow(dead_code)]
pub mod tree;
#[allow(dead_code)]
pub mod worker;

/// Entries shown per folder; the rest become a «N more — filter to find»
/// row.
pub const MAX_DIR_ENTRIES: usize = 5_000;
