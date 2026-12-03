//! `fs-worker`: the thread that lists folders for the file tree (SPEC 13).
//!
//! Listing uses the `ignore` crate one level deep, so `.gitignore`, `.ignore`,
//! `.git/info/exclude` and the global git excludes apply (including the ones
//! of parent folders); `.git/` is always hidden. Answers go back to the event
//! loop as [`UserEvent::DirListed`]; the UI drops answers of an old
//! generation.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

use winit::event_loop::EventLoopProxy;

use super::MAX_DIR_ENTRIES;
use super::tree::{DirEntryInfo, EntryKind, NodeId, compare_entries};
use crate::event::UserEvent;

/// What `fs-worker` is asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsRequest {
    ListDir {
        generation: u64,
        node: NodeId,
        path: PathBuf,
        opts: WalkOpts,
    },
}

/// Filters of a walk, from `config.json` → `files`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkOpts {
    pub show_hidden: bool,
    pub respect_gitignore: bool,
}

impl From<crate::config::FilesConfig> for WalkOpts {
    fn from(c: crate::config::FilesConfig) -> Self {
        Self {
            show_hidden: c.show_hidden,
            respect_gitignore: c.respect_gitignore,
        }
    }
}

/// Handle of the `fs-worker` thread. Dropping it ends the thread.
pub struct FsWorker {
    tx: mpsc::Sender<FsRequest>,
}

impl FsWorker {
    /// Starts `fs-worker`, answering through `proxy`.
    pub fn spawn(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self::spawn_with(move |ev| {
            let _ = proxy.send_event(ev);
        })
    }

    fn spawn_with<E>(mut emit: E) -> Self
    where
        E: FnMut(UserEvent) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<FsRequest>();
        let spawned = thread::Builder::new()
            .name("fs-worker".into())
            .spawn(move || {
                while let Ok(request) = rx.recv() {
                    handle(request, &mut emit);
                }
            });
        if let Err(err) = spawned {
            log::warn!("fs-worker thread failed to start: {err}");
        }
        Self { tx }
    }

    pub fn request(&self, request: FsRequest) {
        if self.tx.send(request).is_err() {
            log::warn!("fs-worker is not running; request dropped");
        }
    }
}

fn handle(request: FsRequest, emit: &mut impl FnMut(UserEvent)) {
    match request {
        FsRequest::ListDir {
            generation,
            node,
            path,
            opts,
        } => {
            let (entries, truncated) = match list_dir(&path, opts) {
                Ok((entries, truncated)) => (Ok(entries), truncated),
                Err(err) => (Err(err), 0),
            };
            emit(UserEvent::DirListed {
                generation,
                node,
                entries,
                truncated,
            });
        }
    }
}

/// A walker over `path` with the tree's filters, `depth` levels deep.
pub fn walker(path: &Path, opts: WalkOpts, depth: Option<usize>) -> ignore::WalkBuilder {
    let mut builder = ignore::WalkBuilder::new(path);
    let respect = opts.respect_gitignore;
    builder
        .max_depth(depth)
        .follow_links(false)
        .hidden(!opts.show_hidden)
        .parents(respect)
        .ignore(respect)
        .git_ignore(respect)
        .git_global(respect)
        .git_exclude(respect)
        .filter_entry(|e| e.file_name() != ".git");
    builder
}

/// Lists `path` one level deep: entries in tree order, at most
/// [`MAX_DIR_ENTRIES`], and how many were left out.
pub fn list_dir(path: &Path, opts: WalkOpts) -> Result<(Vec<DirEntryInfo>, u32), String> {
    // The walker reports an unreadable root as an error entry; check it
    // first for a clear message.
    std::fs::read_dir(path).map_err(|err| err.to_string())?;
    let mut entries: Vec<(DirEntryInfo, PathBuf)> = Vec::new();
    for item in walker(path, opts, Some(1)).build() {
        let entry = match item {
            Ok(entry) => entry,
            Err(err) => {
                log::debug!("fs-worker: {}: {err}", path.display());
                continue;
            }
        };
        if entry.depth() == 0 {
            continue;
        }
        let Some(file_type) = entry.file_type() else {
            continue;
        };
        let kind = if file_type.is_symlink() {
            EntryKind::Symlink {
                target_is_dir: std::fs::metadata(entry.path()).is_ok_and(|m| m.is_dir()),
            }
        } else if file_type.is_dir() {
            EntryKind::Dir
        } else {
            // Size is read below, only for the entries that are kept.
            EntryKind::File { size: 0 }
        };
        entries.push((
            DirEntryInfo {
                name: entry.file_name().to_string_lossy().into_owned(),
                kind,
            },
            entry.into_path(),
        ));
    }
    entries.sort_by(|a, b| compare_entries(&a.0, &b.0));
    let truncated = entries.len().saturating_sub(MAX_DIR_ENTRIES);
    entries.truncate(MAX_DIR_ENTRIES);
    let entries = entries
        .into_iter()
        .map(|(mut info, path)| {
            if let EntryKind::File { size } = &mut info.kind {
                *size = std::fs::metadata(&path).map_or(0, |m| m.len());
            }
            info
        })
        .collect();
    Ok((entries, u32::try_from(truncated).unwrap_or(u32::MAX)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::Duration;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir =
            std::env::temp_dir().join(format!("xlr8-fs-{tag}-{}-{nanos}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    const ALL: WalkOpts = WalkOpts {
        show_hidden: true,
        respect_gitignore: true,
    };

    fn names(path: &Path, opts: WalkOpts) -> Vec<String> {
        let (entries, _) = list_dir(path, opts).expect("listed");
        entries.into_iter().map(|e| e.name).collect()
    }

    #[test]
    fn gitignore_is_respected_unless_disabled() {
        let dir = temp_dir("gitignore");
        // A `.git` folder makes `ignore` treat this as a repository.
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join(".gitignore"), "target/\n*.log\n").unwrap();
        fs::create_dir_all(dir.join("target")).unwrap();
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("build.log"), "x").unwrap();
        fs::write(dir.join("main.rs"), "fn main() {}").unwrap();
        fs::write(dir.join("src").join("trace.log"), "x").unwrap();
        fs::write(dir.join("src").join("lib.rs"), "").unwrap();

        assert_eq!(names(&dir, ALL), ["src", ".gitignore", "main.rs"]);
        // Parent `.gitignore` files apply to a subfolder.
        assert_eq!(names(&dir.join("src"), ALL), ["lib.rs"]);
        let no_ignore = WalkOpts {
            respect_gitignore: false,
            ..ALL
        };
        // `.git/` stays hidden either way.
        assert_eq!(
            names(&dir, no_ignore),
            ["src", "target", ".gitignore", "build.log", "main.rs"]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hidden_entries_follow_show_hidden() {
        let dir = temp_dir("hidden");
        fs::create_dir_all(dir.join(".config")).unwrap();
        fs::write(dir.join(".env"), "A=1").unwrap();
        fs::write(dir.join("README.md"), "").unwrap();
        assert_eq!(names(&dir, ALL), [".config", ".env", "README.md"]);
        let no_hidden = WalkOpts {
            show_hidden: false,
            ..ALL
        };
        assert_eq!(names(&dir, no_hidden), ["README.md"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn order_sizes_and_truncation() {
        let dir = temp_dir("order");
        fs::create_dir_all(dir.join("zeta")).unwrap();
        fs::create_dir_all(dir.join("Alpha")).unwrap();
        fs::write(dir.join("b.txt"), "12345").unwrap();
        fs::write(dir.join("A.txt"), "").unwrap();
        let (entries, truncated) = list_dir(&dir, ALL).unwrap();
        let got: Vec<_> = entries.iter().map(|e| (e.name.as_str(), e.kind)).collect();
        assert_eq!(
            got,
            [
                ("Alpha", EntryKind::Dir),
                ("zeta", EntryKind::Dir),
                ("A.txt", EntryKind::File { size: 0 }),
                ("b.txt", EntryKind::File { size: 5 }),
            ]
        );
        assert_eq!(truncated, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_over_the_cap_is_truncated() {
        let dir = temp_dir("cap");
        for i in 0..MAX_DIR_ENTRIES + 1_000 {
            fs::write(dir.join(format!("f{i:05}.txt")), "").unwrap();
        }
        let (entries, truncated) = list_dir(&dir, ALL).unwrap();
        assert_eq!(entries.len(), MAX_DIR_ENTRIES);
        assert_eq!(truncated, 1_000);
        assert_eq!(entries[0].name, "f00000.txt");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn symlinks_are_listed_not_followed() {
        let dir = temp_dir("symlink");
        fs::create_dir_all(dir.join("real").join("inner")).unwrap();
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(dir.join("real"), dir.join("link")).is_ok();
        // Needs Developer Mode or admin rights on Windows: skipped without.
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(dir.join("real"), dir.join("link")).is_ok();
        if !made {
            eprintln!("symlinks unavailable here; skipped");
            let _ = fs::remove_dir_all(&dir);
            return;
        }
        let (entries, _) = list_dir(&dir, ALL).unwrap();
        let link = entries.iter().find(|e| e.name == "link").expect("link");
        assert_eq!(
            link.kind,
            EntryKind::Symlink {
                target_is_dir: true
            }
        );
        // In the tree a link never becomes a folder node.
        let mut tree = super::super::tree::FileTree::new(dir.clone(), None, 1);
        tree.begin_load(0);
        tree.apply_listing(0, Ok(entries), 0);
        let id = tree.find(&dir.join("link")).expect("link node");
        assert_eq!(tree.begin_load(id), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unreadable_folder_is_an_error() {
        let missing = temp_dir("missing").join("nope");
        assert!(list_dir(&missing, ALL).is_err());
    }

    #[test]
    fn worker_answers_with_dir_listed() {
        let dir = temp_dir("worker");
        fs::write(dir.join("a.txt"), "").unwrap();
        let (tx, rx) = mpsc::channel();
        let worker = FsWorker::spawn_with(move |ev| {
            let _ = tx.send(ev);
        });
        worker.request(FsRequest::ListDir {
            generation: 7,
            node: 3,
            path: dir.clone(),
            opts: ALL,
        });
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(UserEvent::DirListed {
                generation,
                node,
                entries,
                truncated,
            }) => {
                assert_eq!((generation, node, truncated), (7, 3, 0));
                assert_eq!(entries.expect("ok")[0].name, "a.txt");
            }
            Ok(other) => panic!("unexpected {other:?}"),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                panic!("no answer")
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
