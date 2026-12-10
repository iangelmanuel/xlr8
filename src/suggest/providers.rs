//! `Tab` completion providers by context (SPEC 09). Pure: everything comes
//! from memory ([`Sources`]); what is missing from the background caches is
//! reported in [`Missing`] so the caller asks the `suggest-worker` for it.
//!
//! - Command position: history entries starting with everything typed
//!   (they replace the whole line), then `PATH` executables and builtins.
//! - Arguments: files and folders of the directory the token names.
//! - `git`: subcommands, and branches after `checkout`, `switch`, `merge`,
//!   `rebase`, `branch`, `push`, `pull`, `diff`, `log`.
//! - `npm run`, `pnpm run`, `yarn`, `bun run`: `package.json` scripts.
//! - `make`: Makefile targets. `cargo`: subcommands and `[alias]` keys.

use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

use super::context::{TokenContext, analyze};
use super::worker::CacheData;
use crate::editor::highlight::{CommandIndex, shell_builtins};
use crate::editor::{CompletionItem, CompletionKind};
use crate::history::History;
use crate::shell::profiles::ShellKind;

/// Most candidates a popup shows.
pub const MAX_CANDIDATES: usize = 50;

const GIT_SUBCOMMANDS: &[&str] = &[
    "add",
    "am",
    "bisect",
    "blame",
    "branch",
    "checkout",
    "cherry-pick",
    "clean",
    "clone",
    "commit",
    "config",
    "diff",
    "fetch",
    "grep",
    "init",
    "log",
    "merge",
    "mv",
    "pull",
    "push",
    "rebase",
    "reflog",
    "remote",
    "reset",
    "restore",
    "revert",
    "rm",
    "show",
    "stash",
    "status",
    "switch",
    "tag",
    "worktree",
];

/// `git` subcommands whose arguments complete with branches.
const GIT_BRANCH_SUBCOMMANDS: &[&str] = &[
    "checkout", "switch", "merge", "rebase", "branch", "push", "pull", "diff", "log",
];

const CARGO_SUBCOMMANDS: &[&str] = &[
    "add",
    "bench",
    "build",
    "check",
    "clean",
    "clippy",
    "doc",
    "fetch",
    "fix",
    "fmt",
    "init",
    "install",
    "metadata",
    "new",
    "publish",
    "remove",
    "run",
    "search",
    "test",
    "tree",
    "uninstall",
    "update",
    "vendor",
];

/// Executable extensions hidden when the bare name is also listed (Windows).
const EXE_EXTENSIONS: &[&str] = &[".exe", ".cmd", ".bat", ".com", ".ps1"];

/// Everything the providers read, all in memory.
pub struct Sources<'a> {
    pub history: &'a History,
    pub index: &'a CommandIndex,
    /// Listings and project files (`None` while the cache is busy).
    pub cache: Option<&'a CacheData>,
    /// Branches of the tab's repo.
    pub git_refs: &'a [String],
    pub shell: ShellKind,
    pub cwd: Option<&'a Path>,
    pub project: Option<&'a Path>,
    pub home: Option<&'a Path>,
    /// Unix seconds (history frecency).
    pub now: u64,
    /// Windows rules: case-insensitive names, `\` separators, `PATHEXT`.
    pub windows: bool,
}

/// Cache entries the providers needed but did not find.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Missing {
    pub dirs: Vec<PathBuf>,
    pub project_files: Option<PathBuf>,
}

/// Candidates for `text` with the cursor at `cursor`, best first, without
/// duplicates, at most [`MAX_CANDIDATES`].
pub fn complete(text: &str, cursor: usize, src: &Sources<'_>) -> (Vec<CompletionItem>, Missing) {
    let mut missing = Missing::default();
    let Some(ctx) = analyze(text, cursor) else {
        return (Vec::new(), missing);
    };
    let mut items = Vec::new();
    if ctx.is_command() {
        history_items(text, cursor, src, &mut items);
        command_items(&ctx, src, &mut items);
        if looks_like_path(&ctx.typed, src.windows) {
            path_items(&ctx, src, &mut items, &mut missing);
        }
    } else {
        let files = program_items(&ctx, src, &mut items, &mut missing);
        if files {
            path_items(&ctx, src, &mut items, &mut missing);
        }
    }
    let mut seen = HashSet::new();
    items.retain(|i: &CompletionItem| seen.insert((i.replace.clone(), i.insert_text.clone())));
    items.truncate(MAX_CANDIDATES);
    (items, missing)
}

/// History entries starting with everything before the cursor; they
/// replace the whole line.
fn history_items(text: &str, cursor: usize, src: &Sources<'_>, out: &mut Vec<CompletionItem>) {
    let typed = &text[..cursor];
    if typed.trim().is_empty() {
        return;
    }
    for e in src
        .history
        .prefix_candidates(typed, src.project, src.now, MAX_CANDIDATES)
    {
        if e.command == typed {
            continue;
        }
        let label = match e.command.split_once('\n') {
            Some((first, _)) => format!("{first} ↵"),
            None => e.command.clone(),
        };
        out.push(CompletionItem {
            label,
            insert_text: e.command.clone(),
            detail: Some(format!("×{}", e.count)),
            kind: CompletionKind::History,
            replace: 0..text.len(),
        });
    }
}

/// `PATH` executables and shell builtins starting with the token.
fn command_items(ctx: &TokenContext, src: &Sources<'_>, out: &mut Vec<CompletionItem>) {
    if ctx.typed.is_empty() || ctx.quote.is_some() || looks_like_path(&ctx.typed, src.windows) {
        return;
    }
    let fold = src.windows || matches!(src.shell, ShellKind::Pwsh | ShellKind::PowerShell);
    let matches = |name: &str| starts_with(name, &ctx.typed, fold);
    let mut names: Vec<String> = src.index.names_with_prefix(&ctx.typed, 500);
    names.extend(
        shell_builtins(src.shell)
            .into_iter()
            .filter(|b| matches(b))
            .map(str::to_owned),
    );
    names.sort();
    names.dedup();
    if src.windows {
        // `git` and `git.exe`: keep the short one.
        let all: HashSet<String> = names.iter().cloned().collect();
        names.retain(|n| {
            !EXE_EXTENSIONS.iter().any(|ext| {
                n.strip_suffix(ext)
                    .is_some_and(|stem| !stem.is_empty() && all.contains(stem))
            })
        });
    }
    for name in names {
        out.push(item(name.clone(), name, CompletionKind::Command, ctx));
    }
}

/// Program-specific candidates. Returns whether files should follow.
fn program_items(
    ctx: &TokenContext,
    src: &Sources<'_>,
    out: &mut Vec<CompletionItem>,
    missing: &mut Missing,
) -> bool {
    let Some(program) = ctx.program() else {
        return true;
    };
    let program = program_key(program, src.windows);
    let flag = ctx.typed.starts_with('-');
    let words = ctx.words.len();
    let sub = ctx.words.get(1).map(String::as_str);
    match program.as_str() {
        "git" if words == 1 => {
            push_static(GIT_SUBCOMMANDS, CompletionKind::Git, ctx, out);
            false
        }
        "git" if !flag && sub.is_some_and(|s| GIT_BRANCH_SUBCOMMANDS.contains(&s)) => {
            for r in src.git_refs {
                if starts_with(r, &ctx.typed, false) {
                    out.push(item(r.clone(), r.clone(), CompletionKind::Branch, ctx));
                }
            }
            true
        }
        "npm" | "pnpm" | "bun" if words == 2 && sub == Some("run") => {
            scripts(src, missing, |f| &f.npm_scripts, ctx, out);
            false
        }
        "yarn" if words == 1 || (words == 2 && sub == Some("run")) => {
            scripts(src, missing, |f| &f.npm_scripts, ctx, out);
            false
        }
        "make" if !flag => {
            scripts(src, missing, |f| &f.make_targets, ctx, out);
            false
        }
        "cargo" if words == 1 => {
            push_static(CARGO_SUBCOMMANDS, CompletionKind::Command, ctx, out);
            scripts(src, missing, |f| &f.cargo_aliases, ctx, out);
            false
        }
        _ => true,
    }
}

/// `git.EXE` → `git` on Windows; the name without its directory.
fn program_key(program: &str, windows: bool) -> String {
    let name = if windows {
        program.rsplit(['/', '\\']).next().unwrap_or(program)
    } else {
        program.rsplit('/').next().unwrap_or(program)
    };
    if !windows {
        return name.to_owned();
    }
    let lower = name.to_ascii_lowercase();
    EXE_EXTENSIONS
        .iter()
        .find_map(|ext| lower.strip_suffix(ext))
        .unwrap_or(&lower)
        .to_owned()
}

fn push_static(
    names: &[&str],
    kind: CompletionKind,
    ctx: &TokenContext,
    out: &mut Vec<CompletionItem>,
) {
    for name in names {
        if starts_with(name, &ctx.typed, false) {
            out.push(item((*name).to_owned(), (*name).to_owned(), kind, ctx));
        }
    }
}

/// Names from the `cwd`'s project files (requested when not cached yet).
fn scripts(
    src: &Sources<'_>,
    missing: &mut Missing,
    pick: impl Fn(&super::worker::ProjectFiles) -> &Vec<String>,
    ctx: &TokenContext,
    out: &mut Vec<CompletionItem>,
) {
    let Some(cwd) = src.cwd else {
        return;
    };
    let Some(files) = src.cache.and_then(|c| c.project_files.get(cwd)) else {
        missing.project_files = Some(cwd.to_path_buf());
        return;
    };
    for name in pick(files) {
        if starts_with(name, &ctx.typed, false) {
            out.push(item(
                name.clone(),
                name.clone(),
                CompletionKind::Script,
                ctx,
            ));
        }
    }
}

/// Navigation commands whose path arguments only accept directories.
fn is_dir_only_command(ctx: &TokenContext, src: &Sources<'_>) -> bool {
    let Some(program) = ctx.program() else {
        return false;
    };
    let key = program_key(program, src.windows);
    let fold = src.windows || matches!(src.shell, ShellKind::Pwsh | ShellKind::PowerShell);
    if fold {
        key.eq_ignore_ascii_case("cd")
            || key.eq_ignore_ascii_case("pushd")
            || key.eq_ignore_ascii_case("rmdir")
            || key.eq_ignore_ascii_case("set-location")
    } else {
        matches!(key.as_str(), "cd" | "pushd" | "rmdir") || key.eq_ignore_ascii_case("set-location")
    }
}

/// Resolves the directory referenced by the current argument token (or `cd `
/// position) so `App` can prefetch it in the background while the user types
/// path separators before pressing `Tab`.
pub fn target_dir_for_prefetch(
    text: &str,
    cursor: usize,
    cwd: Option<&Path>,
    home: Option<&Path>,
    windows: bool,
) -> Option<PathBuf> {
    let ctx = analyze(text, cursor)?;
    if ctx.is_command() && !looks_like_path(&ctx.typed, windows) {
        return None;
    }
    let typed = ctx.typed.as_str();
    let split = if windows {
        typed.rfind(['/', '\\'])
    } else {
        typed.rfind('/')
    };
    let dir_part = match split {
        Some(i) => &typed[..=i],
        None => "",
    };
    resolve_base_dir(dir_part, cwd, home, windows)
}

/// Files and folders of the directory the token names (relative to the
/// tab's `cwd`, `~` is home). Hidden entries only when the name typed
/// starts with `.`. Folders end with a separator; names that need it are
/// quoted for the shell.
fn path_items(
    ctx: &TokenContext,
    src: &Sources<'_>,
    out: &mut Vec<CompletionItem>,
    missing: &mut Missing,
) {
    let typed = ctx.typed.as_str();
    let split = if src.windows {
        typed.rfind(['/', '\\'])
    } else {
        typed.rfind('/')
    };
    let (dir_part, name_prefix) = match split {
        Some(i) => (&typed[..=i], &typed[i + 1..]),
        None => ("", typed),
    };
    let Some(base) = base_dir(dir_part, src) else {
        return;
    };
    let Some(listing) = src.cache.and_then(|c| c.dirs.get(&base)) else {
        missing.dirs.push(base);
        return;
    };
    let dirs_only = is_dir_only_command(ctx, src);
    let sep = separator(dir_part, src);
    let show_hidden = name_prefix.starts_with('.');
    for entry in &listing.items {
        if dirs_only && !entry.is_dir {
            continue;
        }
        if entry.name.starts_with('.') && !show_hidden {
            continue;
        }
        if !starts_with(&entry.name, name_prefix, src.windows) {
            continue;
        }
        let mut path = format!("{dir_part}{}", entry.name);
        let mut label = entry.name.clone();
        if entry.is_dir {
            path.push(sep);
            label.push(sep);
        }
        let insert = quote_path(&path, ctx.quote, entry.is_dir, src.shell);
        let kind = if entry.is_dir {
            CompletionKind::Dir
        } else {
            CompletionKind::File
        };
        out.push(item(label, insert, kind, ctx));
    }
}

/// Directory a token's `dir_part` refers to.
fn base_dir(dir_part: &str, src: &Sources<'_>) -> Option<PathBuf> {
    resolve_base_dir(dir_part, src.cwd, src.home, src.windows)
}

fn resolve_base_dir(
    dir_part: &str,
    cwd: Option<&Path>,
    home: Option<&Path>,
    windows: bool,
) -> Option<PathBuf> {
    if dir_part.is_empty() {
        return cwd.map(Path::to_path_buf);
    }
    if let Some(rest) = dir_part
        .strip_prefix("~/")
        .or_else(|| dir_part.strip_prefix("~\\").filter(|_| windows))
    {
        return home.map(|h| h.join(rest));
    }
    if dir_part == "~" {
        return home.map(Path::to_path_buf);
    }
    let path = Path::new(dir_part);
    if path.is_absolute() || (!windows && dir_part.starts_with('/')) {
        return Some(path.to_path_buf());
    }
    cwd.map(|cwd| cwd.join(dir_part))
}

/// Separator appended to folders: the one already typed, else `\` for
/// Windows shells and `/` for POSIX shells (also on Windows, where Git
/// Bash would read `\` as an escape).
fn separator(dir_part: &str, src: &Sources<'_>) -> char {
    if dir_part.ends_with('\\') {
        return '\\';
    }
    if dir_part.ends_with('/') {
        return '/';
    }
    let posix = matches!(
        src.shell,
        ShellKind::Bash | ShellKind::Zsh | ShellKind::Fish
    );
    if src.windows && !posix { '\\' } else { '/' }
}

/// Characters that make a path need quotes.
fn needs_quotes(path: &str) -> bool {
    path.chars().any(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '\'' | '"' | '&' | '|' | ';' | '<' | '>' | '(' | ')' | '$' | '`' | '*' | '?'
            )
    })
}

/// `path` quoted for `shell` when it needs it (or the token was already
/// quoted). Folders leave the quote open so typing can continue inside it.
fn quote_path(path: &str, quote: Option<char>, is_dir: bool, shell: ShellKind) -> String {
    if quote.is_none() && !needs_quotes(path) {
        return path.to_owned();
    }
    let pwsh = matches!(shell, ShellKind::Pwsh | ShellKind::PowerShell);
    let q = quote.unwrap_or(if matches!(shell, ShellKind::Other) {
        '"'
    } else {
        '\''
    });
    let escaped = match (q, pwsh) {
        ('\'', true) => path.replace('\'', "''"),
        ('\'', false) => path.replace('\'', "'\\''"),
        (_, true) => path.replace('"', "`\""),
        (_, false) => path.replace('"', "\\\""),
    };
    let mut out = String::with_capacity(escaped.len() + 2);
    out.push(q);
    out.push_str(&escaped);
    if !is_dir {
        out.push(q);
    }
    out
}

fn looks_like_path(typed: &str, windows: bool) -> bool {
    typed.starts_with('.')
        || typed.starts_with('~')
        || typed.contains('/')
        || (windows && typed.contains('\\'))
}

fn starts_with(name: &str, prefix: &str, fold: bool) -> bool {
    if fold {
        name.len() >= prefix.len()
            && name.is_char_boundary(prefix.len())
            && name[..prefix.len()].eq_ignore_ascii_case(prefix)
    } else {
        name.starts_with(prefix)
    }
}

fn item(
    label: String,
    insert_text: String,
    kind: CompletionKind,
    ctx: &TokenContext,
) -> CompletionItem {
    CompletionItem {
        label,
        insert_text,
        detail: None,
        kind,
        replace: ctx.replace.clone(),
    }
}

/// Longest common prefix of every candidate's text when all replace the
/// same range (zsh-style insertion with several candidates).
pub fn common_insertion(items: &[CompletionItem]) -> Option<(Range<usize>, String)> {
    let first = items.first()?;
    if items.iter().any(|i| i.replace != first.replace) {
        return None;
    }
    let mut prefix: &str = &first.insert_text;
    for i in &items[1..] {
        let common = prefix
            .char_indices()
            .zip(i.insert_text.chars())
            .find(|((_, a), b)| a != b)
            .map_or_else(
                || prefix.len().min(i.insert_text.len()),
                |((idx, _), _)| idx,
            );
        let common = (0..=common)
            .rev()
            .find(|&n| prefix.is_char_boundary(n))
            .unwrap_or(0);
        prefix = &prefix[..common];
    }
    Some((first.replace.clone(), prefix.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::HistoryEntry;
    use crate::suggest::worker::{DirItem, DirListing, ProjectFiles};

    const NOW: u64 = 1_764_547_200;

    struct Fixture {
        history: History,
        index: CommandIndex,
        cache: CacheData,
        refs: Vec<String>,
        cwd: PathBuf,
        home: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let mut history = History::new(1000);
            history.merge(
                [
                    "git status",
                    "git stash pop",
                    "gitk --all",
                    "cargo test\n--all",
                ]
                .iter()
                .map(|c| HistoryEntry {
                    command: (*c).to_owned(),
                    count: 1,
                    last_used: NOW,
                    projects: Vec::new(),
                })
                .collect(),
                NOW,
            );
            let cwd = PathBuf::from(if cfg!(windows) { r"C:\w" } else { "/w" });
            let home = PathBuf::from(if cfg!(windows) { r"C:\home" } else { "/home" });
            let mut cache = CacheData::default();
            let dir = |names: &[(&str, bool)]| DirListing {
                items: names
                    .iter()
                    .map(|(n, d)| DirItem {
                        name: (*n).to_owned(),
                        is_dir: *d,
                    })
                    .collect(),
                truncated: false,
            };
            cache.dirs.insert(
                cwd.clone(),
                dir(&[
                    (".env", false),
                    ("Cargo.toml", false),
                    ("my docs", true),
                    ("src", true),
                    ("src.txt", false),
                ]),
            );
            cache
                .dirs
                .insert(cwd.join("src/"), dir(&[("main.rs", false), ("ui", true)]));
            cache
                .dirs
                .insert(home.join(""), dir(&[("notes.md", false)]));
            cache.project_files.insert(
                cwd.clone(),
                ProjectFiles {
                    npm_scripts: vec!["build".into(), "dev".into()],
                    make_targets: vec!["all".into(), "clean".into()],
                    cargo_aliases: vec!["xtask".into()],
                },
            );
            Self {
                history,
                index: CommandIndex::from_entries(["git", "git.exe", "gitk", "grep", "cargo"]),
                cache,
                refs: vec!["main".into(), "feature/x".into(), "origin/main".into()],
                cwd,
                home,
            }
        }

        fn src(&self, shell: ShellKind) -> Sources<'_> {
            Sources {
                history: &self.history,
                index: &self.index,
                cache: Some(&self.cache),
                git_refs: &self.refs,
                shell,
                cwd: Some(&self.cwd),
                project: None,
                home: Some(&self.home),
                now: NOW,
                windows: cfg!(windows),
            }
        }

        fn complete(&self, text: &str) -> Vec<CompletionItem> {
            complete(text, text.len(), &self.src(ShellKind::Bash)).0
        }
    }

    fn inserts(items: &[CompletionItem]) -> Vec<&str> {
        items.iter().map(|i| i.insert_text.as_str()).collect()
    }

    fn of_kind(items: &[CompletionItem], kind: CompletionKind) -> Vec<&str> {
        items
            .iter()
            .filter(|i| i.kind == kind)
            .map(|i| i.insert_text.as_str())
            .collect()
    }

    #[test]
    fn command_position_history_then_executables() {
        let f = Fixture::new();
        let items = f.complete("git");
        let history = of_kind(&items, CompletionKind::History);
        assert_eq!(history.len(), 3, "{history:?}");
        assert!(history.contains(&"git status") && history.contains(&"gitk --all"));
        assert!(
            items
                .iter()
                .filter(|i| i.kind == CompletionKind::History)
                .all(|i| i.replace == (0..3))
        );
        let commands = of_kind(&items, CompletionKind::Command);
        assert!(commands.contains(&"git") && commands.contains(&"gitk"));
        // History goes first.
        assert_eq!(items[0].kind, CompletionKind::History);
        if cfg!(windows) {
            assert!(!commands.contains(&"git.exe"), "{commands:?}");
        }
        // Builtins of the shell.
        let items = f.complete("ech");
        assert!(of_kind(&items, CompletionKind::Command).contains(&"echo"));
    }

    #[test]
    fn multiline_history_is_offered_with_a_mark() {
        let f = Fixture::new();
        // History only in command position (the first token).
        assert!(of_kind(&f.complete("cargo t"), CompletionKind::History).is_empty());
        let items = f.complete("carg");
        let h: Vec<_> = items
            .iter()
            .filter(|i| i.kind == CompletionKind::History)
            .collect();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].label, "cargo test ↵");
        assert_eq!(h[0].insert_text, "cargo test\n--all");
    }

    #[test]
    fn arguments_complete_files_and_folders() {
        let f = Fixture::new();
        let items = f.complete("cat s");
        assert_eq!(inserts(&items), ["src/", "src.txt"]);
        assert_eq!(items[0].kind, CompletionKind::Dir);
        assert_eq!(items[0].replace, 4..5);
        // Hidden only when asked for.
        assert!(!inserts(&f.complete("cat ")).contains(&".env"));
        assert_eq!(inserts(&f.complete("cat .e")), [".env"]);
        // Into a subfolder (cached as `cwd/src/`).
        assert_eq!(inserts(&f.complete("cat src/m")), ["src/main.rs"]);
        // Home.
        assert_eq!(inserts(&f.complete("cat ~/n")), ["~/notes.md"]);
    }

    #[test]
    fn navigation_commands_suggest_only_directories() {
        let f = Fixture::new();
        // `cd`, `pushd`, `rmdir`, `Set-Location` filter out regular files (`Cargo.toml`, `src.txt`).
        for cmd in ["cd ", "pushd ", "rmdir ", "Set-Location "] {
            let items = complete(cmd, cmd.len(), &f.src(ShellKind::Pwsh)).0;
            assert!(!items.is_empty(), "{cmd}");
            assert!(
                items.iter().all(|i| i.kind == CompletionKind::Dir),
                "{cmd}: expected only dirs, got {items:?}"
            );
        }
        // Case-insensitive in PowerShell / Windows.
        let upper = complete("CD s", 4, &f.src(ShellKind::Pwsh)).0;
        assert_eq!(upper.len(), 1);
        assert_eq!(upper[0].kind, CompletionKind::Dir);
        // General commands still include both files and directories.
        let cat = f.complete("cat s");
        assert_eq!(inserts(&cat), ["src/", "src.txt"]);
        let code = f.complete("code s");
        assert_eq!(inserts(&code), ["src/", "src.txt"]);
    }

    #[test]
    fn prefetch_resolves_target_directory() {
        let cwd = Path::new("/repo");
        let home = Path::new("/home/u");
        assert_eq!(
            target_dir_for_prefetch("cd ", 3, Some(cwd), Some(home), false),
            Some(PathBuf::from("/repo"))
        );
        assert_eq!(
            target_dir_for_prefetch("cd src/", 7, Some(cwd), Some(home), false),
            Some(PathBuf::from("/repo/src/"))
        );
        assert_eq!(
            target_dir_for_prefetch("cat ~/docs/", 11, Some(cwd), Some(home), false),
            Some(PathBuf::from("/home/u/docs/"))
        );
        assert_eq!(
            target_dir_for_prefetch("git", 3, Some(cwd), Some(home), false),
            None
        );
    }

    #[test]
    fn paths_with_spaces_are_quoted_per_shell() {
        let f = Fixture::new();
        let bash = complete("cd my", 5, &f.src(ShellKind::Bash)).0;
        assert_eq!(inserts(&bash), ["'my docs/"]);
        let pwsh = complete("cd my", 5, &f.src(ShellKind::Pwsh)).0;
        let sep = if cfg!(windows) { '\\' } else { '/' };
        assert_eq!(inserts(&pwsh), [format!("'my docs{sep}").as_str()]);
        // An open quote keeps its style.
        let quoted = complete("cd \"my", 6, &f.src(ShellKind::Bash)).0;
        assert_eq!(inserts(&quoted), ["\"my docs/"]);
        assert_eq!(
            quote_path("a'b c", None, false, ShellKind::Pwsh),
            "'a''b c'"
        );
        assert_eq!(
            quote_path("a'b c", None, false, ShellKind::Bash),
            "'a'\\''b c'"
        );
        assert_eq!(quote_path("plain", None, false, ShellKind::Bash), "plain");
    }

    #[test]
    fn missing_listings_are_requested() {
        let f = Fixture::new();
        let (items, missing) = complete("cat other/x", 11, &f.src(ShellKind::Bash));
        assert!(items.is_empty());
        assert_eq!(missing.dirs, [f.cwd.join("other/")]);
    }

    #[test]
    fn git_subcommands_and_branches() {
        let f = Fixture::new();
        let items = f.complete("git sta");
        assert_eq!(inserts(&items), ["stash", "status"]);
        assert!(items.iter().all(|i| i.kind == CompletionKind::Git));
        let items = f.complete("git checkout ma");
        assert_eq!(of_kind(&items, CompletionKind::Branch), ["main"]);
        let items = f.complete("git push origin ");
        assert_eq!(
            of_kind(&items, CompletionKind::Branch),
            ["main", "feature/x", "origin/main"]
        );
        // Flags never complete branches.
        assert!(of_kind(&f.complete("git log --"), CompletionKind::Branch).is_empty());
    }

    #[test]
    fn task_runners() {
        let f = Fixture::new();
        assert_eq!(inserts(&f.complete("npm run d")), ["dev"]);
        assert_eq!(inserts(&f.complete("pnpm run ")), ["build", "dev"]);
        assert_eq!(inserts(&f.complete("bun run b")), ["build"]);
        assert_eq!(inserts(&f.complete("yarn de")), ["dev"]);
        assert_eq!(inserts(&f.complete("make c")), ["clean"]);
        let items = f.complete("cargo x");
        assert_eq!(of_kind(&items, CompletionKind::Script), ["xtask"]);
        let items = f.complete("cargo t");
        assert_eq!(of_kind(&items, CompletionKind::Command), ["test", "tree"]);
        // Scripts are requested when the cwd is not cached.
        let mut src = f.src(ShellKind::Bash);
        let other = PathBuf::from("/other");
        src.cwd = Some(&other);
        let (items, missing) = complete("npm run ", 8, &src);
        assert!(items.is_empty());
        assert_eq!(missing.project_files, Some(other.clone()));
    }

    #[test]
    fn program_keys() {
        assert_eq!(program_key(r"C:\Git\GIT.EXE", true), "git");
        assert_eq!(program_key("/usr/bin/git", false), "git");
        assert_eq!(program_key("Git", false), "Git");
    }

    #[test]
    fn common_prefix_of_candidates() {
        let it = |s: &str, r: Range<usize>| CompletionItem {
            label: s.into(),
            insert_text: s.into(),
            detail: None,
            kind: CompletionKind::File,
            replace: r,
        };
        let items = [it("status", 4..6), it("stash", 4..6)];
        assert_eq!(common_insertion(&items), Some((4..6, "sta".into())));
        let items = [it("ñandú", 0..1), it("ñame", 0..1)];
        assert_eq!(common_insertion(&items), Some((0..1, "ña".into())));
        let mixed = [it("a", 0..1), it("ab", 0..2)];
        assert_eq!(common_insertion(&mixed), None);
        assert_eq!(common_insertion(&[]), None);
        assert_eq!(
            common_insertion(&[it("one", 0..0)]),
            Some((0..0, "one".into()))
        );
    }

    /// SPEC 09: the `Tab` popup over 50 000 history entries, with a
    /// 1-character prefix that matches all of them (worst case).
    #[test]
    fn popup_perf_50k() {
        use std::time::{Duration, Instant};
        let mut f = Fixture::new();
        f.history = History::new(100_000);
        f.history.merge(
            (0..50_000u32)
                .map(|i| HistoryEntry {
                    command: format!("git commit -m \"change number {i}\""),
                    count: i % 37 + 1,
                    last_used: NOW - u64::from(i % 1000) * 3600,
                    projects: Vec::new(),
                })
                .collect(),
            NOW,
        );
        let src = f.src(ShellKind::Bash);
        let _ = complete("g", 1, &src);
        let mut best = Duration::MAX;
        for _ in 0..3 {
            let t = Instant::now();
            let (items, _) = complete("g", 1, &src);
            best = best.min(t.elapsed());
            assert_eq!(items.len(), MAX_CANDIDATES);
        }
        eprintln!("Tab popup over 50 000 entries: {best:?}");
        let budget = if cfg!(debug_assertions) {
            Duration::from_millis(500)
        } else {
            Duration::from_millis(16)
        };
        assert!(best < budget, "popup took {best:?} (budget {budget:?})");
    }
}
