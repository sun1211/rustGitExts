//! The rows of the left panel's tree, as data. Spec: `apps/desktop/src/renderer/browse/left-panel/repo-objects-tree.tsx`
//! (node ids, grouping, sorting, empty sentences, search) and `apps/desktop/e2e/left-panel.test.ts` ("structure",
//! "search and category toggles"); pictures `003-browse-commit-selected`. No drawing here: the panel draws these rows, and
//! every decision (what is open, what matches, what is hidden) is a function tested below.

use std::collections::{BTreeMap, BTreeSet};

use gx_git_model::models::refs::RefKind;
use gx_git_model::models::{BranchTracking, GitRef, Remote, Stash, Submodule, Worktree};

/// The six roots, in the original's order (`CATEGORY_ORDER`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Root {
    Branches,
    Remotes,
    Tags,
    Stashes,
    Worktrees,
    Submodules,
}

impl Root {
    pub const ALL: [Root; 6] = [
        Root::Branches,
        Root::Remotes,
        Root::Tags,
        Root::Stashes,
        Root::Worktrees,
        Root::Submodules,
    ];

    /// Slug used in node ids (`root:branches`).
    pub fn slug(self) -> &'static str {
        match self {
            Root::Branches => "branches",
            Root::Remotes => "remotes",
            Root::Tags => "tags",
            Root::Stashes => "stashes",
            Root::Worktrees => "worktrees",
            Root::Submodules => "submodules",
        }
    }

    /// The label as written in the data; the panel draws it upper-case (`.sidebar-section`).
    pub fn title(self) -> &'static str {
        match self {
            Root::Branches => "Branches",
            Root::Remotes => "Remotes",
            Root::Tags => "Tags",
            Root::Stashes => "Stashes",
            Root::Worktrees => "Worktrees",
            Root::Submodules => "Submodules",
        }
    }

    /// The sentence of an empty section; only stashes, worktrees and submodules have one (`buildEmptySectionNode`), the other
    /// roots stay bare headers.
    pub fn empty_text(self) -> Option<&'static str> {
        match self {
            Root::Stashes => Some("No stashes"),
            Root::Worktrees => Some("No additional worktrees"),
            Root::Submodules => Some("No submodules"),
            Root::Branches | Root::Remotes | Root::Tags => None,
        }
    }

    /// Label of the button next to the empty sentence (worktrees and submodules only).
    pub fn empty_action(self) -> Option<&'static str> {
        match self {
            Root::Worktrees => Some("Add Worktree…"),
            Root::Submodules => Some("Add Submodule…"),
            _ => None,
        }
    }
}

/// What the tree is built from: the refs and the repository overview (`refs.load`).
pub struct SidebarInput<'a> {
    pub refs: &'a [GitRef],
    pub remotes: &'a [Remote],
    pub stashes: &'a [Stash],
    /// `git worktree list`; the first entry is the main worktree and is not shown.
    pub worktrees: &'a [Worktree],
    pub submodules: &'a [Submodule],
    pub tracking: &'a [BranchTracking],
    /// The checked-out branch, when there is one.
    pub current_branch: Option<&'a str>,
}

/// UI-only state of the tree: what is open, the search text, which categories are hidden.
#[derive(Clone, Debug)]
pub struct SidebarState {
    pub filter: String,
    /// Ids of the open nodes. Every root starts open (the mac design shows every section open, `defaultExpanded(true)`);
    /// folders and remotes start closed.
    expanded: BTreeSet<String>,
    hidden: BTreeSet<Root>,
}

impl Default for SidebarState {
    fn default() -> Self {
        Self {
            filter: String::new(),
            expanded: Root::ALL.iter().map(|r| format!("root:{}", r.slug())).collect(),
            hidden: BTreeSet::new(),
        }
    }
}

impl SidebarState {
    /// Opens a closed node and closes an open one.
    pub fn toggle(&mut self, node_id: &str) {
        if !self.expanded.remove(node_id) {
            self.expanded.insert(node_id.to_owned());
        }
    }

    /// Hides exactly these categories (what was remembered).
    pub fn set_hidden(&mut self, hidden: BTreeSet<Root>) {
        self.hidden = hidden;
    }

    /// Shows a hidden category and hides a shown one (the toggles in the footer).
    pub fn toggle_category(&mut self, root: Root) {
        if !self.hidden.remove(&root) {
            self.hidden.insert(root);
        }
    }

    /// Opens a node; an open one stays open.
    pub fn open(&mut self, node_id: &str) {
        self.expanded.insert(node_id.to_owned());
    }

    /// Shows a category; a shown one stays shown.
    pub fn show_category(&mut self, root: Root) {
        self.hidden.remove(&root);
    }

    pub fn is_expanded(&self, node_id: &str) -> bool {
        self.expanded.contains(node_id)
    }

    pub fn is_hidden(&self, root: Root) -> bool {
        self.hidden.contains(&root)
    }
}

/// What a row is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowKind {
    Root(Root),
    Folder,
    Remote,
    Branch,
    RemoteBranch,
    Tag,
    Stash,
    Worktree,
    Submodule,
    /// The sentence of an empty section.
    Empty(Root),
}

/// One row of the tree, top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The original's node id (`root:tags`, `folder:branch:feature`, `branch:feature/x`, `remote-branch:origin/main`, ...).
    pub id: String,
    pub kind: RowKind,
    /// Nesting level: a root is 0, its children 1.
    pub depth: u8,
    pub label: String,
    /// Has a twisty (a root with children, a folder, a remote with branches).
    pub expandable: bool,
    pub expanded: bool,
    /// The checked-out local branch.
    pub current: bool,
    /// `↑1 ↓2` next to a branch that differs from its upstream.
    pub badge: Option<String>,
}

impl Row {
    pub fn new(id: String, kind: RowKind, depth: u8, label: String) -> Self {
        Self {
            id,
            kind,
            depth,
            label,
            expandable: false,
            expanded: false,
            current: false,
            badge: None,
        }
    }
}

/// A node of a slash-separated name tree.
#[derive(Default)]
struct Node {
    children: BTreeMap<String, Node>,
    /// The full name when a ref ends here.
    full_name: Option<String>,
}

/// Inserts `name` into `tree`, one node per `/` segment.
fn insert(tree: &mut Node, name: &str) {
    let mut node = tree;
    for segment in name.split('/') {
        node = node.children.entry(segment.to_owned()).or_default();
    }
    node.full_name = Some(name.to_owned());
}

/// True when `name` contains the (lower-cased) search text; an empty search matches everything.
fn matches(name: &str, needle: &str) -> bool {
    needle.is_empty() || name.to_lowercase().contains(needle)
}

/// `↑1 ↓2` for a branch that is ahead and/or behind its upstream; `None` when it is level or has no upstream.
fn tracking_badge(info: Option<&BranchTracking>) -> Option<String> {
    let info = info?;
    let mut parts = Vec::new();
    // 1. Ahead first, then behind, like the original's `getTrackingBadge`.
    if info.ahead > 0 {
        parts.push(format!("↑{}", info.ahead));
    }
    if info.behind > 0 {
        parts.push(format!("↓{}", info.behind));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

/// The rows of the tree for `input` in `state`.
pub fn rows(input: &SidebarInput<'_>, state: &SidebarState) -> Vec<Row> {
    let needle = state.filter.trim().to_lowercase();
    let searching = !needle.is_empty();
    let mut out = Vec::new();
    for root in Root::ALL {
        // 1. A hidden category is not drawn at all.
        if state.is_hidden(root) {
            continue;
        }
        let mut body = Vec::new();
        root_rows(root, input, state, &needle, &mut body);
        // 2. While searching, a category without a match disappears instead of showing empty.
        if searching && body.is_empty() {
            continue;
        }
        // 3. Without a search an empty stash/worktree/submodule section shows its sentence.
        if body.is_empty() && !searching {
            if let Some(text) = root.empty_text() {
                body.push(Row::new(
                    format!("empty:{}", root.slug()),
                    RowKind::Empty(root),
                    1,
                    text.to_owned(),
                ));
            }
        }
        let id = format!("root:{}", root.slug());
        let mut row = Row::new(id.clone(), RowKind::Root(root), 0, root.title().to_owned());
        row.expandable = !body.is_empty();
        // 4. A search opens everything so the matches are visible (`allIds(nodes)`).
        row.expanded = row.expandable && (searching || state.is_expanded(&id));
        let open = row.expanded;
        out.push(row);
        if open {
            out.extend(body);
        }
    }
    out
}

/// Appends the rows under `root` to `out`.
fn root_rows(root: Root, input: &SidebarInput<'_>, state: &SidebarState, needle: &str, out: &mut Vec<Row>) {
    let searching = !needle.is_empty();
    match root {
        Root::Branches => {
            let mut tree = Node::default();
            for r in input
                .refs
                .iter()
                .filter(|r| r.kind == RefKind::Head && matches(&r.name, needle))
            {
                insert(&mut tree, &r.name);
            }
            let spec = TreeSpec {
                scope: "branch",
                leaf_kind: RowKind::Branch,
                leaf_id_prefix: "branch:",
                current: input.current_branch,
                tracking: input.tracking,
                force_open: searching,
            };
            tree_rows(&tree, &spec, state, "", 1, out);
        }
        Root::Remotes => {
            // One row per configured remote (even without branches), each with its own name tree; `HEAD` aliases are not
            // branches.
            for remote in input.remotes {
                let mut tree = Node::default();
                let own_prefix = format!("{}/", remote.name);
                for r in input.refs.iter().filter(|r| {
                    r.kind == RefKind::Remote
                        && r.remote == remote.name
                        && !r.name.ends_with("/HEAD")
                        && matches(&r.name, needle)
                }) {
                    insert(&mut tree, r.name.strip_prefix(&own_prefix).unwrap_or(&r.name));
                }
                let id = format!("remote:{}", remote.name);
                let mut row = Row::new(id.clone(), RowKind::Remote, 1, remote.name.clone());
                row.expandable = !tree.children.is_empty();
                row.expanded = row.expandable && (searching || state.is_expanded(&id));
                let open = row.expanded;
                out.push(row);
                if open {
                    let scope = format!("remote-{}", remote.name);
                    let leaf_id_prefix = format!("remote-branch:{}/", remote.name);
                    let spec = TreeSpec {
                        scope: &scope,
                        leaf_kind: RowKind::RemoteBranch,
                        leaf_id_prefix: &leaf_id_prefix,
                        current: None,
                        tracking: &[],
                        force_open: searching,
                    };
                    tree_rows(&tree, &spec, state, "", 2, out);
                }
            }
        }
        Root::Tags => {
            let mut tree = Node::default();
            // The peeled `^{}` entry of an annotated tag is not a row of its own.
            for r in input
                .refs
                .iter()
                .filter(|r| r.kind == RefKind::Tag && !r.is_dereference && matches(&r.name, needle))
            {
                insert(&mut tree, &r.name);
            }
            let spec = TreeSpec {
                scope: "tag",
                leaf_kind: RowKind::Tag,
                leaf_id_prefix: "tag:",
                current: None,
                tracking: &[],
                force_open: searching,
            };
            tree_rows(&tree, &spec, state, "", 1, out);
        }
        Root::Stashes => {
            for stash in input.stashes.iter().filter(|s| matches(&s.message, needle)) {
                // An empty message falls back to the selector, like the original.
                let label = if stash.message.is_empty() {
                    &stash.reflog_selector
                } else {
                    &stash.message
                };
                out.push(Row::new(
                    format!("stash:{}", stash.reflog_selector),
                    RowKind::Stash,
                    1,
                    label.clone(),
                ));
            }
        }
        Root::Worktrees => {
            // `git worktree list` lists the main worktree first; the sidebar shows only the additional ones.
            for worktree in input
                .worktrees
                .iter()
                .skip(1)
                .filter(|w| matches(&w.path, needle))
            {
                let label = worktree
                    .path
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or(&worktree.path);
                out.push(Row::new(
                    format!("worktree:{}", worktree.path),
                    RowKind::Worktree,
                    1,
                    label.to_owned(),
                ));
            }
        }
        Root::Submodules => {
            for submodule in input
                .submodules
                .iter()
                .filter(|s| matches(s.path.as_str(), needle))
            {
                out.push(Row::new(
                    format!("submodule:{}", submodule.path.as_str()),
                    RowKind::Submodule,
                    1,
                    submodule.path.as_str().to_owned(),
                ));
            }
        }
    }
}

/// What every level of one name tree shares.
struct TreeSpec<'a> {
    /// Id scope of the folders (`branch`, `tag`, `remote-origin`).
    scope: &'a str,
    leaf_kind: RowKind,
    /// Id of a leaf = this prefix + the name below the remote/root (`branch:`, `remote-branch:origin/`, `tag:`).
    leaf_id_prefix: &'a str,
    /// The checked-out branch (only for local branches).
    current: Option<&'a str>,
    tracking: &'a [BranchTracking],
    /// While searching every folder is open.
    force_open: bool,
}

/// Appends the rows of a name tree: folders first, then leaves, each group sorted without regard to case.
/// `prefix` is the path down to `node` (`feature/` for the children of `feature`).
fn tree_rows(
    node: &Node,
    spec: &TreeSpec<'_>,
    state: &SidebarState,
    prefix: &str,
    depth: u8,
    out: &mut Vec<Row>,
) {
    let mut entries: Vec<(&String, &Node)> = node.children.iter().collect();
    // Folders (nodes with children) before leaves; ties by lower-cased name.
    entries.sort_by_key(|(name, child)| (child.children.is_empty(), name.to_lowercase()));
    for (name, child) in entries {
        // 1. A leaf is one ref; its id carries the full name.
        if child.children.is_empty() {
            let full = child
                .full_name
                .clone()
                .unwrap_or_else(|| format!("{prefix}{name}"));
            let mut row = Row::new(
                format!("{}{full}", spec.leaf_id_prefix),
                spec.leaf_kind.clone(),
                depth,
                name.clone(),
            );
            if spec.leaf_kind == RowKind::Branch {
                row.current = spec.current == Some(full.as_str());
                row.badge = tracking_badge(spec.tracking.iter().find(|t| t.name == full));
            }
            out.push(row);
            continue;
        }
        // 2. A folder: its id is the path down to it; its children are one level deeper.
        let path = format!("{prefix}{name}");
        let id = format!("folder:{}:{path}", spec.scope);
        let mut row = Row::new(id.clone(), RowKind::Folder, depth, name.clone());
        row.expandable = true;
        row.expanded = spec.force_open || state.is_expanded(&id);
        let open = row.expanded;
        out.push(row);
        if open {
            tree_rows(child, spec, state, &format!("{path}/"), depth + 1, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::models::refs::create_git_ref;
    use gx_git_model::primitives::{parse_object_id, ObjectId};

    fn id() -> ObjectId {
        parse_object_id("0123456789abcdef0123456789abcdef01234567").expect("an object id")
    }

    /// The refs of the reference repository (`TempRepo::demo`): `main`, `feature/login`, remote `origin` with both, tags
    /// `v1.0` and `v1.1` (annotated, so it also has a peeled `^{}` entry).
    fn demo_refs() -> Vec<GitRef> {
        vec![
            create_git_ref(id(), "refs/heads/main", ""),
            create_git_ref(id(), "refs/heads/feature/login", ""),
            create_git_ref(id(), "refs/remotes/origin/main", "origin"),
            create_git_ref(id(), "refs/remotes/origin/feature/login", "origin"),
            create_git_ref(id(), "refs/tags/v1.0", ""),
            create_git_ref(id(), "refs/tags/v1.1", ""),
            create_git_ref(id(), "refs/tags/v1.1^{}", ""),
        ]
    }

    fn origin() -> Vec<Remote> {
        vec![Remote {
            name: "origin".into(),
            fetch_url: "https://example.com/demo.git".into(),
            push_url: None,
            color: None,
        }]
    }

    fn stashes() -> Vec<Stash> {
        vec![Stash {
            index: 0,
            reflog_selector: "stash@{0}".into(),
            message: "On main: WIP on app".into(),
            object_id: id(),
        }]
    }

    /// The reference repository with everything the overview carries; tests override single fields.
    struct Fixture {
        refs: Vec<GitRef>,
        remotes: Vec<Remote>,
        stashes: Vec<Stash>,
        tracking: Vec<BranchTracking>,
    }

    impl Fixture {
        fn demo() -> Self {
            Self {
                refs: demo_refs(),
                remotes: origin(),
                stashes: stashes(),
                tracking: vec![],
            }
        }

        fn rows(&self, state: &SidebarState) -> Vec<Row> {
            rows(
                &SidebarInput {
                    refs: &self.refs,
                    remotes: &self.remotes,
                    stashes: &self.stashes,
                    worktrees: &[],
                    submodules: &[],
                    tracking: &self.tracking,
                    current_branch: Some("main"),
                },
                state,
            )
        }
    }

    /// Indented labels, one per row.
    fn summary(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| format!("{}{}", "  ".repeat(usize::from(r.depth)), r.label))
            .collect()
    }

    fn ids(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.id.as_str()).collect()
    }

    /// Reference picture 003: six roots in the original's order, folders and remotes closed, the empty roots with their
    /// sentence, `git worktree list`'s main entry not shown.
    #[test]
    fn the_reference_repository_shows_these_rows() {
        let rows = Fixture::demo().rows(&SidebarState::default());
        assert_eq!(
            summary(&rows),
            [
                "Branches",
                "  feature",
                "  main",
                "Remotes",
                "  origin",
                "Tags",
                "  v1.0",
                "  v1.1",
                "Stashes",
                "  On main: WIP on app",
                "Worktrees",
                "  No additional worktrees",
                "Submodules",
                "  No submodules",
            ]
        );
        assert_eq!(
            ids(&rows),
            [
                "root:branches",
                "folder:branch:feature",
                "branch:main",
                "root:remotes",
                "remote:origin",
                "root:tags",
                "tag:v1.0",
                "tag:v1.1",
                "root:stashes",
                "stash:stash@{0}",
                "root:worktrees",
                "empty:worktrees",
                "root:submodules",
                "empty:submodules",
            ]
        );
    }

    /// Spec: the roots appear "in the original's order: Branches, Remotes, Tags, Stashes, Worktrees, Submodules".
    #[test]
    fn roots_keep_the_originals_order() {
        let rows = Fixture::demo().rows(&SidebarState::default());
        let roots: Vec<&str> = rows
            .iter()
            .filter(|r| r.depth == 0)
            .map(|r| r.id.as_str())
            .collect();
        assert_eq!(
            roots,
            [
                "root:branches",
                "root:remotes",
                "root:tags",
                "root:stashes",
                "root:worktrees",
                "root:submodules"
            ]
        );
    }

    /// Spec: the current branch is bold and the others are not; only a local branch can be current.
    #[test]
    fn only_the_checked_out_branch_is_current() {
        let rows = Fixture::demo().rows(&SidebarState::default());
        let current: Vec<&str> = rows.iter().filter(|r| r.current).map(|r| r.id.as_str()).collect();
        assert_eq!(current, ["branch:main"]);
    }

    /// Spec: "slash-named ones grouped in folders that start collapsed"; a leaf shows just its last segment and keeps the full
    /// name in its id (`branch:feature/x`).
    #[test]
    fn a_folder_opens_to_its_children() {
        let mut state = SidebarState::default();
        let fixture = Fixture::demo();
        assert!(!ids(&fixture.rows(&state)).contains(&"branch:feature/login"));
        state.toggle("folder:branch:feature");
        let rows = fixture.rows(&state);
        assert_eq!(&summary(&rows)[1..4], ["  feature", "    login", "  main"]);
        assert_eq!(rows[2].id, "branch:feature/login");
        // closing it again restores the reference rows
        state.toggle("folder:branch:feature");
        assert_eq!(summary(&fixture.rows(&state))[2], "  main");
    }

    /// Spec: "lists remotes with their branches": `remote-branch:origin/main`, grouped in folders like local branches
    /// (`folder:remote-origin:feature`), the remote's `HEAD` alias left out.
    #[test]
    fn a_remote_lists_its_branches_under_its_own_prefix() {
        let mut fixture = Fixture::demo();
        fixture
            .refs
            .push(create_git_ref(id(), "refs/remotes/origin/HEAD", "origin"));
        let mut state = SidebarState::default();
        state.toggle("remote:origin");
        state.toggle("folder:remote-origin:feature");
        let rows = fixture.rows(&state);
        let remote_ids: Vec<&str> = rows
            .iter()
            .filter(|r| {
                matches!(r.kind, RowKind::Remote | RowKind::RemoteBranch)
                    || r.id.starts_with("folder:remote-")
            })
            .map(|r| r.id.as_str())
            .collect();
        assert_eq!(
            remote_ids,
            [
                "remote:origin",
                "folder:remote-origin:feature",
                "remote-branch:origin/feature/login",
                "remote-branch:origin/main"
            ]
        );
    }

    /// Spec: the twisty closes a root; its rows disappear and the root stays.
    #[test]
    fn a_closed_root_hides_its_rows() {
        let mut state = SidebarState::default();
        state.toggle("root:tags");
        let tree = summary(&Fixture::demo().rows(&state));
        assert!(tree.contains(&"Tags".to_owned()));
        assert!(!tree.iter().any(|l| l.contains("v1.0")));
    }

    /// Spec: peeled tag entries (`v1.1^{}`) are not rows of their own.
    #[test]
    fn dereferenced_tags_are_not_listed() {
        let rows = Fixture::demo().rows(&SidebarState::default());
        assert_eq!(rows.iter().filter(|r| r.kind == RowKind::Tag).count(), 2);
    }

    /// Spec "search and category toggles": the search box filters every category, expands the matches and hides categories
    /// with no match; it is not case sensitive and reaches tags.
    #[test]
    fn search_expands_matches_and_hides_the_rest() {
        let fixture = Fixture::demo();
        let mut state = SidebarState {
            filter: "login".into(),
            ..Default::default()
        };
        // `origin` stays a row, with its `feature` folder open (the original's `buildRemotes` keeps every remote)
        assert_eq!(
            summary(&fixture.rows(&state)),
            [
                "Branches",
                "  feature",
                "    login",
                "Remotes",
                "  origin",
                "    feature",
                "      login"
            ]
        );
        state.filter = "V1.0".into();
        let rows = fixture.rows(&state);
        assert_eq!(ids(&rows)[0], "root:remotes");
        assert!(ids(&rows).contains(&"tag:v1.0"));
        assert!(!ids(&rows).contains(&"tag:v1.1"));
        assert!(!ids(&rows).contains(&"root:stashes"));
    }

    /// The original hides a root with no match while searching: here nothing matches `zzz` but the remote row stays, so the
    /// only root left is Remotes.
    #[test]
    fn a_search_without_matches_leaves_only_what_the_original_keeps() {
        let state = SidebarState {
            filter: "zzz".into(),
            ..Default::default()
        };
        let rows = Fixture::demo().rows(&state);
        assert_eq!(ids(&rows), ["root:remotes", "remote:origin"]);
        let mut fixture = Fixture::demo();
        fixture.remotes.clear();
        assert!(fixture.rows(&state).is_empty());
    }

    /// Spec: the toggles show and hide each category.
    #[test]
    fn a_hidden_category_is_gone() {
        let fixture = Fixture::demo();
        let mut state = SidebarState::default();
        state.toggle_category(Root::Remotes);
        let rows = fixture.rows(&state);
        assert!(!ids(&rows).contains(&"root:remotes"));
        assert!(!ids(&rows).contains(&"remote:origin"));
        assert!(ids(&rows).contains(&"root:tags"));
        state.toggle_category(Root::Remotes);
        assert!(ids(&fixture.rows(&state)).contains(&"root:remotes"));
    }

    /// Spec: "shows ahead/behind next to a branch that differs from its upstream"; level or upstream-less branches show none.
    #[test]
    fn a_branch_that_differs_from_its_upstream_shows_arrows() {
        let mut fixture = Fixture::demo();
        fixture.tracking = vec![
            BranchTracking {
                name: "main".into(),
                upstream: Some("origin/main".into()),
                ahead: 2,
                behind: 1,
                is_upstream_gone: false,
            },
            BranchTracking {
                name: "feature/login".into(),
                upstream: Some("origin/feature/login".into()),
                ahead: 0,
                behind: 0,
                is_upstream_gone: false,
            },
        ];
        let rows = fixture.rows(&SidebarState::default());
        let main = rows.iter().find(|r| r.id == "branch:main").expect("main row");
        assert_eq!(main.badge.as_deref(), Some("↑2 ↓1"));
        fixture.tracking[0].behind = 0;
        let rows = fixture.rows(&SidebarState::default());
        assert_eq!(
            rows.iter()
                .find(|r| r.id == "branch:main")
                .expect("main row")
                .badge
                .as_deref(),
            Some("↑2")
        );
        fixture.tracking.clear();
        let rows = fixture.rows(&SidebarState::default());
        assert!(rows.iter().all(|r| r.badge.is_none()));
    }

    /// Worktrees skip the main entry; a stash with an empty message falls back to its selector; submodules show their path.
    #[test]
    fn worktrees_stashes_and_submodules_read_like_the_original() {
        let worktree = |path: &str| Worktree {
            path: path.into(),
            head_object_id: None,
            branch: None,
            is_bare: false,
            is_detached: false,
            is_locked: false,
            lock_reason: None,
            is_prunable: false,
            prune_reason: None,
        };
        let worktrees = [worktree("/work/main"), worktree("/work/wt-branch")];
        let silent = [Stash {
            index: 0,
            reflog_selector: "stash@{0}".into(),
            message: String::new(),
            object_id: id(),
        }];
        let rows = rows(
            &SidebarInput {
                refs: &[],
                remotes: &[],
                stashes: &silent,
                worktrees: &worktrees,
                submodules: &[],
                tracking: &[],
                current_branch: None,
            },
            &SidebarState::default(),
        );
        assert_eq!(
            ids(&rows),
            [
                "root:branches",
                "root:remotes",
                "root:tags",
                "root:stashes",
                "stash:stash@{0}",
                "root:worktrees",
                "worktree:/work/wt-branch",
                "root:submodules",
                "empty:submodules"
            ]
        );
        assert_eq!(rows[4].label, "stash@{0}");
        assert_eq!(rows[6].label, "wt-branch");
        // an empty Branches/Remotes/Tags root is a bare header with no twisty
        assert!(!rows[0].expandable);
    }
}
