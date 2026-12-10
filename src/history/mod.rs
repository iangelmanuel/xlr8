//! Persistent command history (SPEC 09).
//!
//! Only successful commands (exit code `0`) with text become suggestions;
//! private ones (leading space or tab) never enter. Entries are deduplicated
//! by exact text and ranked by frecency:
//! `score = count × weight(age) × project bonus`.
//!
//! Prefix queries use a `Vec` of indices sorted by command bytes: a prefix is
//! a binary-searched range, so a 1-character prefix over 50 000 entries is
//! scored in well under 1 ms (no trie: more memory for the same cost).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::shell::record::{CommandRecord, CommandState};

pub mod ai_usage;
pub mod stats;
pub mod store;

/// Current `history.json` format version.
pub const HISTORY_VERSION: u32 = 1;

/// Projects kept per entry; the least used is dropped.
pub const MAX_PROJECTS: usize = 4;

/// Frecency bonus when the entry was used in the active tab's project.
const PROJECT_BONUS: f64 = 2.0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectUse {
    #[serde(with = "json_path")]
    pub root: PathBuf,
    pub count: u32,
    /// Unix seconds.
    pub last_used: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub command: String,
    pub count: u32,
    /// Unix seconds.
    pub last_used: u64,
    /// At most [`MAX_PROJECTS`] projects, the least used is dropped.
    #[serde(default)]
    pub projects: Vec<ProjectUse>,
}

impl HistoryEntry {
    pub fn is_multiline(&self) -> bool {
        self.command.contains('\n')
    }

    /// Frecency of the entry at `now`, with the bonus when it was used in
    /// `project`.
    pub fn score(&self, now: u64, project: Option<&Path>) -> f64 {
        let bonus = match project {
            Some(p) if self.projects.iter().any(|u| u.root.as_os_str() == p) => PROJECT_BONUS,
            _ => 1.0,
        };
        f64::from(self.count) * age_weight(now.saturating_sub(self.last_used)) * bonus
    }

    /// Adds one use at `at` (unix seconds), in `project` when known.
    fn touch(&mut self, at: u64, project: Option<&Path>) {
        self.count = self.count.saturating_add(1);
        self.last_used = self.last_used.max(at);
        if let Some(root) = project {
            add_project(
                &mut self.projects,
                ProjectUse {
                    root: root.to_path_buf(),
                    count: 1,
                    last_used: at,
                },
            );
        }
    }

    /// Folds `other` (same command) into `self`: counts add up, the latest
    /// use wins and projects merge.
    fn absorb(&mut self, other: HistoryEntry) {
        self.count = self.count.saturating_add(other.count);
        self.last_used = self.last_used.max(other.last_used);
        for p in other.projects {
            add_project(&mut self.projects, p);
        }
    }
}

/// Adds `usage` to `projects` (merging with the same root) and keeps the
/// [`MAX_PROJECTS`] most used.
fn add_project(projects: &mut Vec<ProjectUse>, usage: ProjectUse) {
    if let Some(p) = projects.iter_mut().find(|p| p.root == usage.root) {
        p.count = p.count.saturating_add(usage.count);
        p.last_used = p.last_used.max(usage.last_used);
    } else {
        projects.push(usage);
    }
    if projects.len() > MAX_PROJECTS {
        projects.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| b.last_used.cmp(&a.last_used))
        });
        projects.truncate(MAX_PROJECTS);
    }
}

/// Weight of an entry by the age of its last use, in seconds.
fn age_weight(age: u64) -> f64 {
    const HOUR: u64 = 3600;
    const DAY: u64 = 24 * HOUR;
    match age {
        a if a < HOUR => 4.0,
        a if a < DAY => 2.0,
        a if a < 7 * DAY => 1.0,
        a if a < 30 * DAY => 0.5,
        _ => 0.25,
    }
}

/// `history.json`.
#[derive(Debug, Serialize, Deserialize)]
pub struct HistoryFile {
    pub version: u32,
    pub entries: Vec<HistoryEntry>,
}

/// Borrowed form of [`HistoryFile`] for writing without cloning.
#[derive(Serialize)]
struct HistoryFileRef<'a> {
    version: u32,
    entries: &'a [HistoryEntry],
}

/// A finished command ready to be recorded (built on the UI thread).
#[derive(Debug, Clone)]
pub struct FinishedCommand {
    /// `OSC 633;E` text (or the text the editor sent).
    pub command: Option<String>,
    /// Sent with a leading space or tab: never stored in the history.
    pub private: bool,
    pub cwd: Option<PathBuf>,
    /// Git root containing `cwd`.
    pub project: Option<PathBuf>,
    pub state: CommandState,
    pub exit_code: Option<i32>,
    pub duration: Option<Duration>,
    pub finished_at: SystemTime,
}

impl FinishedCommand {
    /// The text the history stores for this command, or `None` when it must
    /// not enter: failed, interrupted, without text or private.
    pub fn history_text(&self) -> Option<&str> {
        if self.private || self.state != CommandState::Succeeded || self.exit_code != Some(0) {
            return None;
        }
        normalize(self.command.as_deref()?)
    }
}

/// Finished records with an id above `after`, in order, ready to record,
/// and the id to remember for the next call. Stops at the first record still
/// running so none is skipped. `private_id` is the record the editor sent
/// with a leading space; `project` is the tab's git root.
pub fn collect_finished<'a>(
    records: impl IntoIterator<Item = &'a CommandRecord>,
    after: u64,
    private_id: Option<u64>,
    project: Option<&Path>,
) -> (Vec<FinishedCommand>, u64) {
    let mut last = after;
    let mut out = Vec::new();
    for r in records.into_iter().filter(|r| r.id > after) {
        // Restored from the saved session (SPEC 14): already counted when
        // they ran.
        if r.origin.is_restored() {
            last = r.id;
            continue;
        }
        if r.state == CommandState::Running {
            break;
        }
        let Some(finished_at) = r.finished_at else {
            break;
        };
        let leading_space = r
            .command
            .as_deref()
            .is_some_and(|c| c.starts_with([' ', '\t']));
        out.push(FinishedCommand {
            command: r.command.clone(),
            private: private_id == Some(r.id) || leading_space,
            cwd: r.cwd.clone(),
            project: project.map(Path::to_path_buf),
            state: r.state,
            exit_code: r.exit_code,
            duration: r.duration,
            finished_at,
        });
        last = r.id;
    }
    (out, last)
}

/// History key of `command`: trailing whitespace removed. `None` when empty
/// or private (leading space or tab).
pub fn normalize(command: &str) -> Option<&str> {
    if command.starts_with([' ', '\t']) {
        return None;
    }
    let text = command.trim_end();
    (!text.is_empty()).then_some(text)
}

/// Unix seconds of `at` (0 before the epoch).
pub fn unix_secs(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Why `history.json` or `stats.json` could not be read.
#[derive(Debug)]
pub enum JsonLoadError {
    Syntax(serde_json::Error),
    UnknownVersion(u32),
}

impl std::fmt::Display for JsonLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax(err) => write!(f, "invalid JSON: {err}"),
            Self::UnknownVersion(v) => write!(f, "unknown version {v}"),
        }
    }
}

impl std::error::Error for JsonLoadError {}

/// No project in a [`RankKey`] slot.
const NO_PROJECT: u32 = u32::MAX;

/// Ranking data of one entry, stored contiguously in `sorted` order so a
/// prefix range is scored with a sequential scan instead of chasing each
/// entry's heap pointers (the difference between ~10 ms and < 1 ms for a
/// 1-character prefix over 50 000 entries).
#[derive(Debug, Clone, Copy)]
struct RankKey {
    count: u32,
    /// Byte length of the command.
    len: u32,
    last_used: u64,
    /// Interned project roots ([`NO_PROJECT`] when unused).
    projects: [u32; MAX_PROJECTS],
    multiline: bool,
}

impl RankKey {
    fn score(&self, now: u64, project: Option<u32>) -> f64 {
        let bonus = match project {
            Some(id) if self.projects.contains(&id) => PROJECT_BONUS,
            _ => 1.0,
        };
        f64::from(self.count) * age_weight(now.saturating_sub(self.last_used)) * bonus
    }
}

/// In-memory history with a sorted index for prefix queries.
#[derive(Debug, Clone)]
pub struct History {
    entries: Vec<HistoryEntry>,
    /// Indices into `entries` sorted by `command` bytes: prefix = binary
    /// search range.
    sorted: Vec<u32>,
    /// Ranking keys aligned with `sorted`.
    keys: Vec<RankKey>,
    by_command: HashMap<Box<str>, u32>,
    /// Interned project roots referenced by `keys`.
    project_ids: HashMap<PathBuf, u32>,
    max_entries: usize,
    /// Pause from the palette (memory only).
    paused: bool,
}

impl History {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Vec::new(),
            sorted: Vec::new(),
            keys: Vec::new(),
            by_command: HashMap::new(),
            project_ids: HashMap::new(),
            max_entries: max_entries.max(1),
            paused: false,
        }
    }

    /// Builds a history from stored entries: invalid ones are dropped,
    /// duplicates merged and the result trimmed to `max_entries`.
    pub fn from_entries(entries: Vec<HistoryEntry>, max_entries: usize) -> Self {
        let mut history = Self::new(max_entries);
        history.merge(entries, unix_secs(SystemTime::now()));
        history
    }

    /// Parses `history.json`.
    pub fn from_json(text: &str, max_entries: usize) -> Result<Self, JsonLoadError> {
        let file: HistoryFile = serde_json::from_str(text).map_err(JsonLoadError::Syntax)?;
        if file.version != HISTORY_VERSION {
            return Err(JsonLoadError::UnknownVersion(file.version));
        }
        Ok(Self::from_entries(file.entries, max_entries))
    }

    /// Compact `history.json` text (SPEC 20).
    pub fn to_json(&self) -> String {
        let file = HistoryFileRef {
            version: HISTORY_VERSION,
            entries: &self.entries,
        };
        serde_json::to_string(&file).unwrap_or_else(|err| {
            log::warn!("history: cannot serialize: {err}");
            String::new()
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    #[cfg(test)]
    pub fn get(&self, command: &str) -> Option<&HistoryEntry> {
        self.by_command
            .get(command)
            .map(|&i| &self.entries[i as usize])
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Records `cmd` when it qualifies (see [`FinishedCommand::history_text`])
    /// and the history is not paused. Returns whether the history changed.
    pub fn record(&mut self, cmd: &FinishedCommand) -> bool {
        if self.paused {
            return false;
        }
        let Some(text) = cmd.history_text() else {
            return false;
        };
        self.add_use(text, unix_secs(cmd.finished_at), cmd.project.as_deref());
        true
    }

    /// One use of `text` (already normalized) at `at`.
    fn add_use(&mut self, text: &str, at: u64, project: Option<&Path>) {
        if let Some(&i) = self.by_command.get(text) {
            self.entries[i as usize].touch(at, project);
            let pos = self.sorted_pos(text);
            self.keys[pos] = self.rank_key(i as usize);
            return;
        }
        let mut entry = HistoryEntry {
            command: text.to_owned(),
            count: 0,
            last_used: at,
            projects: Vec::new(),
        };
        entry.touch(at, project);
        self.insert(entry);
        if self.entries.len() > self.max_entries {
            self.evict_batch(at);
        }
    }

    /// Appends a new entry (its command is not in the history yet).
    fn insert(&mut self, entry: HistoryEntry) {
        let i = self.entries.len() as u32;
        let pos = self.sorted_pos(&entry.command);
        self.by_command.insert(entry.command.as_str().into(), i);
        self.entries.push(entry);
        self.sorted.insert(pos, i);
        let key = self.rank_key(i as usize);
        self.keys.insert(pos, key);
    }

    /// Position in `sorted` of `command` (or where it would be inserted).
    fn sorted_pos(&self, command: &str) -> usize {
        let entries = &self.entries;
        self.sorted
            .partition_point(|&j| entries[j as usize].command.as_str() < command)
    }

    /// Id of `root`, interning it when new.
    fn intern(&mut self, root: &Path) -> u32 {
        if let Some(&id) = self.project_ids.get(root) {
            return id;
        }
        let id = self.project_ids.len() as u32;
        self.project_ids.insert(root.to_path_buf(), id);
        id
    }

    /// Ranking key of `entries[i]`.
    fn rank_key(&mut self, i: usize) -> RankKey {
        let mut projects = [NO_PROJECT; MAX_PROJECTS];
        for slot in 0..self.entries[i].projects.len().min(MAX_PROJECTS) {
            let root = self.entries[i].projects[slot].root.clone();
            projects[slot] = self.intern(&root);
        }
        let e = &self.entries[i];
        RankKey {
            count: e.count,
            len: u32::try_from(e.command.len()).unwrap_or(u32::MAX),
            last_used: e.last_used,
            projects,
            multiline: e.is_multiline(),
        }
    }

    /// Over the limit: drops the lowest-scored 1 % (global score, without
    /// project bonus) in one go, so eviction is not paid on every command.
    fn evict_batch(&mut self, now: u64) {
        let batch = self.max_entries.div_ceil(100);
        let keep = self
            .entries
            .len()
            .saturating_sub(batch)
            .min(self.max_entries);
        self.trim_to(keep.max(1), now);
    }

    /// Changes the limit and trims to it by lowest score when needed.
    pub fn set_max_entries(&mut self, max_entries: usize, now: u64) {
        self.max_entries = max_entries.max(1);
        if self.entries.len() > self.max_entries {
            self.trim_to(self.max_entries, now);
        }
    }

    /// Keeps the `keep` best-scored entries (global score; ties keep the most
    /// recent).
    fn trim_to(&mut self, keep: usize, now: u64) {
        if self.entries.len() <= keep {
            return;
        }
        let mut entries = std::mem::take(&mut self.entries);
        entries.sort_by(|a, b| {
            b.score(now, None)
                .total_cmp(&a.score(now, None))
                .then_with(|| b.last_used.cmp(&a.last_used))
        });
        entries.truncate(keep);
        self.rebuild(entries);
    }

    /// Replaces every entry and rebuilds both indices.
    fn rebuild(&mut self, entries: Vec<HistoryEntry>) {
        self.entries = entries;
        self.by_command = self
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.command.as_str().into(), i as u32))
            .collect();
        self.sorted = (0..self.entries.len() as u32).collect();
        let entries = &self.entries;
        self.sorted.sort_unstable_by(|&a, &b| {
            entries[a as usize]
                .command
                .cmp(&entries[b as usize].command)
        });
        self.project_ids.clear();
        let sorted = std::mem::take(&mut self.sorted);
        self.keys = sorted.iter().map(|&i| self.rank_key(i as usize)).collect();
        self.sorted = sorted;
    }

    /// Empties the history (the pause state stays).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.sorted.clear();
        self.keys.clear();
        self.by_command.clear();
        self.project_ids.clear();
    }

    /// Folds `incoming` into the history: counts add up, the latest use
    /// wins, projects merge. Invalid entries (empty or private text) are
    /// dropped and the result is trimmed to `max_entries`.
    pub fn merge(&mut self, incoming: Vec<HistoryEntry>, now: u64) {
        let mut entries = std::mem::take(&mut self.entries);
        let mut index: HashMap<String, usize> = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.command.clone(), i))
            .collect();
        for mut entry in incoming {
            let Some(text) = normalize(&entry.command) else {
                continue;
            };
            if entry.count == 0 {
                continue;
            }
            if text.len() != entry.command.len() {
                entry.command = text.to_owned();
            }
            let mut projects = std::mem::take(&mut entry.projects);
            projects.retain(|p| !p.root.as_os_str().is_empty() && p.count > 0);
            match index.get(&entry.command) {
                Some(&i) => {
                    entry.projects = projects;
                    entries[i].absorb(entry);
                }
                None => {
                    for p in projects {
                        add_project(&mut entry.projects, p);
                    }
                    index.insert(entry.command.clone(), entries.len());
                    entries.push(entry);
                }
            }
        }
        self.rebuild(entries);
        if self.entries.len() > self.max_entries {
            self.trim_to(self.max_entries, now);
        }
    }

    /// Positions in `sorted` of the entries whose command starts with
    /// `prefix` (byte order).
    fn prefix_range(&self, prefix: &str) -> std::ops::Range<usize> {
        let entries = &self.entries;
        let start = self.sorted_pos(prefix);
        let len = self.sorted[start..]
            .partition_point(|&i| entries[i as usize].command.starts_with(prefix));
        start..start + len
    }

    /// Interned id of `project`; `None` when no entry was used there.
    fn project_id(&self, project: Option<&Path>) -> Option<u32> {
        self.project_ids.get(project?).copied()
    }

    /// Best single-line entry for ghost text: starts with `prefix`
    /// (case-sensitive), is not `prefix` itself, highest score with the
    /// project bonus; ties go to the most recent.
    pub fn best_prefix(
        &self,
        prefix: &str,
        project: Option<&Path>,
        now: u64,
    ) -> Option<&HistoryEntry> {
        if prefix.is_empty() {
            return None;
        }
        let range = self.prefix_range(prefix);
        let project = self.project_id(project);
        let prefix_len = prefix.len() as u32;
        let mut best: Option<(usize, f64, u64)> = None;
        for (pos, key) in self.keys[range.clone()].iter().enumerate() {
            if key.len == prefix_len || key.multiline {
                continue;
            }
            let score = key.score(now, project);
            let better = match best {
                None => true,
                Some((_, s, last)) => score > s || (score == s && key.last_used > last),
            };
            if better {
                best = Some((pos, score, key.last_used));
            }
        }
        best.map(|(pos, _, _)| &self.entries[self.sorted[range.start + pos] as usize])
    }

    /// Entries starting with `prefix` (multiline included), best first, at
    /// most `limit`.
    pub fn prefix_candidates(
        &self,
        prefix: &str,
        project: Option<&Path>,
        now: u64,
        limit: usize,
    ) -> Vec<&HistoryEntry> {
        let range = self.prefix_range(prefix);
        let project = self.project_id(project);
        let mut scored: Vec<(usize, f64, u64)> = self.keys[range.clone()]
            .iter()
            .enumerate()
            .map(|(pos, key)| (range.start + pos, key.score(now, project), key.last_used))
            .collect();
        // Positions are in byte order, so `a.0 < b.0` breaks ties by command.
        let order = |a: &(usize, f64, u64), b: &(usize, f64, u64)| {
            b.1.total_cmp(&a.1)
                .then_with(|| b.2.cmp(&a.2))
                .then_with(|| a.0.cmp(&b.0))
        };
        // Only the best `limit` are sorted: O(n) selection first.
        if limit == 0 {
            return Vec::new();
        }
        if scored.len() > limit {
            scored.select_nth_unstable_by(limit - 1, order);
            scored.truncate(limit);
        }
        scored.sort_by(order);
        scored
            .into_iter()
            .map(|(pos, _, _)| &self.entries[self.sorted[pos] as usize])
            .collect()
    }

    /// Every command, most recently used first (for `↑`/`↓`).
    pub fn by_recency(&self) -> Vec<&str> {
        let mut order: Vec<&HistoryEntry> = self.entries.iter().collect();
        order.sort_by(|a, b| {
            b.last_used
                .cmp(&a.last_used)
                .then_with(|| b.count.cmp(&a.count))
        });
        order.into_iter().map(|e| e.command.as_str()).collect()
    }
}

/// Paths in JSON always use `/`, on every platform; on Windows they are read
/// back with `\` so they compare equal to native paths.
pub(crate) mod json_path {
    use std::path::{Path, PathBuf};

    use serde::{Deserialize, Deserializer, Serializer};

    pub fn to_json(path: &Path) -> String {
        let text = path.to_string_lossy();
        if cfg!(windows) {
            text.replace('\\', "/")
        } else {
            text.into_owned()
        }
    }

    pub fn from_json(text: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(text.replace('/', "\\"))
        } else {
            PathBuf::from(text)
        }
    }

    pub fn serialize<S: Serializer>(path: &Path, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&to_json(path))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<PathBuf, D::Error> {
        let text = String::deserialize(d)?;
        Ok(from_json(&text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const NOW: u64 = 1_764_547_200;
    const HOUR: u64 = 3600;
    const DAY: u64 = 24 * HOUR;

    fn root(name: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!("C:\\dev\\{name}"))
        } else {
            PathBuf::from(format!("/dev/{name}"))
        }
    }

    fn finished(cmd: &str, at: u64) -> FinishedCommand {
        FinishedCommand {
            command: Some(cmd.to_owned()),
            private: false,
            cwd: None,
            project: None,
            state: CommandState::Succeeded,
            exit_code: Some(0),
            duration: Some(Duration::from_millis(10)),
            finished_at: UNIX_EPOCH + Duration::from_secs(at),
        }
    }

    fn entry(cmd: &str, count: u32, last_used: u64) -> HistoryEntry {
        HistoryEntry {
            command: cmd.to_owned(),
            count,
            last_used,
            projects: Vec::new(),
        }
    }

    fn assert_indices(h: &History) {
        assert_eq!(h.sorted.len(), h.entries.len());
        assert_eq!(h.keys.len(), h.entries.len());
        for (pos, key) in h.keys.iter().enumerate() {
            let e = &h.entries[h.sorted[pos] as usize];
            assert_eq!((key.count, key.last_used), (e.count, e.last_used));
        }
        assert_eq!(h.by_command.len(), h.entries.len());
        for w in h.sorted.windows(2) {
            assert!(h.entries[w[0] as usize].command < h.entries[w[1] as usize].command);
        }
        for (i, e) in h.entries.iter().enumerate() {
            assert_eq!(h.by_command[e.command.as_str()], i as u32);
        }
    }

    #[test]
    fn only_successful_commands_with_text_are_recorded() {
        let mut h = History::new(100);
        assert!(h.record(&finished("cargo test", NOW)));

        let mut failed = finished("cargo tset", NOW);
        failed.state = CommandState::Failed;
        failed.exit_code = Some(101);
        assert!(!h.record(&failed));

        let mut interrupted = finished("sleep 10", NOW);
        interrupted.state = CommandState::Interrupted;
        interrupted.exit_code = Some(130);
        assert!(!h.record(&interrupted));

        let mut nonzero = finished("false", NOW);
        nonzero.exit_code = Some(1);
        assert!(!h.record(&nonzero));

        let mut no_code = finished("x", NOW);
        no_code.exit_code = None;
        assert!(!h.record(&no_code));

        let mut no_text = finished("", NOW);
        no_text.command = None;
        assert!(!h.record(&no_text));
        assert!(!h.record(&finished("   ", NOW)));

        assert_eq!(h.len(), 1);
        assert_indices(&h);
    }

    #[test]
    fn private_commands_never_enter() {
        let mut h = History::new(100);
        assert!(!h.record(&finished(" secret --token x", NOW)));
        assert!(!h.record(&finished("\tsecret", NOW)));
        let mut marked = finished("ls", NOW);
        marked.private = true;
        assert!(!h.record(&marked));
        assert!(h.is_empty());
    }

    #[test]
    fn duplicates_increment_count() {
        let mut h = History::new(100);
        h.record(&finished("git status", NOW - DAY));
        h.record(&finished("git status  ", NOW));
        assert_eq!(h.len(), 1);
        let e = h.get("git status").expect("entry");
        assert_eq!(e.count, 2);
        assert_eq!(e.last_used, NOW);
    }

    #[test]
    fn paused_history_records_nothing() {
        let mut h = History::new(100);
        h.set_paused(true);
        assert!(!h.record(&finished("ls", NOW)));
        h.set_paused(false);
        assert!(h.record(&finished("ls", NOW)));
    }

    #[test]
    fn projects_are_tracked_and_capped() {
        let mut h = History::new(100);
        let names = ["a", "a", "a", "b", "c", "d", "e"];
        for (i, name) in names.iter().enumerate() {
            let mut cmd = finished("make", NOW + i as u64);
            cmd.project = Some(root(name));
            h.record(&cmd);
        }
        let e = h.get("make").expect("entry");
        assert_eq!(e.count, 7);
        assert_eq!(e.projects.len(), MAX_PROJECTS);
        let a = e.projects.iter().find(|p| p.root == root("a")).expect("a");
        assert_eq!(a.count, 3);
        // Ties on count drop the oldest use: "b".
        assert!(e.projects.iter().all(|p| p.root != root("b")));
        assert!(e.projects.iter().any(|p| p.root == root("e")));
    }

    fn rec(id: u64, text: &str, state: CommandState) -> CommandRecord {
        use crate::shell::record::{AbsLine, LineRange};
        let done = state != CommandState::Running;
        CommandRecord {
            id,
            command: Some(text.to_owned()),
            cwd: Some(root("x")),
            started_at: UNIX_EPOCH + Duration::from_secs(NOW),
            finished_at: done.then(|| UNIX_EPOCH + Duration::from_secs(NOW + 1)),
            duration: done.then(|| Duration::from_secs(1)),
            exit_code: match state {
                CommandState::Succeeded => Some(0),
                CommandState::Failed => Some(2),
                _ => None,
            },
            lines: LineRange {
                prompt: AbsLine(0),
                input: None,
                output: AbsLine(0),
                end: None,
            },
            state,
            origin: crate::shell::record::RecordOrigin::Live,
        }
    }

    #[test]
    fn collect_finished_skips_restored_records() {
        use crate::shell::record::{InterruptCause, RecordOrigin};
        let mut old = rec(1, "restored", CommandState::Succeeded);
        old.origin = RecordOrigin::Restored { interrupted: None };
        let mut cut = rec(2, "npm run dev", CommandState::Interrupted);
        cut.origin = RecordOrigin::Restored {
            interrupted: Some(InterruptCause::ClosedByXlr8),
        };
        let records = [old, cut, rec(3, "ls", CommandState::Succeeded)];
        let (cmds, last) = collect_finished(&records, 0, None, None);
        assert_eq!(last, 3);
        let texts: Vec<_> = cmds.iter().filter_map(|c| c.command.as_deref()).collect();
        assert_eq!(texts, ["ls"]);
    }

    #[test]
    fn collect_finished_takes_new_records_in_order() {
        let records = [
            rec(1, "old", CommandState::Succeeded),
            rec(2, "ls", CommandState::Succeeded),
            rec(3, "lss", CommandState::Failed),
            rec(4, " hidden", CommandState::Succeeded),
            rec(5, "editor-private", CommandState::Succeeded),
            rec(6, "sleep 9", CommandState::Running),
        ];
        let project = root("p");
        let (cmds, last) = collect_finished(&records, 1, Some(5), Some(&project));
        assert_eq!(last, 5);
        let texts: Vec<_> = cmds
            .iter()
            .map(|c| c.command.as_deref().unwrap_or(""))
            .collect();
        assert_eq!(texts, ["ls", "lss", " hidden", "editor-private"]);
        assert_eq!(
            cmds.iter().map(|c| c.private).collect::<Vec<_>>(),
            [false, false, true, true]
        );
        assert!(
            cmds.iter()
                .all(|c| c.project.as_deref() == Some(project.as_path()))
        );
        assert_eq!(cmds[1].state, CommandState::Failed);

        // Nothing new until the running one finishes.
        let (cmds, last) = collect_finished(&records, 5, None, None);
        assert!(cmds.is_empty());
        assert_eq!(last, 5);

        let mut h = History::new(100);
        for c in collect_finished(&records, 0, Some(5), None).0 {
            h.record(&c);
        }
        let stored: Vec<_> = h.entries().iter().map(|e| e.command.as_str()).collect();
        assert_eq!(stored, ["old", "ls"]);
    }

    #[test]
    fn age_weights() {
        let e = |age| entry("x", 1, NOW - age).score(NOW, None);
        assert_eq!(e(0), 4.0);
        assert_eq!(e(HOUR - 1), 4.0);
        assert_eq!(e(HOUR), 2.0);
        assert_eq!(e(DAY), 1.0);
        assert_eq!(e(7 * DAY), 0.5);
        assert_eq!(e(30 * DAY), 0.25);
        assert_eq!(e(400 * DAY), 0.25);
    }

    #[test]
    fn project_bonus_wins_on_equal_count_and_age() {
        let mut h = History::new(100);
        let mut here = finished("npm run dev", NOW);
        here.project = Some(root("web"));
        let mut there = finished("npm run build", NOW);
        there.project = Some(root("api"));
        h.record(&here);
        h.record(&there);
        let best = h.best_prefix("npm", Some(&root("web")), NOW).expect("best");
        assert_eq!(best.command, "npm run dev");
        let best = h.best_prefix("npm", Some(&root("api")), NOW).expect("best");
        assert_eq!(best.command, "npm run build");
    }

    #[test]
    fn best_prefix_rules() {
        let mut h = History::new(100);
        h.merge(
            vec![
                entry("git status", 5, NOW - DAY),
                entry("git stash", 5, NOW - 2 * DAY),
                entry("git", 50, NOW),
                entry("git log\n--oneline", 99, NOW),
                entry("Git", 99, NOW),
            ],
            NOW,
        );
        // Ties (same count, same weight) go to the most recent.
        assert_eq!(
            h.best_prefix("git s", None, NOW).expect("best").command,
            "git status"
        );
        // Never the text itself, never multiline, case-sensitive.
        assert_eq!(
            h.best_prefix("git", None, NOW).expect("best").command,
            "git status"
        );
        assert!(h.best_prefix("GIT", None, NOW).is_none());
        assert!(h.best_prefix("", None, NOW).is_none());
        assert!(h.best_prefix("zzz", None, NOW).is_none());
    }

    #[test]
    fn prefix_candidates_include_multiline_and_are_ranked() {
        let mut h = History::new(100);
        h.merge(
            vec![
                entry("cargo build", 1, NOW),
                entry("cargo test", 9, NOW),
                entry("cargo run\n--release", 3, NOW),
                entry("cat x", 99, NOW),
            ],
            NOW,
        );
        let c: Vec<_> = h
            .prefix_candidates("cargo", None, NOW, 10)
            .into_iter()
            .map(|e| e.command.as_str())
            .collect();
        assert_eq!(c, ["cargo test", "cargo run\n--release", "cargo build"]);
        assert_eq!(h.prefix_candidates("cargo", None, NOW, 1).len(), 1);
        assert_eq!(h.prefix_candidates("", None, NOW, 10).len(), 4);
    }

    #[test]
    fn eviction_drops_one_percent_by_score() {
        let mut h = History::new(200);
        // 200 entries: the first 2 are old and rarely used.
        let mut entries = vec![
            entry("old-1", 1, NOW - 90 * DAY),
            entry("old-2", 1, NOW - 90 * DAY),
        ];
        entries.extend((0..198).map(|i| entry(&format!("cmd-{i:03}"), 5, NOW)));
        h.merge(entries, NOW);
        assert_eq!(h.len(), 200);
        h.record(&finished("new", NOW));
        // 201 > 200: the batch removes 1 % (2 entries) → 199 kept.
        assert_eq!(h.len(), 199);
        assert!(h.get("old-1").is_none());
        assert!(h.get("old-2").is_none());
        assert!(h.get("new").is_some());
        assert_indices(&h);
    }

    #[test]
    fn lowering_max_entries_trims_by_score() {
        let mut h = History::new(1000);
        h.merge(
            (0..300)
                .map(|i| entry(&format!("c{i}"), i + 1, NOW))
                .collect(),
            NOW,
        );
        h.set_max_entries(100, NOW);
        assert_eq!(h.len(), 100);
        assert!(h.get("c299").is_some());
        assert!(h.get("c0").is_none());
        assert_indices(&h);
    }

    #[test]
    fn merge_sums_counts_and_keeps_latest() {
        let mut h = History::new(100);
        let mut local = entry("ls", 3, NOW - DAY);
        local.projects.push(ProjectUse {
            root: root("a"),
            count: 3,
            last_used: NOW - DAY,
        });
        h.merge(vec![local], NOW);
        let mut imported = entry("ls  ", 2, NOW);
        imported.projects.push(ProjectUse {
            root: root("a"),
            count: 2,
            last_used: NOW,
        });
        h.merge(
            vec![
                imported,
                entry(" private", 1, NOW),
                entry("", 1, NOW),
                entry("zero", 0, NOW),
            ],
            NOW,
        );
        assert_eq!(h.len(), 1);
        let e = h.get("ls").expect("ls");
        assert_eq!(e.count, 5);
        assert_eq!(e.last_used, NOW);
        assert_eq!(e.projects.len(), 1);
        assert_eq!(e.projects[0].count, 5);
    }

    #[test]
    fn by_recency_orders_by_last_used() {
        let mut h = History::new(100);
        h.merge(
            vec![
                entry("a", 1, NOW - 10),
                entry("b", 1, NOW),
                entry("c", 1, NOW - 5),
            ],
            NOW,
        );
        assert_eq!(h.by_recency(), ["b", "c", "a"]);
    }

    #[test]
    fn clear_empties_everything() {
        let mut h = History::new(100);
        h.record(&finished("ls", NOW));
        h.clear();
        assert!(h.is_empty());
        assert!(h.best_prefix("l", None, NOW).is_none());
        h.record(&finished("ls", NOW));
        assert_eq!(h.get("ls").expect("ls").count, 1);
    }

    #[test]
    fn json_round_trip_uses_forward_slashes() {
        let mut h = History::new(100);
        let mut cmd = finished("cargo test", NOW);
        cmd.project = Some(root("xlr8"));
        h.record(&cmd);
        let text = h.to_json();
        assert!(text.contains("\"version\":1"), "{text}");
        assert!(!text.contains('\\'), "{text}");
        let back = History::from_json(&text, 100).expect("parse");
        assert_eq!(back.entries(), h.entries());
        assert_eq!(
            back.get("cargo test").expect("entry").projects[0].root,
            root("xlr8")
        );
    }

    #[test]
    fn json_errors() {
        assert!(matches!(
            History::from_json("{nope", 100),
            Err(JsonLoadError::Syntax(_))
        ));
        assert!(matches!(
            History::from_json(r#"{"version": 7, "entries": []}"#, 100),
            Err(JsonLoadError::UnknownVersion(7))
        ));
        let h = History::from_json(
            r#"{"version": 1, "entries": [{"command": "ls", "count": 2, "last_used": 1}]}"#,
            100,
        )
        .expect("parse");
        assert_eq!(h.get("ls").expect("ls").count, 2);
    }

    /// SPEC 09: `best_prefix` < 1 ms with 50 000 entries and a 1-character
    /// prefix that matches all of them (worst case). The 1 ms budget is
    /// checked in release builds (`cargo test --release best_prefix`); debug
    /// builds only guard against pathological regressions.
    #[test]
    fn best_prefix_perf_50k() {
        let mut h = History::new(100_000);
        let entries = (0..50_000u32)
            .map(|i| HistoryEntry {
                command: format!("git commit -m \"change number {i}\""),
                count: i % 37 + 1,
                last_used: NOW - u64::from(i % 1000) * HOUR,
                projects: vec![ProjectUse {
                    root: root(&format!("p{}", i % 7)),
                    count: 1,
                    last_used: NOW,
                }],
            })
            .collect();
        h.merge(entries, NOW);
        assert_eq!(h.len(), 50_000);
        let project = root("p3");
        // Warm up, then take the best of several runs.
        let _ = h.best_prefix("g", Some(&project), NOW);
        let mut best = Duration::MAX;
        for _ in 0..5 {
            let t = Instant::now();
            let hit = h.best_prefix("g", Some(&project), NOW);
            best = best.min(t.elapsed());
            assert!(hit.is_some());
        }
        let budget = if cfg!(debug_assertions) {
            Duration::from_millis(50)
        } else {
            Duration::from_millis(1)
        };
        eprintln!("best_prefix over 50 000 entries: {best:?}");
        assert!(
            best < budget,
            "best_prefix took {best:?} (budget {budget:?})"
        );
    }
}
