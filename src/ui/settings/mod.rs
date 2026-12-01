//! Settings screen (SPEC 10): full-window overlay with categories, controls,
//! theme gallery, keybinding editor and `config.json` editor.
#![allow(dead_code)] // Wired into the overlay in SPEC 10 Step 4.

pub mod fields;
pub mod worker;

/// Problem found in the config.json editor text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize, // 0-based
    pub col: usize,
    pub severity: Severity,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}
