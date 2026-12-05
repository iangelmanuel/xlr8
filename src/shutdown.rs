//! Safe close (SPEC 14): busy tabs get Ctrl+C through their PTY, a second
//! one after 300 ms and a kill at `session.close_timeout_ms`, without
//! blocking the UI thread; then the final session save.
