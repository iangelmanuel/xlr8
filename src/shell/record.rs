//! Command records built from shell integration marks.

/// Absolute line: lines that entered the history + the cursor's line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AbsLine(pub u64);
