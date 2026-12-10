//! `xlr8 --bench perf` (SPEC 20): measures startup, PTY resizes, idle
//! RAM/private memory/threads/CPU/redraws over a 5 s window, executable size
//! and Tab completion latency (uncached and cached) on a 500-entry directory.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use winit::event_loop::ActiveEventLoop;

use super::App;
use crate::bench::{self, PerfMetrics};
use crate::editor::CompletionProvider;

/// Wait after the first frame so the shell finishes starting up and the 5 s
/// cursor-blink idle timer expires before the quiet idle window begins.
const SETTLE: Duration = Duration::from_secs(6);
/// Length of the quiet idle measurement window.
const IDLE_WINDOW: Duration = Duration::from_secs(5);
/// Additional tabs opened after the 1-tab idle sample (1 + 9 = 10 tabs total).
const EXTRA_TABS: usize = 9;
/// Safety timeout waiting for the 9 additional tabs to finish spawning.
const TEN_TABS_SPAWN_TIMEOUT: Duration = Duration::from_secs(15);
/// Stabilization delay after all 10 tabs are open before sampling memory.
const TEN_TABS_SETTLE: Duration = Duration::from_secs(2);
/// Upper bound waiting for `suggest-worker` to answer the uncached Tab query.
const TAB_TIMEOUT: Duration = Duration::from_secs(5);
/// Number of directories and regular files in the synthetic Tab directory
/// (250 + 250 = 500 entries).
const TAB_DIRS: usize = 250;
const TAB_FILES: usize = 250;
/// Iterations for the cached Tab completion micro-measurement.
const TAB_CACHED_ITERS: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    WaitFirstFrame,
    Settle,
    Idle,
    TenTabsSpawning,
    TenTabsSettle,
    TabUncached,
    Done,
}

/// State of `xlr8 --bench perf`.
pub struct PerfRun {
    phase: Phase,
    deadline: Option<Instant>,
    idle_started: Option<Instant>,
    idle_start_cpu_ms: f64,
    idle_redraws: u32,
    tab_dir: Option<PathBuf>,
    tab_started: Option<Instant>,
    pub report: PerfMetrics,
}

impl PerfRun {
    pub fn new() -> Self {
        Self {
            phase: Phase::WaitFirstFrame,
            deadline: None,
            idle_started: None,
            idle_start_cpu_ms: 0.0,
            idle_redraws: 0,
            tab_dir: None,
            tab_started: None,
            report: PerfMetrics::default(),
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub fn finished_report(&self) -> PerfMetrics {
        self.report.clone()
    }

    fn cleanup_tab_dir(&mut self) {
        if let Some(dir) = self.tab_dir.take() {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

impl Drop for PerfRun {
    fn drop(&mut self) {
        self.cleanup_tab_dir();
    }
}

/// Creates a temporary directory with 250 subdirectories and 250 files.
fn prepare_tab_dir() -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("xlr8-bench-perf-tab-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    for i in 0..TAB_DIRS {
        std::fs::create_dir(dir.join(format!("dir_{i:03}")))?;
    }
    for i in 0..TAB_FILES {
        std::fs::write(dir.join(format!("file_{i:03}.txt")), b"")?;
    }
    Ok(dir)
}

impl App {
    fn perf_run(&mut self) -> Option<&mut PerfRun> {
        self.bench.as_mut().and_then(|r| r.perf.as_mut())
    }

    /// Called after each presented frame.
    pub(super) fn bench_perf_frame(&mut self, now: Instant) {
        let Some(run) = self.perf_run() else {
            return;
        };
        match run.phase {
            Phase::WaitFirstFrame => {
                run.phase = Phase::Settle;
                run.deadline = Some(now + SETTLE);
            }
            Phase::Idle => {
                run.idle_redraws = run.idle_redraws.saturating_add(1);
            }
            Phase::Settle
            | Phase::TenTabsSpawning
            | Phase::TenTabsSettle
            | Phase::TabUncached
            | Phase::Done => {}
        }
    }

    /// Called from `about_to_wait`: advances the perf phases when their
    /// deadlines pass without causing extra redraws during `Idle`.
    pub(super) fn bench_perf_tick(&mut self, now: Instant, event_loop: &ActiveEventLoop) {
        let Some((phase, due)) = self
            .bench
            .as_ref()
            .and_then(|r| r.perf.as_ref())
            .map(|p| (p.phase, p.deadline.is_some_and(|d| now >= d)))
        else {
            return;
        };
        if !due {
            return;
        }
        match phase {
            Phase::Settle => {
                let resizes = self.tabs.active().map_or(0, |t| t.session.resize_count());
                let sample = bench::sample_process_metrics();
                if let Some(run) = self.perf_run() {
                    run.report.startup_pty_resizes = resizes;
                    run.idle_start_cpu_ms = sample.cpu_ms;
                    run.idle_started = Some(now);
                    run.idle_redraws = 0;
                    run.phase = Phase::Idle;
                    run.deadline = Some(now + IDLE_WINDOW);
                }
                log::info!("bench perf: settled ({resizes} PTY resizes), measuring 5 s idle…");
            }
            Phase::Idle => {
                let sample = bench::sample_process_metrics();
                let first_frame_ms = self.first_frame.map_or(0.0, bench::ms);
                let binary_bytes = bench::current_binary_bytes();
                let (idle_cpu_ms, idle_cpu_pct, idle_redraws) = {
                    let Some(run) = self.perf_run() else {
                        return;
                    };
                    let elapsed_ms = run
                        .idle_started
                        .map_or(IDLE_WINDOW.as_secs_f64() * 1000.0, |t| {
                            now.saturating_duration_since(t).as_secs_f64() * 1000.0
                        });
                    let cpu_ms = (sample.cpu_ms - run.idle_start_cpu_ms).max(0.0);
                    let cpu_pct = if elapsed_ms > 0.0 {
                        (cpu_ms / elapsed_ms) * 100.0
                    } else {
                        0.0
                    };
                    run.report.binary_bytes = binary_bytes;
                    run.report.first_frame_ms = first_frame_ms;
                    run.report.idle_rss_bytes = sample.rss_bytes;
                    run.report.idle_private_bytes = sample.private_bytes;
                    run.report.idle_threads = sample.threads;
                    run.report.idle_cpu_ms = cpu_ms;
                    run.report.idle_cpu_pct = cpu_pct;
                    run.report.idle_redraws = run.idle_redraws;
                    (cpu_ms, cpu_pct, run.idle_redraws)
                };
                log::info!(
                    "bench perf: idle done — rss={:.2} MiB, private={:.2} MiB, threads={}, cpu={:.2} ms ({:.3}%), redraws={}",
                    sample.rss_bytes as f64 / (1024.0 * 1024.0),
                    sample.private_bytes as f64 / (1024.0 * 1024.0),
                    sample.threads,
                    idle_cpu_ms,
                    idle_cpu_pct,
                    idle_redraws,
                );
                self.start_perf_ten_tabs(now);
            }
            Phase::TenTabsSpawning => {
                log::warn!(
                    "bench perf: timed out waiting for 10 tabs ({} open); settling anyway",
                    self.tabs.len()
                );
                if let Some(run) = self.perf_run() {
                    run.phase = Phase::TenTabsSettle;
                    run.deadline = Some(now + TEN_TABS_SETTLE);
                }
            }
            Phase::TenTabsSettle => {
                let sample = bench::sample_process_metrics();
                if let Some(run) = self.perf_run() {
                    run.report.idle_10_tabs_rss_bytes = sample.rss_bytes;
                    run.report.idle_10_tabs_private_bytes = sample.private_bytes;
                }
                log::info!(
                    "bench perf: 10 tabs idle ({} open) — rss={:.2} MiB, private={:.2} MiB",
                    self.tabs.len(),
                    sample.rss_bytes as f64 / (1024.0 * 1024.0),
                    sample.private_bytes as f64 / (1024.0 * 1024.0),
                );
                self.start_perf_tab_bench(event_loop);
            }
            Phase::TabUncached => {
                log::warn!("bench perf: timed out waiting for uncached Tab listing");
                if let Some(run) = self.perf_run() {
                    run.deadline = None;
                    run.phase = Phase::Done;
                    run.cleanup_tab_dir();
                }
                self.finish_bench(event_loop);
            }
            Phase::WaitFirstFrame | Phase::Done => {}
        }
    }

    fn start_perf_ten_tabs(&mut self, now: Instant) {
        let profile = self.default_profile();
        if let Some(run) = self.perf_run() {
            run.phase = Phase::TenTabsSpawning;
            run.deadline = Some(now + TEN_TABS_SPAWN_TIMEOUT);
        }
        log::info!("bench perf: spawning {EXTRA_TABS} additional tabs…");
        for _ in 0..EXTRA_TABS {
            self.spawn_tab(profile.clone());
        }
    }

    /// Called from `UserEvent::TabSpawned` once a new tab has been added.
    pub(super) fn bench_perf_on_tab_spawned(&mut self, now: Instant) {
        let waiting = self
            .bench
            .as_ref()
            .and_then(|r| r.perf.as_ref())
            .is_some_and(|p| p.phase == Phase::TenTabsSpawning);
        if waiting
            && self.tabs.len() > EXTRA_TABS
            && let Some(run) = self.perf_run()
        {
            run.phase = Phase::TenTabsSettle;
            run.deadline = Some(now + TEN_TABS_SETTLE);
        }
    }

    fn start_perf_tab_bench(&mut self, event_loop: &ActiveEventLoop) {
        let dir = match prepare_tab_dir() {
            Ok(dir) => dir,
            Err(err) => {
                log::error!("bench perf: cannot prepare Tab dir: {err}");
                if let Some(run) = self.perf_run() {
                    run.deadline = None;
                    run.phase = Phase::Done;
                }
                self.finish_bench(event_loop);
                return;
            }
        };
        if let Some(tab) = self.tabs.active_mut() {
            tab.cwd = Some(dir.clone());
            tab.editor.clear();
            tab.editor.insert_str("cd ");
        }
        self.completion = None;
        let started = Instant::now();
        if let Some(run) = self.perf_run() {
            run.tab_dir = Some(dir);
            run.tab_started = Some(started);
            run.phase = Phase::TabUncached;
            run.deadline = Some(started + TAB_TIMEOUT);
        }
        self.tab_complete();
        // If the listing was somehow already cached, finish right away.
        if self.completion.is_some() {
            self.finish_perf_tab_bench(event_loop);
        }
    }

    /// Called from `UserEvent::SuggestCacheUpdated { path }` after the app's
    /// own cache-update handler has run.
    pub(super) fn bench_perf_on_cache_updated(
        &mut self,
        path: &Path,
        event_loop: &ActiveEventLoop,
    ) {
        let matches = self
            .bench
            .as_ref()
            .and_then(|r| r.perf.as_ref())
            .is_some_and(|p| {
                p.phase == Phase::TabUncached && p.tab_dir.as_deref().is_some_and(|dir| dir == path)
            });
        if !matches {
            return;
        }
        if self.completion.is_none() {
            log::info!(
                "bench perf: first Tab missed cache and popup did not auto-open (requires 2nd Tab)"
            );
        }
        self.finish_perf_tab_bench(event_loop);
    }

    fn finish_perf_tab_bench(&mut self, event_loop: &ActiveEventLoop) {
        let uncached_ms = self
            .bench
            .as_ref()
            .and_then(|r| r.perf.as_ref())
            .and_then(|p| p.tab_started)
            .map_or(0.0, |t| bench::ms(t.elapsed()));
        let cached_us = self.tabs.active().map_or(0.0, |tab| {
            let snapshot = Self::editor_snapshot(tab);
            let started = Instant::now();
            for _ in 0..TAB_CACHED_ITERS {
                let items = self.suggest.completions(&snapshot);
                std::hint::black_box(items);
            }
            started.elapsed().as_secs_f64() * 1_000_000.0 / f64::from(TAB_CACHED_ITERS)
        });
        log::info!("bench perf: Tab uncached={uncached_ms:.2} ms, cached={cached_us:.1} us");
        if let Some(run) = self.perf_run() {
            run.report.tab_uncached_ms = uncached_ms;
            run.report.tab_cached_us = cached_us;
            run.deadline = None;
            run.phase = Phase::Done;
            run.cleanup_tab_dir();
        }
        self.finish_bench(event_loop);
    }
}
