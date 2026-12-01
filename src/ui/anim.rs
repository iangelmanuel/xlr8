//! Lightweight time-based UI animations (hover tint, toast/tooltip fade).
//!
//! Animations are strictly demand-driven: once all transitions reach their
//! target, [`AnimationMap::is_active`] returns `false` and the event loop
//! schedules zero wakeups.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::state::WidgetId;

/// Identifies one animated scalar channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)] // Variants used across hover, tooltips, toasts, sidebar and overlays.
pub enum AnimKey {
    Hover(WidgetId),
    TooltipFade,
    ToastFade(u64),
    SidebarWidth,
    TabBarOpacity,
    OverlayFade,
}

#[derive(Debug, Clone, Copy)]
struct Anim {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
}

impl Anim {
    fn value(self, now: Instant) -> f32 {
        if self.duration.is_zero() || now >= self.start + self.duration {
            return self.to;
        }
        let t =
            now.saturating_duration_since(self.start).as_secs_f32() / self.duration.as_secs_f32();
        let eased = ease_out_cubic(t.clamp(0.0, 1.0));
        self.from + (self.to - self.from) * eased
    }

    fn is_done(self, now: Instant) -> bool {
        self.duration.is_zero() || now >= self.start + self.duration
    }
}

/// Smooth ease-out curve (`1 - (1 - t)^3`).
pub fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

/// Tracks active and settled UI scalar transitions.
#[derive(Debug, Default)]
pub struct AnimationMap {
    items: HashMap<AnimKey, Anim>,
}

#[allow(dead_code)] // Used by UiState, toasts and widgets.
impl AnimationMap {
    /// Starts or smoothly retargets an animation toward `target`.
    pub fn set_target(&mut self, key: AnimKey, target: f32, duration: Duration, now: Instant) {
        if let Some(existing) = self.items.get(&key) {
            if (existing.to - target).abs() < f32::EPSILON {
                return;
            }
            let current = existing.value(now);
            self.items.insert(
                key,
                Anim {
                    from: current,
                    to: target,
                    start: now,
                    duration,
                },
            );
        } else {
            self.items.insert(
                key,
                Anim {
                    from: 0.0,
                    to: target,
                    start: now,
                    duration,
                },
            );
        }
    }

    /// Sets `key` immediately to `value` without animating.
    pub fn set_immediate(&mut self, key: AnimKey, value: f32, now: Instant) {
        self.items.insert(
            key,
            Anim {
                from: value,
                to: value,
                start: now,
                duration: Duration::ZERO,
            },
        );
    }

    /// Evaluates the current value of `key`, or `default` if never started.
    pub fn value(&self, key: AnimKey, default: f32, now: Instant) -> f32 {
        self.items.get(&key).map_or(default, |a| a.value(now))
    }

    /// Drops settled animations whose target is `0.0` (so the map stays small).
    pub fn prune(&mut self, now: Instant) {
        self.items
            .retain(|_, a| !a.is_done(now) || a.to.abs() > f32::EPSILON);
    }

    /// `true` only while at least one transition is still in progress.
    pub fn is_active(&self, now: Instant) -> bool {
        self.items.values().any(|a| !a.is_done(now))
    }

    /// `true` while the specific animation `key` is still in progress.
    pub fn is_key_active(&self, key: AnimKey, now: Instant) -> bool {
        self.items.get(&key).is_some_and(|a| !a.is_done(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_eases_and_stops_when_done() {
        let mut map = AnimationMap::default();
        let t0 = Instant::now();
        let dur = Duration::from_millis(120);

        assert!(!map.is_active(t0));
        map.set_target(AnimKey::TooltipFade, 1.0, dur, t0);
        assert!(map.is_active(t0));
        assert_eq!(map.value(AnimKey::TooltipFade, 0.0, t0), 0.0);

        let mid = map.value(AnimKey::TooltipFade, 0.0, t0 + Duration::from_millis(60));
        assert!(mid > 0.5 && mid < 1.0);

        let end = t0 + dur;
        assert!(!map.is_active(end));
        assert_eq!(map.value(AnimKey::TooltipFade, 0.0, end), 1.0);
    }
}
