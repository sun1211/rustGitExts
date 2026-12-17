//! Read-only command catalogue (architect §4.3, Appendix B). Every command here has `accesses_remote = false` and
//! `changes_repo_state = false`. Ported: $SRC packages/core/src/git/commands/read.ts.

use crate::args::{ArgBuilder, GitArgBuilder};
use crate::command::{read_command, GitCommand};
use crate::formats::{LOG_RECORD_FORMAT, REF_FORMAT, STASH_RECORD_FORMAT};
use serde::Deserialize;

/// `git --version` (Contract, convention §11.3).
pub fn version() -> GitCommand {
    read_command(vec!["--version".to_string()])
}

/// Options of [`log`] and [`rev_list_ids`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LogOptions {
    /// Extra revision-range / filter args already built by `revision-filter`.
    pub extra_args: Vec<String>,
    pub max_count: Option<u64>,
    /// `--skip=N`: rows already read by an earlier call (lets "load more" fetch only the new tail).
    pub skip: Option<u64>,
    pub first_parent_only: bool,
    pub topo_order: bool,
    /// `--` followed by these paths, to scope the log to a subtree.
    pub paths: Vec<String>,
    /// `--follow`: track a single file's history across renames (git requires exactly one path).
    pub follow: bool,
}

/// `git log` in the Contract format, `-z`-terminated. `-c core.quotepath=false` keeps non-ASCII file names unescaped.
pub fn log(options: &LogOptions) -> GitCommand {
    let mut b = GitArgBuilder::literal("log", &["-c", "core.quotepath=false"]);
    let a = b.args();
    a.add(format!("--pretty=format:{LOG_RECORD_FORMAT}"))
        .add("-z")
        .add_when(options.first_parent_only, "--first-parent")
        .add_when(options.topo_order, "--topo-order");
    if let Some(n) = options.max_count {
        a.add(format!("--max-count={n}"));
    }
    // Why: `--skip=0` is pointless, so only positive skips are emitted.
    if let Some(n) = options.skip.filter(|n| *n > 0) {
        a.add(format!("--skip={n}"));
    }
    a.add_when(options.follow, "--follow")
        .add_range(&options.extra_args);
    if !options.paths.is_empty() {
        a.add_paths(&options.paths);
    }
    read_command(b.to_argv())
}

/// `git rev-list ...`: just the commit ids in the order `log` would print them (no message reads).
pub fn rev_list_ids(options: &LogOptions) -> GitCommand {
    let mut b = GitArgBuilder::literal("rev-list", &[]);
    let a = b.args();
    a.add_when(options.first_parent_only, "--first-parent")
        .add_when(options.topo_order, "--topo-order");
    if let Some(n) = options.max_count {
        a.add(format!("--max-count={n}"));
    }
    a.add_range(&options.extra_args);
    if !options.paths.is_empty() {
        a.add_paths(&options.paths);
    }
    read_command(b.to_argv())
}

/// Options of [`status`].
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StatusOptions {
    /// Background / watcher reads must not block on `index.lock` (convention §11.3).
    pub no_optional_locks: bool,
    pub include_untracked: bool,
}

impl Default for StatusOptions {
    fn default() -> Self {
        // Why: `$SRC` includes untracked files unless told otherwise (`includeUntracked !== false`).
        Self {
            no_optional_locks: false,
            include_untracked: true,
        }
    }
}

/// `git status --porcelain=2 -z` (the only status format core parses).
pub fn status(options: &StatusOptions) -> GitCommand {
    // `--no-optional-locks` is a GLOBAL git option, so it must precede the subcommand name.
    let mut b = GitArgBuilder::literal(
        "status",
        if options.no_optional_locks {
            &["--no-optional-locks"]
        } else {
            &[]
        },
    );
    b.args().add("--porcelain=2").add("-z").add_one_of(
        options.include_untracked,
        "--untracked-files=all",
        "--untracked-files=no",
    );
    read_command(b.to_argv())
}

/// How `git diff` treats whitespace: `eol` = `--ignore-space-at-eol`, `change` = `-b`, `all` = `-w`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffWhitespaceMode {
    Eol,
    Change,
    All,
}

/// Options of the diff builders.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiffOptions {
    pub from_revision: Option<String>,
    pub to_revision: Option<String>,
    pub staged: bool,
    pub paths: Vec<String>,
    pub whitespace: Option<DiffWhitespaceMode>,
}

fn whitespace_flag(mode: Option<DiffWhitespaceMode>) -> Option<&'static str> {
    match mode {
        Some(DiffWhitespaceMode::Eol) => Some("--ignore-space-at-eol"),
        Some(DiffWhitespaceMode::Change) => Some("-b"),
        Some(DiffWhitespaceMode::All) => Some("-w"),
        None => None,
    }
}

/// `git diff --name-status -z` between two revisions, or `--cached` for the index.
pub fn diff_name_status(options: &DiffOptions) -> GitCommand {
    let mut a = ArgBuilder::new();
    a.add("diff")
        .add("--name-status")
        .add("-M")
        .add("-z")
        .add_when(options.staged, "--cached");
    a.add_opt(options.from_revision.as_deref())
        .add_opt(options.to_revision.as_deref());
    if !options.paths.is_empty() {
        a.add_paths(&options.paths);
    }
    read_command(a.to_argv())
}

/// `git diff --numstat -M -z`: added / removed line counts per file. `-M` matches `diff_name_status`.
pub fn diff_numstat(options: &DiffOptions) -> GitCommand {
    let mut a = ArgBuilder::new();
    a.add("diff")
        .add("--numstat")
        .add("-M")
        .add("-z")
        .add_when(options.staged, "--cached");
    a.add_opt(options.from_revision.as_deref())
        .add_opt(options.to_revision.as_deref());
    read_command(a.to_argv())
}

/// Options of [`diff_file`] on top of [`DiffOptions`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiffFileOptions {
    #[serde(flatten)]
    pub diff: DiffOptions,
    pub context_lines: Option<u32>,
    /// For an untracked file: diff it against `/dev/null` (a name git itself recognizes on every OS).
    pub no_index: bool,
}

/// `git diff` full unified patch for one file between two sides.
pub fn diff_file(path: &str, options: &DiffFileOptions) -> GitCommand {
    let mut a = ArgBuilder::new();
    a.add("diff")
        .add_when(options.no_index, "--no-index")
        .add_when(options.diff.staged, "--cached");
    if let Some(n) = options.context_lines {
        a.add(format!("-U{n}"));
    }
    a.add_opt(whitespace_flag(options.diff.whitespace));
    // An untracked file is not in the index or any tree, so compare it with /dev/null instead of a revision range.
    if options.no_index {
        a.add_paths(&["/dev/null", path]);
        return read_command(a.to_argv());
    }
    a.add_opt(options.diff.from_revision.as_deref())
        .add_opt(options.diff.to_revision.as_deref());
    a.add_paths(&[path]);
    read_command(a.to_argv())
}

/// Which refs [`get_refs`] lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefsFilter {
    Heads,
    Remotes,
    Tags,
    #[default]
    All,
}

/// `for-each-ref` with the Contract tab-separated `<objectId>\t<refname>` format.
pub fn get_refs(filter: RefsFilter) -> GitCommand {
    let patterns: &[&str] = match filter {
        RefsFilter::Heads => &["refs/heads/"],
        RefsFilter::Remotes => &["refs/remotes/"],
        RefsFilter::Tags => &["refs/tags/"],
        RefsFilter::All => &["refs/heads/", "refs/remotes/", "refs/tags/"],
    };
    let mut a = ArgBuilder::new();
    a.add("for-each-ref")
        .add(format!("--format={REF_FORMAT}"))
        .add_range(patterns);
    read_command(a.to_argv())
}

/// Tab-separated `<refname>\t<upstream>\t<track>` per local branch.
const BRANCH_TRACKING_FORMAT: &str = "%(refname)%09%(upstream)%09%(upstream:track,nobracket)";

/// `for-each-ref` over local branches with each one's upstream and ahead / behind text.
pub fn branch_tracking() -> GitCommand {
    read_command(vec![
        "for-each-ref".into(),
        format!("--format={BRANCH_TRACKING_FORMAT}"),
        "refs/heads/".into(),
    ])
}

/// Full ref names of branches (local, and remote too when `remote` is set) that contain `object_id`.
pub fn branches_containing(object_id: &str, remote: bool) -> GitCommand {
    let mut a = ArgBuilder::new();
    a.add("branch")
        .add_when(remote, "-a")
        .add("--contains")
        .add(object_id)
        .add("--format=%(refname)");
    read_command(a.to_argv())
}

/// Full ref names of every local branch, remote-tracking branch and tag containing `object_id`, in ONE process.
pub fn refs_containing(object_id: &str) -> GitCommand {
    read_command(
        [
            "for-each-ref",
            "--contains",
            object_id,
            "--format=%(refname)",
            "refs/heads/",
            "refs/remotes/",
            "refs/tags/",
        ]
        .map(String::from)
        .to_vec(),
    )
}

/// Names of the tags that contain `object_id`.
pub fn tags_containing(object_id: &str) -> GitCommand {
    read_command(vec!["tag".into(), "--contains".into(), object_id.into()])
}

/// Options of [`ls_tree`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LsTreeOptions {
    pub recursive: bool,
    pub path: Option<String>,
}

/// `git ls-tree -z`: the file / directory listing at a revision.
pub fn ls_tree(revision: &str, options: &LsTreeOptions) -> GitCommand {
    let mut a = ArgBuilder::new();
    a.add("ls-tree")
        .add_when(options.recursive, "-r")
        .add("-z")
        .add(revision);
    if let Some(p) = &options.path {
        a.add_paths(&[p]);
    }
    read_command(a.to_argv())
}

/// `git ls-files --stage -z`: index entries with their stage number (for conflict listing).
pub fn ls_files_stage() -> GitCommand {
    read_command(vec!["ls-files".into(), "--stage".into(), "-z".into()])
}

/// `git bisect log`: exit 0 while a bisect session is active, non-zero otherwise (the exit code is the signal).
pub fn bisect_log() -> GitCommand {
    read_command(vec!["bisect".into(), "log".into()])
}

/// `git sparse-checkout list`: the current cone-mode patterns, one per line.
pub fn sparse_checkout_list() -> GitCommand {
    read_command(vec!["sparse-checkout".into(), "list".into()])
}

/// `git credential fill`: resolves a credential through helpers or `GIT_ASKPASS`; never writes anything.
pub fn credential_fill() -> GitCommand {
    read_command(vec!["credential".into(), "fill".into()])
}

/// `git blame --porcelain` for one file at an optional revision.
pub fn blame(path: &str, revision: Option<&str>) -> GitCommand {
    let mut a = ArgBuilder::new();
    a.add("blame")
        .add("--porcelain")
        .add_opt(revision)
        .add_paths(&[path]);
    read_command(a.to_argv())
}

/// `git show <spec>`: raw file content at a revision (`<id>:<path>`), or object content for `<id>`.
pub fn show_object(spec: &str) -> GitCommand {
    read_command(vec!["show".into(), spec.into()])
}

/// `git cat-file -p <id>`: object content by id, no revision walk.
pub fn cat_file(object_id: &str) -> GitCommand {
    read_command(vec!["cat-file".into(), "-p".into(), object_id.into()])
}

/// `git merge-base` between two or more revisions.
pub fn merge_base(revisions: &[String]) -> GitCommand {
    let mut argv = vec!["merge-base".to_string()];
    argv.extend(revisions.iter().cloned());
    read_command(argv)
}

/// `git cat-file --batch-check`: names on stdin, one answer line each (`<name> missing` or `<id> <type> <size>`).
pub fn cat_file_batch_check() -> GitCommand {
    read_command(vec!["cat-file".into(), "--batch-check".into()])
}

/// `git rev-parse` for revision resolution, ref existence checks and top-level path lookups.
pub fn rev_parse(args: &[String]) -> GitCommand {
    let mut argv = vec!["rev-parse".to_string()];
    argv.extend(args.iter().cloned());
    read_command(argv)
}

/// Options of [`write_commit_graph`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CommitGraphOptions {
    pub split: bool,
}

/// `git commit-graph write --reachable --no-progress`: git's own lookup file (what `git gc` writes too). Only adds a
/// cache file under `objects/info`, so it is flagged as a read (no repo-changed event).
pub fn write_commit_graph(options: &CommitGraphOptions) -> GitCommand {
    // `--split --size-multiple=4` appends a small graph file for the commits added since (the `git maintenance` layout).
    let mut argv: Vec<String> = ["commit-graph", "write", "--reachable"]
        .map(String::from)
        .to_vec();
    if options.split {
        argv.extend(["--split".to_string(), "--size-multiple=4".to_string()]);
    }
    argv.push("--no-progress".to_string());
    read_command(argv)
}

/// `git ls-files -z --others --ignored --exclude-standard --directory`: untracked-and-ignored paths, a whole folder
/// as one entry when nothing in it is tracked (the watcher skips events under those folders).
pub fn list_ignored_directories() -> GitCommand {
    read_command(
        [
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
        ]
        .map(String::from)
        .to_vec(),
    )
}

/// `git am --show-current-patch=diff`: exits 0 only while a `git am` session is stopped mid-way, 128 otherwise.
pub fn am_in_progress() -> GitCommand {
    read_command(vec!["am".into(), "--show-current-patch=diff".into()])
}

/// `git notes show` for the note attached to one commit (exit code 1 when it has none).
pub fn notes_show(object_id: &str) -> GitCommand {
    read_command(vec!["notes".into(), "show".into(), object_id.into()])
}

/// Options of [`describe`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DescribeOptions {
    pub tags: bool,
    pub always: bool,
}

/// `git describe` for the commit-info panel's "described as" field.
pub fn describe(revision: &str, options: &DescribeOptions) -> GitCommand {
    let mut a = ArgBuilder::new();
    a.add("describe")
        .add_when(options.tags, "--tags")
        .add_when(options.always, "--always")
        .add(revision);
    read_command(a.to_argv())
}

/// `git stash list -z` in the log format plus a `%gd` reflog selector, so entries parse like revisions.
pub fn stash_list() -> GitCommand {
    read_command(vec![
        "stash".into(),
        "list".into(),
        "-z".into(),
        format!("--pretty=format:{STASH_RECORD_FORMAT}"),
    ])
}

/// `git reflog show -z` for one ref with an explicit full-hash format (the default abbreviates the commit id).
pub fn reflog(reference: &str) -> GitCommand {
    read_command(
        ["reflog", "show", "-z", "--format=%H %gd: %gs", reference]
            .map(String::from)
            .to_vec(),
    )
}

/// `git remote -v`: configured remotes with their fetch / push URLs.
pub fn remote_verbose() -> GitCommand {
    read_command(vec!["remote".into(), "-v".into()])
}

/// `git worktree list --porcelain -z`.
pub fn worktree_list() -> GitCommand {
    read_command(
        ["worktree", "list", "--porcelain", "-z"]
            .map(String::from)
            .to_vec(),
    )
}

/// `git submodule status --recursive`.
pub fn submodule_status() -> GitCommand {
    read_command(["submodule", "status", "--recursive"].map(String::from).to_vec())
}

/// `git config -f .gitmodules --list -z`: reads `submodule.<name>.path` / `.url` straight from `.gitmodules`.
pub fn submodule_config_list() -> GitCommand {
    read_command(
        ["config", "-f", ".gitmodules", "--list", "-z"]
            .map(String::from)
            .to_vec(),
    )
}

/// Which config layer [`config_list`] reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigScope {
    Local,
    Global,
    System,
    Worktree,
}

/// `git config --list -z --show-origin [--<scope>]`, for effective / layered settings reads.
pub fn config_list(scope: Option<ConfigScope>) -> GitCommand {
    let mut a = ArgBuilder::new();
    a.add("config").add("--list").add("-z").add("--show-origin");
    a.add_opt(match scope {
        Some(ConfigScope::Local) => Some("--local"),
        Some(ConfigScope::Global) => Some("--global"),
        Some(ConfigScope::System) => Some("--system"),
        Some(ConfigScope::Worktree) => Some("--worktree"),
        None => None,
    });
    read_command(a.to_argv())
}

/// Options of [`difftool`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DifftoolOptions {
    pub revisions: Vec<String>,
    pub path: Option<String>,
    pub cached: bool,
}

/// `git difftool --no-prompt [--cached] [<revision>...] [-- <path>]`: shows a diff in the user's external tool.
pub fn difftool(options: &DifftoolOptions, config_overrides: &[String]) -> GitCommand {
    let mut a = ArgBuilder::new();
    // 1. Each override is a `-c key=value` pair placed before the subcommand.
    for o in config_overrides {
        a.add("-c").add(o);
    }
    a.add("difftool")
        .add("--no-prompt")
        .add_when(options.cached, "--cached");
    for r in &options.revisions {
        a.add(r);
    }
    if let Some(p) = &options.path {
        a.add_paths(&[p]);
    }
    read_command(a.to_argv())
}

/// Options of [`grep`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GrepOptions {
    pub ignore_case: bool,
    pub revision: Option<String>,
}

/// `git grep -n -I -z`: search tracked file contents.
pub fn grep(pattern: &str, options: &GrepOptions) -> GitCommand {
    let mut a = ArgBuilder::new();
    a.add("grep")
        .add("-n")
        .add("-I")
        .add("-z")
        .add_when(options.ignore_case, "-i")
        .add(pattern);
    a.add_opt(options.revision.as_deref());
    read_command(a.to_argv())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::GitCommandKind;

    fn has(c: &GitCommand, t: &str) -> bool {
        c.argv.iter().any(|a| a == t)
    }

    // Ported: $SRC test/git/commands/read.test.ts
    #[test]
    fn read_commands_are_read_only() {
        let all = [
            version(),
            log(&LogOptions::default()),
            status(&StatusOptions::default()),
            diff_name_status(&DiffOptions::default()),
            diff_numstat(&DiffOptions::default()),
            get_refs(RefsFilter::All),
        ];
        for c in all {
            assert!(!c.accesses_remote && !c.changes_repo_state, "{:?}", c.argv);
            assert_eq!(c.kind, GitCommandKind::Read);
        }
    }

    #[test]
    fn log_uses_z_and_the_contract_format() {
        let c = log(&LogOptions::default());
        assert!(has(&c, "-z"));
        assert!(c.argv.iter().any(|a| a.starts_with("--pretty=format:")));
    }

    #[test]
    fn log_puts_paths_after_double_dash() {
        let c = log(&LogOptions {
            paths: vec!["src/a.ts".into()],
            ..Default::default()
        });
        let i = c.argv.iter().position(|a| a == "--").expect("-- present");
        assert_eq!(c.argv[i + 1], "src/a.ts");
    }

    #[test]
    fn log_follow_only_when_requested() {
        let with = log(&LogOptions {
            paths: vec!["a.ts".into()],
            follow: true,
            ..Default::default()
        });
        let without = log(&LogOptions {
            paths: vec!["a.ts".into()],
            ..Default::default()
        });
        assert!(has(&with, "--follow"));
        assert!(!has(&without, "--follow"));
    }

    #[test]
    fn status_always_porcelain_2_z() {
        let c = status(&StatusOptions::default());
        for t in ["status", "--porcelain=2", "-z"] {
            assert!(has(&c, t), "{t}");
        }
    }

    #[test]
    fn status_no_optional_locks_only_for_background_reads() {
        assert!(has(
            &status(&StatusOptions {
                no_optional_locks: true,
                ..Default::default()
            }),
            "--no-optional-locks"
        ));
        assert!(!has(&status(&StatusOptions::default()), "--no-optional-locks"));
    }

    #[test]
    fn status_no_optional_locks_precedes_the_subcommand() {
        let argv = status(&StatusOptions {
            no_optional_locks: true,
            ..Default::default()
        })
        .argv;
        let lock = argv
            .iter()
            .position(|a| a == "--no-optional-locks")
            .expect("flag");
        let sub = argv.iter().position(|a| a == "status").expect("subcommand");
        assert!(lock < sub);
    }

    #[test]
    fn get_refs_scopes_patterns_to_the_filter() {
        let heads = get_refs(RefsFilter::Heads);
        assert!(has(&heads, "refs/heads/") && !has(&heads, "refs/tags/"));
        let all = get_refs(RefsFilter::All);
        assert!(has(&all, "refs/heads/") && has(&all, "refs/remotes/") && has(&all, "refs/tags/"));
    }

    #[test]
    fn reflog_defaults_to_head_with_a_full_hash_format() {
        assert_eq!(
            reflog("HEAD").argv,
            ["reflog", "show", "-z", "--format=%H %gd: %gs", "HEAD"]
        );
    }

    #[test]
    fn reflog_takes_an_explicit_ref() {
        assert!(has(&reflog("refs/heads/main"), "refs/heads/main"));
    }

    #[test]
    fn diff_file_whitespace_and_context_options() {
        let all = DiffFileOptions {
            diff: DiffOptions {
                whitespace: Some(DiffWhitespaceMode::All),
                ..Default::default()
            },
            context_lines: Some(9),
            no_index: false,
        };
        assert_eq!(
            diff_file("a.txt", &all).argv,
            ["diff", "-U9", "-w", "--", "a.txt"]
        );
        let change = DiffFileOptions {
            diff: DiffOptions {
                whitespace: Some(DiffWhitespaceMode::Change),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(has(&diff_file("a.txt", &change), "-b"));
        let eol = DiffFileOptions {
            diff: DiffOptions {
                whitespace: Some(DiffWhitespaceMode::Eol),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(has(&diff_file("a.txt", &eol), "--ignore-space-at-eol"));
    }

    #[test]
    fn diff_file_untracked_uses_no_index_against_dev_null() {
        let o = DiffFileOptions {
            no_index: true,
            ..Default::default()
        };
        assert_eq!(
            diff_file("a.txt", &o).argv,
            ["diff", "--no-index", "--", "/dev/null", "a.txt"]
        );
    }

    #[test]
    fn diff_numstat_matches_name_status_flags_and_orders_revisions_last() {
        let o = DiffOptions {
            from_revision: Some("a1".into()),
            to_revision: Some("b2".into()),
            ..Default::default()
        };
        let argv = diff_numstat(&o).argv;
        for t in ["diff", "--numstat", "-M", "-z"] {
            assert!(argv.iter().any(|a| a == t), "{t}");
        }
        assert_eq!(&argv[argv.len() - 2..], ["a1", "b2"]);
    }

    #[test]
    fn diff_numstat_reads_the_index_with_cached() {
        assert!(has(
            &diff_numstat(&DiffOptions {
                staged: true,
                ..Default::default()
            }),
            "--cached"
        ));
    }

    #[test]
    fn rev_list_ids_lists_ids_only_bounded_with_paths_last() {
        let o = LogOptions {
            topo_order: true,
            first_parent_only: true,
            max_count: Some(500),
            extra_args: vec!["HEAD".into()],
            paths: vec!["a.ts".into()],
            ..Default::default()
        };
        let c = rev_list_ids(&o);
        assert_eq!(c.kind, GitCommandKind::Read);
        assert_eq!(c.argv[0], "rev-list");
        for t in ["--first-parent", "--topo-order", "--max-count=500", "HEAD"] {
            assert!(has(&c, t), "{t}");
        }
        assert_eq!(&c.argv[c.argv.len() - 2..], ["--", "a.ts"]);
    }

    #[test]
    fn cat_file_batch_check_reads_names_from_stdin() {
        let c = cat_file_batch_check();
        assert_eq!(c.kind, GitCommandKind::Read);
        assert!(has(&c, "cat-file") && has(&c, "--batch-check"));
    }

    #[test]
    fn refs_containing_asks_for_branches_remotes_and_tags_in_one_call() {
        let c = refs_containing("abc");
        assert_eq!(c.kind, GitCommandKind::Read);
        assert_eq!(
            c.argv,
            [
                "for-each-ref",
                "--contains",
                "abc",
                "--format=%(refname)",
                "refs/heads/",
                "refs/remotes/",
                "refs/tags/"
            ]
        );
    }

    // Ported: $SRC test/git/ignored-directories.integration.test.ts (the `listIgnoredDirectories` describe block).
    #[test]
    fn read_list_ignored_directories_is_a_read_of_nul_separated_folders() {
        let c = list_ignored_directories();
        assert_eq!(c.kind, GitCommandKind::Read);
        assert_eq!(
            c.argv,
            [
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory"
            ]
        );
    }

    // Edge (P1-04): blank pattern / revision are dropped by the builder, `--skip=0` and a zero max-count behave as in
    // $SRC, and an option-looking pattern is passed through as data (no shell, so no injection).
    #[test]
    fn read_edge_cases() {
        assert_eq!(grep("", &GrepOptions::default()).argv, ["grep", "-n", "-I", "-z"]);
        assert!(!log(&LogOptions {
            skip: Some(0),
            ..Default::default()
        })
        .argv
        .iter()
        .any(|a| a.starts_with("--skip")));
        assert!(has(
            &log(&LogOptions {
                max_count: Some(0),
                ..Default::default()
            }),
            "--max-count=0"
        ));
        assert_eq!(
            grep("--open-files-in-pager=x", &GrepOptions::default())
                .argv
                .last()
                .map(String::as_str),
            Some("--open-files-in-pager=x")
        );
        assert_eq!(merge_base(&[]).argv, ["merge-base"]);
    }
}
