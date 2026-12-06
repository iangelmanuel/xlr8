//! The app side of the browser preview's detection (SPEC 14): each reader
//! reports the local server URLs it sees; the app keeps them per tab and
//! has the `port-probe` thread check that something listens.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::App;
use crate::event::{TabId, UserEvent};
use crate::ports::{PROBE_RETRIES, PROBE_RETRY_EVERY, PortProber, PortScanner, Probe};

impl App {
    /// The detection for a new tab's reader; `None` with `--bench`.
    pub(super) fn port_scanner(&self, tab: TabId) -> Option<PortScanner> {
        if self.bench.is_some() {
            return None;
        }
        let proxy = self.proxy.clone();
        Some(PortScanner::new(
            tab,
            Arc::clone(&self.ports_enabled),
            Box::new(move |tab, url, port| {
                let _ = proxy.send_event(UserEvent::PortDetected { tab, url, port });
            }),
        ))
    }

    /// `browser.detect_ports` changed (or startup).
    pub(super) fn sync_port_detection(&mut self) {
        let on = self.settings.config.browser.detect_ports;
        self.ports_enabled.store(on, Ordering::Relaxed);
    }

    /// `UserEvent::PortDetected`.
    pub(super) fn on_port_detected(&mut self, tab: TabId, url: String, port: u16) {
        if !self.ports_enabled.load(Ordering::Relaxed) {
            return;
        }
        let now = std::time::Instant::now();
        let ipv6 = crate::ports::ipv6_fallback(&url);
        let Some(entry) = self.tabs.get_mut(tab) else {
            return;
        };
        if entry.ports.detected(url, port, now) {
            self.probe(Probe {
                tab,
                port,
                ipv6,
                retries: PROBE_RETRIES,
            });
        }
        if self.tabs.active_id() == Some(tab) {
            self.schedule_redraw();
        }
    }

    /// `UserEvent::PortProbed`.
    pub(super) fn on_port_probed(&mut self, tab: TabId, port: u16, listening: bool) {
        let changed = self
            .tabs
            .get_mut(tab)
            .is_some_and(|t| t.ports.probed(port, listening));
        if changed && self.tabs.active_id() == Some(tab) {
            self.schedule_redraw();
        }
    }

    /// Checks again that the ports of `tab` listen (once each): after a
    /// command ended (`OSC 133;D`) and when the Browser menu opens. A port
    /// that stopped goes.
    pub(super) fn recheck_ports(&mut self, tab: TabId) {
        let Some(ports) = self.tabs.get(tab).map(|t| t.ports.ports()) else {
            return;
        };
        for (port, ipv6) in ports {
            self.probe(Probe {
                tab,
                port,
                ipv6,
                retries: 0,
            });
        }
    }

    fn probe(&mut self, probe: Probe) {
        if self.port_prober.is_none() {
            let proxy = self.proxy.clone();
            match PortProber::spawn(PROBE_RETRY_EVERY, move |tab, port, listening| {
                let _ = proxy.send_event(UserEvent::PortProbed {
                    tab,
                    port,
                    listening,
                });
            }) {
                Ok(prober) => self.port_prober = Some(prober),
                Err(err) => {
                    log::warn!("ports: cannot start the port-probe thread: {err}");
                    return;
                }
            }
        }
        if let Some(prober) = &self.port_prober {
            prober.probe(probe);
        }
    }
}
