//! Source control (SPEC 17): running git ([`exec`]), the Git Output log
//! ([`output`]) and the `scm-worker` thread that runs write operations
//! ([`ops`]) one at a time, in arrival order.
//!
//! Reads stay on `git-worker` with their debounce; writes are serial here
//! because two at once would collide on `index.lock`. When an operation ends
//! the UI gets `UserEvent::ScmDone` and forces a `git-worker` refresh.

pub mod exec;
pub mod ops;
pub mod output;
#[cfg(test)]
pub mod testutil;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;

use winit::event_loop::EventLoopProxy;

use self::ops::{ScmError, ScmOp, ScmRequest};
use crate::event::UserEvent;

/// Handle to the `scm-worker` thread.
pub struct ScmWorker {
    tx: mpsc::Sender<ScmRequest>,
    next_id: AtomicU64,
}

impl ScmWorker {
    /// Spawns `scm-worker`; results arrive as `UserEvent::ScmDone`.
    pub fn spawn(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self::spawn_with(move |id, repo, result| {
            let _ = proxy.send_event(UserEvent::ScmDone { id, repo, result });
        })
    }

    fn spawn_with<E>(mut emit: E) -> Self
    where
        E: FnMut(u64, PathBuf, Result<(), ScmError>) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<ScmRequest>();
        let spawned = thread::Builder::new()
            .name("scm-worker".into())
            .spawn(move || {
                // FIFO: one operation at a time, in arrival order.
                while let Ok(req) = rx.recv() {
                    let result = ops::run(&req.repo, &req.op);
                    emit(req.id, req.repo, result);
                }
            });
        if let Err(err) = spawned {
            log::warn!("scm-worker thread failed to start: {err}");
        }
        Self {
            tx,
            next_id: AtomicU64::new(1),
        }
    }

    /// Queues `op` on the repo at `repo` (its root); returns the id that
    /// `ScmDone` carries.
    #[allow(dead_code)] // called from the Source Control panel (SPEC 17, step 5)
    pub fn submit(&self, repo: PathBuf, op: ScmOp) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        if self.tx.send(ScmRequest { id, repo, op }).is_err() {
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
        assert_eq!((id, &done_repo, result), (first, &root, Ok(())));
        let (id, _, result) = wait();
        assert_eq!((id, result), (second, Ok(())));
        let (id, _, result) = wait();
        assert_eq!(id, third);
        assert!(matches!(result, Err(ScmError::Git { .. })), "{result:?}");

        assert_eq!(repo.staged(), ["a.txt"]);
    }
}
