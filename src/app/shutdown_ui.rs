//! The app side of the safe close (SPEC 14): closing the window stops the
//! busy tabs with Ctrl+C (then kills what is left), saves the session one
//! last time and exits. The window stays up meanwhile, with a
//! `Stopping N processes…` strip; a second close kills at once.

use std::time::Instant;

use alacritty_terminal::term::TermMode;
use winit::event_loop::ActiveEventLoop;

use super::App;
use crate::event::TabId;
use crate::restore::store::StoreRequest;
use crate::shutdown::{self, Busy, SAVE_WAIT, ShutdownState, Step, TabProbe};
use crate::tabs::Tab;
use crate::ui::layout::{Rect, rgba};
use crate::ui::widgets::Painter;

impl App {
    /// The window's close button, `Alt+F4` or the system's close: the first
    /// one starts the safe close, the next one ends it at once.
    pub(super) fn request_close(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        match &self.shutdown {
            ShutdownState::Running => self.begin_shutdown(now, event_loop),
            ShutdownState::Stopping { busy, .. } => {
                log::info!("close: second close, killing what is still running");
                let busy = busy.clone();
                self.kill_tabs(&busy);
                self.finish_stopping(now, event_loop);
            }
            ShutdownState::Saving { .. } => event_loop.exit(),
        }
    }

    fn begin_shutdown(&mut self, now: Instant, event_loop: &ActiveEventLoop) {
        let mut busy = Vec::new();
        for tab in self.tabs.tabs() {
            match shutdown::busy(&probe(tab)) {
                Busy::No => {}
                Busy::Yes | Busy::Unknown => {
                    tab.session.interrupt();
                    busy.push(tab.id);
                    if let Some(id) = running_record(tab) {
                        self.closing_records.insert((tab.id, id));
                    }
                }
            }
        }
        if busy.is_empty() {
            self.finish_stopping(now, event_loop);
            return;
        }
        log::info!("close: stopping {} tabs with Ctrl+C", busy.len());
        self.shutdown = ShutdownState::Stopping {
            started: now,
            busy,
            second_ctrl_c_sent: false,
        };
        self.schedule_redraw();
    }

    /// Advances the close (called before the event loop sleeps); returns
    /// when to wake for its next deadline.
    pub(super) fn shutdown_tick(
        &mut self,
        now: Instant,
        event_loop: &ActiveEventLoop,
    ) -> Option<Instant> {
        match self.shutdown.clone() {
            ShutdownState::Running => None,
            ShutdownState::Saving { since } => {
                let until = since + SAVE_WAIT;
                if now >= until {
                    log::warn!("close: the final save did not answer in time; exiting");
                    event_loop.exit();
                    return None;
                }
                Some(until)
            }
            ShutdownState::Stopping {
                started,
                busy,
                second_ctrl_c_sent,
            } => {
                let timeout = std::time::Duration::from_millis(
                    self.settings.config.session.close_timeout_ms.into(),
                );
                let mut second = second_ctrl_c_sent;
                let mut busy: Vec<TabId> = busy
                    .into_iter()
                    .filter(|id| {
                        self.tabs
                            .get(*id)
                            .is_some_and(|tab| !shutdown::stopped(&probe(tab), second))
                    })
                    .collect();
                if !busy.is_empty() {
                    match shutdown::step(started, second, timeout, now) {
                        Step::SecondCtrlC => {
                            for id in &busy {
                                if let Some(tab) = self.tabs.get(*id) {
                                    tab.session.interrupt();
                                }
                            }
                            second = true;
                            // Tabs that cannot tell count as stopped now.
                            busy.retain(|id| {
                                self.tabs
                                    .get(*id)
                                    .is_some_and(|tab| !shutdown::stopped(&probe(tab), true))
                            });
                        }
                        Step::Kill => {
                            log::info!("close: killing {} tabs after the timeout", busy.len());
                            self.kill_tabs(&busy);
                            busy.clear();
                        }
                        Step::Wait(_) => {}
                    }
                }
                if busy.is_empty() {
                    self.finish_stopping(now, event_loop);
                    return self.shutdown_tick(now, event_loop);
                }
                let changed = matches!(&self.shutdown, ShutdownState::Stopping { busy: b, .. } if b.len() != busy.len());
                self.shutdown = ShutdownState::Stopping {
                    started,
                    busy,
                    second_ctrl_c_sent: second,
                };
                if changed {
                    self.schedule_redraw();
                }
                match shutdown::step(started, second, timeout, now) {
                    Step::Wait(at) => Some(at),
                    _ => Some(now),
                }
            }
        }
    }

    /// Every busy tab stopped (or was killed): the final save, then exit
    /// when it answers (or after [`SAVE_WAIT`]).
    pub(super) fn finish_stopping(&mut self, now: Instant, event_loop: &ActiveEventLoop) {
        let Some(store) = &self.session_store else {
            event_loop.exit();
            return;
        };
        if let Some(meta) = self.session_meta(true) {
            store.send(StoreRequest::Meta(Box::new(meta)));
        }
        store.send(StoreRequest::Final);
        self.session_meta_dirty = false;
        self.shutdown = ShutdownState::Saving { since: now };
        self.schedule_redraw();
    }

    /// `UserEvent::SessionSaved`.
    pub(super) fn on_session_saved(&mut self, event_loop: &ActiveEventLoop) {
        if matches!(self.shutdown, ShutdownState::Saving { .. }) {
            event_loop.exit();
        }
    }

    fn kill_tabs(&mut self, ids: &[TabId]) {
        for id in ids {
            if let Some(tab) = self.tabs.get_mut(*id) {
                tab.session.close_pty();
            }
        }
    }

    /// The `Stopping N processes…` strip above the status bar.
    pub(super) fn draw_shutdown_strip(p: &mut Painter, viewport: Rect, statusbar_h: f32, n: usize) {
        let t = *p.tokens();
        let h = statusbar_h;
        let strip = Rect::new(0.0, viewport.h - statusbar_h - h, viewport.w, h);
        p.rect(strip, rgba(t.warning, 1.0), None, 0.0, viewport);
        let label = p.styled(
            &shutdown::stopping_label(n),
            crate::ui::design::LABEL,
            Some(strip.w),
        );
        let x = strip.x + p.s(crate::ui::design::SPACE[4]);
        p.emit_centered_y(
            &label,
            x,
            strip.y,
            strip.h,
            rgba(p.theme.background, 1.0),
            viewport,
        );
    }
}

/// What closing needs to know about `tab`.
fn probe(tab: &Tab) -> TabProbe {
    let mode = *tab.session.term().lock().mode();
    let (integrated, running_record) = {
        let log = tab
            .session
            .command_log()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (log.is_integrated(), log.current().is_some())
    };
    TabProbe {
        integrated,
        running_record,
        direct_tui: mode.intersects(
            TermMode::ALT_SCREEN | TermMode::MOUSE_MODE | TermMode::KITTY_KEYBOARD_PROTOCOL,
        ),
        alt_screen: mode.contains(TermMode::ALT_SCREEN),
        foreground_busy: tab.session.foreground_busy(),
        exited: tab.session.has_exited(),
    }
}

/// The id of the record running in `tab`, if any.
fn running_record(tab: &Tab) -> Option<u64> {
    tab.session
        .command_log()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .current()
        .map(|r| r.id)
}
