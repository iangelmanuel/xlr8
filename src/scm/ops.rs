//! Write operations of the Source Control panel (SPEC 17), run one at a time
//! on `scm-worker` with the git CLI (hooks, signing and credential helpers
//! behave as in the user's terminal).

use std::collections::HashSet;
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
pub enum ScmOp {
    /// Paths relative to the repo root.
    Stage(Vec<PathBuf>),
    Unstage(Vec<PathBuf>),
    /// Reverts the working tree changes of these paths to the index;
    /// untracked ones are deleted for good.
    Discard(Vec<PathBuf>),
    StageAll,
    UnstageAll,
    /// Every working tree change reverted, every untracked file deleted.
    DiscardAll,
    /// «Add to .gitignore»: appends each path, anchored to the root.
    Ignore(Vec<PathBuf>),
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
        ScmOp::Ignore(paths) => append_gitignore(repo, paths),
        ScmOp::Discard(paths) => {
            if paths.is_empty() {
                Ok(())
            } else {
                discard(repo, Some(paths))
            }
        }
        ScmOp::DiscardAll => discard(repo, None),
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

/// Appends `paths` to the root `.gitignore` (one pattern per line, anchored
/// with `/`, special characters escaped), on its own line after the file's
/// last one; patterns already there are skipped.
fn append_gitignore(repo: &Path, paths: &[PathBuf]) -> Result<(), ScmError> {
    let file = repo.join(".gitignore");
    let io = |err: std::io::Error| ScmError::Git {
        code: -1,
        stderr: format!("cannot write .gitignore: {err}"),
    };
    let current = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(io(err)),
    };
    let existing: Vec<&str> = current.lines().map(str::trim_end).collect();
    let mut added = String::new();
    for path in paths {
        let pattern = ignore_pattern(&path_bytes(path));
        if !existing.contains(&pattern.as_str()) && !added.lines().any(|l| l == pattern) {
            added.push_str(&pattern);
            added.push('\n');
        }
    }
    if added.is_empty() {
        return Ok(());
    }
    let newline = if current.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut text = current;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push_str(newline);
    }
    text.push_str(&added.replace('\n', newline));
    std::fs::write(&file, text).map_err(io)
}

/// A `.gitignore` line matching exactly `rel` from the repo root.
fn ignore_pattern(rel: &str) -> String {
    let mut out = String::from("/");
    for c in rel.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '\\' | '!' | '#') {
            out.push('\\');
        }
        out.push(c);
    }
    // Trailing spaces are ignored by git unless escaped.
    let trimmed = out.trim_end_matches(' ').len();
    let spaces = out.len() - trimmed;
    out.truncate(trimmed);
    for _ in 0..spaces {
        out.push_str("\\ ");
    }
    out
}

/// Discards the working tree changes of `paths` (all when `None`):
/// tracked files go back to their index version (`git restore
/// --worktree`), untracked ones are deleted with their emptied folders.
/// Conflicted files are left for the merge flow.
fn discard(repo: &Path, paths: Option<&[PathBuf]>) -> Result<(), ScmError> {
    let unmerged: Vec<PathBuf> = ls_files(repo, &["--unmerged"], paths)?;
    let changed: Vec<PathBuf> = ls_files(repo, &["--modified", "--deleted"], paths)?
        .into_iter()
        .filter(|p| !unmerged.contains(p))
        .fold(Vec::new(), |mut acc, p| {
            if !acc.contains(&p) {
                acc.push(p);
            }
            acc
        });
    let untracked = ls_files(repo, &["--others", "--exclude-standard"], paths)?;
    if !changed.is_empty() {
        git_paths(repo, &["restore", "--worktree"], &changed)?;
    }
    for rel in untracked {
        let path = repo.join(&rel);
        if path.is_dir() {
            // A nested repository: never deleted from here.
            continue;
        }
        std::fs::remove_file(&path).map_err(|err| ScmError::Git {
            code: -1,
            stderr: format!("cannot delete {}: {err}", rel.display()),
        })?;
        // Folders left empty go too, up to the repo root.
        let mut dir = path.parent();
        while let Some(d) = dir {
            if d == repo || std::fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
    }
    Ok(())
}

/// `git ls-files -z <flags>` of the whole repo, kept to `paths` (all when
/// `None`; `ls-files` takes no pathspec file): repo-relative paths, each
/// once. `--unmerged` lines (`mode oid stage<TAB>path`) give their path.
fn ls_files(
    repo: &Path,
    flags: &[&str],
    paths: Option<&[PathBuf]>,
) -> Result<Vec<PathBuf>, ScmError> {
    let out = GitCmd::new(repo)
        .args(["-c", "core.quotepath=false", "ls-files", "-z"])
        .args(flags)
        .read_only()
        .timeout(LOCAL_TIMEOUT)
        .run();
    if !out.success() {
        return result_of(out).map(|()| Vec::new());
    }
    let wanted: Option<HashSet<String>> =
        paths.map(|paths| paths.iter().map(|p| path_bytes(p)).collect());
    let mut seen: HashSet<String> = HashSet::new();
    let mut found: Vec<PathBuf> = Vec::new();
    for entry in out.stdout.split(|&b| b == 0).filter(|e| !e.is_empty()) {
        let text = String::from_utf8_lossy(entry);
        let rel = match text.split_once('\t') {
            Some((_, path)) if flags.contains(&"--unmerged") => path,
            _ => text.as_ref(),
        };
        let rel = rel.trim_end_matches('/');
        if wanted.as_ref().is_some_and(|w| !w.contains(rel)) || !seen.insert(rel.to_owned()) {
            continue;
        }
        found.push(PathBuf::from(rel));
    }
    Ok(found)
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
    fn discard_reverts_selected_files_and_deletes_untracked() {
        let Some(repo) = TempRepo::new("ops-discard") else {
            return;
        };
        repo.write("a.txt", "a\n");
        repo.write("b.txt", "b\n");
        repo.write("gone.txt", "g\n");
        repo.commit_all("base");
        repo.write("a.txt", "a changed\n");
        repo.write("b.txt", "b changed\n");
        repo.remove("gone.txt");
        repo.write("new/dir/u.txt", "untracked\n");
        // A staged change survives a discard of the working tree.
        repo.write("s.txt", "staged\n");
        repo.git(&["add", "s.txt"]);
        repo.write("s.txt", "staged then edited\n");

        let paths = vec![
            PathBuf::from("a.txt"),
            PathBuf::from("gone.txt"),
            PathBuf::from("new/dir/u.txt"),
            PathBuf::from("s.txt"),
        ];
        run(repo.path(), &ScmOp::Discard(paths)).expect("discard");
        let read = |rel: &str| std::fs::read_to_string(repo.path().join(rel)).ok();
        assert_eq!(read("a.txt").as_deref(), Some("a\n"));
        assert_eq!(read("b.txt").as_deref(), Some("b changed\n"));
        assert_eq!(read("gone.txt").as_deref(), Some("g\n"));
        assert_eq!(read("s.txt").as_deref(), Some("staged\n"));
        assert!(!repo.path().join("new").exists(), "emptied folders go too");
        assert_eq!(repo.staged(), ["s.txt"]);
    }

    #[test]
    fn discard_all_cleans_the_working_tree_but_keeps_ignored_and_staged() {
        let Some(repo) = TempRepo::new("ops-discard-all") else {
            return;
        };
        repo.write(".gitignore", "*.log\n");
        repo.write("a.txt", "a\n");
        repo.commit_all("base");
        repo.write("a.txt", "changed\n");
        repo.write("u.txt", "untracked\n");
        repo.write("keep.log", "ignored\n");
        repo.write("st.txt", "staged\n");
        repo.git(&["add", "st.txt"]);

        run(repo.path(), &ScmOp::DiscardAll).expect("discard all");
        let status = repo.git(&["status", "--porcelain", "--untracked-files=all"]);
        assert_eq!(status, "A  st.txt\n");
        assert!(repo.path().join("keep.log").is_file());
    }

    #[test]
    fn discard_works_before_the_first_commit() {
        let Some(repo) = TempRepo::new("ops-discard-unborn") else {
            return;
        };
        repo.write("a.txt", "a\n");
        repo.git(&["add", "a.txt"]);
        repo.write("a.txt", "edited\n");
        repo.write("u.txt", "u\n");
        run(repo.path(), &ScmOp::DiscardAll).expect("discard all");
        let a = std::fs::read_to_string(repo.path().join("a.txt")).expect("read");
        assert_eq!(a, "a\n");
        assert!(!repo.path().join("u.txt").exists());
    }

    #[test]
    fn ignore_appends_anchored_patterns_once() {
        let Some(repo) = TempRepo::new("ops-ignore") else {
            return;
        };
        repo.write(".gitignore", "target/");
        repo.write("logs/a.log", "x\n");
        repo.write("[x] #1.txt", "y\n");
        let paths = vec![PathBuf::from("logs/a.log"), PathBuf::from("[x] #1.txt")];
        run(repo.path(), &ScmOp::Ignore(paths.clone())).expect("ignore");
        run(repo.path(), &ScmOp::Ignore(paths)).expect("ignore again");
        let text = std::fs::read_to_string(repo.path().join(".gitignore")).expect("read");
        assert_eq!(text, "target/\n/logs/a.log\n/\\[x\\] \\#1.txt\n");
        // git agrees: both files are ignored now.
        let status = repo.git(&["status", "--porcelain", "--untracked-files=all"]);
        assert!(
            !status.contains("a.log") && !status.contains("#1"),
            "{status}"
        );
    }

    #[test]
    fn ignore_patterns_escape_trailing_spaces() {
        assert_eq!(ignore_pattern("a b "), "/a b\\ ");
        assert_eq!(ignore_pattern("!x"), "/\\!x");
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
