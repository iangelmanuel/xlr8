//! Source control (SPEC 17): running git ([`exec`]), the Git Output log
//! ([`output`]) and the `scm-worker` thread that runs write operations
//! ([`ops`]) one at a time, in arrival order.
//!
//! Reads stay on `git-worker` with their debounce; writes are serial here
//! because two at once would collide on `index.lock`. When an operation ends
//! the UI gets `UserEvent::ScmDone` and forces a `git-worker` refresh.

pub mod autofetch;
pub mod exec;
pub mod gh;
pub mod graph;
pub mod ops;
pub mod output;
pub mod patch;
pub mod remote;
#[cfg(test)]
pub mod testutil;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use winit::event_loop::EventLoopProxy;

use self::ops::{ScmError, ScmOp, ScmReply, ScmRequest};
use crate::event::UserEvent;

type ScmEmit = Box<dyn FnMut(u64, PathBuf, Result<ScmReply, ScmError>) + Send>;

/// Handle to the lazily-started `scm-worker` thread.
pub struct ScmWorker {
    init: Mutex<Option<ScmEmit>>,
    tx: OnceLock<Option<mpsc::Sender<ScmRequest>>>,
    next_id: AtomicU64,
    /// The operation running now and its cancel flag.
    running: Running,
}

type Running = Arc<Mutex<Option<(u64, Arc<AtomicBool>)>>>;

impl ScmWorker {
    /// Creates a lazy handle; `scm-worker` spawns on the first [`ScmWorker::submit`]
    /// so startup spawns no unused thread. Results arrive as `UserEvent::ScmDone`.
    pub fn spawn(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self::spawn_with(move |id, repo, result| {
            let _ = proxy.send_event(UserEvent::ScmDone { id, repo, result });
        })
    }

    fn spawn_with<E>(emit: E) -> Self
    where
        E: FnMut(u64, PathBuf, Result<ScmReply, ScmError>) + Send + 'static,
    {
        Self {
            init: Mutex::new(Some(Box::new(emit))),
            tx: OnceLock::new(),
            next_id: AtomicU64::new(1),
            running: Arc::new(Mutex::new(None)),
        }
    }

    fn sender(&self) -> Option<&mpsc::Sender<ScmRequest>> {
        self.tx
            .get_or_init(|| {
                let mut emit = self.init.lock().ok()?.take()?;
                let (tx, rx) = mpsc::channel::<ScmRequest>();
                let running = Arc::clone(&self.running);
                match thread::Builder::new()
                    .name("scm-worker".into())
                    .spawn(move || {
                        // FIFO: one operation at a time, in arrival order.
                        while let Ok(req) = rx.recv() {
                            let flag = Arc::new(AtomicBool::new(false));
                            if let Ok(mut current) = running.lock() {
                                *current = Some((req.id, Arc::clone(&flag)));
                            }
                            let result = ops::run_with(&req.repo, &req.op, &flag);
                            if let Ok(mut current) = running.lock() {
                                *current = None;
                            }
                            emit(req.id, req.repo, result);
                        }
                    }) {
                    Ok(_) => Some(tx),
                    Err(err) => {
                        log::warn!("scm-worker thread failed to start: {err}");
                        None
                    }
                }
            })
            .as_ref()
    }

    /// Stops operation `id` if it is the one running (its git process is
    /// killed; it answers `Cancelled`).
    pub fn cancel(&self, id: u64) {
        if let Ok(current) = self.running.lock()
            && let Some((running, flag)) = current.as_ref()
            && *running == id
        {
            flag.store(true, Ordering::Release);
        }
    }

    /// Queues `op` on the repo at `repo` (its root); returns the id that
    /// `ScmDone` carries.
    pub fn submit(&self, repo: PathBuf, op: ScmOp) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let Some(tx) = self.sender() else {
            log::warn!("scm-worker is unavailable; operation {id} dropped");
            return id;
        };
        if tx.send(ScmRequest { id, repo, op }).is_err() {
            log::warn!("scm-worker is gone; operation {id} dropped");
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::testutil::TempRepo;
    use super::*;

    #[test]
    fn runs_operations_in_order_and_reports_each() {
        let Some(repo) = TempRepo::new("worker-fifo") else {
            return;
        };
        repo.write("a.txt", "a\n");
        repo.write("b.txt", "b\n");
        let (tx, rx) = mpsc::channel();
        let worker = ScmWorker::spawn_with(move |id, repo, result| {
            let _ = tx.send((id, repo, result));
        });
        let root = repo.path().to_path_buf();
        let first = worker.submit(root.clone(), ScmOp::StageAll);
        let second = worker.submit(root.clone(), ScmOp::Unstage(vec![PathBuf::from("b.txt")]));
        let third = worker.submit(root.join("missing"), ScmOp::StageAll);

        let wait = || rx.recv_timeout(Duration::from_secs(30)).expect("ScmDone");
        let (id, done_repo, result) = wait();
        assert_eq!((id, &done_repo, result), (first, &root, Ok(ScmReply::Done)));
        let (id, _, result) = wait();
        assert_eq!((id, result), (second, Ok(ScmReply::Done)));
        let (id, _, result) = wait();
        assert_eq!(id, third);
        assert!(matches!(result, Err(ScmError::Git { .. })), "{result:?}");

        assert_eq!(repo.staged(), ["a.txt"]);
    }
}
