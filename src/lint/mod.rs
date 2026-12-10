//! Code editor diagnostics, local syntax validation, CLI linters, and formatting (SPEC 19).

#![allow(dead_code)]

pub mod local;

/// Diagnostic severity ordered from highest (`Error`) to lowest (`Info`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// Origin of a [`Diagnostic`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticSource {
    /// Built-in in-process validator: `"json"`, `"toml"`, `"yaml"`, or `"brackets"`.
    LocalSyntax(&'static str),
    /// External CLI linter: `"biome"`, `"eslint"`, `"tsc"`, `"ruff"`, `"cargo"`, or custom name.
    Cli(String),
}

impl DiagnosticSource {
    /// Human-readable source label shown in tooltips and the Problems tray.
    pub fn label(&self) -> &str {
        match self {
            Self::LocalSyntax(name) => name,
            Self::Cli(name) => name.as_str(),
        }
    }
}

/// A single diagnostic anchored to a 0-based `(line, char_col)` range in a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    /// 0-based start line.
    pub start_line: u32,
    /// 0-based start character column.
    pub start_col: u32,
    /// 0-based end line (inclusive).
    pub end_line: u32,
    /// 0-based end character column (exclusive; `>= start_col + 1` when `end_line == start_line`).
    pub end_col: u32,
    pub message: String,
    /// Optional rule or error code (e.g. `"E0308"`, `"no-unused-vars"`).
    pub code: Option<String>,
    pub source: DiagnosticSource,
}
