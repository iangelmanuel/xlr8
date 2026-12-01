//! Background git status worker using the `git` CLI (`git status
//! --porcelain=v2 --branch` + `git diff --numstat HEAD`), with per-`cwd`
//! caching, deduplication, 150 ms debounce, and a 2 s per-command timeout.
//! The same thread also lists branches for completion (SPEC 09:
//! `git for-each-ref`) per repo root.

use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use winit::event_loop::EventLoopProxy;

use crate::event::UserEvent;

/// Debounce window after a trigger before spawning `git`.
const DEBOUNCE: Duration = Duration::from_millis(150);

/// Maximum time a single `git` subprocess is allowed to run before being killed.
const CMD_TIMEOUT: Duration = Duration::from_secs(2);

/// Poll interval while waiting for a `git` subprocess with a timeout.
const POLL_STEP: Duration = Duration::from_millis(10);

/// Windows process creation flag that suppresses console window flashes.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Repository status snapshot shown in the status bar and sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitStatus {
    /// Current branch name, or `"@<short-oid>"` in detached HEAD.
    pub branch: String,
    pub detached: bool,
    /// Commits ahead of upstream.
    pub ahead: u32,
    /// Commits behind upstream.
    pub behind: u32,
    /// `true` when there are staged, unstaged or untracked changes.
    pub dirty: bool,
    /// Lines added in the working tree + index vs HEAD.
    pub added: u32,
    /// Lines deleted in the working tree + index vs HEAD.
    pub deleted: u32,
}

struct GitRequest {
    generation: u64,
    cwd: PathBuf,
    force_refresh: bool,
}

/// Handle to the background `git-worker` thread.
/// Message to the `git-worker` thread.
enum Msg {
    Status(GitRequest),
    /// Local and remote branches of the repo at this root.
    Refs(PathBuf),
}

pub struct GitWorker {
    tx: mpsc::Sender<Msg>,
    latest_gen: Arc<AtomicU64>,
}

impl GitWorker {
    /// Spawns the `git-worker` thread that delivers results via `proxy`.
    pub fn spawn(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self::spawn_with_refs(DEBOUNCE, query_git_status, query_git_refs, move |ev| {
            let _ = proxy.send_event(ev);
        })
    }

    #[cfg(test)]
    fn spawn_with<Q, E>(debounce: Duration, query: Q, emit: E) -> Self
    where
        Q: FnMut(&Path) -> Option<GitStatus> + Send + 'static,
        E: FnMut(UserEvent) + Send + 'static,
    {
        Self::spawn_with_refs(debounce, query, |_: &Path| None, emit)
    }

    fn spawn_with_refs<Q, R, E>(debounce: Duration, query: Q, refs: R, emit: E) -> Self
    where
        Q: FnMut(&Path) -> Option<GitStatus> + Send + 'static,
        R: FnMut(&Path) -> Option<Vec<String>> + Send + 'static,
        E: FnMut(UserEvent) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<Msg>();
        let latest_gen = Arc::new(AtomicU64::new(0));

        let spawned = thread::Builder::new()
            .name("git-worker".into())
            .spawn(move || worker_loop(rx, debounce, query, refs, emit));
        if let Err(err) = spawned {
            log::warn!("git-worker thread failed to start: {err}");
        }

        Self { tx, latest_gen }
    }

    /// Schedules a git status lookup for `cwd`.
    ///
    /// When `force_refresh` is `false` and `cwd` is already cached, the cached
    /// snapshot is delivered immediately without spawning `git`. When
    /// `force_refresh` is `true` (or on cache miss), requests for the same
    /// `cwd` within the debounce window are deduplicated into a single query.
    pub fn request(&self, cwd: PathBuf, force_refresh: bool) -> u64 {
        let generation = self.latest_gen.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = self.tx.send(Msg::Status(GitRequest {
            generation,
            cwd,
            force_refresh,
        }));
        generation
    }

    /// Lists the branches of the repo at `root`; answers with
    /// `UserEvent::GitRefsUpdated`.
    pub fn request_refs(&self, root: PathBuf) {
        let _ = self.tx.send(Msg::Refs(root));
    }

    /// Schedules a forced refresh for each unique `cwd` in `cwds`.
    pub fn request_many(&self, cwds: impl IntoIterator<Item = PathBuf>) {
        let mut seen = Vec::<PathBuf>::new();
        for cwd in cwds {
            if !seen.contains(&cwd) {
                seen.push(cwd.clone());
                self.request(cwd, true);
            }
        }
    }
}

struct PendingEntry {
    generation: u64,
    force_refresh: bool,
}

/// Requests waiting to run: statuses deduplicated per `cwd` (in arrival
/// order), branch listings per root.
#[derive(Default)]
struct Queue {
    pending: HashMap<PathBuf, PendingEntry>,
    order: VecDeque<PathBuf>,
    refs: Vec<PathBuf>,
}

impl Queue {
    fn push(&mut self, msg: Msg) {
        match msg {
            Msg::Status(req) => match self.pending.get_mut(&req.cwd) {
                Some(entry) => {
                    entry.generation = entry.generation.max(req.generation);
                    entry.force_refresh |= req.force_refresh;
                }
                None => {
                    self.order.push_back(req.cwd.clone());
                    self.pending.insert(
                        req.cwd,
                        PendingEntry {
                            generation: req.generation,
                            force_refresh: req.force_refresh,
                        },
                    );
                }
            },
            Msg::Refs(root) => {
                if !self.refs.contains(&root) {
                    self.refs.push(root);
                }
            }
        }
    }
}

fn worker_loop<Q, R, E>(
    rx: mpsc::Receiver<Msg>,
    debounce: Duration,
    mut query: Q,
    mut query_refs: R,
    mut emit: E,
) where
    Q: FnMut(&Path) -> Option<GitStatus>,
    R: FnMut(&Path) -> Option<Vec<String>>,
    E: FnMut(UserEvent),
{
    let mut cache: HashMap<PathBuf, Option<GitStatus>> = HashMap::new();
    let mut queue = Queue::default();

    while let Ok(msg) = rx.recv() {
        match msg {
            Msg::Status(first) => {
                // Fast path: non-forced request that already hits the cache
                // emits immediately without waiting for the debounce window.
                if !first.force_refresh
                    && let Some(cached) = cache.get(&first.cwd)
                {
                    emit(UserEvent::GitStatusUpdated {
                        generation: first.generation,
                        cwd: first.cwd,
                        status: cached.clone(),
                    });
                    continue;
                }
                queue.push(Msg::Status(first));

                // Debounce: coalesce rapid triggers across tabs and
                // deduplicate by cwd.
                let deadline = Instant::now() + debounce;
                while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
                    match rx.recv_timeout(remaining) {
                        Ok(msg) => queue.push(msg),
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            }
            // Branch listings run right away (no debounce).
            refs @ Msg::Refs(_) => queue.push(refs),
        }

        // Statuses first (they drive the status bar), then branch listings;
        // repeat while messages keep arriving.
        loop {
            run_statuses(&rx, &mut queue, &mut cache, &mut query, &mut emit);
            for root in std::mem::take(&mut queue.refs) {
                let refs = query_refs(&root).unwrap_or_default();
                emit(UserEvent::GitRefsUpdated { root, refs });
            }
            while let Ok(msg) = rx.try_recv() {
                queue.push(msg);
            }
            if queue.order.is_empty() && queue.refs.is_empty() {
                break;
            }
        }
    }
}

/// Runs every queued status request (from the cache unless forced).
fn run_statuses<Q, E>(
    rx: &mpsc::Receiver<Msg>,
    queue: &mut Queue,
    cache: &mut HashMap<PathBuf, Option<GitStatus>>,
    query: &mut Q,
    emit: &mut E,
) where
    Q: FnMut(&Path) -> Option<GitStatus>,
    E: FnMut(UserEvent),
{
    while let Some(cwd) = queue.order.pop_front() {
        // Drain any newly arrived requests before running the next query so
        // repeated triggers for the same cwd collapse together.
        while let Ok(msg) = rx.try_recv() {
            queue.push(msg);
        }
        let Some(entry) = queue.pending.remove(&cwd) else {
            continue;
        };
        let status = if !entry.force_refresh
            && let Some(cached) = cache.get(&cwd)
        {
            cached.clone()
        } else {
            let fresh = query(&cwd);
            cache.insert(cwd.clone(), fresh.clone());
            fresh
        };
        emit(UserEvent::GitStatusUpdated {
            generation: entry.generation,
            cwd,
            status,
        });
    }
}

/// Local and remote branch names of the repo at `root`
/// (`git for-each-ref --format=%(refname:short) refs/heads refs/remotes`).
pub fn query_git_refs(root: &Path) -> Option<Vec<String>> {
    let out = run_git(
        root,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads",
            "refs/remotes",
        ],
        CMD_TIMEOUT,
    )?;
    Some(parse_refs(&out))
}

/// One ref per line, without duplicates; empty lines and a symbolic
/// `<remote>/HEAD` are dropped. (`refname:short` prints
/// `refs/remotes/origin/HEAD` as `origin`, which is kept: it still checks
/// out the remote's default branch.)
fn parse_refs(out: &str) -> Vec<String> {
    let mut refs: Vec<String> = Vec::new();
    for line in out.lines().map(str::trim) {
        if line.is_empty() || line.ends_with("/HEAD") || line == "HEAD" {
            continue;
        }
        if !refs.iter().any(|r| r == line) {
            refs.push(line.to_owned());
        }
    }
    refs
}

/// Queries git status and working-tree diff stats for `cwd`. Returns `None`
/// outside a repository, if `git` is not installed, or if the status command
/// times out.
pub fn query_git_status(cwd: &Path) -> Option<GitStatus> {
    let status_out = run_git(cwd, &["status", "--porcelain=v2", "--branch"], CMD_TIMEOUT)?;
    let parsed = parse_porcelain_v2(&status_out)?;

    let diff_args: &[&str] = if parsed.initial_commit {
        &["diff", "--cached", "--numstat"]
    } else {
        &["diff", "--numstat", "HEAD"]
    };
    let (added, deleted) = run_git(cwd, diff_args, CMD_TIMEOUT)
        .map(|out| parse_numstat(&out))
        .unwrap_or((0, 0));

    Some(GitStatus {
        branch: parsed.branch,
        detached: parsed.detached,
        ahead: parsed.ahead,
        behind: parsed.behind,
        dirty: parsed.dirty,
        added,
        deleted,
    })
}

fn run_git(cwd: &Path, args: &[&str], timeout: Duration) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(cwd)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            log::debug!("git {:?} spawn failed: {err}", args);
            return None;
        }
    };

    // Drain stdout on a helper thread so large diffs never block on a full pipe.
    let mut stdout = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    log::debug!("git {:?} timed out after {:?}", args, timeout);
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(POLL_STEP);
            }
            Err(err) => {
                log::debug!("git {:?} wait failed: {err}", args);
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };

    let bytes = reader.join().unwrap_or_default();
    let status = status?;
    if !status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedPorcelain {
    branch: String,
    detached: bool,
    initial_commit: bool,
    ahead: u32,
    behind: u32,
    dirty: bool,
}

fn parse_porcelain_v2(stdout: &str) -> Option<ParsedPorcelain> {
    let mut oid: Option<&str> = None;
    let mut head: Option<&str> = None;
    let mut initial_commit = false;
    let mut ahead = 0u32;
    let mut behind = 0u32;
    let mut dirty = false;

    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("# branch.oid ") {
            let val = rest.trim();
            if val == "(initial)" {
                initial_commit = true;
            } else {
                oid = Some(val);
            }
        } else if let Some(rest) = line.strip_prefix("# branch.head ") {
            head = Some(rest.trim());
        } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
            for token in rest.split_whitespace() {
                if let Some(n) = token.strip_prefix('+') {
                    ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = token.strip_prefix('-') {
                    behind = n.parse().unwrap_or(0);
                }
            }
        } else if !line.is_empty() && !line.starts_with("# ") {
            // `1 ` (ordinary), `2 ` (renamed/copied), `u ` (unmerged), `? ` (untracked).
            dirty = true;
        }
    }

    let head = head?;
    let (branch, detached) = if head == "(detached)" {
        let short = oid
            .map(|h| &h[..h.len().min(7)])
            .filter(|s| !s.is_empty())
            .unwrap_or("HEAD");
        (format!("@{short}"), true)
    } else {
        (head.to_owned(), false)
    };

    Some(ParsedPorcelain {
        branch,
        detached,
        initial_commit,
        ahead,
        behind,
        dirty,
    })
}

fn parse_numstat(stdout: &str) -> (u32, u32) {
    let mut added = 0u32;
    let mut deleted = 0u32;
    for line in stdout.lines() {
        let mut parts = line.split('\t');
        let (Some(a), Some(d)) = (parts.next(), parts.next()) else {
            continue;
        };
        // Binary files report `-\t-\t<path>` and are skipped.
        if let (Ok(a), Ok(d)) = (a.parse::<u32>(), d.parse::<u32>()) {
            added = added.saturating_add(a);
            deleted = deleted.saturating_add(d);
        }
    }
    (added, deleted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn worker_deduplicates_bursts_and_caches_per_cwd() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_q = Arc::clone(&calls);
        let (ev_tx, ev_rx) = mpsc::channel();
        let worker = GitWorker::spawn_with(
            Duration::from_millis(20),
            move |cwd| {
                let n = calls_q.fetch_add(1, Ordering::AcqRel) + 1;
                Some(GitStatus {
                    branch: format!("{}-{n}", cwd.display()),
                    detached: false,
                    ahead: 0,
                    behind: 0,
                    dirty: false,
                    added: 0,
                    deleted: 0,
                })
            },
            move |ev| {
                let _ = ev_tx.send(ev);
            },
        );

        let repo_a = PathBuf::from("/repo-a");
        let repo_b = PathBuf::from("/repo-b");

        // 10 requests for repo_a + 5 for repo_b in one burst -> 1 query each.
        for _ in 0..10 {
            worker.request(repo_a.clone(), true);
        }
        for _ in 0..5 {
            worker.request(repo_b.clone(), true);
        }

        let mut got = Vec::new();
        for _ in 0..2 {
            let ev = ev_rx
                .recv_timeout(Duration::from_secs(2))
                .expect("two updates");
            if let UserEvent::GitStatusUpdated { cwd, status, .. } = ev {
                got.push((cwd, status.unwrap().branch));
            }
        }
        assert_eq!(calls.load(Ordering::Acquire), 2);
        assert_eq!(got.len(), 2);

        // Non-forced request for cached repo_a returns immediately without running query.
        worker.request(repo_a.clone(), false);
        let ev = ev_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("cached update");
        assert!(matches!(ev, UserEvent::GitStatusUpdated { cwd, .. } if cwd == repo_a));
        assert_eq!(calls.load(Ordering::Acquire), 2);

        // Forced refresh re-runs query and updates cache.
        worker.request(repo_a.clone(), true);
        let ev = ev_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("forced update");
        assert!(matches!(ev, UserEvent::GitStatusUpdated { cwd, .. } if cwd == repo_a));
        assert_eq!(calls.load(Ordering::Acquire), 3);
    }

    #[test]
    fn parses_normal_branch_ahead_behind_and_dirty() {
        let sample = "\
# branch.oid 0123456789abcdef0123456789abcdef01234567
# branch.head main
# branch.upstream origin/main
# branch.ab +3 -2
1 .M N... 100644 100644 100644 aaaa bbbb src/main.rs
? untracked.txt
";
        let p = parse_porcelain_v2(sample).expect("parsed");
        assert_eq!(p.branch, "main");
        assert!(!p.detached);
        assert!(!p.initial_commit);
        assert_eq!(p.ahead, 3);
        assert_eq!(p.behind, 2);
        assert!(p.dirty);
    }

    #[test]
    fn parses_detached_head_and_initial_repo() {
        let detached = "\
# branch.oid abcdef1234567890
# branch.head (detached)
";
        let p = parse_porcelain_v2(detached).expect("parsed");
        assert_eq!(p.branch, "@abcdef1");
        assert!(p.detached);
        assert!(!p.dirty);

        let initial = "\
# branch.oid (initial)
# branch.head main
? README.md
";
        let p = parse_porcelain_v2(initial).expect("parsed");
        assert_eq!(p.branch, "main");
        assert!(p.initial_commit);
        assert!(p.dirty);
    }

    #[test]
    fn parses_numstat_skipping_binary_files() {
        let sample = "12\t4\tsrc/app.rs\n-\t-\tassets/logo.png\n3\t0\tREADME.md\n";
        assert_eq!(parse_numstat(sample), (15, 4));
    }

    #[test]
    fn live_git_repo_tracks_commits_edits_untracked_and_branches() {
        let git_ok = Command::new("git")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !git_ok {
            eprintln!("skipping live git test: git not in PATH");
            return;
        }

        let unique = format!(
            "xlr8-git-test-{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        );
        let root = std::env::temp_dir().join(unique);
        let repo = root.join("repo");
        let outside = root.join("outside");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(&outside).unwrap();

        let run = |args: &[&str]| {
            let st = Command::new("git")
                .args(args)
                .current_dir(&repo)
                .env("GIT_AUTHOR_NAME", "Test")
                .env("GIT_AUTHOR_EMAIL", "test@example.com")
                .env("GIT_COMMITTER_NAME", "Test")
                .env("GIT_COMMITTER_EMAIL", "test@example.com")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .unwrap();
            assert!(st.success(), "git {args:?} failed");
        };

        // Outside a repo → None.
        assert_eq!(query_git_status(&outside), None);

        // Fresh repo without commits.
        run(&["init", "-b", "main"]);
        std::fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
        let st = query_git_status(&repo).expect("initial repo status");
        assert_eq!(st.branch, "main");
        assert!(st.dirty);

        // Initial commit → clean.
        run(&["add", "a.txt"]);
        run(&["commit", "-m", "init"]);
        let st = query_git_status(&repo).expect("clean status");
        assert_eq!(st.branch, "main");
        assert!(!st.dirty);
        assert_eq!((st.added, st.deleted), (0, 0));

        // Modify file → dirty + (+2, -1).
        std::fs::write(repo.join("a.txt"), "one\nTWO\nthree\n").unwrap();
        let st = query_git_status(&repo).expect("modified status");
        assert!(st.dirty);
        assert_eq!((st.added, st.deleted), (2, 1));

        // Commit changes → clean again.
        run(&["add", "a.txt"]);
        run(&["commit", "-m", "edit"]);
        let st = query_git_status(&repo).expect("after commit");
        assert!(!st.dirty);
        assert_eq!((st.added, st.deleted), (0, 0));

        // Untracked file → dirty, diff 0/0.
        std::fs::write(repo.join("new.txt"), "hello\n").unwrap();
        let st = query_git_status(&repo).expect("untracked status");
        assert!(st.dirty);
        assert_eq!((st.added, st.deleted), (0, 0));

        // Branch switch.
        run(&["checkout", "-b", "feature/ui"]);
        let st = query_git_status(&repo).expect("branch switched");
        assert_eq!(st.branch, "feature/ui");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refs_parsing() {
        let out = "main\nfeature/x\norigin/HEAD\norigin\norigin/main\n\nmain\n";
        assert_eq!(
            parse_refs(out),
            ["main", "feature/x", "origin", "origin/main"]
        );
    }

    #[test]
    fn worker_lists_refs() {
        let (ev_tx, ev_rx) = mpsc::channel();
        let worker = GitWorker::spawn_with_refs(
            Duration::from_millis(5),
            |_| None,
            |root: &Path| Some(vec![format!("{}-main", root.display())]),
            move |ev| {
                let _ = ev_tx.send(ev);
            },
        );
        worker.request_refs(PathBuf::from("/r"));
        worker.request_refs(PathBuf::from("/r"));
        let ev = ev_rx.recv_timeout(Duration::from_secs(2)).expect("refs");
        match ev {
            UserEvent::GitRefsUpdated { root, refs } => {
                assert_eq!(root, PathBuf::from("/r"));
                assert_eq!(refs, [format!("{}-main", Path::new("/r").display())]);
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}
