//! Suggestions for the input editor (SPEC 09): ghost text from the history
//! and, from the following steps, the `Tab` completion popup.
//!
//! [`SuggestionEngine`] owns the UI thread's [`History`] and answers from
//! memory only: it never reads the disk nor runs processes.

use std::collections::HashSet;
use std::path::Path;
use std::time::SystemTime;

use crate::editor::{CompletionItem, CompletionProvider, EditorSnapshot};
use crate::history::{History, unix_secs};

/// Completion provider backed by the persistent history.
pub struct SuggestionEngine {
    history: History,
}

impl SuggestionEngine {
    pub fn new(history: History) -> Self {
        Self { history }
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn history_mut(&mut self) -> &mut History {
        &mut self.history
    }

    /// Ghost text for `text` with the cursor at `cursor`: the rest of the best
    /// history entry that starts with `text` (case-sensitive, project bonus),
    /// never the entry equal to `text` and never a multiline one. Only for
    /// non-empty, single-line text with the cursor at the end and no
    /// selection.
    pub fn ghost_for(
        &self,
        text: &str,
        cursor: usize,
        has_selection: bool,
        project: Option<&Path>,
        now: u64,
    ) -> Option<String> {
        if text.is_empty() || text.contains('\n') || cursor != text.len() || has_selection {
            return None;
        }
        let entry = self.history.best_prefix(text, project, now)?;
        Some(entry.command[text.len()..].to_owned())
    }
}

impl CompletionProvider for SuggestionEngine {
    fn ghost_text(&self, snapshot: &EditorSnapshot) -> Option<String> {
        self.ghost_for(
            &snapshot.text,
            snapshot.cursor_byte,
            snapshot.has_selection,
            snapshot.project.as_deref(),
            unix_secs(SystemTime::now()),
        )
    }

    fn completions(&self, _snapshot: &EditorSnapshot) -> Vec<CompletionItem> {
        Vec::new()
    }
}

/// Part of `ghost` accepted by `Ctrl+→` (`Option+→` on macOS): leading
/// whitespace plus the next word.
pub fn ghost_next_word(ghost: &str) -> &str {
    let start = ghost.len() - ghost.trim_start().len();
    let end = ghost[start..]
        .find(char::is_whitespace)
        .map_or(ghost.len(), |i| start + i);
    &ghost[..end]
}

/// `↑`/`↓` list, oldest first (newest last, as the editor walks it): the
/// tab's session commands (failed ones included, to fix a typo) and then the
/// persistent history by most recent use, without duplicates (the newest
/// occurrence wins).
///
/// `session` is oldest..newest; `persistent` is newest first.
pub fn navigation_history<'a>(
    session: &'a [String],
    persistent: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut newest_first: Vec<&str> = Vec::new();
    let all = session.iter().rev().map(String::as_str).chain(persistent);
    for cmd in all {
        if !cmd.trim().is_empty() && seen.insert(cmd) {
            newest_first.push(cmd);
        }
    }
    newest_first.into_iter().rev().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::HistoryEntry;
    use crate::shell::profiles::ShellKind;
    use std::path::PathBuf;

    const NOW: u64 = 1_764_547_200;

    fn engine(entries: &[(&str, u32)]) -> SuggestionEngine {
        let mut h = History::new(1000);
        h.merge(
            entries
                .iter()
                .map(|(c, n)| HistoryEntry {
                    command: (*c).to_owned(),
                    count: *n,
                    last_used: NOW,
                    projects: Vec::new(),
                })
                .collect(),
            NOW,
        );
        SuggestionEngine::new(h)
    }

    #[test]
    fn ghost_is_the_rest_of_the_best_entry() {
        let e = engine(&[("git status --short", 5), ("git stash", 2), ("ls", 9)]);
        let g = |t: &str| e.ghost_for(t, t.len(), false, None, NOW);
        assert_eq!(g("git st").as_deref(), Some("atus --short"));
        assert_eq!(g("git stas").as_deref(), Some("h"));
        // Exact match only: no ghost for the full command, nor other cases.
        assert_eq!(g("ls"), None);
        assert_eq!(g("LS"), None);
        assert_eq!(g(""), None);
    }

    #[test]
    fn ghost_conditions() {
        let e = engine(&[("cargo test", 1), ("cargo run\n--release", 50)]);
        // Cursor not at the end, selection, multiline text.
        assert_eq!(e.ghost_for("cargo", 2, false, None, NOW), None);
        assert_eq!(e.ghost_for("cargo", 5, true, None, NOW), None);
        assert_eq!(e.ghost_for("cargo\nx", 7, false, None, NOW), None);
        // A multiline entry never becomes ghost text, even if it ranks first.
        assert_eq!(
            e.ghost_for("cargo", 5, false, None, NOW).as_deref(),
            Some(" test")
        );
    }

    #[test]
    fn provider_uses_the_snapshot() {
        let e = engine(&[("npm run dev", 1)]);
        let snap = EditorSnapshot {
            text: "npm r".into(),
            cursor_byte: 5,
            cwd: None,
            shell: ShellKind::Bash,
            project: Some(PathBuf::from("/repo")),
            has_selection: false,
        };
        assert_eq!(e.ghost_text(&snap).as_deref(), Some("un dev"));
        assert!(e.completions(&snap).is_empty());
    }

    #[test]
    fn accepting_by_word_then_whole() {
        use crate::editor::InputEditor;
        let e = engine(&[("git status --short", 1)]);
        let mut ed = InputEditor::new();
        ed.insert_str("git st");
        let ghost =
            |ed: &InputEditor| e.ghost_for(ed.text(), ed.cursor(), ed.has_selection(), None, NOW);
        // Ctrl+→: one word.
        let g = ghost(&ed).expect("ghost");
        ed.insert_str(ghost_next_word(&g));
        assert_eq!(ed.text(), "git status");
        // →: the rest.
        let g = ghost(&ed).expect("ghost");
        assert_eq!(g, " --short");
        ed.insert_str(&g);
        assert_eq!(ed.text(), "git status --short");
        assert_eq!(ghost(&ed), None);
        // Each acceptance is one undo step.
        assert!(ed.undo());
        assert_eq!(ed.text(), "git status");
    }

    #[test]
    fn next_word_of_the_ghost() {
        assert_eq!(ghost_next_word("atus --short"), "atus");
        assert_eq!(ghost_next_word(" --short x"), " --short");
        assert_eq!(ghost_next_word("end"), "end");
        assert_eq!(ghost_next_word("   "), "   ");
        assert_eq!(ghost_next_word(""), "");
    }

    #[test]
    fn navigation_is_session_then_persistent() {
        let session = vec!["cargo tset".to_owned(), "ls".to_owned()];
        let persistent = ["git push", "ls", "cargo test", "  "];
        let list = navigation_history(&session, persistent);
        // Walked from the end: ls, cargo tset, git push, cargo test.
        assert_eq!(list, ["cargo test", "git push", "cargo tset", "ls"]);
        assert!(navigation_history(&[], []).is_empty());
    }
}
