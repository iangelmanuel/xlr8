//! Default shell detection.

use portable_pty::CommandBuilder;

/// Returns the command for the user's default shell.
///
/// - Windows: `pwsh.exe` if found in `PATH`, else `powershell.exe`, else `cmd.exe`.
/// - Unix: `$SHELL` if set and non-empty, else `/bin/sh`.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "spawned by the PTY session (SPEC 01, step 6)")
)]
pub fn default_shell() -> CommandBuilder {
    let program = default_shell_program();
    log::info!("default shell: {program}");
    CommandBuilder::new(program)
}

#[cfg(windows)]
fn default_shell_program() -> String {
    ["pwsh.exe", "powershell.exe"]
        .into_iter()
        .find_map(find_in_path)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cmd.exe".to_owned())
}

#[cfg(not(windows))]
fn default_shell_program() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|shell| !shell.trim().is_empty())
        .unwrap_or_else(|| "/bin/sh".to_owned())
}

/// Returns the full path of `name` in the first `PATH` directory containing it.
#[cfg(windows)]
fn find_in_path(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shell_has_non_empty_program() {
        let cmd = default_shell();
        let program = cmd.get_argv().first().expect("argv has a program");
        assert!(!program.is_empty());
    }
}
