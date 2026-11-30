//! Mouse wheel scrolling: line acceleration and the alternate-screen
//! fallback that turns the wheel into arrow keys.

use std::time::{Duration, Instant};

use winit::event::MouseScrollDelta;

/// Lines per wheel notch before acceleration.
pub const WHEEL_LINES: f32 = 3.0;
/// A notch this soon after the previous one raises the multiplier.
pub const WHEEL_BURST_MS: u64 = 50;
/// Highest multiplier of a burst.
pub const WHEEL_MAX_MULT: u8 = 4;

/// The scrollbar hides this long after the last scroll.
pub const SCROLLBAR_HIDE_MS: u64 = 1000;

/// How long the visual bell flash lasts.
pub const BELL_FLASH_MS: u64 = 100;

/// How long a settings notice stays in the overlay row.
pub const NOTICE_MS: u64 = 5_000;

/// Something shown for a fixed time after its last trigger (the scrollbar,
/// the bell flash). A new trigger extends the deadline. Hiding costs a
/// single redraw: there is no continuous redraw while it is shown.
#[derive(Debug)]
pub struct Timed {
    visible_until: Option<Instant>,
    duration: Duration,
}

/// The scrollbar: shown from a scroll until `SCROLLBAR_HIDE_MS` after the
/// last one.
pub type ScrollbarState = Timed;

impl Timed {
    pub const fn new(duration_ms: u64) -> Self {
        Self {
            visible_until: None,
            duration: Duration::from_millis(duration_ms),
        }
    }

    /// Triggered at `now`.
    pub fn show(&mut self, now: Instant) {
        self.visible_until = Some(now + self.duration);
    }

    pub fn visible(&self, now: Instant) -> bool {
        self.visible_until.is_some_and(|until| now < until)
    }

    /// When it must hide next, if shown.
    pub fn hide_at(&self) -> Option<Instant> {
        self.visible_until
    }

    /// Clears an expired deadline. Returns `true` exactly once per hide,
    /// when a redraw is needed to remove it.
    pub fn expire(&mut self, now: Instant) -> bool {
        match self.visible_until {
            Some(until) if now >= until => {
                self.visible_until = None;
                true
            }
            _ => false,
        }
    }
}

/// Converts wheel events into lines, accelerating bursts of notches.
#[derive(Debug, Default)]
pub struct WheelAccel {
    last: Option<Instant>,
    mult: u8,
    /// Touchpad pixels not yet worth a whole line.
    pixel_acc: f64,
}

impl WheelAccel {
    /// Lines to scroll for `delta`: positive is up (towards older output).
    ///
    /// - `LineDelta`: `WHEEL_LINES` per notch × the burst multiplier, which
    ///   grows by 1 (up to `WHEEL_MAX_MULT`) for each notch less than
    ///   `WHEEL_BURST_MS` after the previous one and resets otherwise.
    /// - `PixelDelta` (touchpad): pixels accumulate and turn into lines by
    ///   `cell_height`, without acceleration.
    pub fn lines(&mut self, delta: MouseScrollDelta, now: Instant, cell_height: f32) -> i32 {
        match delta {
            MouseScrollDelta::LineDelta(_, y) => {
                if y == 0.0 {
                    return 0;
                }
                let burst = self.last.is_some_and(|last| {
                    now.saturating_duration_since(last) < Duration::from_millis(WHEEL_BURST_MS)
                });
                self.mult = if burst {
                    (self.mult + 1).min(WHEEL_MAX_MULT)
                } else {
                    1
                };
                self.last = Some(now);
                let lines = (y * WHEEL_LINES * f32::from(self.mult)).round() as i32;
                // High-resolution wheels report fractions of a notch: still
                // move at least one line.
                if lines == 0 { y.signum() as i32 } else { lines }
            }
            MouseScrollDelta::PixelDelta(pos) => {
                if cell_height <= 0.0 {
                    return 0;
                }
                self.pixel_acc += pos.y;
                let cell = f64::from(cell_height);
                let lines = (self.pixel_acc / cell).trunc();
                self.pixel_acc -= lines * cell;
                lines as i32
            }
        }
    }
}

/// Arrow keys for `lines` of wheel in the alternate screen with
/// `ALTERNATE_SCROLL`: one up/down arrow per line (`less` scrolls).
pub fn alternate_scroll_bytes(lines: i32, app_cursor: bool) -> Vec<u8> {
    let arrow: &[u8] = match (lines > 0, app_cursor) {
        (true, false) => b"\x1b[A",
        (true, true) => b"\x1bOA",
        (false, false) => b"\x1b[B",
        (false, true) => b"\x1bOB",
    };
    arrow.repeat(lines.unsigned_abs() as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;

    const CELL: f32 = 18.0;

    fn notch(up: bool) -> MouseScrollDelta {
        MouseScrollDelta::LineDelta(0.0, if up { 1.0 } else { -1.0 })
    }

    #[test]
    fn slow_notches_scroll_three_lines() {
        let mut accel = WheelAccel::default();
        let t0 = Instant::now();
        assert_eq!(accel.lines(notch(true), t0, CELL), 3);
        assert_eq!(
            accel.lines(notch(true), t0 + Duration::from_millis(200), CELL),
            3
        );
        assert_eq!(
            accel.lines(notch(false), t0 + Duration::from_millis(400), CELL),
            -3
        );
    }

    #[test]
    fn fast_notches_accelerate_up_to_four_times() {
        let mut accel = WheelAccel::default();
        let t0 = Instant::now();
        let step = Duration::from_millis(30);
        let got: Vec<i32> = (0..6)
            .map(|i| accel.lines(notch(true), t0 + step * i, CELL))
            .collect();
        assert_eq!(got, [3, 6, 9, 12, 12, 12]);
        // A pause resets the burst.
        assert_eq!(
            accel.lines(notch(true), t0 + step * 5 + Duration::from_millis(60), CELL),
            3
        );
    }

    #[test]
    fn exactly_burst_interval_is_not_a_burst() {
        let mut accel = WheelAccel::default();
        let t0 = Instant::now();
        accel.lines(notch(true), t0, CELL);
        assert_eq!(
            accel.lines(
                notch(true),
                t0 + Duration::from_millis(WHEEL_BURST_MS),
                CELL
            ),
            3
        );
    }

    #[test]
    fn fractional_notch_moves_at_least_one_line() {
        let mut accel = WheelAccel::default();
        let t0 = Instant::now();
        assert_eq!(
            accel.lines(MouseScrollDelta::LineDelta(0.0, 0.1), t0, CELL),
            1
        );
        assert_eq!(
            accel.lines(
                MouseScrollDelta::LineDelta(0.0, -0.1),
                t0 + Duration::from_secs(1),
                CELL
            ),
            -1
        );
        assert_eq!(
            accel.lines(MouseScrollDelta::LineDelta(2.0, 0.0), t0, CELL),
            0
        );
    }

    #[test]
    fn pixels_accumulate_without_acceleration() {
        let mut accel = WheelAccel::default();
        let t0 = Instant::now();
        let px = |y| MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, y));
        assert_eq!(accel.lines(px(10.0), t0, CELL), 0);
        assert_eq!(accel.lines(px(10.0), t0, CELL), 1); // 20 px → 1 line, 2 left
        assert_eq!(accel.lines(px(34.0), t0, CELL), 2); // 36 px → 2 lines
        assert_eq!(accel.lines(px(-18.0), t0, CELL), -1);
    }

    #[test]
    fn scrollbar_hides_once_after_one_second() {
        let mut bar = ScrollbarState::new(SCROLLBAR_HIDE_MS);
        let t0 = Instant::now();
        assert!(!bar.visible(t0));
        assert_eq!(bar.hide_at(), None);
        bar.show(t0);
        assert!(bar.visible(t0 + Duration::from_millis(999)));
        // A new scroll extends the deadline.
        bar.show(t0 + Duration::from_millis(500));
        assert!(!bar.expire(t0 + Duration::from_millis(1200)));
        assert!(bar.visible(t0 + Duration::from_millis(1200)));
        let end = t0 + Duration::from_millis(1500);
        assert!(!bar.visible(end));
        assert!(bar.expire(end));
        assert!(!bar.expire(end));
        assert_eq!(bar.hide_at(), None);
    }

    #[test]
    fn bell_flash_restarts_on_a_new_bell() {
        let mut bell = Timed::new(BELL_FLASH_MS);
        let t0 = Instant::now();
        bell.show(t0);
        bell.show(t0 + Duration::from_millis(80));
        assert!(bell.visible(t0 + Duration::from_millis(150)));
        assert!(bell.expire(t0 + Duration::from_millis(180)));
        assert!(!bell.visible(t0 + Duration::from_millis(180)));
    }

    #[test]
    fn alternate_scroll_sends_arrows() {
        assert_eq!(alternate_scroll_bytes(2, false), b"\x1b[A\x1b[A");
        assert_eq!(alternate_scroll_bytes(-1, false), b"\x1b[B");
        assert_eq!(alternate_scroll_bytes(1, true), b"\x1bOA");
        assert_eq!(alternate_scroll_bytes(-3, true), b"\x1bOB\x1bOB\x1bOB");
        assert!(alternate_scroll_bytes(0, false).is_empty());
    }
}
