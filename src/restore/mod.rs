//! Persistent sessions (SPEC 14): `session.json` with the window, layout,
//! tabs and blocks, one `.ansi` file per tab with its output, the instance
//! lock, the `session-store` thread that snapshots and writes them, and the
//! restore at startup.
