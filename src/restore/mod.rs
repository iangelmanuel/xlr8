//! Persistent sessions (SPEC 14): `session.json` with the window, layout,
//! tabs and blocks, one `.ansi` file per tab with its output, the instance
//! lock, the `session-store` thread that snapshots and writes them, and the
//! restore at startup.

pub mod lock;

// Read and written from step 6 (the `session-store` thread) and step 7 (the
// restore at startup) of SPEC 14.
#[allow(dead_code)]
pub mod model;
#[allow(dead_code)]
pub mod snapshot;
pub mod store;
