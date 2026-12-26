//! Local-mutation command catalogue (architect §4.3, Appendix B). Commands here change the repository but never
//! touch the network (`accesses_remote = false`). A few "action" commands that only write files outside refs/index
//! are classified as reads exactly as in the original, so they do not invalidate caches or fire change events.
//! Ported: $SRC packages/core/src/git/commands/local-mutations.ts.

use crate::args::{js_trim, ArgBuilder, ArgError, GitArgBuilder, GitConfigItem};
use crate::command::{mutate_command, read_command, GitCommand};
use gx_git_model::literal_pathspec;
use serde::Deserialize;

/// Builds a mutating command from literal tokens that never need blank-skipping (the TS array form).
fn m(tokens: &[&str]) -> GitCommand {
    mutate_command(tokens.iter().map(|t| (*t).to_string()).collect())
}

/// `[sub-command…, name?]`: the TS `[..., ...(name !== undefined ? [name] : [])]` form (no blank skipping).
fn m_opt(tokens: &[&str], name: Option<&str>) -> GitCommand {
    let mut argv: Vec<String> = tokens.iter().map(|t| (*t).to_string()).collect();
    argv.extend(name.map(String::from));
    mutate_command(argv)
}

// ---------------------------------------------------------------------------
// Staging
// ---------------------------------------------------------------------------

/// Picked file names as pathspecs that mean only themselves: git would read `a[1].txt` as a pattern and also take `a1.txt`.
fn literal(paths: &[String]) -> Vec<String> {
    paths.iter().map(|path| literal_pathspec(path)).collect()
}

/// `git add -- <paths>`.
pub fn stage_files(paths: &[String]) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("add").add_paths(&literal(paths));
    mutate_command(b.to_argv())
}

/// `git restore --staged -- <paths>`: unstages without touching the working tree.
pub fn unstage_files(paths: &[String]) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("restore").add("--staged").add_paths(&literal(paths));
    mutate_command(b.to_argv())
}

/// `git update-index --[no-]assume-unchanged -- <paths>`.
pub fn assume_unchanged_files(paths: &[String], assume_unchanged: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("update-index")
        .add_one_of(assume_unchanged, "--assume-unchanged", "--no-assume-unchanged")
        .add_paths(paths);
    mutate_command(b.to_argv())
}

/// `git update-index --[no-]skip-worktree -- <paths>`.
pub fn skip_worktree_files(paths: &[String], skip: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("update-index")
        .add_one_of(skip, "--skip-worktree", "--no-skip-worktree")
        .add_paths(paths);
    mutate_command(b.to_argv())
}

/// `git rm --cached -- <path>`: stop tracking a file without deleting it from the working tree.
pub fn stop_tracking_file(path: &str) -> GitCommand {
    m(&["rm", "--cached", "--", &literal_pathspec(path)])
}

/// `git checkout [<revision>] -- <paths>` (discard working-tree changes to specific files).
pub fn checkout_files(paths: &[String], revision: Option<&str>) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("checkout").add_opt(revision).add_paths(&literal(paths));
    mutate_command(b.to_argv())
}

// ---------------------------------------------------------------------------
// Commit
// ---------------------------------------------------------------------------

/// Options of [`commit`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CommitOptions {
    pub amend: bool,
    pub sign_off: bool,
    pub author: Option<String>,
    /// Path of a file already holding the message (core writes it before running the command).
    pub message_file: Option<String>,
    pub no_verify: bool,
    /// `None` = git's configured default; `Some(true/false)` forces signing on/off.
    pub gpg_sign: Option<bool>,
    pub gpg_key_id: Option<String>,
    pub allow_empty: bool,
    pub reset_author: bool,
}

/// `git commit -F <messageFile> ...`: the message always goes through a file, never `-m`.
pub fn commit(options: &CommitOptions) -> GitCommand {
    let mut b = GitArgBuilder::literal("commit", &[]);
    let key_id = options.gpg_key_id.as_deref().unwrap_or("");
    let author = options.author.as_deref().unwrap_or("");
    let a = b.args();
    a.add_when(options.amend, "--amend")
        // `--no-verify` only by explicit user choice (convention §11.4); hooks run by default.
        .add_when(options.no_verify, "--no-verify")
        .add_when(options.sign_off, "--signoff")
        .add_when(!author.is_empty(), format!("--author={author}"))
        .add_when(options.gpg_sign == Some(false), "--no-gpg-sign")
        .add_when(options.gpg_sign == Some(true) && key_id.is_empty(), "--gpg-sign")
        .add_when(
            options.gpg_sign == Some(true) && !key_id.is_empty(),
            format!("--gpg-sign={key_id}"),
        )
        .add_when(options.message_file.is_some(), "-F")
        .add_opt(options.message_file.as_deref())
        .add_when(options.allow_empty, "--allow-empty")
        // `--reset-author` only makes sense together with `--amend`.
        .add_when(options.reset_author && options.amend, "--reset-author");
    mutate_command(b.to_argv())
}

/// Kind of [`commit_fixup`].
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FixupKind {
    Fixup,
    Squash,
    Amend,
}

/// `git commit --fixup|--squash=<rev> --no-edit` (`--fixup=amend:<rev>` also rewords).
pub fn commit_fixup(revision: &str, kind: FixupKind) -> GitCommand {
    let flag = match kind {
        FixupKind::Squash => format!("--squash={revision}"),
        FixupKind::Amend => format!("--fixup=amend:{revision}"),
        FixupKind::Fixup => format!("--fixup={revision}"),
    };
    mutate_command(vec!["commit".into(), flag, "--no-edit".into()])
}

// ---------------------------------------------------------------------------
// Branches, checkout, tags
// ---------------------------------------------------------------------------

/// How to treat uncommitted local changes before a checkout (Original: `LocalChangesAction`).
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum LocalChangesAction {
    #[default]
    DontChange,
    Merge,
    Reset,
    Stash,
}

/// Options of [`checkout_branch`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CheckoutBranchOptions {
    pub remote: bool,
    pub local_changes: LocalChangesAction,
    pub new_branch_name: Option<String>,
    /// With `new_branch_name`: `-B` (reset the branch if it exists) instead of `-b`.
    pub reset_if_exists: bool,
}

/// `git checkout [--merge|--force] [-b|-B <new>] [--track] <branchName>`.
pub fn checkout_branch(branch_name: &str, options: &CheckoutBranchOptions) -> GitCommand {
    let mut b = GitArgBuilder::literal("checkout", &[]);
    let a = b.args();
    a.add_when(options.local_changes == LocalChangesAction::Merge, "--merge")
        .add_when(options.local_changes == LocalChangesAction::Reset, "--force");
    if let Some(new_name) = options.new_branch_name.as_deref() {
        a.add_one_of(options.reset_if_exists, "-B", "-b").add(new_name);
        a.add_when(options.remote, "--track");
    }
    a.add(branch_name);
    mutate_command(b.to_argv())
}

/// `git checkout [--merge|--force] <revision>`: a bare revision (detached HEAD).
pub fn checkout_revision(revision: &str, local_changes: LocalChangesAction) -> GitCommand {
    let mut b = GitArgBuilder::literal("checkout", &[]);
    b.args()
        .add_when(local_changes == LocalChangesAction::Merge, "--merge")
        .add_when(local_changes == LocalChangesAction::Reset, "--force")
        .add(revision);
    mutate_command(b.to_argv())
}

/// `git branch [-f] <name> <startPoint>`, or `git checkout -b <name> <startPoint>` when `checkout`.
/// `force` cannot be combined with `checkout` (the original ignores it then).
pub fn create_branch(name: &str, start_point: &str, checkout: bool, force: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    if checkout {
        b.add("checkout").add("-b").add(name).add(start_point);
    } else {
        b.add("branch").add_when(force, "-f").add(name).add(start_point);
    }
    mutate_command(b.to_argv())
}

/// `git checkout --orphan <name> [<startPoint>]`.
pub fn create_orphan_branch(name: &str, start_point: Option<&str>) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("checkout").add("--orphan").add(name).add_opt(start_point);
    mutate_command(b.to_argv())
}

/// `git branch -m <name> <newName>`.
pub fn rename_branch(name: &str, new_name: &str) -> GitCommand {
    m(&["branch", "-m", name, new_name])
}

/// Options of [`delete_branches`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeleteBranchesOptions {
    pub force: bool,
    pub is_remote: bool,
}

/// `git branch --delete [--force] [--remotes] <names…>`. Confirmation for unmerged branches is core's job (§11.4).
pub fn delete_branches(names: &[String], options: &DeleteBranchesOptions) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("branch")
        .add("--delete")
        .add_when(options.force, "--force")
        .add_when(options.is_remote, "--remotes")
        .add_range(names);
    mutate_command(b.to_argv())
}

/// How [`create_tag`] creates the tag.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TagOperation {
    #[default]
    Lightweight,
    Annotate,
    SignDefaultKey,
    SignSpecificKey,
}

/// Options of [`create_tag`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CreateTagOptions {
    pub operation: TagOperation,
    pub force: bool,
    pub message_file: Option<String>,
    pub sign_key_id: Option<String>,
}

/// `git tag [-f] [-a|-s|-u <key>] [-F <messageFile>] <name> -- <objectId>`.
pub fn create_tag(name: &str, object_id: &str, options: &CreateTagOptions) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("tag").add_when(options.force, "-f");
    match options.operation {
        TagOperation::Lightweight => {}
        TagOperation::Annotate => {
            b.add("-a");
        }
        TagOperation::SignDefaultKey => {
            b.add("-s");
        }
        // The original passes `-u <key>` as ONE token ("-u KEY"); kept so the argv stays byte-equal.
        TagOperation::SignSpecificKey => {
            b.add(format!("-u {}", options.sign_key_id.as_deref().unwrap_or("")));
        }
    }
    b.add_when(options.message_file.is_some(), "-F")
        .add_opt(options.message_file.as_deref());
    b.add(js_trim(name)).add("--").add(object_id);
    mutate_command(b.to_argv())
}

/// `git tag -d <names…>`.
pub fn delete_tags(names: &[String]) -> GitCommand {
    let mut argv = vec!["tag".to_string(), "-d".to_string()];
    argv.extend(names.iter().cloned());
    mutate_command(argv)
}

// ---------------------------------------------------------------------------
// Reset, clean
// ---------------------------------------------------------------------------

/// Mode of [`reset`].
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
    Keep,
    Merge,
}

/// Options of [`reset`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ResetOptions {
    pub commit: Option<String>,
    pub path: Option<String>,
}

/// `git reset --<mode> [<commit>] [-- <path>]`.
pub fn reset(mode: ResetMode, options: &ResetOptions) -> GitCommand {
    let flag = match mode {
        ResetMode::Soft => "--soft",
        ResetMode::Mixed => "--mixed",
        ResetMode::Hard => "--hard",
        ResetMode::Keep => "--keep",
        ResetMode::Merge => "--merge",
    };
    let mut b = ArgBuilder::new();
    b.add("reset").add(flag).add_opt(options.commit.as_deref());
    if let Some(path) = options.path.as_ref() {
        b.add_paths(std::slice::from_ref(path));
    }
    mutate_command(b.to_argv())
}

/// Which files [`clean`] removes.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CleanMode {
    #[default]
    OnlyNonIgnored,
    OnlyIgnored,
    All,
}

/// Options of [`clean`]. `dry_run` defaults to TRUE: a preview always comes before the destructive run (§11.4).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CleanOptions {
    pub dry_run: bool,
    pub directories: bool,
    pub paths: Vec<String>,
    pub exclude: Vec<String>,
}

impl Default for CleanOptions {
    fn default() -> Self {
        Self {
            dry_run: true,
            directories: false,
            paths: Vec::new(),
            exclude: Vec::new(),
        }
    }
}

/// `git clean [-X|-x] [-d] [--dry-run|-f] [-e <pattern>]… [-- <paths>]`.
pub fn clean(mode: CleanMode, options: &CleanOptions) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("clean");
    // Only-ignored → -X, all → -x, only-non-ignored → nothing (blank is skipped by `add`).
    b.add_one_of(
        mode == CleanMode::OnlyIgnored,
        "-X",
        if mode == CleanMode::All { "-x" } else { "" },
    );
    b.add_when(options.directories, "-d");
    b.add_one_of(options.dry_run, "--dry-run", "-f");
    for pattern in &options.exclude {
        // `-e <pattern>` keeps matching files even though `clean` would otherwise remove them.
        b.add("-e").add(pattern);
    }
    b.add_paths(&options.paths);
    mutate_command(b.to_argv())
}

// ---------------------------------------------------------------------------
// Stash
// ---------------------------------------------------------------------------

/// Options of [`stash_save`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StashSaveOptions {
    pub untracked: bool,
    pub keep_index: bool,
    pub staged_only: bool,
    pub message: Option<String>,
    pub selected_files: Vec<String>,
}

/// `git stash push [-u] [-k] [-S] [-m <message>] [-- <files>]`.
pub fn stash_save(options: &StashSaveOptions) -> GitCommand {
    let message = options.message.as_deref().unwrap_or("");
    let mut b = ArgBuilder::new();
    b.add("stash")
        .add("push")
        .add_when(options.untracked, "-u")
        .add_when(options.keep_index, "-k")
        .add_when(options.staged_only, "-S")
        .add_when(!message.is_empty(), "-m")
        .add_when(!message.is_empty(), message)
        .add_paths(&literal(&options.selected_files));
    mutate_command(b.to_argv())
}

/// `git stash apply [<name>]`.
pub fn stash_apply(name: Option<&str>) -> GitCommand {
    m_opt(&["stash", "apply"], name)
}

/// `git stash pop [<name>]`.
pub fn stash_pop(name: Option<&str>) -> GitCommand {
    m_opt(&["stash", "pop"], name)
}

/// `git stash drop [<name>]`.
pub fn stash_drop(name: Option<&str>) -> GitCommand {
    m_opt(&["stash", "drop"], name)
}

// ---------------------------------------------------------------------------
// Cherry-pick, revert, merge, rebase (local part: no network)
// ---------------------------------------------------------------------------

/// Options of [`cherry_pick`]. `commit` defaults to true (only an explicit `false` adds `--no-commit`).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CherryPickOptions {
    pub commit: bool,
    pub mainline_parent: Option<i64>,
    pub add_reference: bool,
}

impl Default for CherryPickOptions {
    fn default() -> Self {
        Self {
            commit: true,
            mainline_parent: None,
            add_reference: false,
        }
    }
}

/// `git cherry-pick [--no-commit] [-x] [-m <n>] <objectId>`.
pub fn cherry_pick(object_id: &str, options: &CherryPickOptions) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("cherry-pick")
        .add_when(!options.commit, "--no-commit")
        .add_when(options.add_reference, "-x")
        .add_when(options.mainline_parent.is_some(), "-m")
        .add_opt(options.mainline_parent.map(|n| n.to_string()).as_deref())
        .add(object_id);
    mutate_command(b.to_argv())
}

/// Options of [`revert`]. `auto_commit` defaults to true.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RevertOptions {
    pub auto_commit: bool,
    pub mainline_parent: Option<i64>,
}

impl Default for RevertOptions {
    fn default() -> Self {
        Self {
            auto_commit: true,
            mainline_parent: None,
        }
    }
}

/// `git revert [--no-commit] [-m <n>] <objectId>`.
pub fn revert(object_id: &str, options: &RevertOptions) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("revert")
        .add_when(!options.auto_commit, "--no-commit")
        .add_when(options.mainline_parent.is_some(), "-m")
        .add_opt(options.mainline_parent.map(|n| n.to_string()).as_deref())
        .add(object_id);
    mutate_command(b.to_argv())
}

/// Options of [`merge_branch`]. `allow_fast_forward` defaults to true (only `false` adds `--no-ff`).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MergeOptions {
    pub allow_fast_forward: bool,
    pub squash: bool,
    pub no_commit: bool,
    pub strategy: Option<String>,
    pub allow_unrelated_histories: bool,
    pub message_file: Option<String>,
    /// `-m <message>`: the merge commit's message as one argument. The original hands a typed message to git as a file (`-F`), but
    /// `git merge -F -` cannot read stdin and core writes no temp files, so the words travel in argv (never through a shell). A blank
    /// message is no message.
    pub message: Option<String>,
    /// `--log=<n>`: append up to n one-line summaries of the merged commits to the merge message.
    pub log_count: Option<i64>,
}

impl Default for MergeOptions {
    fn default() -> Self {
        Self {
            allow_fast_forward: true,
            squash: false,
            no_commit: false,
            strategy: None,
            allow_unrelated_histories: false,
            message_file: None,
            message: None,
            log_count: None,
        }
    }
}

/// The words of [`MergeOptions::message`] when there are any besides blanks.
fn typed_message(options: &MergeOptions) -> Option<&str> {
    options.message.as_deref().filter(|m| !m.trim().is_empty())
}

/// `git merge [--no-ff] [--squash] [--no-commit] [-s <strategy>] [--allow-unrelated-histories] [--log=<n>]
/// [-F <file>] [-m <message>] <branch>`: a local merge (the branch is already fetched).
pub fn merge_branch(branch: &str, options: &MergeOptions) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("merge")
        .add_one_of(!options.allow_fast_forward, "--no-ff", "")
        .add_when(options.squash, "--squash")
        .add_when(options.no_commit, "--no-commit")
        .add_when(options.strategy.is_some(), "-s")
        .add_opt(options.strategy.as_deref())
        .add_when(options.allow_unrelated_histories, "--allow-unrelated-histories")
        .add_when(
            options.log_count.is_some(),
            format!("--log={}", options.log_count.unwrap_or(0)),
        )
        .add_when(options.message_file.is_some(), "-F")
        .add_opt(options.message_file.as_deref())
        // A blank message says nothing, so git writes its own ("Merge branch 'x'").
        .add_when(typed_message(options).is_some(), "-m")
        .add_opt(typed_message(options))
        .add(branch);
    mutate_command(b.to_argv())
}

/// Options of [`rebase`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RebaseOptions {
    pub branch_name: String,
    pub onto: Option<String>,
    pub from: Option<String>,
    pub interactive: bool,
    /// `None` = default (`--autosquash` when interactive); `Some(false)` = `--no-autosquash`.
    pub auto_squash: Option<bool>,
    pub preserve_merges: bool,
    pub auto_stash: bool,
    pub ignore_date: bool,
    /// `None` = leave git's default; `Some(true/false)` = `--update-refs` / `--no-update-refs`.
    pub update_refs: Option<bool>,
    /// A finished todo list written by the interactive-rebase editor; git copies it over its own list.
    pub todo_file: Option<String>,
}

/// `git rebase [-c sequence.editor=…] [--ignore-date] [-i --autosquash] … [--onto X] [<from>] <branch>`.
/// Errors when only one of `from` / `onto` is given.
pub fn rebase(options: &RebaseOptions) -> Result<GitCommand, ArgError> {
    // 1. `from` and `onto` only make sense together.
    if options.from.is_some() != options.onto.is_some() {
        return Err(ArgError::FromOntoMismatch);
    }
    let mut b = GitArgBuilder::new("rebase")?;
    // 2. A prepared todo list replaces git's own through `sequence.editor = cp '<file>'`. The path is
    //    single-quoted (embedded quotes escaped) because git hands the editor command to a shell.
    if let Some(todo) = options.todo_file.as_deref() {
        let quoted = todo.replace('\\', "/").replace('\'', "'\\''");
        b.add_config(GitConfigItem {
            key: "sequence.editor".to_string(),
            value: format!("cp '{quoted}'"),
        })?;
    }
    let a = b.args();
    a.add_when(options.ignore_date, "--ignore-date")
        .add_when(options.interactive, "-i")
        .add_when(
            options.interactive,
            if options.auto_squash == Some(false) {
                "--no-autosquash"
            } else {
                "--autosquash"
            },
        )
        .add_when(options.preserve_merges, "--rebase-merges")
        .add_when(
            options.update_refs.is_some(),
            if options.update_refs == Some(true) {
                "--update-refs"
            } else {
                "--no-update-refs"
            },
        )
        .add_when(options.auto_stash, "--autostash")
        .add_when(options.onto.is_some(), "--onto")
        .add_opt(options.onto.as_deref())
        .add_opt(options.from.as_deref())
        .add(&options.branch_name);
    Ok(mutate_command(b.to_argv()))
}

/// `git merge --abort`.
pub fn abort_merge() -> GitCommand {
    m(&["merge", "--abort"])
}

/// `git commit --no-edit`: concludes a merge once conflicts are resolved.
pub fn continue_merge() -> GitCommand {
    m(&["commit", "--no-edit"])
}

/// `git rebase --abort`.
pub fn abort_rebase() -> GitCommand {
    m(&["rebase", "--abort"])
}

/// `git rebase --continue`.
pub fn continue_rebase() -> GitCommand {
    m(&["rebase", "--continue"])
}

/// `git rebase --skip`.
pub fn skip_rebase() -> GitCommand {
    m(&["rebase", "--skip"])
}

/// `git rebase --edit-todo`.
pub fn edit_todo_rebase() -> GitCommand {
    m(&["rebase", "--edit-todo"])
}

/// `git cherry-pick --abort`.
pub fn abort_cherry_pick() -> GitCommand {
    m(&["cherry-pick", "--abort"])
}

/// `git revert --abort`.
pub fn abort_revert() -> GitCommand {
    m(&["revert", "--abort"])
}

/// `git am --abort`.
pub fn abort_apply_mailbox() -> GitCommand {
    m(&["am", "--abort"])
}

/// `git am --continue`.
pub fn continue_apply_mailbox() -> GitCommand {
    m(&["am", "--continue"])
}

/// `git am --skip`.
pub fn skip_apply_mailbox() -> GitCommand {
    m(&["am", "--skip"])
}

/// `git [-c k=v]… mergetool --no-prompt [-- <path>]`: hands the conflict to the user's external merge tool.
pub fn mergetool(path: Option<&str>, config_overrides: &[String]) -> GitCommand {
    let mut b = ArgBuilder::new();
    // `-c key=value` per override goes before the sub-command.
    for over in config_overrides {
        b.add("-c").add(over);
    }
    b.add("mergetool").add("--no-prompt");
    if let Some(p) = path {
        b.add_paths(&[p]);
    }
    mutate_command(b.to_argv())
}

/// `git add -- <path>`: marks a conflicted path as resolved.
pub fn resolve_conflict(path: &str) -> GitCommand {
    m(&["add", "--", path])
}

/// `git rm -- <path>`: removes a conflicted path (delete/modify conflict resolved as "delete").
pub fn remove_conflict(path: &str) -> GitCommand {
    m(&["rm", "--", path])
}

// ---------------------------------------------------------------------------
// Bisect
// ---------------------------------------------------------------------------

/// `git bisect start`.
pub fn start_bisect() -> GitCommand {
    m(&["bisect", "start"])
}

/// `git bisect good [<objectId>]`.
pub fn mark_bisect_good(object_id: Option<&str>) -> GitCommand {
    m_opt(&["bisect", "good"], object_id)
}

/// `git bisect bad [<objectId>]`.
pub fn mark_bisect_bad(object_id: Option<&str>) -> GitCommand {
    m_opt(&["bisect", "bad"], object_id)
}

/// `git bisect skip`.
pub fn skip_bisect() -> GitCommand {
    m(&["bisect", "skip"])
}

/// `git bisect reset`.
pub fn stop_bisect() -> GitCommand {
    m(&["bisect", "reset"])
}

// ---------------------------------------------------------------------------
// Config, notes, submodules, worktrees, patches, archive, misc
// ---------------------------------------------------------------------------

/// `git config [--global] <key> <value>`.
pub fn set_setting(key: &str, value: &str, global: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("config").add_when(global, "--global").add(key).add(value);
    mutate_command(b.to_argv())
}

/// `git config [--global] --unset <key>`.
pub fn unset_setting(key: &str, global: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("config")
        .add_when(global, "--global")
        .add("--unset")
        .add(key);
    mutate_command(b.to_argv())
}

/// `git config --remove-section <section>`.
pub fn remove_config_section(section: &str) -> GitCommand {
    m(&["config", "--remove-section", section])
}

/// `git notes add -f -F <messageFile> <objectId>`.
pub fn edit_notes(object_id: &str, message_file: &str) -> GitCommand {
    m(&["notes", "add", "-f", "-F", message_file, object_id])
}

/// `git submodule add [-f] [-b <branch>] <remotePath> <localPath>`.
pub fn add_submodule(remote_path: &str, local_path: &str, branch: Option<&str>, force: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("submodule")
        .add("add")
        .add_when(force, "-f")
        .add_when(branch.is_some(), "-b")
        .add_opt(branch)
        .add(remote_path)
        .add(local_path);
    mutate_command(b.to_argv())
}

/// `git submodule update --init --recursive [--remote] [-- <paths>]`.
pub fn submodule_update(paths: &[String], remote: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("submodule")
        .add("update")
        .add("--init")
        .add("--recursive")
        .add_when(remote, "--remote")
        .add_paths(paths);
    mutate_command(b.to_argv())
}

/// `git submodule deinit -f -- <path>`: first half of "remove submodule".
pub fn submodule_deinit(path: &str) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("submodule").add("deinit").add("-f").add_paths(&[path]);
    mutate_command(b.to_argv())
}

/// `git rm -f -- <path>`: second half of "remove submodule" (drops the gitlink and `.gitmodules` entry).
pub fn remove_from_index(path: &str) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("rm").add("-f").add_paths(&[path]);
    mutate_command(b.to_argv())
}

/// `git submodule sync [<name>]`.
pub fn submodule_sync(name: Option<&str>) -> GitCommand {
    m_opt(&["submodule", "sync"], name)
}

/// `git worktree add [-b <newBranch>] <path> [<branch>]`: with `new_branch` the new branch starts at HEAD.
pub fn worktree_add(path: &str, branch: &str, new_branch: Option<&str>) -> GitCommand {
    match new_branch {
        Some(nb) => m(&["worktree", "add", "-b", nb, path]),
        None => m(&["worktree", "add", path, branch]),
    }
}

/// `git worktree remove [--force] <path>`.
pub fn worktree_remove(path: &str, force: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("worktree")
        .add("remove")
        .add_when(force, "--force")
        .add(path);
    mutate_command(b.to_argv())
}

/// `git worktree prune`.
pub fn worktree_prune() -> GitCommand {
    m(&["worktree", "prune"])
}

// ---------------------------------------------------------------------------
// Sparse checkout
// ---------------------------------------------------------------------------

/// `git sparse-checkout init [--cone]`.
pub fn sparse_checkout_init(cone: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("sparse-checkout").add("init").add_when(cone, "--cone");
    mutate_command(b.to_argv())
}

/// `git sparse-checkout set <patterns…>`: replaces the whole pattern set.
pub fn sparse_checkout_set(patterns: &[String]) -> GitCommand {
    let mut argv = vec!["sparse-checkout".to_string(), "set".to_string()];
    argv.extend(patterns.iter().cloned());
    mutate_command(argv)
}

/// `git sparse-checkout disable`.
pub fn sparse_checkout_disable() -> GitCommand {
    m(&["sparse-checkout", "disable"])
}

// ---------------------------------------------------------------------------
// Patches and misc
// ---------------------------------------------------------------------------

/// Options of [`apply_patch`] / [`apply_patch_check`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ApplyPatchOptions {
    pub reverse: bool,
    pub cached: bool,
}

/// `git apply --check [--reverse] [--cached] <patchFile>`: the safety check before line staging (§11.4). A READ.
pub fn apply_patch_check(patch_file: &str, options: &ApplyPatchOptions) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("apply")
        .add("--check")
        .add_when(options.reverse, "--reverse")
        .add_when(options.cached, "--cached")
        .add(patch_file);
    read_command(b.to_argv())
}

/// `git apply [--reverse] [--cached] <patchFile>`.
pub fn apply_patch(patch_file: &str, options: &ApplyPatchOptions) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("apply")
        .add_when(options.reverse, "--reverse")
        .add_when(options.cached, "--cached")
        .add(patch_file);
    mutate_command(b.to_argv())
}

/// Options of [`apply_mailbox_patch`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ApplyMailboxOptions {
    pub sign_off: bool,
    pub ignore_whitespace: bool,
}

/// `git am [--signoff] [--ignore-whitespace] <patchFile>`.
pub fn apply_mailbox_patch(patch_file: &str, options: &ApplyMailboxOptions) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("am")
        .add_when(options.sign_off, "--signoff")
        .add_when(options.ignore_whitespace, "--ignore-whitespace")
        .add(patch_file);
    mutate_command(b.to_argv())
}

/// `git format-patch [-1] -o <dir> <range>`: writes files only, so it is classified as a READ.
pub fn format_patch(revision_range: &str, output_dir: &str, single: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("format-patch")
        .add_when(single, "-1")
        .add("-o")
        .add(output_dir)
        .add(revision_range);
    read_command(b.to_argv())
}

/// Archive format of [`archive`].
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ArchiveFormat {
    #[default]
    Zip,
    Tar,
}

/// `git archive --format=<f> -o <file> <revision> [-- <paths…>]`: writes a file only, so it is a READ.
pub fn archive(revision: &str, output_file: &str, format: ArchiveFormat, paths: &[String]) -> GitCommand {
    let name = match format {
        ArchiveFormat::Zip => "zip",
        ArchiveFormat::Tar => "tar",
    };
    let mut b = ArgBuilder::new();
    b.add("archive")
        .add(format!("--format={name}"))
        .add("-o")
        .add(output_file)
        .add(revision)
        .add_paths(paths);
    read_command(b.to_argv())
}

/// Options of [`add_files`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AddFilesOptions {
    pub force: bool,
    pub dry_run: bool,
}

/// `git add [-n] [-f] -- <pattern>`: a dry run is a READ, the real add a mutation.
pub fn add_files(pattern: &str, options: &AddFilesOptions) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("add")
        .add_when(options.dry_run, "-n")
        .add_when(options.force, "-f")
        .add_paths(&[pattern]);
    if options.dry_run {
        read_command(b.to_argv())
    } else {
        mutate_command(b.to_argv())
    }
}

/// `git init [--bare --shared=all] <directory>`; a "central" repository is bare and group-shared.
pub fn init_repository(directory: &str, bare: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("init")
        .add_when(bare, "--bare")
        .add_when(bare, "--shared=all")
        .add(directory);
    mutate_command(b.to_argv())
}

/// `git gc [--aggressive]`.
pub fn gc(aggressive: bool) -> GitCommand {
    let mut b = ArgBuilder::new();
    b.add("gc").add_when(aggressive, "--aggressive");
    mutate_command(b.to_argv())
}

/// Options of [`fsck`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FsckOptions {
    /// `--lost-found`: also write dangling objects into `.git/lost-found/` (so this one is a mutation).
    pub lost_found: bool,
    pub unreachable: bool,
    /// `--no-reflogs`: do not treat reflog-only commits as reachable.
    pub no_reflogs: bool,
    pub full: bool,
}

/// `git fsck [--full] [--unreachable] [--no-reflogs] [--lost-found]`; without options the plain full check.
pub fn fsck(options: Option<&FsckOptions>) -> GitCommand {
    // 1. No options at all: the plain full check, a READ.
    let Some(o) = options else {
        return read_command(vec!["fsck".to_string(), "--full".to_string()]);
    };
    let mut b = ArgBuilder::new();
    b.add("fsck")
        .add_when(o.full, "--full")
        .add_when(o.unreachable, "--unreachable")
        .add_when(o.no_reflogs, "--no-reflogs")
        .add_when(o.lost_found, "--lost-found");
    // 2. `--lost-found` writes into .git, so only then is it a mutation.
    if o.lost_found {
        mutate_command(b.to_argv())
    } else {
        read_command(b.to_argv())
    }
}

/// `git prune`: permanently deletes unreachable loose objects.
pub fn prune() -> GitCommand {
    m(&["prune"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::GitCommandKind;

    fn has(c: &GitCommand, t: &str) -> bool {
        c.argv.iter().any(|a| a == t)
    }

    // Ported: $SRC test/git/commands/local-mutations.test.ts
    #[test]
    fn local_mutations_change_repo_state_but_never_touch_the_remote() {
        let all = [
            checkout_branch("main", &CheckoutBranchOptions::default()),
            commit(&CommitOptions {
                message_file: Some("/tmp/msg".into()),
                ..Default::default()
            }),
            delete_branches(&["old".into()], &DeleteBranchesOptions::default()),
            stash_save(&StashSaveOptions::default()),
        ];
        for c in all {
            assert!(!c.accesses_remote, "{:?}", c.argv);
            assert!(c.changes_repo_state, "{:?}", c.argv);
            assert_eq!(c.kind, GitCommandKind::Mutate);
        }
    }

    #[test]
    fn local_checkout_branch_adds_merge_or_force_for_the_chosen_action() {
        let with = |a| {
            checkout_branch(
                "main",
                &CheckoutBranchOptions {
                    local_changes: a,
                    ..Default::default()
                },
            )
        };
        assert!(has(&with(LocalChangesAction::Merge), "--merge"));
        assert!(has(&with(LocalChangesAction::Reset), "--force"));
        assert!(!has(&with(LocalChangesAction::DontChange), "--merge"));
    }

    #[test]
    fn local_checkout_branch_creates_and_tracks_a_new_branch() {
        let c = checkout_branch(
            "origin/feature",
            &CheckoutBranchOptions {
                remote: true,
                new_branch_name: Some("feature".into()),
                ..Default::default()
            },
        );
        assert_eq!(c.argv, ["checkout", "-b", "feature", "--track", "origin/feature"]);
    }

    #[test]
    fn local_checkout_branch_uses_capital_b_to_reset_an_existing_branch() {
        let c = checkout_branch(
            "origin/feature",
            &CheckoutBranchOptions {
                remote: true,
                new_branch_name: Some("feature".into()),
                reset_if_exists: true,
                ..Default::default()
            },
        );
        assert!(has(&c, "-B") && !has(&c, "-b"));
    }

    #[test]
    fn local_merge_sends_a_typed_message_as_one_argument_before_the_branch() {
        let typed = merge_branch(
            "side",
            &MergeOptions {
                message: Some("- keep this --as one".into()),
                ..Default::default()
            },
        );
        assert_eq!(typed.argv, ["merge", "-m", "- keep this --as one", "side"]);
        // Blank words are no message; none at all adds nothing either.
        for message in [Some("  \n ".to_owned()), None] {
            let none = merge_branch(
                "side",
                &MergeOptions {
                    message,
                    ..Default::default()
                },
            );
            assert_eq!(none.argv, ["merge", "side"]);
        }
    }

    #[test]
    fn local_commit_passes_the_message_only_via_f() {
        let c = commit(&CommitOptions {
            message_file: Some("/tmp/COMMIT_EDITMSG".into()),
            ..Default::default()
        });
        assert!(has(&c, "-F") && !has(&c, "-m"));
    }

    #[test]
    fn local_commit_reset_author_needs_amend() {
        let with = |amend| {
            commit(&CommitOptions {
                amend,
                reset_author: true,
                ..Default::default()
            })
        };
        assert!(has(&with(true), "--reset-author"));
        assert!(!has(&with(false), "--reset-author"));
    }

    #[test]
    fn local_commit_no_verify_only_when_requested() {
        assert!(!has(&commit(&CommitOptions::default()), "--no-verify"));
        let c = commit(&CommitOptions {
            no_verify: true,
            ..Default::default()
        });
        assert!(has(&c, "--no-verify"));
    }

    #[test]
    fn local_delete_branches_round_trips_force() {
        let c = delete_branches(
            &["feature".into()],
            &DeleteBranchesOptions {
                force: true,
                ..Default::default()
            },
        );
        assert_eq!(c.argv, ["branch", "--delete", "--force", "feature"]);
    }

    #[test]
    fn local_delete_branches_remotes_flag() {
        let c = delete_branches(
            &["origin/x".into()],
            &DeleteBranchesOptions {
                is_remote: true,
                ..Default::default()
            },
        );
        assert!(has(&c, "--remotes"));
    }

    #[test]
    fn local_create_tag_annotated_puts_the_object_id_after_dashes() {
        let c = create_tag(
            "v1.0.0",
            "abc123",
            &CreateTagOptions {
                operation: TagOperation::Annotate,
                ..Default::default()
            },
        );
        assert_eq!(c.argv, ["tag", "-a", "v1.0.0", "--", "abc123"]);
    }

    #[test]
    fn local_create_tag_signed_with_default_key() {
        let c = create_tag(
            "v1",
            "abc",
            &CreateTagOptions {
                operation: TagOperation::SignDefaultKey,
                ..Default::default()
            },
        );
        assert!(has(&c, "-s"));
    }

    #[test]
    fn local_clean_defaults_to_a_dry_run() {
        assert!(has(&clean(CleanMode::All, &CleanOptions::default()), "--dry-run"));
    }

    #[test]
    fn local_clean_force_only_when_dry_run_is_off() {
        let c = clean(
            CleanMode::All,
            &CleanOptions {
                dry_run: false,
                ..Default::default()
            },
        );
        assert!(has(&c, "-f") && !has(&c, "--dry-run"));
    }

    #[test]
    fn local_stash_save_untracked_and_message() {
        let c = stash_save(&StashSaveOptions {
            untracked: true,
            message: Some("wip".into()),
            ..Default::default()
        });
        assert_eq!(c.argv, ["stash", "push", "-u", "-m", "wip"]);
    }

    #[test]
    fn local_rebase_routes_the_sequence_editor_to_cp_of_the_todo_file() {
        let c = rebase(&RebaseOptions {
            branch_name: "feature".into(),
            interactive: true,
            todo_file: Some("C:\\tmp\\todo".into()),
            ..Default::default()
        })
        .expect("valid options");
        assert_eq!(c.argv[..2], ["-c", "sequence.editor=cp 'C:/tmp/todo'"]);
        assert!(has(&c, "-i"));
    }

    // Edge (P1-05): option-looking and hostile values stay single argv items (no shell is involved), except where
    // the original itself builds a shell command (the todo path), which must escape single quotes.
    #[test]
    fn local_edge_option_looking_values_stay_one_argv_item() {
        let c = checkout_files(&["--force".into(), "-x".into()], None);
        assert_eq!(c.argv, ["checkout", "--", "--force", "-x"]);
        let c = create_tag(" -d ", "abc", &CreateTagOptions::default());
        assert_eq!(c.argv, ["tag", "-d", "--", "abc"]);
        let c = delete_branches(&["a b".into(), "".into()], &DeleteBranchesOptions::default());
        assert_eq!(c.argv, ["branch", "--delete", "a b"]);
    }

    #[test]
    fn local_edge_rebase_rejects_from_without_onto_and_quotes_the_todo_path() {
        let only_from = rebase(&RebaseOptions {
            branch_name: "f".into(),
            from: Some("x".into()),
            ..Default::default()
        });
        assert_eq!(only_from.unwrap_err(), ArgError::FromOntoMismatch);
        let quoted = rebase(&RebaseOptions {
            branch_name: "f".into(),
            todo_file: Some("/tmp/it's/todo".into()),
            ..Default::default()
        })
        .expect("valid");
        assert_eq!(quoted.argv[1], "sequence.editor=cp '/tmp/it'\\''s/todo'");
    }

    // Edge (P1-05): the four classified-as-read "action" commands and the add dry run keep their read kind.
    #[test]
    fn local_edge_read_classified_actions() {
        let reads = [
            apply_patch_check("p", &ApplyPatchOptions::default()),
            format_patch("a..b", "out", false),
            archive("HEAD", "a.zip", ArchiveFormat::Zip, &[]),
            fsck(None),
            fsck(Some(&FsckOptions::default())),
            add_files(
                "x",
                &AddFilesOptions {
                    dry_run: true,
                    ..Default::default()
                },
            ),
        ];
        for c in reads {
            assert_eq!(c.kind, GitCommandKind::Read, "{:?}", c.argv);
            assert!(!c.changes_repo_state && !c.accesses_remote);
        }
        let lost = fsck(Some(&FsckOptions {
            lost_found: true,
            ..Default::default()
        }));
        assert_eq!(lost.kind, GitCommandKind::Mutate);
    }
}
