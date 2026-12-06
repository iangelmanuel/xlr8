//! Safe close (SPEC 14): busy tabs get Ctrl+C through their PTY, a second
//! one after 300 ms and a kill at `session.close_timeout_ms`, without
//! blocking the UI thread; then the final session save.
//!
//! This module holds the state and the decisions; the app applies them.
//! Deadlines are met with `ControlFlow::WaitUntil`, never by sleeping.

use std::time::{Duration, Instant};

use crate::event::TabId;

/// Second Ctrl+C (Claude Code needs two to exit).
pub const SECOND_CTRL_C_AFTER: Duration = Duration::from_millis(300);
/// Longest wait for the final save before exiting anyway (the last
/// periodic save is still on disk).
pub const SAVE_WAIT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShutdownState {
    Running,
    /// Waiting for the busy tabs.
    Stopping {
        started: Instant,
        busy: Vec<TabId>,
        second_ctrl_c_sent: bool,
    },
    /// Waiting for `SessionSaved` (at most [`SAVE_WAIT`]).
    Saving {
        since: Instant,
    },
}

impl ShutdownState {
    pub fn is_running(&self) -> bool {
        matches!(self, ShutdownState::Running)
    }
}

/// What a tab looks like when the window closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabProbe {
    /// Shell integration is on (`OSC 133` seen).
    pub integrated: bool,
    /// A command record is running (`C` without `D`).
    pub running_record: bool,
    /// Alternate screen, mouse reporting or kitty keyboard (a TUI).
    pub direct_tui: bool,
    /// On the alternate screen (a TUI is still up).
    pub alt_screen: bool,
    /// Something other than the shell is in the foreground (Unix); `None`
    /// where the OS cannot tell.
    pub foreground_busy: Option<bool>,
    pub exited: bool,
}

/// Whether a tab must be stopped before closing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    No,
    Yes,
    /// Without integration and with no way to know (Windows): it gets both
    /// Ctrl+C and counts as stopped after the second one.
    Unknown,
}

pub fn busy(p: &TabProbe) -> Busy {
    if p.exited {
        return Busy::No;
    }
    if p.integrated {
        return if p.running_record || p.direct_tui {
            Busy::Yes
        } else {
            Busy::No
        };
    }
    match p.foreground_busy {
        Some(true) => Busy::Yes,
        Some(false) => Busy::No,
        None => Busy::Unknown,
    }
}

/// A busy tab stopped: its command ended (`OSC 133;D`), it left the
/// alternate screen back to a prompt, or its shell exited. Without
/// integration: the shell is in the foreground again (Unix), or the second
/// Ctrl+C went out (where the OS cannot tell).
pub fn stopped(p: &TabProbe, second_ctrl_c_sent: bool) -> bool {
    if p.exited {
        return true;
    }
    if p.integrated {
        return !p.running_record && !p.alt_screen;
    }
    match p.foreground_busy {
        Some(busy) => !busy,
        None => second_ctrl_c_sent,
    }
}

/// What the stop sequence does at `now`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Nothing yet; wake at this time.
    Wait(Instant),
    /// Send the second Ctrl+C to the tabs still busy.
    SecondCtrlC,
    /// Kill the tabs still busy.
    Kill,
}

pub fn step(started: Instant, second_sent: bool, timeout: Duration, now: Instant) -> Step {
    let kill_at = started + timeout;
    if now >= kill_at {
        return Step::Kill;
    }
    let second_at = started + SECOND_CTRL_C_AFTER;
    if !second_sent {
        if now >= second_at {
            return Step::SecondCtrlC;
        }
        return Step::Wait(second_at.min(kill_at));
    }
    Step::Wait(kill_at)
}

/// Sessions of tabs closed while busy (SPEC 14): the tab left the UI at
/// once; its session gets the same Ctrl+C sequence here and is killed at
/// the timeout, with nobody waiting.
pub struct BackgroundClose<S> {
    entries: Vec<Closing<S>>,
}

struct Closing<S> {
    session: S,
    started: Instant,
    second_ctrl_c_sent: bool,
}

impl<S> Default for BackgroundClose<S> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<S> BackgroundClose<S> {
    /// `session` already got its first Ctrl+C.
    pub fn push(&mut self, session: S, now: Instant) {
        self.entries.push(Closing {
            session,
            started: now,
            second_ctrl_c_sent: false,
        });
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Drops the sessions that stopped, sends the second Ctrl+C and kills
    /// at the timeout; returns when to come back.
    pub fn tick(
        &mut self,
        now: Instant,
        timeout: Duration,
        mut stopped: impl FnMut(&S, bool) -> bool,
        mut interrupt: impl FnMut(&S),
        mut kill: impl FnMut(&mut S),
    ) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        self.entries.retain_mut(|c| {
            if stopped(&c.session, c.second_ctrl_c_sent) {
                return false;
            }
            match step(c.started, c.second_ctrl_c_sent, timeout, now) {
                Step::Kill => {
                    kill(&mut c.session);
                    return false;
                }
                Step::SecondCtrlC => {
                    interrupt(&c.session);
                    c.second_ctrl_c_sent = true;
                    if stopped(&c.session, true) {
                        return false;
                    }
                }
                Step::Wait(_) => {}
            }
            if let Step::Wait(at) = step(c.started, c.second_ctrl_c_sent, timeout, now) {
                next = Some(next.map_or(at, |n| n.min(at)));
            }
            true
        });
        next
    }
}

/// `Stopping N processes…`.
pub fn stopping_label(n: usize) -> String {
    if n == 1 {
        "Stopping 1 process…".to_owned()
    } else {
        format!("Stopping {n} processes…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe() -> TabProbe {
        TabProbe {
            integrated: true,
            running_record: false,
            direct_tui: false,
            alt_screen: false,
            foreground_busy: None,
            exited: false,
        }
    }

    #[test]
    fn busy_tabs() {
        assert_eq!(busy(&probe()), Busy::No);
        let running = TabProbe {
            running_record: true,
            ..probe()
        };
        assert_eq!(busy(&running), Busy::Yes);
        let tui = TabProbe {
            direct_tui: true,
            ..probe()
        };
        assert_eq!(busy(&tui), Busy::Yes);
        let classic = TabProbe {
            integrated: false,
            ..probe()
        };
        assert_eq!(busy(&classic), Busy::Unknown);
        let unix_idle = TabProbe {
            foreground_busy: Some(false),
            ..classic
        };
        assert_eq!(busy(&unix_idle), Busy::No);
        let unix_busy = TabProbe {
            foreground_busy: Some(true),
            ..classic
        };
        assert_eq!(busy(&unix_busy), Busy::Yes);
        let gone = TabProbe {
            exited: true,
            ..running
        };
        assert_eq!(busy(&gone), Busy::No);
    }

    #[test]
    fn stopped_tabs() {
        let running = TabProbe {
            running_record: true,
            ..probe()
        };
        assert!(!stopped(&running, true));
        // `D` arrived.
        assert!(stopped(&probe(), false));
        // A TUI still on the alternate screen.
        let tui = TabProbe {
            alt_screen: true,
            direct_tui: true,
            ..probe()
        };
        assert!(!stopped(&tui, true));
        let classic = TabProbe {
            integrated: false,
            ..probe()
        };
        assert!(!stopped(&classic, false));
        assert!(stopped(&classic, true));
        let unix = TabProbe {
            foreground_busy: Some(true),
            ..classic
        };
        assert!(!stopped(&unix, true));
        assert!(stopped(
            &TabProbe {
                exited: true,
                ..unix
            },
            false
        ));
    }

    #[test]
    fn steps_of_the_sequence() {
        let t0 = Instant::now();
        let timeout = Duration::from_millis(1_500);
        let ms = |n| t0 + Duration::from_millis(n);
        assert_eq!(step(t0, false, timeout, ms(10)), Step::Wait(ms(300)));
        assert_eq!(step(t0, false, timeout, ms(300)), Step::SecondCtrlC);
        assert_eq!(step(t0, true, timeout, ms(400)), Step::Wait(ms(1_500)));
        assert_eq!(step(t0, true, timeout, ms(1_500)), Step::Kill);
        // A timeout shorter than the second Ctrl+C kills first.
        let short = Duration::from_millis(200);
        assert_eq!(step(t0, false, short, ms(10)), Step::Wait(ms(200)));
        assert_eq!(step(t0, false, short, ms(250)), Step::Kill);
    }

    #[test]
    fn background_close_runs_the_sequence() {
        use std::cell::RefCell;
        #[derive(Default)]
        struct Fake {
            interrupts: RefCell<u32>,
            killed: bool,
            stops_after_second: bool,
        }
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let timeout = Duration::from_millis(1_500);
        let mut bg = BackgroundClose::default();
        bg.push(Fake::default(), t0);
        bg.push(
            Fake {
                stops_after_second: true,
                ..Fake::default()
            },
            t0,
        );
        let stopped = |f: &Fake, second: bool| f.killed || (f.stops_after_second && second);
        let interrupt = |f: &Fake| *f.interrupts.borrow_mut() += 1;
        let next = bg.tick(ms(10), timeout, stopped, interrupt, |f| f.killed = true);
        assert_eq!(next, Some(ms(300)));
        assert_eq!(bg.len(), 2);
        // The second Ctrl+C stops one of them.
        let next = bg.tick(ms(300), timeout, stopped, interrupt, |f| f.killed = true);
        assert_eq!(bg.len(), 1);
        assert_eq!(next, Some(ms(1_500)));
        assert_eq!(*bg.entries[0].session.interrupts.borrow(), 1);
        // The other one is killed at the timeout.
        let next = bg.tick(ms(1_500), timeout, stopped, interrupt, |f| f.killed = true);
        assert_eq!(next, None);
        assert_eq!(bg.len(), 0);
    }

    #[test]
    fn label() {
        assert_eq!(stopping_label(1), "Stopping 1 process…");
        assert_eq!(stopping_label(3), "Stopping 3 processes…");
    }
}
