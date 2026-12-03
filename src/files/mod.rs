//! File explorer, code viewer and diff back end (SPEC 13).
//!
//! Everything here runs off the UI thread: directory listing and the path
//! index (`fs-worker`), syntax highlighting (`highlight-worker`), diffs
//! (`diff-worker`), the folder watcher and editor detection
//! (`editor-detect`). The UI thread only paints what these workers send back.
