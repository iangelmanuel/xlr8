//! Git Output (SPEC 17): an in-memory log of every `git` (and `gh`) command
//! xlr8 runs, reads and writes alike. A ring of [`CAPACITY`] entries with
//! the time, folder, arguments, exit and output (cut to [`MAX_OUTPUT`]).
//! URLs with embedded credentials are redacted before anything is stored.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Entries kept; the oldest is dropped first.
pub const CAPACITY: usize = 1_000;

/// Bytes of output kept per entry.
pub const MAX_OUTPUT: usize = 64 * 1024;

/// How a command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEnd {
    /// The process exited with this code (`-1` when killed by a signal).
    Exited(i32),
    /// It could not start (`git` missing, bad folder…).
    SpawnFailed(String),
    /// It ran past its time limit and was killed.
    TimedOut,
    /// The user cancelled it and it was killed.
    Cancelled,
}

impl RunEnd {
    pub fn success(&self) -> bool {
        *self == Self::Exited(0)
    }
}

/// One logged command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Increasing number, unique for the process lifetime.
    pub seq: u64,
    /// Start time, seconds since the Unix epoch.
    pub time: i64,
    pub dir: PathBuf,
    /// Program and arguments, redacted.
    pub command: String,
    pub end: RunEnd,
    /// stdout then stderr, redacted and cut to [`MAX_OUTPUT`].
    pub output: String,
}

#[derive(Debug)]
struct Ring {
    entries: VecDeque<Entry>,
    next_seq: u64,
}

impl Ring {
    const fn new() -> Self {
        Self {
            entries: VecDeque::new(),
            next_seq: 1,
        }
    }

    fn push(&mut self, mut entry: Entry, capacity: usize) -> u64 {
        entry.seq = self.next_seq;
        self.next_seq += 1;
        while self.entries.len() >= capacity {
            self.entries.pop_front();
        }
        let seq = entry.seq;
        self.entries.push_back(entry);
        seq
    }
}

static LOG: Mutex<Ring> = Mutex::new(Ring::new());

/// Stores a finished command. `command`, `stdout` and `stderr` are redacted
/// here; callers pass them raw.
pub fn record(
    time: SystemTime,
    dir: PathBuf,
    command: &str,
    end: RunEnd,
    stdout: &[u8],
    stderr: &str,
) {
    let entry = Entry {
        seq: 0,
        time: unix_secs(time),
        dir,
        command: redact(command).into_owned(),
        end,
        output: output_text(stdout, stderr),
    };
    match LOG.lock() {
        Ok(mut ring) => {
            ring.push(entry, CAPACITY);
        }
        Err(poisoned) => {
            poisoned.into_inner().push(entry, CAPACITY);
        }
    }
}

/// Every stored entry, oldest first.
pub fn entries() -> Vec<Entry> {
    match LOG.lock() {
        Ok(ring) => ring.entries.iter().cloned().collect(),
        Err(poisoned) => poisoned.into_inner().entries.iter().cloned().collect(),
    }
}

/// The `seq` of the newest entry (0 when empty): the Git Output window
/// redraws only when it changes.
pub fn last_seq() -> u64 {
    match LOG.lock() {
        Ok(ring) => ring.next_seq - 1,
        Err(poisoned) => poisoned.into_inner().next_seq - 1,
    }
}

/// The text of the Git Output window: one block per entry, oldest first.
///
/// ```text
/// [14:02:11] C:/dev/repo
/// $ git add -A --pathspec-from-file=- --pathspec-file-nul
/// <output>
/// exit 0
/// ```
pub fn render_text(entries: &[Entry], offset_secs: i32) -> String {
    if entries.is_empty() {
        return "No git commands yet.\n".to_owned();
    }
    let mut text = String::new();
    for entry in entries {
        let time = crate::localtime::time_string(entry.time, offset_secs);
        text.push_str(&format!("[{time}] {}\n", entry.dir.display()));
        text.push_str("$ ");
        text.push_str(&entry.command);
        text.push('\n');
        if !entry.output.is_empty() {
            text.push_str(&entry.output);
            text.push('\n');
        }
        let end = match &entry.end {
            RunEnd::Exited(code) => format!("exit {code}"),
            RunEnd::SpawnFailed(err) => format!("failed to start: {err}"),
            RunEnd::TimedOut => "timed out".to_owned(),
            RunEnd::Cancelled => "cancelled".to_owned(),
        };
        text.push_str(&end);
        text.push_str("\n\n");
    }
    text
}

fn unix_secs(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// stdout and stderr joined, redacted and cut to [`MAX_OUTPUT`] bytes on a
/// char boundary.
fn output_text(stdout: &[u8], stderr: &str) -> String {
    let stdout = String::from_utf8_lossy(&stdout[..stdout.len().min(MAX_OUTPUT)]);
    let mut text = String::with_capacity((stdout.len() + stderr.len()).min(MAX_OUTPUT + 64));
    text.push_str(stdout.trim_end());
    let stderr = stderr.trim_end();
    if !stderr.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(stderr);
    }
    let mut text = redact(&text).into_owned();
    truncate(&mut text, MAX_OUTPUT);
    text
}

/// Cuts `text` to at most `max` bytes on a char boundary.
pub fn truncate(text: &mut String, max: usize) {
    if text.len() <= max {
        return;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

/// Replaces the user info of every URL (`https://user:token@host/…`,
/// `https://token@host`) with `***`. Text without `://…@` is returned as is.
pub fn redact(text: &str) -> Cow<'_, str> {
    if !text.contains("://") || !text.contains('@') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;
    while let Some(i) = rest.find("://") {
        let start = i + 3;
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let authority_end = tail
            .find(|c: char| {
                matches!(c, '/' | '?' | '#' | '"' | '\'' | '<' | '>' | '`') || c.is_whitespace()
            })
            .unwrap_or(tail.len());
        match tail[..authority_end].rfind('@') {
            Some(at) if at > 0 => {
                out.push_str("***");
                rest = &tail[at..];
                changed = true;
            }
            _ => rest = tail,
        }
    }
    out.push_str(rest);
    if changed {
        Cow::Owned(out)
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_user_and_token() {
        assert_eq!(
            redact("push https://user:ghp_secret@github.com/o/r.git main"),
            "push https://***@github.com/o/r.git main"
        );
        assert_eq!(
            redact("fatal: unable to access 'https://tok@host.io/x/': 403"),
            "fatal: unable to access 'https://***@host.io/x/': 403"
        );
        assert_eq!(
            redact("a http://u:p@h1 b ssh://git:pw@h2:22/r c"),
            "a http://***@h1 b ssh://***@h2:22/r c"
        );
        // A password with `@` inside: everything before the last `@`.
        assert_eq!(redact("https://u:p@ss@host/r"), "https://***@host/r");
    }

    #[test]
    fn leaves_urls_without_credentials_alone() {
        for text in [
            "https://github.com/o/r.git",
            "git@github.com:o/r.git",
            "ssh://github.com/o/r and mail me@example.com",
            "https://host/path?who=a@b",
            "no urls here",
            "https://@host/r",
        ] {
            assert!(matches!(redact(text), Cow::Borrowed(_)), "{text}");
        }
    }

    #[test]
    fn output_is_joined_redacted_and_cut() {
        let text = output_text(b"out\n", "err https://a:b@h/r\n");
        assert_eq!(text, "out\nerr https://***@h/r");
        assert_eq!(output_text(b"", "only err"), "only err");

        let big = "é".repeat(MAX_OUTPUT);
        let text = output_text(big.as_bytes(), "");
        assert!(text.len() <= MAX_OUTPUT);
        assert!(text.chars().all(|c| c == 'é' || c == '\u{fffd}'));
    }

    #[test]
    fn ring_keeps_the_newest_entries() {
        let mut ring = Ring::new();
        let entry = |n: u8| Entry {
            seq: 0,
            time: 0,
            dir: PathBuf::new(),
            command: format!("git {n}"),
            end: RunEnd::Exited(0),
            output: String::new(),
        };
        for n in 0..5 {
            ring.push(entry(n), 3);
        }
        let commands: Vec<&str> = ring.entries.iter().map(|e| e.command.as_str()).collect();
        assert_eq!(commands, ["git 2", "git 3", "git 4"]);
        assert_eq!(ring.entries.back().map(|e| e.seq), Some(5));
    }

    #[test]
    fn text_has_one_block_per_entry() {
        let entry = |command: &str, end: RunEnd, output: &str| Entry {
            seq: 0,
            time: 3_600 + 2 * 60 + 11,
            dir: PathBuf::from("repo"),
            command: command.to_owned(),
            end,
            output: output.to_owned(),
        };
        let text = render_text(
            &[
                entry("git status", RunEnd::Exited(0), ""),
                entry("git push", RunEnd::Exited(1), "rejected"),
                entry("git fetch", RunEnd::TimedOut, ""),
            ],
            0,
        );
        assert_eq!(
            text,
            "[01:02:11] repo\n$ git status\nexit 0\n\n\
             [01:02:11] repo\n$ git push\nrejected\nexit 1\n\n\
             [01:02:11] repo\n$ git fetch\ntimed out\n\n"
        );
        assert_eq!(render_text(&[], 0), "No git commands yet.\n");
    }

    #[test]
    fn record_redacts_the_command() {
        record(
            SystemTime::now(),
            PathBuf::from("."),
            "git clone https://me:pat@example.com/r.git xlr8-redact-test",
            RunEnd::Exited(0),
            b"",
            "",
        );
        let found = entries()
            .into_iter()
            .rev()
            .find(|e| e.command.ends_with("xlr8-redact-test"))
            .expect("entry");
        assert_eq!(
            found.command,
            "git clone https://***@example.com/r.git xlr8-redact-test"
        );
        assert!(last_seq() >= found.seq);
    }
}
