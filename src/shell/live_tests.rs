//! Integration tests with real shells over a real PTY, without a window
//! (the session reports through an `mpsc` channel). A test whose shell is
//! not installed prints a message and passes.
//!
//! The tests wait for marks with generous timeouts, never with fixed sleeps.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::event::UserEvent;
use crate::session::{Launch, TermSession, TermSize};
use crate::shell::detect::{self, RealSystem};
use crate::shell::integration::{build_command, new_nonce};
use crate::shell::profiles::Profile;
use crate::shell::record::{CommandRecord, CommandState};

/// Shell startup (profile scripts, PSReadLine) on a slow CI runner.
const START_TIMEOUT: Duration = Duration::from_secs(30);
/// One command.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);

/// A temporary directory removed on drop.
pub(crate) struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("xlr8-live-{tag}-{}", new_nonce()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        // The shell reports the long, canonical form of the path.
        let dir = canonical(&dir);
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `path` canonicalized, without the `\\?\` prefix on Windows.
pub(crate) fn canonical(path: &Path) -> PathBuf {
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = full.to_string_lossy();
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned())
}

/// Same directory, ignoring case on Windows and a trailing separator.
pub(crate) fn same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let text = canonical(p)
            .to_string_lossy()
            .trim_end_matches(['/', '\\'])
            .to_owned();
        if cfg!(windows) {
            text.to_lowercase()
        } else {
            text
        }
    };
    norm(a) == norm(b)
}

/// A shell running in a PTY with the xlr8 integration.
pub(crate) struct Live {
    pub session: TermSession,
    rx: Receiver<UserEvent>,
    /// Holds the data directory with the scripts.
    _data: TempDir,
}

impl Live {
    /// Starts `profile` integrated (the test fails if it is not), in
    /// `start_dir`, with `env` added, and waits for its first prompt.
    pub fn start(profile: &Profile, env: &[(&str, &str)], start_dir: &Path) -> Self {
        let data = TempDir::new("data");
        let nonce = new_nonce();
        let mut profile = profile.clone();
        for (key, value) in env {
            profile
                .env
                .insert((*key).to_owned(), Some((*value).to_owned()));
        }
        let (command, integrated) = build_command(&profile, Some(&data.0), &nonce, Some(start_dir));
        assert!(integrated, "{} is not integrated", profile.name);
        let (tx, rx) = channel();
        let session = TermSession::spawn(
            Launch {
                command,
                nonce,
                cwd: Some(start_dir.to_path_buf()),
            },
            TermSize {
                cols: 120,
                rows: 30,
            },
            tx,
            &Config::default(),
        )
        .expect("shell starts");
        let live = Self {
            session,
            rx,
            _data: data,
        };
        live.wait("the first prompt", START_TIMEOUT, |live| {
            live.with_log(|log| log.is_integrated())
        });
        live
    }

    pub fn with_log<T>(&self, f: impl FnOnce(&crate::shell::record::CommandLog) -> T) -> T {
        let log = self
            .session
            .command_log()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&log)
    }

    pub fn records(&self) -> Vec<CommandRecord> {
        self.with_log(|log| log.records().iter().cloned().collect())
    }

    /// Polls `done` until it holds or `timeout` passes (then panics with the
    /// screen contents).
    pub fn wait(&self, what: &str, timeout: Duration, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + timeout;
        loop {
            if done(self) {
                return;
            }
            if Instant::now() >= deadline {
                panic!(
                    "timed out waiting for {what}\nrecords: {:#?}\nscreen:\n{}",
                    self.records(),
                    self.screen()
                );
            }
            // Wakes on output; the timeout only bounds the poll.
            let _ = self.rx.recv_timeout(Duration::from_millis(50));
            while self.rx.try_recv().is_ok() {}
            self.session.ack_output();
            self.session.ack_command_log();
        }
    }

    /// The visible screen as text, for failure messages.
    pub fn screen(&self) -> String {
        use alacritty_terminal::grid::Dimensions;
        use alacritty_terminal::index::{Column, Line};
        let term = self.session.term().lock();
        let mut text = String::new();
        for line in 0..term.screen_lines() as i32 {
            let row = &term.grid()[Line(line)];
            let mut row_text: String = (0..term.columns()).map(|col| row[Column(col)].c).collect();
            row_text.truncate(row_text.trim_end().len());
            text.push_str(&row_text);
            text.push('\n');
        }
        text
    }

    /// Types `line` and Enter.
    pub fn type_line(&self, line: &str) {
        self.session.write(line.as_bytes());
        self.session.write(b"\r");
    }

    /// Types `line` and waits until it produced a finished record.
    pub fn run(&self, line: &str) -> CommandRecord {
        let before = self.with_log(|log| log.records().back().map(|r| r.id));
        self.type_line(line);
        self.wait(&format!("`{line}` to finish"), COMMAND_TIMEOUT, |live| {
            live.with_log(|log| {
                log.records()
                    .back()
                    .is_some_and(|r| Some(r.id) != before && r.state != CommandState::Running)
            })
        });
        // The next prompt (and its OSC 7) follows the D mark.
        let last = self.records().pop().expect("a record");
        self.wait("the next prompt", COMMAND_TIMEOUT, |_| true);
        last
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.session.kill();
    }
}

/// A detected profile by name, or `None` with a message (test skipped).
pub(crate) fn detected(name: &str) -> Option<Profile> {
    let found = detect::detect(&RealSystem)
        .into_iter()
        .find(|p| p.name == name);
    if found.is_none() {
        eprintln!("skipped: shell profile {name:?} not installed");
    }
    found
}

/// `pwsh` on any OS.
fn pwsh() -> Option<Profile> {
    if cfg!(windows) {
        return detected("PowerShell");
    }
    let found =
        detect::find_in_path(&RealSystem, "pwsh").map(|path| Profile::detected("pwsh", path));
    if found.is_none() {
        eprintln!("skipped: pwsh not installed");
    }
    found
}

/// Command lines and their expected exit codes; then `cd`, an empty line
/// and one more command.
fn check_powershell(profile: &Profile) {
    let home = TempDir::new("home");
    let target = TempDir::new("cd");
    let live = Live::start(profile, &[], &home.0);
    assert!(same_dir(&live.session.cwd().expect("initial cwd"), &home.0));

    let hi = live.run("Write-Output hi");
    assert_eq!(hi.command.as_deref(), Some("Write-Output hi"));
    assert_eq!((hi.exit_code, hi.state), (Some(0), CommandState::Succeeded));

    let fail = if cfg!(windows) {
        "cmd /c exit 3"
    } else {
        "sh -c 'exit 3'"
    };
    let failed = live.run(fail);
    assert_eq!(failed.command.as_deref(), Some(fail));
    assert_eq!(
        (failed.exit_code, failed.state),
        (Some(3), CommandState::Failed)
    );

    let cmdlet = live.run("Get-Item ./does-not-exist");
    assert_eq!(
        (cmdlet.exit_code, cmdlet.state),
        (Some(1), CommandState::Failed)
    );

    let cd = format!(
        "Set-Location '{}'",
        target.0.to_string_lossy().replace('\'', "''")
    );
    let moved = live.run(&cd);
    assert_eq!(moved.command.as_deref(), Some(cd.as_str()));
    assert_eq!(moved.exit_code, Some(0));
    live.wait("the cwd to change", COMMAND_TIMEOUT, |live| {
        live.session
            .cwd()
            .is_some_and(|cwd| same_dir(&cwd, &target.0))
    });

    // An empty line creates no record.
    live.type_line("");
    let done = live.run("Write-Output 'a;b\\c'");
    assert_eq!(done.command.as_deref(), Some("Write-Output 'a;b\\c'"));
    assert!(same_dir(done.cwd.as_deref().expect("cwd"), &target.0));
    let texts: Vec<_> = live
        .records()
        .iter()
        .map(|r| r.command.clone().unwrap_or_default())
        .collect();
    assert_eq!(
        texts,
        [
            "Write-Output hi",
            fail,
            "Get-Item ./does-not-exist",
            cd.as_str(),
            "Write-Output 'a;b\\c'"
        ]
    );
    // Output starts on the line after the prompt.
    assert!(hi.lines.output > hi.lines.prompt);
}

#[test]
fn pwsh_integration() {
    if let Some(profile) = pwsh() {
        check_powershell(&profile);
    }
}

#[cfg(windows)]
#[test]
fn windows_powershell_integration() {
    if let Some(profile) = detected("Windows PowerShell") {
        check_powershell(&profile);
    }
}

/// `bash` on Unix; Git Bash on Windows.
fn bash() -> Option<Profile> {
    detected(if cfg!(windows) { "Git Bash" } else { "bash" })
}

/// A path as a POSIX shell on this OS takes it: `C:/Users/...` for Git
/// Bash.
pub(crate) fn shell_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// `true`, `false`, `(exit 7)`, `cd`, an empty line and a command whose
/// text has `;`, `\` and quotes, in a POSIX-like shell.
pub(crate) fn check_posix(profile: &Profile) {
    let home = TempDir::new("home");
    let target = TempDir::new("cd");
    let live = Live::start(profile, &[], &home.0);

    let ok = live.run("true");
    assert_eq!(ok.command.as_deref(), Some("true"));
    assert_eq!((ok.exit_code, ok.state), (Some(0), CommandState::Succeeded));

    let failed = live.run("false");
    assert_eq!(failed.command.as_deref(), Some("false"));
    assert_eq!(
        (failed.exit_code, failed.state),
        (Some(1), CommandState::Failed)
    );

    let sub = live.run("(exit 7)");
    assert_eq!(sub.command.as_deref(), Some("(exit 7)"));
    assert_eq!((sub.exit_code, sub.state), (Some(7), CommandState::Failed));

    let cd = format!("cd '{}'", shell_path(&target.0));
    let moved = live.run(&cd);
    assert_eq!(moved.command.as_deref(), Some(cd.as_str()));
    assert_eq!(moved.exit_code, Some(0));
    live.wait("the cwd to change", COMMAND_TIMEOUT, |live| {
        live.session
            .cwd()
            .is_some_and(|cwd| same_dir(&cwd, &target.0))
    });

    // Git Bash reports the Windows path (`pwd -W`), not `/c/...`.
    let cwd = live.session.cwd().expect("cwd");
    if cfg!(windows) {
        assert_eq!(cwd.to_string_lossy().chars().nth(1), Some(':'), "{cwd:?}");
    }

    live.type_line("");
    let text = r#"echo 'a;b\c' "d"; true"#;
    let last = live.run(text);
    assert_eq!(last.command.as_deref(), Some(text));
    assert_eq!(last.exit_code, Some(0));
    assert!(same_dir(last.cwd.as_deref().expect("cwd"), &target.0));
    let texts: Vec<_> = live
        .records()
        .iter()
        .map(|r| r.command.clone().unwrap_or_default())
        .collect();
    assert_eq!(texts, ["true", "false", "(exit 7)", cd.as_str(), text]);
    assert!(ok.lines.output > ok.lines.prompt);
}

#[test]
fn bash_integration() {
    if let Some(profile) = bash() {
        check_posix(&profile);
    }
}
