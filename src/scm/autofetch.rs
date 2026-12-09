//! Automatic fetch (SPEC 17, `source_control.auto_fetch_minutes`): off at
//! 0 (the default). When on, a fetch runs every N minutes, only while the
//! window is focused, the repo has a remote and no other operation runs.
//! Out of focus nothing is scheduled: no wakeups, no git processes.

use std::time::{Duration, Instant};

/// When the last automatic fetch ran.
#[derive(Debug, Default, Clone, Copy)]
pub struct AutoFetch {
    last: Option<Instant>,
}

/// What the scheduler looks at.
#[derive(Debug, Clone, Copy)]
pub struct FetchConditions {
    pub minutes: u32,
    pub focused: bool,
    /// The panel's repo has at least one remote.
    pub has_remote: bool,
    /// Another Source Control operation is running.
    pub busy: bool,
}

impl AutoFetch {
    fn interval(minutes: u32) -> Duration {
        Duration::from_secs(u64::from(minutes) * 60)
    }

    /// Whether a fetch should start now. The first check after turning it
    /// on (or at startup) only starts the clock.
    pub fn due(&mut self, now: Instant, c: FetchConditions) -> bool {
        if c.minutes == 0 || !c.focused || !c.has_remote {
            return false;
        }
        let Some(last) = self.last else {
            self.last = Some(now);
            return false;
        };
        !c.busy && now.duration_since(last) >= Self::interval(c.minutes)
    }

    /// A fetch started now.
    pub fn started(&mut self, now: Instant) {
        self.last = Some(now);
    }

    /// When the event loop should wake for the next check (`None`: never,
    /// while off or out of focus).
    pub fn next_at(&self, c: FetchConditions) -> Option<Instant> {
        if c.minutes == 0 || !c.focused || !c.has_remote {
            return None;
        }
        Some(self.last? + Self::interval(c.minutes))
    }

    /// Turned off (or the setting changed): the clock starts again.
    pub fn reset(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(minutes: u32) -> FetchConditions {
        FetchConditions {
            minutes,
            focused: true,
            has_remote: true,
            busy: false,
        }
    }

    #[test]
    fn zero_minutes_never_fetches_nor_wakes() {
        let mut auto = AutoFetch::default();
        let t0 = Instant::now();
        for minute in 0..=10u64 {
            let now = t0 + Duration::from_secs(minute * 60);
            assert!(!auto.due(now, on(0)));
            assert_eq!(auto.next_at(on(0)), None);
        }
    }

    #[test]
    fn fetches_every_interval_while_focused_and_idle() {
        let mut auto = AutoFetch::default();
        let t0 = Instant::now();
        assert!(!auto.due(t0, on(5)), "the first check starts the clock");
        assert_eq!(auto.next_at(on(5)), Some(t0 + Duration::from_secs(300)));
        assert!(!auto.due(t0 + Duration::from_secs(299), on(5)));
        let t1 = t0 + Duration::from_secs(300);
        assert!(auto.due(t1, on(5)));
        auto.started(t1);
        assert!(!auto.due(t1 + Duration::from_secs(10), on(5)));
        assert!(auto.due(t1 + Duration::from_secs(600), on(5)));
    }

    #[test]
    fn waits_for_focus_remote_and_idle() {
        let mut auto = AutoFetch::default();
        let t0 = Instant::now();
        auto.due(t0, on(1));
        let later = t0 + Duration::from_secs(120);
        let unfocused = FetchConditions {
            focused: false,
            ..on(1)
        };
        assert!(!auto.due(later, unfocused));
        assert_eq!(auto.next_at(unfocused), None, "no wakeups out of focus");
        let busy = FetchConditions {
            busy: true,
            ..on(1)
        };
        assert!(!auto.due(later, busy));
        let no_remote = FetchConditions {
            has_remote: false,
            ..on(1)
        };
        assert!(!auto.due(later, no_remote));
        assert!(auto.due(later, on(1)));
        auto.reset();
        assert!(!auto.due(later, on(1)));
    }
}
