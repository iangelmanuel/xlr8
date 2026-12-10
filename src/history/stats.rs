//! Usage statistics (SPEC 09): totals, most used programs and directories,
//! slowest commands and focused time per local day.
//!
//! Every finished command of an integrated tab counts, failed and private
//! ones included; a private command (leading space) never stores its line.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use super::{FinishedCommand, JsonLoadError, json_path, normalize, unix_secs};
use crate::localtime;
use crate::shell::record::CommandState;

/// Current `stats.json` format version.
pub const STATS_VERSION: u32 = 1;
/// Programs kept when saving (the least used are dropped).
pub const MAX_PROGRAMS: usize = 500;
/// Directories kept when saving (the least used are dropped).
pub const MAX_DIRS: usize = 1000;
/// Days of usage kept.
pub const RETENTION_DAYS: i64 = 365;
/// Slowest commands kept.
pub const MAX_SLOWEST: usize = 10;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Totals {
    pub executed: u64,
    pub succeeded: u64,
    pub failed: u64,
    pub interrupted: u64,
    pub total_duration_ms: u64,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProgramStat {
    pub count: u64,
    pub succeeded: u64,
    pub total_duration_ms: u64,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DayStat {
    pub active_secs: u64,
    pub commands: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlowCommand {
    pub command: String,
    #[serde(default, with = "opt_json_path")]
    pub cwd: Option<std::path::PathBuf>,
    pub duration_ms: u64,
    /// Unix seconds.
    pub finished_at: u64,
}

/// `stats.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub version: u32,
    pub totals: Totals,
    /// Program name → usage, at most [`MAX_PROGRAMS`] after saving.
    pub programs: HashMap<String, ProgramStat>,
    /// `cwd` (with `/`) → commands, at most [`MAX_DIRS`] after saving.
    pub dirs: HashMap<String, u64>,
    /// Local `YYYY-MM-DD` → usage, [`RETENTION_DAYS`] days.
    pub days: BTreeMap<String, DayStat>,
    /// Top [`MAX_SLOWEST`] by duration; never private commands.
    pub slowest: Vec<SlowCommand>,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            version: STATS_VERSION,
            totals: Totals::default(),
            programs: HashMap::new(),
            dirs: HashMap::new(),
            days: BTreeMap::new(),
            slowest: Vec::new(),
        }
    }
}

impl Stats {
    /// Parses `stats.json`.
    pub fn from_json(text: &str) -> Result<Self, JsonLoadError> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(JsonLoadError::Syntax)?;
        // `#[serde(default)]` would accept `[]` as an empty struct.
        if !value.is_object() {
            return Err(JsonLoadError::Syntax(serde::de::Error::custom(
                "expected a JSON object",
            )));
        }
        let stats: Stats = serde_json::from_value(value).map_err(JsonLoadError::Syntax)?;
        if stats.version != STATS_VERSION {
            return Err(JsonLoadError::UnknownVersion(stats.version));
        }
        Ok(stats)
    }

    /// Compact `stats.json` text (call [`Stats::trim`] first, SPEC 20).
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|err| {
            log::warn!("stats: cannot serialize: {err}");
            String::new()
        })
    }

    pub fn is_empty(&self) -> bool {
        self.totals.executed == 0 && self.days.is_empty()
    }

    /// Counts a finished command on its local day.
    pub fn record(&mut self, cmd: &FinishedCommand) {
        let day = localtime::local_date(cmd.finished_at);
        self.record_on(cmd, &day);
    }

    /// Counts a finished command on `day` (`YYYY-MM-DD`).
    pub fn record_on(&mut self, cmd: &FinishedCommand, day: &str) {
        let succeeded = match cmd.state {
            CommandState::Running => return,
            CommandState::Succeeded => {
                self.totals.succeeded += 1;
                true
            }
            CommandState::Failed => {
                self.totals.failed += 1;
                false
            }
            CommandState::Interrupted => {
                self.totals.interrupted += 1;
                false
            }
        };
        let duration_ms = cmd
            .duration
            .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        let ms = duration_ms.unwrap_or(0);
        self.totals.executed += 1;
        self.totals.total_duration_ms = self.totals.total_duration_ms.saturating_add(ms);
        self.days.entry(day.to_owned()).or_default().commands += 1;

        let text = cmd.command.as_deref();
        if let Some(program) = text.and_then(|t| program_name(t, &pathext())) {
            let p = self.programs.entry(program).or_default();
            p.count += 1;
            p.succeeded += u64::from(succeeded);
            p.total_duration_ms = p.total_duration_ms.saturating_add(ms);
        }
        if let Some(cwd) = &cmd.cwd {
            *self.dirs.entry(json_path::to_json(cwd)).or_default() += 1;
        }
        // Private (flagged or leading space) commands never keep their line.
        let line = if cmd.private {
            None
        } else {
            text.and_then(normalize)
        };
        if let (Some(line), Some(duration_ms)) = (line, duration_ms) {
            self.add_slow(SlowCommand {
                command: line.to_owned(),
                cwd: cmd.cwd.clone(),
                duration_ms,
                finished_at: unix_secs(cmd.finished_at),
            });
        }
    }

    fn add_slow(&mut self, cmd: SlowCommand) {
        if self.slowest.len() >= MAX_SLOWEST
            && self
                .slowest
                .last()
                .is_some_and(|last| last.duration_ms >= cmd.duration_ms)
        {
            return;
        }
        let pos = self
            .slowest
            .partition_point(|s| s.duration_ms >= cmd.duration_ms);
        self.slowest.insert(pos, cmd);
        self.slowest.truncate(MAX_SLOWEST);
    }

    /// Adds focused time to `day` (`YYYY-MM-DD`).
    pub fn add_active_time(&mut self, day: &str, secs: u64) {
        if secs == 0 {
            return;
        }
        let d = self.days.entry(day.to_owned()).or_default();
        d.active_secs = d.active_secs.saturating_add(secs);
    }

    /// Bounds the maps before saving: [`MAX_PROGRAMS`] programs and
    /// [`MAX_DIRS`] directories (least used dropped) and [`RETENTION_DAYS`]
    /// days up to the local day of `now`.
    pub fn trim(&mut self, now: SystemTime) {
        trim_map(&mut self.programs, MAX_PROGRAMS, |p| p.count);
        trim_map(&mut self.dirs, MAX_DIRS, |&n| n);
        let secs = localtime_secs(now);
        let offset = localtime::local_offset_secs(now);
        let cutoff = localtime::date_string(secs - (RETENTION_DAYS - 1) * 86_400, offset);
        self.days = self.days.split_off(&cutoff);
        self.slowest.truncate(MAX_SLOWEST);
    }

    /// Most used programs, best first (ties by name).
    pub fn top_programs(&self, n: usize) -> Vec<(&str, &ProgramStat)> {
        let mut v: Vec<_> = self.programs.iter().map(|(k, p)| (k.as_str(), p)).collect();
        v.sort_by(|a, b| b.1.count.cmp(&a.1.count).then_with(|| a.0.cmp(b.0)));
        v.truncate(n);
        v
    }

    /// Most used directories, best first (ties by path).
    pub fn top_dirs(&self, n: usize) -> Vec<(&str, u64)> {
        let mut v: Vec<_> = self.dirs.iter().map(|(k, &c)| (k.as_str(), c)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        v.truncate(n);
        v
    }
}

/// Longest gap between two input events that still counts as use; longer
/// is idle time.
pub const IDLE_CUTOFF: Duration = Duration::from_secs(5 * 60);

/// Focused-time accounting without timers: every input event or focus
/// change credits the time since the previous one when the window had focus
/// and the gap is at most [`IDLE_CUTOFF`].
#[derive(Debug, Clone, Default)]
pub struct ActiveTimer {
    focused: bool,
    last: Option<Instant>,
    pending: Duration,
}

impl ActiveTimer {
    pub fn new(focused: bool) -> Self {
        Self {
            focused,
            last: None,
            pending: Duration::ZERO,
        }
    }

    /// An input event at `now`.
    pub fn activity(&mut self, now: Instant) {
        if self.focused
            && let Some(last) = self.last
        {
            let gap = now.saturating_duration_since(last);
            if gap <= IDLE_CUTOFF {
                self.pending += gap;
            }
        }
        self.last = Some(now);
    }

    /// The window gained or lost focus at `now`.
    pub fn set_focused(&mut self, focused: bool, now: Instant) {
        self.activity(now);
        self.focused = focused;
    }

    /// Whole seconds credited so far (the fraction stays for later).
    pub fn take_secs(&mut self) -> u64 {
        let secs = self.pending.as_secs();
        self.pending -= Duration::from_secs(secs);
        secs
    }

    /// Credited time not taken yet.
    pub fn pending(&self) -> Duration {
        self.pending
    }

    /// Drops credited time (recording disabled or paused).
    pub fn discard(&mut self) {
        self.pending = Duration::ZERO;
    }
}

/// Signed unix seconds of `now` (for date arithmetic).
fn localtime_secs(now: SystemTime) -> i64 {
    i64::try_from(unix_secs(now)).unwrap_or(i64::MAX)
}

/// Keeps the `max` entries of `map` with the highest `count`.
fn trim_map<V>(map: &mut HashMap<String, V>, max: usize, count: impl Fn(&V) -> u64) {
    if map.len() <= max {
        return;
    }
    let mut v: Vec<(String, V)> = map.drain().collect();
    v.sort_by(|a, b| count(&b.1).cmp(&count(&a.1)).then_with(|| a.0.cmp(&b.0)));
    v.truncate(max);
    map.extend(v);
}

/// Executable extensions stripped from program names on Windows
/// (lowercase, with the dot). Empty elsewhere.
fn pathext() -> Vec<String> {
    if !cfg!(windows) {
        return Vec::new();
    }
    std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD;.PS1".to_owned())
        .split(';')
        .filter(|e| !e.is_empty())
        .map(|e| e.to_ascii_lowercase())
        .collect()
}

/// Program of a command line: first token of the first segment, without
/// leading `NAME=value` assignments or call operators, without its
/// directory and, on Windows, lowercase and without a `PATHEXT` extension.
pub fn program_name(line: &str, pathext: &[String]) -> Option<String> {
    program_name_for(line, pathext, cfg!(windows))
}

fn program_name_for(line: &str, pathext: &[String], windows: bool) -> Option<String> {
    let line = line.lines().next()?;
    let bytes = line.as_bytes();
    let mut i = 0;
    loop {
        // Whitespace and leading operators (`& "C:\x\tool.exe"` in pwsh).
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'&' | b'(') {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        let token = if matches!(bytes[i], b'\'' | b'"') {
            let quote = bytes[i];
            let start = i + 1;
            let end = line[start..]
                .bytes()
                .position(|b| b == quote)
                .map_or(line.len(), |p| start + p);
            i = (end + 1).min(line.len());
            &line[start..end]
        } else {
            let start = i;
            while i < bytes.len()
                && !matches!(
                    bytes[i],
                    b' ' | b'\t' | b'\r' | b'|' | b'&' | b';' | b'<' | b'>' | b'(' | b')'
                )
            {
                i += 1;
            }
            &line[start..i]
        };
        if is_assignment(token) {
            continue;
        }
        let name = if windows {
            token.rsplit(['/', '\\']).next()
        } else {
            token.rsplit('/').next()
        }?;
        if name.is_empty() {
            return None;
        }
        if !windows {
            return Some(name.to_owned());
        }
        let lower = name.to_lowercase();
        let stem = pathext
            .iter()
            .find_map(|ext| lower.strip_suffix(ext.as_str()).filter(|s| !s.is_empty()))
            .unwrap_or(&lower);
        return Some(stem.to_owned());
    }
}

/// `NAME=value` before a command.
fn is_assignment(token: &str) -> bool {
    let Some((name, _)) = token.split_once('=') else {
        return false;
    };
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `Option<PathBuf>` with `/` in JSON.
mod opt_json_path {
    use std::path::PathBuf;

    use serde::{Deserialize, Deserializer, Serializer};

    use super::json_path;

    pub fn serialize<S: Serializer>(path: &Option<PathBuf>, s: S) -> Result<S::Ok, S::Error> {
        match path {
            Some(p) => s.serialize_some(&json_path::to_json(p)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<PathBuf>, D::Error> {
        Ok(Option::<String>::deserialize(d)?.map(|t| json_path::from_json(&t)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{Duration, UNIX_EPOCH};

    const NOW: u64 = 1_764_547_200;
    const DAY: &str = "2025-12-01";

    fn cmd(text: &str, state: CommandState, ms: u64) -> FinishedCommand {
        FinishedCommand {
            command: Some(text.to_owned()),
            private: false,
            cwd: Some(PathBuf::from(if cfg!(windows) {
                r"C:\dev\xlr8"
            } else {
                "/dev/xlr8"
            })),
            project: None,
            state,
            exit_code: match state {
                CommandState::Succeeded => Some(0),
                CommandState::Failed => Some(1),
                _ => None,
            },
            duration: Some(Duration::from_millis(ms)),
            finished_at: UNIX_EPOCH + Duration::from_secs(NOW),
        }
    }

    fn exts() -> Vec<String> {
        vec![".exe".into(), ".cmd".into(), ".ps1".into()]
    }

    #[test]
    fn totals_count_every_state() {
        let mut s = Stats::default();
        s.record_on(&cmd("cargo test", CommandState::Succeeded, 100), DAY);
        s.record_on(&cmd("cargo tset", CommandState::Failed, 20), DAY);
        s.record_on(&cmd("sleep 9", CommandState::Interrupted, 30), DAY);
        s.record_on(&cmd("ignored", CommandState::Running, 30), DAY);
        assert_eq!(
            s.totals,
            Totals {
                executed: 3,
                succeeded: 1,
                failed: 1,
                interrupted: 1,
                total_duration_ms: 150,
            }
        );
        assert_eq!(s.days[DAY].commands, 3);
        let cargo = &s.programs["cargo"];
        assert_eq!(
            (cargo.count, cargo.succeeded, cargo.total_duration_ms),
            (2, 1, 120)
        );
        assert_eq!(s.dirs.values().sum::<u64>(), 3);
        assert!(s.dirs.keys().all(|k| !k.contains('\\')));
    }

    #[test]
    fn program_names() {
        let e = exts();
        let unix = |l: &str| program_name_for(l, &[], false);
        let win = |l: &str| program_name_for(l, &e, true);
        assert_eq!(unix("git status").as_deref(), Some("git"));
        assert_eq!(unix("  /usr/bin/git log | less").as_deref(), Some("git"));
        assert_eq!(unix("FOO=1 BAR=2 make all").as_deref(), Some("make"));
        assert_eq!(unix("ls&&pwd").as_deref(), Some("ls"));
        assert_eq!(unix("Make").as_deref(), Some("Make"));
        assert_eq!(unix("echo a\nls").as_deref(), Some("echo"));
        assert_eq!(unix("").as_deref(), None);
        assert_eq!(unix("FOO=1").as_deref(), None);
        assert_eq!(win(r"C:\Tools\Git.EXE status").as_deref(), Some("git"));
        assert_eq!(
            win(r#"& "C:\Program Files\node\npm.cmd" run"#).as_deref(),
            Some("npm")
        );
        assert_eq!(win("./build.ps1").as_deref(), Some("build"));
        assert_eq!(win("Get-ChildItem").as_deref(), Some("get-childitem"));
        assert_eq!(win("tool.tar.gz").as_deref(), Some("tool.tar.gz"));
    }

    #[test]
    fn slowest_keeps_top_10_without_private() {
        let mut s = Stats::default();
        for i in 0..15u64 {
            s.record_on(
                &cmd(&format!("job {i}"), CommandState::Succeeded, i * 10),
                DAY,
            );
        }
        let mut private = cmd("secret", CommandState::Succeeded, 10_000);
        private.private = true;
        s.record_on(&private, DAY);
        s.record_on(&cmd(" secret2", CommandState::Succeeded, 20_000), DAY);
        assert_eq!(s.slowest.len(), MAX_SLOWEST);
        assert_eq!(s.slowest[0].command, "job 14");
        assert_eq!(s.slowest[9].command, "job 5");
        assert!(
            s.slowest
                .windows(2)
                .all(|w| w[0].duration_ms >= w[1].duration_ms)
        );
        assert!(s.slowest.iter().all(|c| !c.command.contains("secret")));
        // Private commands still count everywhere else.
        assert_eq!(s.totals.executed, 17);
        assert_eq!(s.programs["secret"].count, 1);
        assert_eq!(s.programs["secret2"].count, 1);
    }

    #[test]
    fn active_timer_counts_focused_activity_only() {
        let t0 = Instant::now();
        let s = Duration::from_secs(1);
        let mut t = ActiveTimer::new(true);
        // Activity every 30 s for 10 minutes.
        for i in 0..=20 {
            t.activity(t0 + i * 30 * s);
        }
        assert_eq!(t.take_secs(), 600);
        // A 6-minute gap is idle time.
        t.activity(t0 + 600 * s + 360 * s);
        assert_eq!(t.take_secs(), 0);
        // Unfocused: 10 minutes of events add nothing.
        let t1 = t0 + 2000 * s;
        t.set_focused(false, t1);
        let _ = t.take_secs();
        for i in 1..=20 {
            t.activity(t1 + i * 30 * s);
        }
        assert_eq!(t.take_secs(), 0);
        // Focus back: counting resumes from the focus event.
        let t2 = t1 + 700 * s;
        t.set_focused(true, t2);
        t.activity(t2 + 45 * s);
        assert_eq!(t.take_secs(), 45);
    }

    #[test]
    fn active_timer_keeps_fractions() {
        let t0 = Instant::now();
        let mut t = ActiveTimer::new(true);
        t.activity(t0);
        t.activity(t0 + Duration::from_millis(1500));
        assert_eq!(t.take_secs(), 1);
        t.activity(t0 + Duration::from_millis(2000));
        assert_eq!(t.take_secs(), 1);
        assert_eq!(t.pending(), Duration::ZERO);
        t.activity(t0 + Duration::from_millis(2600));
        t.discard();
        assert_eq!(t.pending(), Duration::ZERO);
    }

    #[test]
    fn active_time_adds_up_per_day() {
        let mut s = Stats::default();
        s.add_active_time(DAY, 60);
        s.add_active_time(DAY, 540);
        s.add_active_time("2025-12-02", 5);
        s.add_active_time("2025-12-03", 0);
        assert_eq!(s.days[DAY].active_secs, 600);
        assert_eq!(s.days.len(), 2);
    }

    #[test]
    fn trim_bounds_maps_and_days() {
        let mut s = Stats::default();
        for i in 0..(MAX_PROGRAMS as u64 + 20) {
            s.programs.insert(
                format!("p{i}"),
                ProgramStat {
                    count: i + 1,
                    ..Default::default()
                },
            );
        }
        for i in 0..(MAX_DIRS as u64 + 5) {
            s.dirs.insert(format!("/d{i}"), i + 1);
        }
        s.add_active_time("2020-01-01", 10);
        s.add_active_time("2024-12-01", 10); // 366 days before 2025-12-01.
        s.add_active_time("2024-12-02", 10); // 365th day.
        s.add_active_time(DAY, 10);
        // Noon UTC keeps the local day at 2025-12-01 in every real zone.
        s.trim(UNIX_EPOCH + Duration::from_secs(NOW + 12 * 3600));
        assert_eq!(s.programs.len(), MAX_PROGRAMS);
        assert!(!s.programs.contains_key("p0"));
        assert!(s.programs.contains_key(&format!("p{}", MAX_PROGRAMS + 19)));
        assert_eq!(s.dirs.len(), MAX_DIRS);
        assert!(!s.dirs.contains_key("/d0"));
        let days: Vec<_> = s.days.keys().map(String::as_str).collect();
        assert_eq!(days, ["2024-12-02", DAY]);
    }

    #[test]
    fn tops_are_sorted() {
        let mut s = Stats::default();
        for (name, n) in [("git", 5), ("ls", 9), ("cargo", 5)] {
            for _ in 0..n {
                s.record_on(&cmd(name, CommandState::Succeeded, 1), DAY);
            }
        }
        let top: Vec<_> = s.top_programs(2).into_iter().map(|(k, _)| k).collect();
        assert_eq!(top, ["ls", "cargo"]);
        assert_eq!(s.top_dirs(10).len(), 1);
        assert_eq!(s.top_dirs(10)[0].1, 19);
    }

    #[test]
    fn json_round_trip_and_errors() {
        let mut s = Stats::default();
        s.record_on(&cmd("cargo build", CommandState::Succeeded, 1234), DAY);
        s.add_active_time(DAY, 42);
        let text = s.to_json();
        assert!(text.contains("\"version\":1"), "{text}");
        assert!(!text.contains('\\'), "{text}");
        let back = Stats::from_json(&text).expect("parse");
        assert_eq!(back, s);
        assert_eq!(back.slowest[0].cwd, s.slowest[0].cwd);

        assert!(matches!(
            Stats::from_json("[]"),
            Err(JsonLoadError::Syntax(_))
        ));
        assert!(matches!(
            Stats::from_json(r#"{"version": 2}"#),
            Err(JsonLoadError::UnknownVersion(2))
        ));
        let partial =
            Stats::from_json(r#"{"version": 1, "totals": {"executed": 3}}"#).expect("partial");
        assert_eq!(partial.totals.executed, 3);
        assert!(partial.programs.is_empty());
    }
}
