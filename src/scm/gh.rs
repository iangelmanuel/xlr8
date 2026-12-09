//! Repositories (SPEC 17): `git init`, `git clone`, and publishing to
//! GitHub through the GitHub CLI (`gh repo create`). xlr8 keeps no GitHub
//! token: `gh` has the user's session, and the visibility chosen is the
//! permission given.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::exec::GitCmd;
use super::ops::{LOCAL_TIMEOUT, NETWORK_TIMEOUT, ScmError, run_cmd};
use super::output::RunEnd;

/// `gh repo create <name> --private|--public [--description <d>]
/// --source=. --remote=origin --push`.
pub fn repo_create_args(name: &str, description: Option<&str>, private: bool) -> Vec<String> {
    let mut args = vec![
        "repo".to_owned(),
        "create".to_owned(),
        name.to_owned(),
        if private { "--private" } else { "--public" }.to_owned(),
    ];
    if let Some(d) = description.map(str::trim).filter(|d| !d.is_empty()) {
        args.push("--description".to_owned());
        args.push(d.to_owned());
    }
    args.extend(
        ["--source=.", "--remote=origin", "--push"]
            .iter()
            .map(|s| (*s).to_owned()),
    );
    args
}

/// The folder a clone of `url` goes to by default: the last path part
/// without `.git` (`https://host/o/name.git`, `git@host:o/name`, a local
/// path).
pub fn clone_folder_name(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches(['/', '\\']);
    let last = trimmed.rsplit(['/', '\\', ':']).next().unwrap_or(trimmed);
    let name = last.strip_suffix(".git").unwrap_or(last);
    if name.is_empty() {
        "repository".to_owned()
    } else {
        name.to_owned()
    }
}

/// `git init` in `dir`.
pub fn init(dir: &Path) -> Result<(), ScmError> {
    run_cmd(&GitCmd::new(dir).arg("init").timeout(LOCAL_TIMEOUT))
}

/// `git clone <url> <dest>/<name>`; answers the new folder.
pub fn clone(url: &str, dest: &Path, cancel: &Arc<AtomicBool>) -> Result<PathBuf, ScmError> {
    let target = dest.join(clone_folder_name(url));
    if target.exists() {
        return Err(ScmError::Git {
            code: -1,
            stderr: format!("{} already exists", target.display()),
        });
    }
    let cmd = GitCmd::new(dest)
        .args(["clone", "--progress", url])
        .arg(&target)
        .timeout(NETWORK_TIMEOUT)
        .cancel(Arc::clone(cancel));
    let command = cmd.arg_strings();
    match run_cmd(&cmd) {
        Ok(()) => Ok(target),
        Err(ScmError::Git { stderr, .. }) if super::remote::is_auth_failure(&stderr) => {
            Err(ScmError::AuthRequired { command })
        }
        Err(err) => Err(err),
    }
}

/// Publishes the repo at `repo` with `gh repo create` (see
/// [`repo_create_args`]). `GhMissing` without `gh`, `GhSignedOut` when
/// `gh auth status` fails.
pub fn publish(
    repo: &Path,
    name: &str,
    description: Option<&str>,
    private: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<(), ScmError> {
    let gh = |args: &[&str]| {
        GitCmd::new(repo)
            .program("gh")
            .args(args)
            .read_only()
            .timeout(LOCAL_TIMEOUT)
            .run()
    };
    if matches!(gh(&["--version"]).end, RunEnd::SpawnFailed(_)) {
        return Err(ScmError::GhMissing);
    }
    if !gh(&["auth", "status"]).success() {
        return Err(ScmError::GhSignedOut);
    }
    let cmd = GitCmd::new(repo)
        .program("gh")
        .args(repo_create_args(name, description, private))
        .timeout(NETWORK_TIMEOUT)
        .cancel(Arc::clone(cancel));
    run_cmd(&cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scm::testutil::TempRepo;

    #[test]
    fn gh_arguments() {
        assert_eq!(
            repo_create_args("me/app", None, true),
            [
                "repo",
                "create",
                "me/app",
                "--private",
                "--source=.",
                "--remote=origin",
                "--push"
            ]
        );
        let public = repo_create_args("app", Some(" A tool "), false);
        assert_eq!(&public[3..6], ["--public", "--description", "A tool"]);
        assert!(!repo_create_args("x", Some("  "), true).contains(&"--description".to_owned()));
    }

    #[test]
    fn clone_folder_names() {
        assert_eq!(clone_folder_name("https://github.com/o/xlr8.git"), "xlr8");
        assert_eq!(clone_folder_name("git@github.com:o/tool"), "tool");
        assert_eq!(clone_folder_name("C:\\repos\\bare.git\\"), "bare");
        assert_eq!(clone_folder_name("/srv/git/proj.git/"), "proj");
        assert_eq!(clone_folder_name(""), "repository");
    }

    #[test]
    fn init_and_clone_a_local_bare() {
        let Some(src) = TempRepo::new("gh-clone-src") else {
            return;
        };
        src.write("a.txt", "a\n");
        src.commit_all("base");
        let bare = src.path().with_extension("origin.git");
        let _ = std::fs::remove_dir_all(&bare);
        src.git(&["clone", "-q", "--bare", ".", &bare.to_string_lossy()]);

        let dest = src.path().with_extension("clones");
        let _ = std::fs::remove_dir_all(&dest);
        std::fs::create_dir_all(&dest).expect("dest");
        let cancel = Arc::new(AtomicBool::new(false));
        let cloned = clone(&bare.to_string_lossy(), &dest, &cancel).expect("clone");
        assert_eq!(
            cloned,
            dest.join(clone_folder_name(&bare.to_string_lossy()))
        );
        assert!(cloned.join("a.txt").is_file());
        assert!(
            clone(&bare.to_string_lossy(), &dest, &cancel).is_err(),
            "exists"
        );

        let fresh = dest.join("fresh");
        std::fs::create_dir_all(&fresh).expect("fresh");
        init(&fresh).expect("init");
        assert!(fresh.join(".git").is_dir());

        let _ = std::fs::remove_dir_all(&dest);
        let _ = std::fs::remove_dir_all(&bare);
    }
}
