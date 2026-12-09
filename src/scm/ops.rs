//! Write operations of the Source Control panel (SPEC 17), run one at a time
//! on `scm-worker` with the git CLI (hooks, signing and credential helpers
//! behave as in the user's terminal).

use std::fmt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use super::exec::{GitCmd, GitOutput};
use super::output::RunEnd;

/// Time limit of a local operation.
pub const LOCAL_TIMEOUT: Duration = Duration::from_secs(30);

/// Wait before the one retry when another git holds `index.lock`.
pub const INDEX_LOCK_RETRY: Duration = Duration::from_millis(500);

/// A write operation on a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // built by the Source Control panel (SPEC 17, step 5)
pub enum ScmOp {
    /// Paths relative to the repo root.
    Stage(Vec<PathBuf>),
    Unstage(Vec<PathBuf>),
    StageAll,
    UnstageAll,
}

/// What `scm-worker` runs: `op` on the repo at `repo` (its root).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScmRequest {
    pub id: u64,
    pub repo: PathBuf,
    pub op: ScmOp,
}

/// Why an operation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScmError {
    /// git exited with `code`; `stderr` is already redacted.
    Git {
        code: i32,
        stderr: String,
    },
    Timeout,
    Cancelled,
}

impl fmt::Display for ScmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Git { stderr, .. } => {
                // The last meaningful line is the one git means for people.
                let line = stderr
                    .lines()
                    .map(str::trim)
                    .rfind(|l| !l.is_empty())
                    .unwrap_or("git failed");
                f.write_str(line)
            }
            Self::Timeout => f.write_str("git took too long and was stopped"),
            Self::Cancelled => f.write_str("Cancelled"),
        }
    }
}

/// Message of a lock that is still held after the retry.
pub const LOCKED_MESSAGE: &str = "Another git process is running in this repository (index.lock exists). Try again when it ends.";

/// Runs `op` in `repo`.
pub fn run(repo: &Path, op: &ScmOp) -> Result<(), ScmError> {
    match op {
        ScmOp::Stage(paths) => git_paths(repo, &["add", "-A"], paths),
        ScmOp::Unstage(paths) => {
            if has_head(repo) {
                git_paths(repo, &["restore", "--staged"], paths)
            } else {
                // Unborn branch: nothing to restore from; drop the entries.
                git_paths(repo, &["rm", "--cached", "-r", "-q"], paths)
            }
        }
        ScmOp::StageAll => git(repo, &["add", "-A"]),
        ScmOp::UnstageAll => {
            if has_head(repo) {
                git(repo, &["reset", "-q"])
            } else {
                git(
                    repo,
                    &["rm", "--cached", "-r", "-q", "--ignore-unmatch", "."],
                )
            }
        }
    }
}

/// `true` when `HEAD` points at a commit (not an unborn branch).
fn has_head(repo: &Path) -> bool {
    GitCmd::new(repo)
        .args(["rev-parse", "--verify", "-q", "HEAD"])
        .read_only()
        .timeout(LOCAL_TIMEOUT)
        .run()
        .success()
}

fn git(repo: &Path, args: &[&str]) -> Result<(), ScmError> {
    run_cmd(&GitCmd::new(repo).args(args).timeout(LOCAL_TIMEOUT))
}

/// `git <args> --pathspec-from-file=-` with the paths NUL-separated on stdin:
/// no command line length limit, and literal paths (no globbing).
fn git_paths(repo: &Path, args: &[&str], paths: &[PathBuf]) -> Result<(), ScmError> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut list = Vec::new();
    for path in paths {
        list.extend_from_slice(path_bytes(path).as_bytes());
        list.push(0);
    }
    let cmd = GitCmd::new(repo)
        .arg("--literal-pathspecs")
        .args(args)
        .args(["--pathspec-from-file=-", "--pathspec-file-nul"])
        .stdin(list)
        .timeout(LOCAL_TIMEOUT);
    run_cmd(&cmd)
}

/// A repo-relative path with `/` separators, as git expects.
fn path_bytes(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

/// Runs `cmd`, retrying once after [`INDEX_LOCK_RETRY`] when another git
/// holds `index.lock`.
fn run_cmd(cmd: &GitCmd) -> Result<(), ScmError> {
    let out = cmd.clone().run();
    if is_index_locked(&out) {
        thread::sleep(INDEX_LOCK_RETRY);
        let retry = cmd.clone().run();
        if is_index_locked(&retry) {
            return Err(ScmError::Git {
                code: exit_code(&retry.end),
                stderr: LOCKED_MESSAGE.to_owned(),
            });
        }
        return result_of(retry);
    }
    result_of(out)
}

fn is_index_locked(out: &GitOutput) -> bool {
    !out.success() && out.stderr.contains("index.lock")
}

fn exit_code(end: &RunEnd) -> i32 {
    match end {
        RunEnd::Exited(code) => *code,
        _ => -1,
    }
}

fn result_of(out: GitOutput) -> Result<(), ScmError> {
    match out.end {
        RunEnd::Exited(0) => Ok(()),
        RunEnd::Exited(code) => Err(ScmError::Git {
            code,
            stderr: out.stderr,
        }),
        RunEnd::SpawnFailed(err) => Err(ScmError::Git {
            code: -1,
            stderr: format!("cannot run git: {err}"),
        }),
        RunEnd::TimedOut => Err(ScmError::Timeout),
        RunEnd::Cancelled => Err(ScmError::Cancelled),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scm::testutil::TempRepo;

    #[test]
    fn stage_and_unstage_selected_paths() {
        let Some(repo) = TempRepo::new("ops-stage") else {
            return;
        };
        repo.write("a.txt", "a\n");
        repo.write("b.txt", "b\n");
        repo.write("dir/c d.txt", "c\n");
        repo.commit_all("base");
        repo.write("a.txt", "a2\n");
        repo.write("b.txt", "b2\n");
        repo.write("dir/c d.txt", "c2\n");

        let paths = vec![PathBuf::from("a.txt"), PathBuf::from("dir").join("c d.txt")];
        run(repo.path(), &ScmOp::Stage(paths)).expect("stage");
        assert_eq!(repo.staged(), ["a.txt", "dir/c d.txt"]);

        run(repo.path(), &ScmOp::Unstage(vec![PathBuf::from("a.txt")])).expect("unstage");
        assert_eq!(repo.staged(), ["dir/c d.txt"]);
    }

    #[test]
    fn stage_all_includes_deletions_and_untracked() {
        let Some(repo) = TempRepo::new("ops-stage-all") else {
            return;
        };
        repo.write("a.txt", "a\n");
        repo.write("gone.txt", "x\n");
        repo.commit_all("base");
        repo.write("a.txt", "changed\n");
        repo.remove("gone.txt");
        repo.write("new.txt", "n\n");

        run(repo.path(), &ScmOp::StageAll).expect("stage all");
        assert_eq!(repo.staged(), ["a.txt", "gone.txt", "new.txt"]);
        run(repo.path(), &ScmOp::UnstageAll).expect("unstage all");
        assert!(repo.staged().is_empty());
    }

    #[test]
    fn unstage_works_before_the_first_commit() {
        let Some(repo) = TempRepo::new("ops-unborn") else {
            return;
        };
        repo.write("a.txt", "a\n");
        repo.write("b.txt", "b\n");
        run(repo.path(), &ScmOp::StageAll).expect("stage all");
        assert_eq!(repo.staged(), ["a.txt", "b.txt"]);
        run(repo.path(), &ScmOp::Unstage(vec![PathBuf::from("a.txt")])).expect("unstage");
        assert_eq!(repo.staged(), ["b.txt"]);
        run(repo.path(), &ScmOp::UnstageAll).expect("unstage all");
        assert!(repo.staged().is_empty());
        // The files stay in the working tree.
        assert!(repo.path().join("a.txt").is_file());
    }

    #[test]
    fn glob_characters_are_literal() {
        let Some(repo) = TempRepo::new("ops-literal") else {
            return;
        };
        repo.write("x.txt", "x\n");
        repo.write("y.txt", "y\n");
        // `*.txt` is not a file name on Windows; `[x].txt` is valid everywhere.
        repo.write("[x].txt", "z\n");
        run(repo.path(), &ScmOp::Stage(vec![PathBuf::from("[x].txt")])).expect("stage");
        assert_eq!(repo.staged(), ["[x].txt"]);
    }

    #[test]
    fn index_lock_is_retried_once() {
        let Some(repo) = TempRepo::new("ops-lock") else {
            return;
        };
        repo.write("a.txt", "a\n");
        let lock = repo.path().join(".git").join("index.lock");

        // Released before the retry: the operation succeeds.
        std::fs::write(&lock, "").expect("lock");
        let releaser = {
            let lock = lock.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(150));
                let _ = std::fs::remove_file(lock);
            })
        };
        run(repo.path(), &ScmOp::StageAll).expect("stage after retry");
        let _ = releaser.join();
        assert_eq!(repo.staged(), ["a.txt"]);

        // Still held: a clear error.
        std::fs::write(&lock, "").expect("lock");
        let err = run(repo.path(), &ScmOp::UnstageAll).expect_err("locked");
        assert_eq!(
            err,
            ScmError::Git {
                code: 128,
                stderr: LOCKED_MESSAGE.to_owned()
            }
        );
        let _ = std::fs::remove_file(&lock);
    }

    #[test]
    fn errors_show_the_last_stderr_line() {
        let err = ScmError::Git {
            code: 1,
            stderr: "hint: one\nfatal: the real reason\n\n".to_owned(),
        };
        assert_eq!(err.to_string(), "fatal: the real reason");
    }
}
