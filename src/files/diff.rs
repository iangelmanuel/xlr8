//! The diff of one changed file (SPEC 13): both sides read with `git show`
//! (and the working tree from disk), lines diffed with `similar` (Patience,
//! 3 lines of context), changed words marked inside paired lines, and the
//! rows of the inline and side-by-side views.
//!
//! - **All**: working tree against `HEAD`; **Unstaged**: working tree
//!   against the index; **Staged**: index against `HEAD`. A side git does
//!   not have (no commits, untracked, deleted) is empty.
//! - A rename compares with its old path on the `HEAD` side.
//! - Unchanged stretches between hunks fold into one row.
//! - Binary and large files get the viewer's errors (same limits).
//! - Lines are compared without their `\n`: a missing newline at the end
//!   of the file is not a change.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use similar::{Algorithm, ChangeTag, DiffTag, TextDiff, capture_diff_slices, group_diff_ops};

use super::document::{
    BINARY_SNIFF, LARGE_BYTES, LARGE_LINES, OpenError, decode, is_binary, normalize_newlines,
};

/// Byte ranges inside a line.
pub type ByteRanges = Vec<(u32, u32)>;

/// Lines of context around each change.
pub const CONTEXT: usize = 3;
/// A pair of changed lines longer than this (both together, in
/// characters) gets no intra-line marks.
pub const MAX_WORD_DIFF_CHARS: usize = 4_000;
/// `git show` gives up after this.
const GIT_TIMEOUT: Duration = Duration::from_secs(5);

/// What the two sides of a diff are. Saved in `session.json` (SPEC 14) as
/// `"all"`, `"unstaged"` or `"staged"`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DiffMode {
    /// Working tree against `HEAD`.
    #[default]
    All,
    /// Working tree against the index.
    Unstaged,
    /// Index against `HEAD`.
    Staged,
    /// What stash `index` changed: its base against the stash (untracked
    /// files from its third parent) (SPEC 17).
    Stash { index: u32 },
    /// What commit `hash` changed against its first parent (the empty tree
    /// for a root commit) (SPEC 17).
    Commit { hash: CommitId },
}

/// A commit hash kept inline (SHA-1 or SHA-256, hex), so [`DiffMode`] stays
/// `Copy`. Saved as its text.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommitId {
    bytes: [u8; 64],
    len: u8,
}

impl CommitId {
    /// `None` unless `hex` is 4 to 64 hex digits.
    pub fn new(hex: &str) -> Option<Self> {
        let hex = hex.trim();
        if !(4..=64).contains(&hex.len()) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let mut bytes = [0u8; 64];
        bytes[..hex.len()].copy_from_slice(hex.as_bytes());
        Some(Self {
            bytes,
            len: hex.len() as u8,
        })
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }

    /// The first 7 digits.
    pub fn short(&self) -> &str {
        &self.as_str()[..usize::from(self.len).min(7)]
    }
}

impl std::fmt::Debug for CommitId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl serde::Serialize for CommitId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for CommitId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        CommitId::new(&text).ok_or_else(|| serde::de::Error::custom("not a commit hash"))
    }
}

impl DiffMode {
    pub const ALL: [DiffMode; 3] = [DiffMode::All, DiffMode::Unstaged, DiffMode::Staged];

    pub fn label(self) -> &'static str {
        match self {
            DiffMode::All => "All",
            DiffMode::Unstaged => "Unstaged",
            DiffMode::Staged => "Staged",
            DiffMode::Stash { .. } => "Stash",
            DiffMode::Commit { .. } => "Commit",
        }
    }

    /// Whether the view offers the All / Unstaged / Staged switch.
    pub fn selectable(self) -> bool {
        !matches!(self, DiffMode::Stash { .. } | DiffMode::Commit { .. })
    }
}

/// A row of the inline view (or one side of a side-by-side row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffRowKind {
    Context,
    Added,
    Deleted,
    /// `lines` unchanged lines, folded; `old_line`/`new_line` are the
    /// first of them.
    Folded {
        lines: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffRow {
    pub kind: DiffRowKind,
    /// 1-based line numbers on each side.
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    /// Changed byte ranges inside the line (its own side).
    pub words: Vec<(u32, u32)>,
}

impl DiffRow {
    fn context(old: usize, new: usize) -> Self {
        Self {
            kind: DiffRowKind::Context,
            old_line: Some(old as u32 + 1),
            new_line: Some(new as u32 + 1),
            words: Vec::new(),
        }
    }
}

/// A hunk as `git diff` prints it (`@@ -old_start,old_len +new_start,new_len @@`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hunk {
    pub old_start: u32,
    pub old_len: u32,
    pub new_start: u32,
    pub new_len: u32,
    /// Its first row in `rows_inline`.
    pub first_row: u32,
}

/// The diff of one file.
#[derive(Debug, Clone)]
#[allow(dead_code)] // `path`, `old_path`, `mode`: what the model is of (logs, tests).
pub struct DiffModel {
    pub path: String,
    pub old_path: Option<String>,
    pub mode: DiffMode,
    pub old_text: Arc<str>,
    pub new_text: Arc<str>,
    /// Byte offset of each line of each side (see [`split_starts`]).
    pub old_starts: Arc<[u32]>,
    pub new_starts: Arc<[u32]>,
    pub hunks: Vec<Hunk>,
    pub rows_inline: Vec<DiffRow>,
    pub rows_split: Vec<(Option<DiffRow>, Option<DiffRow>)>,
}

impl DiffModel {
    /// Line `n` (1-based) of the old side.
    pub fn old_line(&self, n: u32) -> &str {
        line_text(&self.old_text, &self.old_starts, n)
    }

    /// Line `n` (1-based) of the new side.
    pub fn new_line(&self, n: u32) -> &str {
        line_text(&self.new_text, &self.new_starts, n)
    }

    /// Whether the two sides are the same.
    pub fn unchanged(&self) -> bool {
        self.hunks.is_empty()
    }
}

/// Line `n` (1-based) of `text` split at `starts` (see [`split_starts`]).
pub fn line_text<'a>(text: &'a str, starts: &[u32], n: u32) -> &'a str {
    let Some(i) = (n as usize).checked_sub(1) else {
        return "";
    };
    let Some(&start) = starts.get(i) else {
        return "";
    };
    // The last line stops before a final `\n`.
    let body = text.strip_suffix('\n').map_or(text.len(), str::len);
    let end = starts
        .get(i + 1)
        .map_or(body, |&next| (next as usize).saturating_sub(1));
    text.get(start as usize..end.max(start as usize))
        .unwrap_or("")
}

/// Line starts of `text` as a diff counts lines: an empty text has none,
/// and a final `\n` does not start another line.
pub fn split_starts(text: &str) -> Vec<u32> {
    if text.is_empty() {
        return Vec::new();
    }
    let body = text.strip_suffix('\n').unwrap_or(text);
    let mut starts = vec![0u32];
    starts.extend(
        body.bytes()
            .enumerate()
            .filter(|&(_, b)| b == b'\n')
            .map(|(i, _)| i as u32 + 1),
    );
    starts
}

fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.strip_suffix('\n')
        .unwrap_or(text)
        .split('\n')
        .collect()
}

/// Changed byte ranges of a paired old and new line (empty past
/// [`MAX_WORD_DIFF_CHARS`]).
pub fn word_ranges(old: &str, new: &str) -> (ByteRanges, ByteRanges) {
    if old.chars().count() + new.chars().count() > MAX_WORD_DIFF_CHARS {
        return (Vec::new(), Vec::new());
    }
    let push = |ranges: &mut Vec<(u32, u32)>, a: usize, b: usize| {
        if a == b {
            return;
        }
        match ranges.last_mut() {
            Some(last) if last.1 as usize == a => last.1 = b as u32,
            _ => ranges.push((a as u32, b as u32)),
        }
    };
    let (mut olds, mut news) = (Vec::new(), Vec::new());
    let (mut a, mut b) = (0usize, 0usize);
    let diff = TextDiff::from_words(old, new);
    for change in diff.iter_all_changes() {
        let len = change.value().len();
        match change.tag() {
            ChangeTag::Equal => {
                a += len;
                b += len;
            }
            ChangeTag::Delete => {
                push(&mut olds, a, a + len);
                a += len;
            }
            ChangeTag::Insert => {
                push(&mut news, b, b + len);
                b += len;
            }
        }
    }
    (olds, news)
}

/// The diff of `old` and `new` (texts with `\n` line ends).
pub fn compute(
    path: &str,
    old_path: Option<&str>,
    mode: DiffMode,
    old: &str,
    new: &str,
) -> DiffModel {
    let old_lines = split_lines(old);
    let new_lines = split_lines(new);
    let ops = capture_diff_slices(Algorithm::Patience, &old_lines, &new_lines);
    let groups = group_diff_ops(ops, CONTEXT);

    let mut rows: Vec<DiffRow> = Vec::new();
    let mut split: Vec<(Option<DiffRow>, Option<DiffRow>)> = Vec::new();
    let mut hunks = Vec::new();
    let (mut old_pos, mut new_pos) = (0usize, 0usize);
    let fold = |rows: &mut Vec<DiffRow>,
                split: &mut Vec<(Option<DiffRow>, Option<DiffRow>)>,
                old_at: usize,
                new_at: usize,
                lines: usize| {
        let row = DiffRow {
            kind: DiffRowKind::Folded {
                lines: lines as u32,
            },
            old_line: Some(old_at as u32 + 1),
            new_line: Some(new_at as u32 + 1),
            words: Vec::new(),
        };
        split.push((Some(row.clone()), Some(row.clone())));
        rows.push(row);
    };
    for group in &groups {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        let (o0, n0) = (first.old_range().start, first.new_range().start);
        if o0 > old_pos {
            fold(&mut rows, &mut split, old_pos, new_pos, o0 - old_pos);
        }
        let (o1, n1) = (last.old_range().end, last.new_range().end);
        let (old_len, new_len) = ((o1 - o0) as u32, (n1 - n0) as u32);
        hunks.push(Hunk {
            // git prints the line before an empty side.
            old_start: if old_len == 0 {
                o0 as u32
            } else {
                o0 as u32 + 1
            },
            old_len,
            new_start: if new_len == 0 {
                n0 as u32
            } else {
                n0 as u32 + 1
            },
            new_len,
            first_row: rows.len() as u32,
        });
        let (mut dels, mut ins): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
        let flush = |rows: &mut Vec<DiffRow>,
                     split: &mut Vec<(Option<DiffRow>, Option<DiffRow>)>,
                     dels: &mut Vec<usize>,
                     ins: &mut Vec<usize>| {
            let mut del_rows: Vec<DiffRow> = dels
                .iter()
                .map(|&o| DiffRow {
                    kind: DiffRowKind::Deleted,
                    old_line: Some(o as u32 + 1),
                    new_line: None,
                    words: Vec::new(),
                })
                .collect();
            let mut ins_rows: Vec<DiffRow> = ins
                .iter()
                .map(|&n| DiffRow {
                    kind: DiffRowKind::Added,
                    old_line: None,
                    new_line: Some(n as u32 + 1),
                    words: Vec::new(),
                })
                .collect();
            for (k, (&o, &n)) in dels.iter().zip(ins.iter()).enumerate() {
                let (a, b) = word_ranges(old_lines[o], new_lines[n]);
                del_rows[k].words = a;
                ins_rows[k].words = b;
            }
            for k in 0..del_rows.len().max(ins_rows.len()) {
                split.push((del_rows.get(k).cloned(), ins_rows.get(k).cloned()));
            }
            rows.extend(del_rows);
            rows.extend(ins_rows);
            dels.clear();
            ins.clear();
        };
        for op in group {
            match op.tag() {
                DiffTag::Equal => {
                    flush(&mut rows, &mut split, &mut dels, &mut ins);
                    for (o, n) in op.old_range().zip(op.new_range()) {
                        let row = DiffRow::context(o, n);
                        split.push((Some(row.clone()), Some(row.clone())));
                        rows.push(row);
                    }
                }
                DiffTag::Delete | DiffTag::Insert | DiffTag::Replace => {
                    dels.extend(op.old_range());
                    ins.extend(op.new_range());
                }
            }
        }
        flush(&mut rows, &mut split, &mut dels, &mut ins);
        old_pos = o1;
        new_pos = n1;
    }
    if old_pos < old_lines.len() {
        fold(
            &mut rows,
            &mut split,
            old_pos,
            new_pos,
            old_lines.len() - old_pos,
        );
    }
    let old_text: Arc<str> = Arc::from(old);
    let new_text: Arc<str> = Arc::from(new);
    DiffModel {
        path: path.to_owned(),
        old_path: old_path.map(str::to_owned),
        mode,
        old_starts: Arc::from(split_starts(old)),
        new_starts: Arc::from(split_starts(new)),
        old_text,
        new_text,
        hunks,
        rows_inline: rows,
        rows_split: split,
    }
}

/// The rows a folded row stands for, as context (to unfold it).
pub fn unfold(row: &DiffRow) -> Vec<DiffRow> {
    let DiffRowKind::Folded { lines } = row.kind else {
        return vec![row.clone()];
    };
    let (o, n) = (row.old_line.unwrap_or(1), row.new_line.unwrap_or(1));
    (0..lines)
        .map(|k| DiffRow::context((o + k - 1) as usize, (n + k - 1) as usize))
        .collect()
}

/// One side of a diff as bytes; `None`: the side does not have the file.
type Side = Option<Vec<u8>>;

fn git_side(repo_root: &Path, spec: &str) -> Result<Side, OpenError> {
    crate::git::git_output(repo_root, &["show", spec], GIT_TIMEOUT)
        .map_err(|()| OpenError::Io(format!("git show {spec} failed or timed out")))
}

fn work_side(repo_root: &Path, path: &str) -> Result<Side, OpenError> {
    let full = repo_root.join(path);
    match std::fs::metadata(&full) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(OpenError::Io(err.to_string())),
        Ok(meta) if meta.len() > LARGE_BYTES => Err(OpenError::TooLarge {
            size: meta.len(),
            lines: None,
        }),
        Ok(_) => std::fs::read(&full)
            .map(Some)
            .map_err(|err| OpenError::Io(err.to_string())),
    }
}

/// Reads both sides of `path` (relative to `repo_root`, `/` separators)
/// for `mode` and diffs them. `old_path` is the old name of a rename.
pub fn load(
    repo_root: &Path,
    path: &str,
    old_path: Option<&str>,
    mode: DiffMode,
) -> Result<DiffModel, OpenError> {
    let head_path = old_path.unwrap_or(path);
    let (old, new) = match mode {
        DiffMode::All => (
            git_side(repo_root, &format!("HEAD:{head_path}"))?,
            work_side(repo_root, path)?,
        ),
        DiffMode::Unstaged => (
            git_side(repo_root, &format!(":{path}"))?,
            work_side(repo_root, path)?,
        ),
        DiffMode::Staged => (
            git_side(repo_root, &format!("HEAD:{head_path}"))?,
            git_side(repo_root, &format!(":{path}"))?,
        ),
        DiffMode::Commit { hash } => {
            // The first parent (none for a root commit: an empty side).
            let hash = hash.as_str();
            (
                git_side(repo_root, &format!("{hash}^:{head_path}"))?,
                git_side(repo_root, &format!("{hash}:{path}"))?,
            )
        }
        DiffMode::Stash { index } => {
            let stash = format!("stash@{{{index}}}");
            let new = match git_side(repo_root, &format!("{stash}:{path}"))? {
                Some(bytes) => Some(bytes),
                // An untracked file of the stash: its third parent.
                None => git_side(repo_root, &format!("{stash}^3:{path}"))?,
            };
            (git_side(repo_root, &format!("{stash}^1:{path}"))?, new)
        }
    };
    let size = |s: &Side| s.as_ref().map_or(0, |b| b.len() as u64);
    let largest = size(&old).max(size(&new));
    if largest > LARGE_BYTES {
        return Err(OpenError::TooLarge {
            size: largest,
            lines: None,
        });
    }
    let binary = |s: &Side| {
        s.as_ref()
            .is_some_and(|b| is_binary(&b[..b.len().min(BINARY_SNIFF)]))
    };
    if binary(&old) || binary(&new) {
        return Err(OpenError::Binary { size: largest });
    }
    let text = |s: Side| s.map_or_else(String::new, |b| normalize_newlines(decode(&b)));
    let (old, new) = (text(old), text(new));
    let lines = split_starts(&old).len().max(split_starts(&new).len());
    if lines > LARGE_LINES {
        return Err(OpenError::TooLarge {
            size: largest,
            lines: Some(lines as u32),
        });
    }
    Ok(compute(path, old_path, mode, &old, &new))
}

/// A diff to compute in `diff-worker`.
#[derive(Debug, Clone)]
pub struct DiffJob {
    pub request: u64,
    /// The view (tab) asking: a newer job of the same view replaces a
    /// pending one.
    pub view: u64,
    pub repo_root: std::path::PathBuf,
    pub path: String,
    pub old_path: Option<String>,
    pub mode: DiffMode,
}

/// Handle of the `diff-worker` thread.
pub struct DiffWorker {
    tx: std::sync::mpsc::Sender<DiffJob>,
}

impl DiffWorker {
    pub fn spawn(proxy: winit::event_loop::EventLoopProxy<crate::event::UserEvent>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<DiffJob>();
        let spawned = std::thread::Builder::new()
            .name("diff-worker".into())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    // One pending job per view: the newest wins.
                    let mut jobs = vec![first];
                    while let Ok(next) = rx.try_recv() {
                        match jobs.iter_mut().find(|j| j.view == next.view) {
                            Some(slot) => *slot = next,
                            None => jobs.push(next),
                        }
                    }
                    for job in jobs {
                        let started = std::time::Instant::now();
                        let result =
                            load(&job.repo_root, &job.path, job.old_path.as_deref(), job.mode);
                        log::debug!(
                            "diff: {} ({:?}) in {} ms",
                            job.path,
                            job.mode,
                            started.elapsed().as_millis()
                        );
                        let event = crate::event::UserEvent::DiffReady {
                            request: job.request,
                            result,
                        };
                        if proxy.send_event(event).is_err() {
                            return;
                        }
                    }
                }
            });
        if let Err(err) = spawned {
            log::warn!("diff-worker thread failed to start: {err}");
        }
        Self { tx }
    }

    pub fn request(&self, job: DiffJob) {
        let _ = self.tx.send(job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn kinds(m: &DiffModel) -> String {
        m.rows_inline
            .iter()
            .map(|r| match r.kind {
                DiffRowKind::Context => ' ',
                DiffRowKind::Added => '+',
                DiffRowKind::Deleted => '-',
                DiffRowKind::Folded { .. } => '~',
            })
            .collect()
    }

    fn numbered(n: usize) -> String {
        (1..=n).map(|i| format!("line {i}\n")).collect()
    }

    #[test]
    fn hunks_context_and_folds() {
        let old = numbered(30);
        let new = old
            .replace("line 5\n", "line five\n")
            .replace("line 25\n", "");
        let m = compute("f.txt", None, DiffMode::All, &old, &new);
        assert_eq!(m.hunks.len(), 2);
        assert_eq!(
            (m.hunks[0].old_start, m.hunks[0].old_len),
            (2, 7),
            "{:?}",
            m.hunks
        );
        assert_eq!((m.hunks[0].new_start, m.hunks[0].new_len), (2, 7));
        assert_eq!((m.hunks[1].old_start, m.hunks[1].old_len), (22, 7));
        assert_eq!((m.hunks[1].new_start, m.hunks[1].new_len), (22, 6));
        // fold(1) ctx(3) -+ ctx(3) fold(13) ctx(3) - ctx(3) fold(2)
        assert_eq!(kinds(&m), "~   -+   ~   -   ~");
        assert_eq!(m.rows_inline[0].kind, DiffRowKind::Folded { lines: 1 });
        assert_eq!(m.rows_inline[9].kind, DiffRowKind::Folded { lines: 13 });
        assert_eq!(m.rows_inline[9].old_line, Some(9));
        assert_eq!(m.hunks[1].first_row, 10);
        assert_eq!(
            m.rows_inline.last().map(|r| r.kind),
            Some(DiffRowKind::Folded { lines: 2 })
        );
        // Unfolding gives the context rows back.
        let rows = unfold(&m.rows_inline[9]);
        assert_eq!(rows.len(), 13);
        assert_eq!(rows[0].old_line, Some(9));
        assert_eq!(m.old_line(9), "line 9");
        assert_eq!(m.new_line(29), "line 30");
        // Side by side: the deleted line has no partner.
        assert!(m.rows_split.iter().any(|(l, r)| {
            l.as_ref().is_some_and(|l| l.kind == DiffRowKind::Deleted) && r.is_none()
        }));
        assert_eq!(m.rows_split.len(), m.rows_inline.len() - 1);
    }

    #[test]
    fn changed_words_are_marked() {
        let m = compute(
            "a.rs",
            None,
            DiffMode::All,
            "let total = a + b;\n",
            "let sum = a + b;\n",
        );
        let del = &m.rows_inline[0];
        let add = &m.rows_inline[1];
        assert_eq!(del.kind, DiffRowKind::Deleted);
        assert_eq!(del.words, vec![(4, 9)]);
        assert_eq!(add.words, vec![(4, 7)]);
        assert_eq!(m.rows_split.len(), 1);
        // Too long: no marks.
        let long_a = "x".repeat(2_500);
        let long_b = "y".repeat(2_500);
        assert_eq!(word_ranges(&long_a, &long_b), (Vec::new(), Vec::new()));
        // Multibyte.
        let (a, b) = word_ranges("año viejo", "año nuevo");
        assert_eq!(a, vec![(5, 10)]);
        assert_eq!(b, vec![(5, 10)]);
    }

    #[test]
    fn whole_file_added_deleted_and_unchanged() {
        let added = compute("n.txt", None, DiffMode::All, "", "a\nb\n");
        assert_eq!(kinds(&added), "++");
        assert_eq!(
            added.hunks[0],
            Hunk {
                old_start: 0,
                old_len: 0,
                new_start: 1,
                new_len: 2,
                first_row: 0
            }
        );
        let deleted = compute("d.txt", None, DiffMode::All, "a\nb\n", "");
        assert_eq!(kinds(&deleted), "--");
        assert_eq!(
            (deleted.hunks[0].new_start, deleted.hunks[0].new_len),
            (0, 0)
        );
        let same = compute("s.txt", None, DiffMode::All, "a\nb\n", "a\nb\n");
        assert!(same.unchanged());
        assert_eq!(kinds(&same), "~");
        let empty = compute("e.txt", None, DiffMode::All, "", "");
        assert!(empty.rows_inline.is_empty());
        // A missing final newline is not a change.
        assert!(compute("x", None, DiffMode::All, "a\n", "a").unchanged());
    }

    /// `@@ -a,b +c,d @@` headers of `git diff` output.
    fn git_hunks(out: &str) -> Vec<(u32, u32, u32, u32)> {
        let side = |s: &str| {
            let mut it = s[1..].split(',');
            let start = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            let len = it.next().map_or(1, |v| v.parse().unwrap_or(0));
            (start, len)
        };
        out.lines()
            .filter(|l| l.starts_with("@@ "))
            .map(|l| {
                let mut parts = l.split(' ');
                let (a, b) = side(parts.nth(1).unwrap_or("-0"));
                let (c, d) = side(parts.next().unwrap_or("+0"));
                (a, b, c, d)
            })
            .collect()
    }

    fn hunks(m: &DiffModel) -> Vec<(u32, u32, u32, u32)> {
        m.hunks
            .iter()
            .map(|h| (h.old_start, h.old_len, h.new_start, h.new_len))
            .collect()
    }

    #[test]
    fn modes_match_git_in_a_real_repo() {
        let git_ok = Command::new("git")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !git_ok {
            eprintln!("skipping live git test: git not in PATH");
            return;
        }
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let repo = std::env::temp_dir().join(format!("xlr8-diff-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| -> String {
            let out = Command::new("git")
                .args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"])
                .args(args)
                .current_dir(&repo)
                .env("GIT_AUTHOR_NAME", "Test")
                .env("GIT_AUTHOR_EMAIL", "test@example.com")
                .env("GIT_COMMITTER_NAME", "Test")
                .env("GIT_COMMITTER_EMAIL", "test@example.com")
                .stderr(Stdio::null())
                .output()
                .expect("git");
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let write = |name: &str, text: &str| std::fs::write(repo.join(name), text).unwrap();
        git(&["init", "-b", "main"]);

        // No commits yet: All and Staged compare with nothing.
        write("f.txt", &numbered(40));
        git(&["add", "f.txt"]);
        let all = load(&repo, "f.txt", None, DiffMode::All).expect("diff");
        assert_eq!(hunks(&all), vec![(0, 0, 1, 40)]);
        let staged = load(&repo, "f.txt", None, DiffMode::Staged).expect("diff");
        assert_eq!(hunks(&staged), vec![(0, 0, 1, 40)]);
        assert!(
            load(&repo, "f.txt", None, DiffMode::Unstaged)
                .expect("diff")
                .unchanged()
        );

        git(&["commit", "-q", "-m", "one"]);
        write("old.txt", &numbered(10));
        git(&["add", "old.txt"]);
        git(&["commit", "-q", "-m", "two"]);
        // Staged: line 3; unstaged: lines 20 and 35; a rename with an edit.
        let staged_text = numbered(40).replace("line 3\n", "line three\n");
        write("f.txt", &staged_text);
        git(&["add", "f.txt"]);
        write(
            "f.txt",
            &staged_text
                .replace("line 20\n", "line twenty\nextra\n")
                .replace("line 35\n", ""),
        );
        git(&["mv", "old.txt", "new.txt"]);
        write("new.txt", &numbered(10).replace("line 9\n", "line nine\n"));
        git(&["add", "new.txt"]);
        write("u.txt", "untracked\nfile\n");

        let check = |mode: DiffMode, args: &[&str]| {
            let model = load(&repo, "f.txt", None, mode).expect("diff");
            let mut full = vec!["diff", "--no-color", "-U3", "--diff-algorithm=patience"];
            full.extend_from_slice(args);
            full.extend_from_slice(&["--", "f.txt"]);
            assert_eq!(hunks(&model), git_hunks(&git(&full)), "{mode:?}");
            assert!(!model.hunks.is_empty());
        };
        check(DiffMode::All, &["HEAD"]);
        check(DiffMode::Unstaged, &[]);
        check(DiffMode::Staged, &["--cached"]);

        // The rename compares with the old path.
        let renamed = load(&repo, "new.txt", Some("old.txt"), DiffMode::All).expect("diff");
        assert_eq!(hunks(&renamed), vec![(6, 5, 6, 5)]);
        // Untracked: all added; deleted: all removed.
        let untracked = load(&repo, "u.txt", None, DiffMode::All).expect("diff");
        assert_eq!(kinds(&untracked), "++");
        std::fs::remove_file(repo.join("f.txt")).unwrap();
        let deleted = load(&repo, "f.txt", None, DiffMode::All).expect("diff");
        assert!(
            deleted
                .rows_inline
                .iter()
                .all(|r| r.kind == DiffRowKind::Deleted)
        );
        assert_eq!(deleted.rows_inline.len(), 40);
        // Binary.
        std::fs::write(repo.join("b.bin"), [0u8, 1, 2]).unwrap();
        assert!(matches!(
            load(&repo, "b.bin", None, DiffMode::All),
            Err(OpenError::Binary { .. })
        ));
        let _ = std::fs::remove_dir_all(&repo);
    }
}
