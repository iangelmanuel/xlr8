//! Background git status model and worker (SPEC 06).

/// Repository status snapshot shown in the status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitStatus {
    /// Current branch name, or `"@<short-oid>"` in detached HEAD.
    pub branch: String,
    #[allow(dead_code)] // Populated by git worker in Step 8.
    pub detached: bool,
    /// Commits ahead of upstream.
    pub ahead: u32,
    /// Commits behind upstream.
    pub behind: u32,
    /// `true` when there are staged, unstaged or untracked changes.
    pub dirty: bool,
    /// Lines added in the working tree + index vs HEAD.
    pub added: u32,
    /// Lines deleted in the working tree + index vs HEAD.
    pub deleted: u32,
}
