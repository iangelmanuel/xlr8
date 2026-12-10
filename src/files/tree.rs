//! The lazy file tree of the sidebar's Files section (SPEC 13).
//!
//! Nodes live in one `Vec` indexed by [`NodeId`]; a folder is only listed
//! when it is expanded (by `fs-worker`, see [`super::worker`]). The UI keeps
//! the set of expanded folders and flattens the visible rows with
//! [`FileTree::flatten`] after every expand, collapse or listing.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Index of a node in [`FileTree::nodes`]. The root is always `0`.
pub type NodeId = u32;

/// The root node.
pub const ROOT: NodeId = 0;

#[derive(Debug, Clone, PartialEq)]
pub struct FileTree {
    pub root: PathBuf,
    pub repo_root: Option<PathBuf>,
    /// Index = [`NodeId`]. Nodes dropped by a relisting stay in the vector,
    /// unreachable, until the root changes.
    pub nodes: Vec<Node>,
    /// Changes with the root; answers of an older generation are dropped.
    pub generation: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub name: String,
    pub parent: Option<NodeId>,
    pub kind: NodeKind,
    /// A file: its own state; a folder: the most severe of its descendants.
    pub git: Option<GitBadge>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
    File {
        size: u64,
    },
    Dir {
        state: DirState,
        children: Vec<NodeId>,
        /// Entries left out past [`super::MAX_DIR_ENTRIES`].
        truncated: u32,
    },
    /// Shown, never expanded (avoids cycles).
    Symlink {
        target_is_dir: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirState {
    Unloaded,
    Loading,
    Loaded,
    Error(String),
}

/// Git state of a tree row. The order is the severity: a folder shows the
/// greatest badge of its descendants (U > D > M > A > R > ?).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GitBadge {
    Untracked,
    Renamed,
    Added,
    Modified,
    Deleted,
    Conflict,
}

/// One visible row of the flattened tree (expanded folders only).
///
/// `more > 0` marks the «N more — filter to find» row that closes the
/// children of the truncated folder `node`; it is drawn at `depth`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlatRow {
    pub node: NodeId,
    pub depth: u16,
    pub more: u32,
}

/// What `fs-worker` found in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntryInfo {
    pub name: String,
    pub kind: EntryKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File { size: u64 },
    Dir,
    Symlink { target_is_dir: bool },
}

impl EntryKind {
    /// Folders (and links to folders) sort before files.
    pub fn sorts_as_dir(self) -> bool {
        matches!(
            self,
            EntryKind::Dir
                | EntryKind::Symlink {
                    target_is_dir: true
                }
        )
    }
}

/// Tree order: folders first, then files, alphabetical without regard to
/// case (ties broken by the exact name so the order is stable).
pub fn compare_entries(a: &DirEntryInfo, b: &DirEntryInfo) -> Ordering {
    b.kind
        .sorts_as_dir()
        .cmp(&a.kind.sorts_as_dir())
        .then_with(|| compare_names(&a.name, &b.name))
}

fn compare_names(a: &str, b: &str) -> Ordering {
    let lower = |s: &str| s.chars().flat_map(char::to_lowercase).collect::<String>();
    lower(a).cmp(&lower(b)).then_with(|| a.cmp(b))
}

impl FileTree {
    /// A tree rooted at `root`, with nothing listed yet.
    pub fn new(root: PathBuf, repo_root: Option<PathBuf>, generation: u64) -> Self {
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.to_string_lossy().into_owned());
        Self {
            root,
            repo_root,
            nodes: vec![Node {
                name,
                parent: None,
                kind: NodeKind::Dir {
                    state: DirState::Unloaded,
                    children: Vec::new(),
                    truncated: 0,
                },
                git: None,
            }],
            generation,
        }
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id as usize)
    }

    /// Absolute path of `id`.
    pub fn path(&self, id: NodeId) -> PathBuf {
        let mut names = Vec::new();
        let mut cur = Some(id);
        while let Some(n) = cur.and_then(|i| self.node(i)) {
            if n.parent.is_none() {
                break;
            }
            names.push(n.name.as_str());
            cur = n.parent;
        }
        let mut path = self.root.clone();
        for name in names.iter().rev() {
            path.push(name);
        }
        path
    }

    /// Path of `id` relative to the root, with `/` separators.
    pub fn relative_path(&self, id: NodeId) -> String {
        let mut names = Vec::new();
        let mut cur = Some(id);
        while let Some(n) = cur.and_then(|i| self.node(i)) {
            if n.parent.is_none() {
                break;
            }
            names.push(n.name.as_str());
            cur = n.parent;
        }
        names.reverse();
        names.join("/")
    }

    /// The node at `path` (absolute, under the root), if it was listed.
    pub fn find(&self, path: &Path) -> Option<NodeId> {
        let rel = path.strip_prefix(&self.root).ok()?;
        let mut id = ROOT;
        for part in rel.components() {
            let name = part.as_os_str().to_string_lossy();
            let NodeKind::Dir { children, .. } = &self.node(id)?.kind else {
                return None;
            };
            id = *children
                .iter()
                .find(|&&c| self.node(c).is_some_and(|n| n.name == name))?;
        }
        Some(id)
    }

    /// Whether `id` is still in the tree: each folder above it lists it (a
    /// relisting drops removed entries from their folder only).
    pub fn is_attached(&self, id: NodeId) -> bool {
        let mut cur = id;
        while let Some(parent) = self.node(cur).and_then(|n| n.parent) {
            let listed = matches!(
                self.node(parent).map(|n| &n.kind),
                Some(NodeKind::Dir { children, .. }) if children.contains(&cur)
            );
            if !listed {
                return false;
            }
            cur = parent;
        }
        cur == ROOT
    }

    /// Marks folder `id` as loading and returns its path for a `ListDir`
    /// request; `None` for anything but an unloaded or failed folder.
    pub fn begin_load(&mut self, id: NodeId) -> Option<PathBuf> {
        let NodeKind::Dir { state, .. } = &mut self.nodes.get_mut(id as usize)?.kind else {
            return None;
        };
        if !matches!(state, DirState::Unloaded | DirState::Error(_)) {
            return None;
        }
        *state = DirState::Loading;
        Some(self.path(id))
    }

    /// Marks a listed folder for relisting (watcher) and returns its path;
    /// its children stay visible until the new listing arrives.
    pub fn begin_reload(&mut self, id: NodeId) -> Option<PathBuf> {
        let NodeKind::Dir { state, .. } = &mut self.nodes.get_mut(id as usize)?.kind else {
            return None;
        };
        if *state == DirState::Unloaded {
            return None;
        }
        *state = DirState::Loading;
        Some(self.path(id))
    }

    /// Applies a `DirListed` answer to folder `id`. Children with the same
    /// name and kind keep their [`NodeId`] (and so their expansion and
    /// listing); the rest are new. `entries` must already be in tree order.
    pub fn apply_listing(
        &mut self,
        id: NodeId,
        entries: Result<Vec<DirEntryInfo>, String>,
        truncated: u32,
    ) {
        let Some(NodeKind::Dir { children, .. }) = self.nodes.get(id as usize).map(|n| &n.kind)
        else {
            return;
        };
        let entries = match entries {
            Ok(entries) => entries,
            Err(err) => {
                if let Some(Node {
                    kind: NodeKind::Dir { state, .. },
                    ..
                }) = self.nodes.get_mut(id as usize)
                {
                    *state = DirState::Error(err);
                }
                return;
            }
        };
        let old: HashMap<String, NodeId> = children
            .iter()
            .filter_map(|&c| Some((self.node(c)?.name.clone(), c)))
            .collect();
        let mut new_children = Vec::with_capacity(entries.len());
        for entry in entries {
            let reused = old
                .get(&entry.name)
                .copied()
                .filter(|&c| self.node(c).is_some_and(|n| same_kind(&n.kind, entry.kind)));
            let child = match reused {
                Some(c) => {
                    if let (Some(n), EntryKind::File { size }) =
                        (self.nodes.get_mut(c as usize), entry.kind)
                    {
                        n.kind = NodeKind::File { size };
                    }
                    c
                }
                None => {
                    let c = self.nodes.len() as NodeId;
                    self.nodes.push(Node {
                        name: entry.name,
                        parent: Some(id),
                        kind: node_kind(entry.kind),
                        git: None,
                    });
                    c
                }
            };
            new_children.push(child);
        }
        if let Some(Node {
            kind:
                NodeKind::Dir {
                    state,
                    children,
                    truncated: t,
                },
            ..
        }) = self.nodes.get_mut(id as usize)
        {
            *state = DirState::Loaded;
            *children = new_children;
            *t = truncated;
        }
    }

    /// Sets every node's badge from `badges` (relative path → badge, see
    /// [`badge_map`]); nodes not in it get none.
    pub fn apply_badges(&mut self, badges: &HashMap<String, GitBadge>) {
        for id in 1..self.nodes.len() {
            let badge = if badges.is_empty() {
                None
            } else {
                badges.get(&self.relative_path(id as NodeId)).copied()
            };
            if let Some(node) = self.nodes.get_mut(id) {
                node.git = badge;
            }
        }
    }

    /// Removes unreachable (orphan) nodes dropped by earlier relistings and
    /// compacts `self.nodes`, returning the old-to-new [`NodeId`] mapping when
    /// any node was removed (or `None` if all nodes were already reachable).
    pub fn compact(&mut self) -> Option<Vec<Option<NodeId>>> {
        let total = self.nodes.len();
        if total <= 1 {
            return None;
        }
        let mut reachable = vec![false; total];
        let mut stack = vec![ROOT];
        reachable[ROOT as usize] = true;
        let mut live_count = 1usize;
        while let Some(id) = stack.pop() {
            if let Some(NodeKind::Dir { children, .. }) =
                self.nodes.get(id as usize).map(|n| &n.kind)
            {
                for &child in children {
                    let idx = child as usize;
                    if idx < total && !reachable[idx] {
                        reachable[idx] = true;
                        live_count += 1;
                        stack.push(child);
                    }
                }
            }
        }
        if live_count == total {
            return None;
        }
        let mut remap = vec![None; total];
        let mut next_id: NodeId = 0;
        for (old_idx, &alive) in reachable.iter().enumerate() {
            if alive {
                remap[old_idx] = Some(next_id);
                next_id += 1;
            }
        }
        let old_nodes = std::mem::take(&mut self.nodes);
        let mut new_nodes = Vec::with_capacity(live_count);
        for (old_idx, mut node) in old_nodes.into_iter().enumerate() {
            if !reachable[old_idx] {
                continue;
            }
            node.parent = node
                .parent
                .and_then(|p| remap.get(p as usize).copied().flatten());
            if let NodeKind::Dir { children, .. } = &mut node.kind {
                for c in children.iter_mut() {
                    if let Some(mapped) = remap.get(*c as usize).copied().flatten() {
                        *c = mapped;
                    }
                }
            }
            new_nodes.push(node);
        }
        self.nodes = new_nodes;
        Some(remap)
    }

    /// The visible rows: the root's children at depth 0, and the children of
    /// every expanded, listed folder below it. Links are never entered.
    pub fn flatten(&self, expanded: &HashSet<NodeId>) -> Vec<FlatRow> {
        let mut rows = Vec::new();
        self.push_children(ROOT, 0, expanded, &mut rows);
        rows
    }

    fn push_children(
        &self,
        dir: NodeId,
        depth: u16,
        expanded: &HashSet<NodeId>,
        rows: &mut Vec<FlatRow>,
    ) {
        let Some(NodeKind::Dir {
            children,
            truncated,
            ..
        }) = self.node(dir).map(|n| &n.kind)
        else {
            return;
        };
        for &child in children {
            rows.push(FlatRow {
                node: child,
                depth,
                more: 0,
            });
            let is_dir = matches!(
                self.node(child).map(|n| &n.kind),
                Some(NodeKind::Dir { .. })
            );
            if is_dir && expanded.contains(&child) {
                self.push_children(child, depth.saturating_add(1), expanded, rows);
            }
        }
        if *truncated > 0 {
            rows.push(FlatRow {
                node: dir,
                depth,
                more: *truncated,
            });
        }
    }
}

impl GitBadge {
    /// The badge of a change kind.
    pub fn of(kind: crate::git::ChangeKind) -> Self {
        use crate::git::ChangeKind;
        match kind {
            ChangeKind::Untracked => GitBadge::Untracked,
            ChangeKind::Renamed => GitBadge::Renamed,
            ChangeKind::Added => GitBadge::Added,
            ChangeKind::Modified => GitBadge::Modified,
            ChangeKind::Deleted => GitBadge::Deleted,
            ChangeKind::Conflict => GitBadge::Conflict,
        }
    }

    /// The letter drawn on a file row.
    pub fn letter(self) -> &'static str {
        match self {
            GitBadge::Untracked => "?",
            GitBadge::Renamed => "R",
            GitBadge::Added => "A",
            GitBadge::Modified => "M",
            GitBadge::Deleted => "D",
            GitBadge::Conflict => "U",
        }
    }
}

/// Badges of the paths under `tree_root` (relative, `/` separators): each
/// changed file with its most severe side, and each folder above it with
/// the most severe badge of its descendants. Changes outside `tree_root`
/// are left out.
pub fn badge_map(tree_root: &Path, changes: &crate::git::RepoChanges) -> HashMap<String, GitBadge> {
    let mut map: HashMap<String, GitBadge> = HashMap::new();
    for change in &changes.files {
        let Some(badge) = [change.staged, change.unstaged]
            .into_iter()
            .flatten()
            .map(GitBadge::of)
            .max()
        else {
            continue;
        };
        let abs = changes.repo_root.join(&change.path);
        let Some(parts) = relative_parts(&abs, tree_root) else {
            continue;
        };
        for end in 1..=parts.len() {
            let key = parts[..end].join("/");
            let slot = map.entry(key).or_insert(badge);
            *slot = (*slot).max(badge);
        }
    }
    map
}

/// The components of `path` below `base`. On Windows the comparison
/// ignores case (git prints `C:/…`, the shell may report `c:\…`).
pub fn relative_parts(path: &Path, base: &Path) -> Option<Vec<String>> {
    let names = |p: &Path| -> Vec<String> {
        p.components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect()
    };
    let (path, base) = (names(path), names(base));
    if path.len() < base.len() {
        return None;
    }
    let same = |a: &String, b: &String| {
        if cfg!(windows) {
            a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
        } else {
            a == b
        }
    };
    path.iter()
        .zip(&base)
        .all(|(a, b)| same(a, b))
        .then(|| path[base.len()..].to_vec())
}

fn node_kind(kind: EntryKind) -> NodeKind {
    match kind {
        EntryKind::File { size } => NodeKind::File { size },
        EntryKind::Dir => NodeKind::Dir {
            state: DirState::Unloaded,
            children: Vec::new(),
            truncated: 0,
        },
        EntryKind::Symlink { target_is_dir } => NodeKind::Symlink { target_is_dir },
    }
}

fn same_kind(node: &NodeKind, entry: EntryKind) -> bool {
    match (node, entry) {
        (NodeKind::File { .. }, EntryKind::File { .. })
        | (NodeKind::Dir { .. }, EntryKind::Dir) => true,
        (NodeKind::Symlink { target_is_dir: a }, EntryKind::Symlink { target_is_dir: b }) => {
            *a == b
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> DirEntryInfo {
        DirEntryInfo {
            name: name.to_owned(),
            kind: EntryKind::File { size: 1 },
        }
    }

    fn dir(name: &str) -> DirEntryInfo {
        DirEntryInfo {
            name: name.to_owned(),
            kind: EntryKind::Dir,
        }
    }

    fn names(tree: &FileTree, rows: &[FlatRow]) -> Vec<String> {
        rows.iter()
            .map(|r| {
                let name = &tree.nodes[r.node as usize].name;
                if r.more > 0 {
                    format!("{}:+{}", r.depth, r.more)
                } else {
                    format!("{}:{name}", r.depth)
                }
            })
            .collect()
    }

    #[test]
    fn order_is_folders_first_then_case_insensitive() {
        let mut v = [
            file("b.txt"),
            dir("src"),
            file("A.txt"),
            dir("Docs"),
            file("a.txt"),
            DirEntryInfo {
                name: "link".to_owned(),
                kind: EntryKind::Symlink {
                    target_is_dir: true,
                },
            },
        ];
        v.sort_by(compare_entries);
        let got: Vec<_> = v.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(got, ["Docs", "link", "src", "A.txt", "a.txt", "b.txt"]);
    }

    #[test]
    fn flatten_follows_expansion_and_truncation() {
        let mut tree = FileTree::new(PathBuf::from("/r"), None, 1);
        assert_eq!(tree.begin_load(ROOT), Some(PathBuf::from("/r")));
        // Loading twice is refused.
        assert_eq!(tree.begin_load(ROOT), None);
        tree.apply_listing(ROOT, Ok(vec![dir("src"), file("a.rs")]), 0);
        let src = tree.find(Path::new("/r/src")).expect("src");
        let mut expanded = HashSet::new();
        assert_eq!(names(&tree, &tree.flatten(&expanded)), ["0:src", "0:a.rs"]);

        expanded.insert(src);
        // Expanded but not listed yet: no children.
        assert_eq!(names(&tree, &tree.flatten(&expanded)), ["0:src", "0:a.rs"]);
        assert_eq!(tree.begin_load(src), Some(PathBuf::from("/r").join("src")));
        tree.apply_listing(src, Ok(vec![file("main.rs")]), 7);
        assert_eq!(
            names(&tree, &tree.flatten(&expanded)),
            ["0:src", "1:main.rs", "1:+7", "0:a.rs"]
        );
        let main = tree.find(&PathBuf::from("/r").join("src").join("main.rs"));
        assert_eq!(
            main.map(|m| tree.relative_path(m)).as_deref(),
            Some("src/main.rs")
        );
    }

    #[test]
    fn relisting_keeps_ids_of_unchanged_entries() {
        let mut tree = FileTree::new(PathBuf::from("/r"), None, 1);
        tree.begin_load(ROOT);
        tree.apply_listing(ROOT, Ok(vec![dir("src"), file("a.rs"), file("b.rs")]), 0);
        let src = tree.find(Path::new("/r/src")).expect("src");
        let a = tree.find(Path::new("/r/a.rs")).expect("a");
        tree.begin_load(src);
        tree.apply_listing(src, Ok(vec![file("x.rs")]), 0);

        assert!(tree.begin_reload(ROOT).is_some());
        tree.apply_listing(ROOT, Ok(vec![dir("src"), file("a.rs"), file("c.rs")]), 0);
        assert_eq!(tree.find(Path::new("/r/src")), Some(src));
        assert_eq!(tree.find(Path::new("/r/a.rs")), Some(a));
        assert_eq!(tree.find(Path::new("/r/b.rs")), None);
        assert!(tree.find(Path::new("/r/c.rs")).is_some());
        // The expanded folder keeps its listing.
        let expanded = HashSet::from([src]);
        assert_eq!(
            names(&tree, &tree.flatten(&expanded)),
            ["0:src", "1:x.rs", "0:a.rs", "0:c.rs"]
        );
    }

    #[test]
    fn removed_folders_are_detached() {
        let mut tree = FileTree::new(PathBuf::from("/r"), None, 1);
        tree.begin_load(ROOT);
        tree.apply_listing(ROOT, Ok(vec![dir("a"), dir("b")]), 0);
        let a = tree.find(Path::new("/r/a")).expect("a");
        tree.begin_load(a);
        tree.apply_listing(a, Ok(vec![dir("inner")]), 0);
        let inner = tree.find(Path::new("/r/a/inner")).expect("inner");
        assert!(tree.is_attached(inner));
        tree.begin_reload(ROOT);
        tree.apply_listing(ROOT, Ok(vec![dir("b")]), 0);
        assert!(!tree.is_attached(a));
        assert!(!tree.is_attached(inner));
        assert!(tree.is_attached(ROOT));
    }

    #[test]
    fn listing_error_is_kept_and_can_be_retried() {
        let mut tree = FileTree::new(PathBuf::from("/r"), None, 1);
        tree.begin_load(ROOT);
        tree.apply_listing(ROOT, Err("access denied".to_owned()), 0);
        assert!(matches!(
            &tree.nodes[0].kind,
            NodeKind::Dir { state: DirState::Error(e), .. } if e == "access denied"
        ));
        assert!(tree.begin_load(ROOT).is_some());
    }

    #[test]
    fn badges_propagate_to_folders_inside_the_root() {
        use crate::git::{ChangeKind, FileChange, RepoChanges};
        let change = |path: &str, staged, unstaged| FileChange {
            path: path.to_owned(),
            old_path: None,
            staged,
            unstaged,
            staged_stat: None,
            unstaged_stat: None,
        };
        let changes = RepoChanges {
            repo_root: PathBuf::from("/repo"),
            files: vec![
                change("src/a.rs", None, Some(ChangeKind::Modified)),
                change("src/ui/b.rs", Some(ChangeKind::Added), None),
                change("src/ui/c.rs", None, Some(ChangeKind::Untracked)),
                change("src/gone.rs", Some(ChangeKind::Deleted), None),
                change("docs/x.md", None, Some(ChangeKind::Conflict)),
                // Both sides: the most severe wins.
                change(
                    "lib.rs",
                    Some(ChangeKind::Added),
                    Some(ChangeKind::Modified),
                ),
            ],
        };
        let map = badge_map(Path::new("/repo"), &changes);
        assert_eq!(map["src/a.rs"], GitBadge::Modified);
        assert_eq!(map["src/ui"], GitBadge::Added);
        assert_eq!(map["src"], GitBadge::Deleted);
        assert_eq!(map["docs"], GitBadge::Conflict);
        assert_eq!(map["lib.rs"], GitBadge::Modified);
        // A tree rooted in a subfolder sees paths relative to it, and
        // nothing from outside.
        let map = badge_map(Path::new("/repo/src"), &changes);
        assert_eq!(map["ui/c.rs"], GitBadge::Untracked);
        assert_eq!(map["ui"], GitBadge::Added);
        assert!(!map.contains_key("docs"));

        let mut tree = FileTree::new(PathBuf::from("/repo/src"), None, 1);
        tree.begin_load(ROOT);
        tree.apply_listing(ROOT, Ok(vec![dir("ui"), file("a.rs"), file("z.rs")]), 0);
        tree.apply_badges(&map);
        let badge = |tree: &FileTree, p: &str| {
            tree.find(&Path::new("/repo/src").join(p))
                .and_then(|n| tree.nodes[n as usize].git)
        };
        assert_eq!(badge(&tree, "ui"), Some(GitBadge::Added));
        assert_eq!(badge(&tree, "a.rs"), Some(GitBadge::Modified));
        assert_eq!(badge(&tree, "z.rs"), None);
        tree.apply_badges(&HashMap::new());
        assert_eq!(badge(&tree, "a.rs"), None);
    }

    #[test]
    fn badges_order_by_severity() {
        use GitBadge::*;
        let mut all = [Modified, Untracked, Conflict, Added, Deleted, Renamed];
        all.sort();
        assert_eq!(
            all,
            [Untracked, Renamed, Added, Modified, Deleted, Conflict]
        );
    }
}
