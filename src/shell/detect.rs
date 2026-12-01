//! Shell detection per OS, with only `PATH` lookups and `stat` (no
//! processes): cheap enough for the startup path. WSL distributions need
//! `wsl.exe` and are detected separately, off the startup path.
//!
//! The system is reached through [`System`] so the detection is a pure
//! function of the environment and the file system in tests.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::profiles::Profile;

/// What detection reads from the system.
pub trait System {
    fn var(&self, key: &str) -> Option<OsString>;
    fn is_file(&self, path: &Path) -> bool;
    fn is_dir(&self, path: &Path) -> bool;
    /// Only Unix detection reads files (`/etc/shells`).
    #[cfg_attr(windows, allow(dead_code))]
    fn read_to_string(&self, path: &Path) -> Option<String>;
    /// The user's home directory.
    fn home(&self) -> Option<PathBuf>;
}

/// The running system.
pub struct RealSystem;

impl System for RealSystem {
    fn var(&self, key: &str) -> Option<OsString> {
        std::env::var_os(key)
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn read_to_string(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    /// `USERPROFILE` on Windows and `HOME` elsewhere; `dirs::home_dir()`
    /// only when they are missing (on Windows it loads shell32, ~4 ms).
    fn home(&self) -> Option<PathBuf> {
        let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        self.var(key)
            .filter(|home| !home.is_empty())
            .map(PathBuf::from)
            .or_else(dirs::home_dir)
    }
}

/// Non-empty value of `key`.
fn var(sys: &dyn System, key: &str) -> Option<OsString> {
    sys.var(key).filter(|value| !value.is_empty())
}

/// The first `PATH` directory that contains the file `name`.
pub fn find_in_path(sys: &dyn System, name: &str) -> Option<PathBuf> {
    let path = var(sys, "PATH")?;
    std::env::split_paths(&path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| dir.join(name))
        .find(|candidate| sys.is_file(candidate))
}

/// Profiles found on this OS, in display order, without WSL.
pub fn detect(sys: &dyn System) -> Vec<Profile> {
    #[cfg(windows)]
    {
        detect_windows(sys)
    }
    #[cfg(not(windows))]
    {
        detect_unix(sys)
    }
}

/// `PowerShell`, `Windows PowerShell`, `Command Prompt` and `Git Bash`.
#[cfg(windows)]
fn detect_windows(sys: &dyn System) -> Vec<Profile> {
    let program_files = var(sys, "ProgramFiles").map(PathBuf::from);
    let system32 = var(sys, "SystemRoot")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("System32");
    let existing = |path: PathBuf| sys.is_file(&path).then_some(path);

    let mut profiles = Vec::new();
    let pwsh = find_in_path(sys, "pwsh.exe").or_else(|| {
        program_files
            .as_ref()
            .and_then(|dir| existing(dir.join(r"PowerShell\7\pwsh.exe")))
    });
    if let Some(pwsh) = pwsh {
        profiles.push(Profile::detected(windows_names::POWERSHELL, pwsh));
    }
    if let Some(powershell) = existing(system32.join(r"WindowsPowerShell\v1.0\powershell.exe")) {
        profiles.push(Profile::detected(
            windows_names::WINDOWS_POWERSHELL,
            powershell,
        ));
    }
    if let Some(cmd) = existing(system32.join("cmd.exe")) {
        profiles.push(Profile::detected(windows_names::COMMAND_PROMPT, cmd));
    }
    let git_bash = program_files
        .as_ref()
        .and_then(|dir| existing(dir.join(r"Git\bin\bash.exe")))
        .or_else(|| git_bash_near_git(sys));
    if let Some(bash) = git_bash {
        profiles.push(Profile::detected(windows_names::GIT_BASH, bash));
    }
    profiles
}

/// `bin\bash.exe` of the Git installation whose `git.exe` is in `PATH`
/// (`<root>\cmd\git.exe`, `<root>\bin\git.exe` or
/// `<root>\mingw64\bin\git.exe`).
#[cfg(windows)]
fn git_bash_near_git(sys: &dyn System) -> Option<PathBuf> {
    let git = find_in_path(sys, "git.exe")?;
    git.ancestors()
        .skip(1)
        .take(3)
        .map(|dir| dir.join(r"bin\bash.exe"))
        .find(|bash| sys.is_file(bash))
}

/// Names of the detected Windows profiles.
#[cfg(windows)]
pub mod windows_names {
    pub const POWERSHELL: &str = "PowerShell";
    pub const WINDOWS_POWERSHELL: &str = "Windows PowerShell";
    pub const COMMAND_PROMPT: &str = "Command Prompt";
    pub const GIT_BASH: &str = "Git Bash";
}

/// Shells detected on Unix, by executable name.
#[cfg(not(windows))]
const UNIX_SHELLS: [&str; 4] = ["bash", "zsh", "fish", "nu"];

/// `bash`, `zsh`, `fish` and `nu` from `$SHELL`, `/etc/shells` or `PATH`,
/// plus a profile for `$SHELL` when it is another shell (`tcsh`…).
#[cfg(not(windows))]
fn detect_unix(sys: &dyn System) -> Vec<Profile> {
    let login_shell = var(sys, "SHELL").map(PathBuf::from);
    let etc_shells: Vec<PathBuf> = sys
        .read_to_string(Path::new("/etc/shells"))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('/'))
        .map(PathBuf::from)
        .collect();
    let named = |path: &Path, name: &str| path.file_name().is_some_and(|f| f == name);

    let mut profiles = Vec::new();
    for name in UNIX_SHELLS {
        // The user's own login shell first: it may be a newer build than
        // the one in /etc/shells (Homebrew bash on macOS).
        let found = login_shell
            .iter()
            .chain(&etc_shells)
            .find(|path| named(path.as_path(), name) && sys.is_file(path.as_path()))
            .cloned()
            .or_else(|| find_in_path(sys, name));
        if let Some(command) = found {
            profiles.push(Profile::detected(name, command));
        }
    }
    if let Some(shell) = login_shell {
        let name = shell
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let known = profiles.iter().any(|p| p.name == name);
        if !name.is_empty() && !known && sys.is_file(&shell) {
            profiles.push(Profile::detected(&name, shell));
        }
    }
    profiles
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::{HashMap, HashSet};

    use super::*;

    /// An environment and a file system in memory.
    #[derive(Default)]
    pub(crate) struct FakeSystem {
        pub vars: HashMap<String, OsString>,
        pub files: HashSet<PathBuf>,
        pub dirs: HashSet<PathBuf>,
        #[cfg_attr(windows, allow(dead_code))]
        pub texts: HashMap<PathBuf, String>,
        pub home: Option<PathBuf>,
    }

    impl FakeSystem {
        pub fn var(mut self, key: &str, value: &str) -> Self {
            self.vars.insert(key.to_owned(), value.into());
            self
        }

        pub fn file(mut self, path: &str) -> Self {
            self.files.insert(PathBuf::from(path));
            self
        }

        pub fn dir(mut self, path: &str) -> Self {
            self.dirs.insert(PathBuf::from(path));
            self
        }

        #[cfg_attr(windows, allow(dead_code))]
        pub fn text(mut self, path: &str, text: &str) -> Self {
            self.texts.insert(PathBuf::from(path), text.to_owned());
            self
        }

        pub fn home(mut self, path: &str) -> Self {
            self.home = Some(PathBuf::from(path));
            self.dirs.insert(PathBuf::from(path));
            self
        }

        /// `PATH` from `dirs`, joined the way the OS does it.
        pub fn path(self, dirs: &[&str]) -> Self {
            let joined = std::env::join_paths(dirs).expect("valid PATH");
            let value = joined.to_string_lossy().into_owned();
            self.var("PATH", &value)
        }
    }

    impl System for FakeSystem {
        fn var(&self, key: &str) -> Option<OsString> {
            self.vars.get(key).cloned()
        }

        fn is_file(&self, path: &Path) -> bool {
            self.files.contains(path)
        }

        fn is_dir(&self, path: &Path) -> bool {
            self.dirs.contains(path)
        }

        fn read_to_string(&self, path: &Path) -> Option<String> {
            self.texts.get(path).cloned()
        }

        fn home(&self) -> Option<PathBuf> {
            self.home.clone()
        }
    }

    pub(crate) fn names(profiles: &[Profile]) -> Vec<&str> {
        profiles.iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn find_in_path_takes_the_first_match() {
        let (a, b) = if cfg!(windows) {
            (r"C:\a", r"C:\b")
        } else {
            ("/a", "/b")
        };
        let sys = FakeSystem::default()
            .path(&[a, "", b])
            .file(&format!("{b}{}x", std::path::MAIN_SEPARATOR))
            .file(&format!("{a}{}y", std::path::MAIN_SEPARATOR));
        assert_eq!(find_in_path(&sys, "x"), Some(Path::new(b).join("x")));
        assert_eq!(find_in_path(&sys, "y"), Some(Path::new(a).join("y")));
        assert_eq!(find_in_path(&sys, "z"), None);
        assert_eq!(find_in_path(&FakeSystem::default(), "x"), None);
    }

    #[cfg(windows)]
    mod windows {
        use super::*;

        fn base() -> FakeSystem {
            FakeSystem::default()
                .var("SystemRoot", r"C:\Windows")
                .var("ProgramFiles", r"C:\Program Files")
                .file(r"C:\Windows\System32\cmd.exe")
                .file(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
        }

        #[test]
        fn everything_installed() {
            let sys = base()
                .path(&[r"C:\tools"])
                .file(r"C:\tools\pwsh.exe")
                .file(r"C:\Program Files\Git\bin\bash.exe");
            let profiles = detect_windows(&sys);
            assert_eq!(
                names(&profiles),
                [
                    "PowerShell",
                    "Windows PowerShell",
                    "Command Prompt",
                    "Git Bash"
                ]
            );
            assert_eq!(profiles[0].command, PathBuf::from(r"C:\tools\pwsh.exe"));
            assert!(profiles.iter().all(|p| p.detected));
        }

        #[test]
        fn pwsh_from_program_files() {
            let sys = base().file(r"C:\Program Files\PowerShell\7\pwsh.exe");
            let profiles = detect_windows(&sys);
            assert_eq!(
                profiles[0].command,
                PathBuf::from(r"C:\Program Files\PowerShell\7\pwsh.exe")
            );
        }

        #[test]
        fn missing_shells_are_not_listed() {
            let profiles = detect_windows(&base());
            assert_eq!(names(&profiles), ["Windows PowerShell", "Command Prompt"]);
        }

        #[test]
        fn git_bash_next_to_git_in_path() {
            let sys = base()
                .path(&[r"D:\Git\cmd"])
                .file(r"D:\Git\cmd\git.exe")
                .file(r"D:\Git\bin\bash.exe");
            let profiles = detect_windows(&sys);
            let git_bash = profiles.iter().find(|p| p.name == "Git Bash");
            assert_eq!(
                git_bash.map(|p| p.command.clone()),
                Some(PathBuf::from(r"D:\Git\bin\bash.exe"))
            );
        }
    }

    #[cfg(not(windows))]
    mod unix {
        use super::*;

        #[test]
        fn shells_from_etc_shells_and_path() {
            let sys = FakeSystem::default()
                .text(
                    "/etc/shells",
                    "# comment\n/bin/sh\n/bin/bash\n/usr/bin/zsh\n",
                )
                .file("/bin/bash")
                .file("/usr/bin/zsh")
                .path(&["/usr/local/bin"])
                .file("/usr/local/bin/fish")
                .file("/usr/local/bin/nu");
            let profiles = detect_unix(&sys);
            assert_eq!(names(&profiles), ["bash", "zsh", "fish", "nu"]);
            assert_eq!(profiles[0].command, PathBuf::from("/bin/bash"));
            assert_eq!(profiles[2].command, PathBuf::from("/usr/local/bin/fish"));
        }

        #[test]
        fn login_shell_path_wins() {
            let sys = FakeSystem::default()
                .var("SHELL", "/opt/homebrew/bin/bash")
                .file("/opt/homebrew/bin/bash")
                .text("/etc/shells", "/bin/bash\n")
                .file("/bin/bash");
            let profiles = detect_unix(&sys);
            assert_eq!(profiles[0].command, PathBuf::from("/opt/homebrew/bin/bash"));
        }

        #[test]
        fn other_login_shell_gets_a_profile() {
            let sys = FakeSystem::default()
                .var("SHELL", "/bin/tcsh")
                .file("/bin/tcsh")
                .text("/etc/shells", "/bin/bash\n/bin/tcsh\n")
                .file("/bin/bash");
            let profiles = detect_unix(&sys);
            assert_eq!(names(&profiles), ["bash", "tcsh"]);
        }

        #[test]
        fn listed_but_missing_shells_are_skipped() {
            let sys = FakeSystem::default().text("/etc/shells", "/bin/bash\n/bin/zsh\n");
            assert!(detect_unix(&sys).is_empty());
        }
    }
}
