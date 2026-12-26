//! Remote-accessing command catalogue (architect §4.3, Appendix B). Commands here have `accesses_remote = true`
//! (except the pure config edits, which are local mutations). Ported: $SRC packages/core/src/git/commands/remote.ts.
//!
//! Deviation from `$SRC` (required by plan P1-06): a remote name, URL or clone path that starts with `-` is
//! REJECTED with [`ArgError::OptionLikeValue`]. The original passes it through, where git would parse
//! `--upload-pack=<program>` as an option. Every other input produces the same argv as `$SRC`, byte for byte.

use crate::args::{js_trim, to_posix_path, ArgBuilder, ArgError};
use crate::command::{mutate_command, remote_command, GitCommand};
use serde::Deserialize;

/// Fails when `value` (after trimming) would be read by git as an option.
fn reject_option_like(what: &'static str, value: &str) -> Result<(), ArgError> {
    if js_trim(value).starts_with('-') {
        return Err(ArgError::OptionLikeValue(what));
    }
    Ok(())
}

/// Tag handling for fetch/pull: git's default (tags reachable from fetched commits), none, or all.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TagOption {
    #[default]
    Default,
    None,
    All,
}

/// Options of [`fetch`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FetchOptions {
    pub remote: Option<String>,
    pub branch: Option<String>,
    pub prune: bool,
    /// Also prune local tags that no longer exist on the remote (`--prune-tags`).
    pub prune_tags: bool,
    pub fetch_tags: bool,
    pub tag_option: TagOption,
    pub all: bool,
    /// `--unshallow`: turn a shallow clone into a full one.
    pub unshallow: bool,
}

/// `git fetch [--all] [--prune] [--prune-tags] [--tags|--no-tags] [--unshallow] --progress [<remote> [<branch>]]`.
pub fn fetch(options: &FetchOptions) -> Result<GitCommand, ArgError> {
    // 1. A remote that looks like an option is refused before any argv exists.
    if let Some(remote) = options.remote.as_deref() {
        reject_option_like("remote name", remote)?;
    }
    let mut b = ArgBuilder::new();
    b.add("fetch")
        .add_when(options.all, "--all")
        .add_when(options.prune, "--prune")
        .add_when(options.prune_tags, "--prune-tags")
        .add_when(
            options.fetch_tags || options.tag_option == TagOption::All,
            "--tags",
        )
        .add_when(options.tag_option == TagOption::None, "--no-tags")
        .add_when(options.unshallow, "--unshallow")
        .add("--progress")
        .add_opt(options.remote.as_deref())
        .add_opt(options.branch.as_deref());
    Ok(remote_command(b.to_argv(), true))
}

/// How [`pull`] integrates fetched commits.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PullStrategy {
    #[default]
    Merge,
    Rebase,
    FetchOnly,
}

/// Options of [`pull`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PullOptions {
    pub remote: String,
    pub branch: Option<String>,
    pub strategy: PullStrategy,
    pub auto_stash: bool,
    pub prune: bool,
    pub prune_tags: bool,
    pub tag_option: TagOption,
    pub unshallow: bool,
}

/// `git pull [--rebase|--no-rebase] [--autostash] … <remote> [<branch>] --progress`; `fetch-only` is a plain fetch.
pub fn pull(options: &PullOptions) -> Result<GitCommand, ArgError> {
    // 1. "fetch-only" is a fetch of that remote/branch with the shared options.
    if options.strategy == PullStrategy::FetchOnly {
        return fetch(&FetchOptions {
            remote: Some(options.remote.clone()),
            branch: options.branch.clone(),
            prune: options.prune,
            prune_tags: options.prune_tags,
            tag_option: options.tag_option,
            unshallow: options.unshallow,
            ..Default::default()
        });
    }
    reject_option_like("remote name", &options.remote)?;
    let mut b = ArgBuilder::new();
    b.add("pull")
        .add_one_of(
            options.strategy == PullStrategy::Rebase,
            "--rebase",
            "--no-rebase",
        )
        .add_when(options.auto_stash, "--autostash")
        .add_when(options.prune, "--prune")
        .add_when(options.prune_tags, "--prune-tags")
        .add_when(options.tag_option == TagOption::All, "--tags")
        .add_when(options.tag_option == TagOption::None, "--no-tags")
        .add_when(options.unshallow, "--unshallow")
        .add("--progress")
        .add(&options.remote)
        .add_opt(options.branch.as_deref());
    Ok(remote_command(b.to_argv(), true))
}

/// How a push treats commits on the remote it would overwrite. Defaults to `None`: a plain push, so a
/// non-fast-forward push is rejected instead of silently overwriting a colleague's work (convention §11.4).
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ForcePushMode {
    #[default]
    None,
    ForceWithLease,
    Force,
}

/// The git flag for a force mode (`None` = no flag).
fn force_push_token(mode: ForcePushMode) -> Option<&'static str> {
    match mode {
        ForcePushMode::ForceWithLease => Some("--force-with-lease"),
        ForcePushMode::Force => Some("--force"),
        ForcePushMode::None => None,
    }
}

/// The remote as pushed: `\` → `/`, then trimmed, then checked.
fn push_remote(remote: &str) -> Result<String, ArgError> {
    let cleaned = js_trim(&to_posix_path(remote)).to_string();
    reject_option_like("remote name", &cleaned)?;
    Ok(cleaned)
}

/// Options of [`push`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PushOptions {
    pub remote: String,
    pub from_branch: String,
    pub to_branch: Option<String>,
    pub force: ForcePushMode,
    pub track: bool,
}

/// `git push [--force[-with-lease]] [-u] --progress <remote> <from>[:<to>]`.
pub fn push(options: &PushOptions) -> Result<GitCommand, ArgError> {
    let remote = push_remote(&options.remote)?;
    // An empty source with a target means "push HEAD to <to>".
    let from = if options.from_branch.is_empty() && options.to_branch.is_some() {
        "HEAD"
    } else {
        options.from_branch.as_str()
    };
    let mut b = ArgBuilder::new();
    b.add("push")
        .add_opt(force_push_token(options.force))
        .add_when(options.track, "-u")
        .add("--progress")
        .add(remote);
    match options.to_branch.as_deref() {
        Some(to) => b.add(format!("{from}:{to}")),
        None => b.add(from),
    };
    Ok(remote_command(b.to_argv(), true))
}

/// Options of [`push_all`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PushAllOptions {
    pub force: ForcePushMode,
    pub track: bool,
}

/// `git push [--force[-with-lease]] [-u] --progress --all <remote>`.
pub fn push_all(remote: &str, options: &PushAllOptions) -> Result<GitCommand, ArgError> {
    let remote = push_remote(remote)?;
    let mut b = ArgBuilder::new();
    b.add("push")
        .add_opt(force_push_token(options.force))
        .add_when(options.track, "-u")
        .add("--progress")
        .add("--all")
        .add(remote);
    Ok(remote_command(b.to_argv(), true))
}

/// Options of [`push_tag`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PushTagOptions {
    pub tag: Option<String>,
    pub all: bool,
    pub force: ForcePushMode,
}

/// `git push [--force[-with-lease]] --progress <remote> --tags`, or `… tag <name>`.
pub fn push_tag(remote: &str, options: &PushTagOptions) -> Result<GitCommand, ArgError> {
    let remote = push_remote(remote)?;
    let mut b = ArgBuilder::new();
    b.add("push")
        .add_opt(force_push_token(options.force))
        .add("--progress")
        .add(remote);
    if options.all {
        b.add("--tags");
    } else if let Some(tag) = options.tag.as_deref() {
        // Spaces cannot be part of a tag name, so they are dropped (the original does the same).
        b.add("tag").add(tag.replace(' ', ""));
    }
    Ok(remote_command(b.to_argv(), true))
}

/// One ref of [`push_multiple`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PushRef {
    pub local_branch: String,
    pub remote_branch: Option<String>,
    pub force: ForcePushMode,
    /// `true` deletes `remote_branch` (`git push <remote> :<remoteBranch>`).
    pub delete: bool,
}

/// `git push --progress <remote> <ref1> <ref2> …`: several branch pushes in one call.
pub fn push_multiple(remote: &str, refs: &[PushRef]) -> Result<GitCommand, ArgError> {
    let remote = push_remote(remote)?;
    let mut b = ArgBuilder::new();
    b.add("push").add("--progress").add(remote);
    // Why: `--force` covers every ref of the command. It is used only when every pushed ref is forced; otherwise the forced ones are
    // marked one by one (`+ref`), so that a ref without Force is still rejected when it is behind.
    let all = |mode: ForcePushMode| refs.iter().filter(|r| !r.delete).all(|r| r.force == mode);
    let all_forced = all(ForcePushMode::Force);
    // The same for a bare `--force-with-lease`: with other rows in the command, the lease names its ref.
    let all_leased = all(ForcePushMode::ForceWithLease);
    for r in refs {
        // 1. Delete: a fully qualified ref (`refs/tags/v1`) must not get a second `refs/heads/` in front.
        if let (true, Some(remote_branch)) = (r.delete, r.remote_branch.as_deref()) {
            if remote_branch.starts_with("refs/") {
                b.add(format!(":{remote_branch}"));
            } else {
                b.add(format!(":refs/heads/{remote_branch}"));
            }
            continue;
        }
        // 2. Push: optional force flag, then `local[:remote]`, with `+` for a force of this ref alone.
        let own_force = r.force == ForcePushMode::Force && !all_forced;
        if r.force == ForcePushMode::ForceWithLease && !all_leased {
            let target = r.remote_branch.as_deref().unwrap_or(&r.local_branch);
            b.add(format!("--force-with-lease={target}"));
        } else if !own_force {
            b.add_opt(force_push_token(r.force));
        }
        let plus = if own_force { "+" } else { "" };
        match r.remote_branch.as_deref() {
            Some(rb) => b.add(format!("{plus}{}:{rb}", r.local_branch)),
            None => b.add(format!("{plus}{}", r.local_branch)),
        };
    }
    Ok(remote_command(b.to_argv(), true))
}

/// `git push <remote> :refs/heads/<name>…`: deletes remote branches.
pub fn delete_remote_branches(remote: &str, branch_local_names: &[String]) -> Result<GitCommand, ArgError> {
    reject_option_like("remote name", remote)?;
    let mut b = ArgBuilder::new();
    b.add("push").add(remote);
    for name in branch_local_names {
        b.add(format!(":refs/heads/{name}"));
    }
    Ok(remote_command(b.to_argv(), true))
}

/// Options of [`clone`].
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CloneOptions {
    pub bare: bool,
    pub init_submodules: bool,
    /// `None`: the remote's HEAD. To skip the checkout use `no_checkout`.
    pub branch: Option<String>,
    pub no_checkout: bool,
    pub depth: Option<i64>,
    /// `Some(true)` = `--single-branch`, `Some(false)` = `--no-single-branch`, `None` = git's default.
    pub single_branch: Option<bool>,
}

/// `git clone -v [--bare] [--recurse-submodules] [--depth N] [--[no-]single-branch] --progress [--no-checkout]
/// [--branch B] <from> <to>`.
pub fn clone(from_path: &str, to_path: &str, options: &CloneOptions) -> Result<GitCommand, ArgError> {
    reject_option_like("clone source", from_path)?;
    reject_option_like("clone destination", to_path)?;
    let branch = options.branch.as_deref().unwrap_or("");
    let mut b = ArgBuilder::new();
    b.add("clone")
        .add("-v")
        .add_when(options.bare, "--bare")
        .add_when(options.init_submodules, "--recurse-submodules")
        .add_when(options.depth.is_some(), "--depth")
        .add_opt(options.depth.map(|d| d.to_string()).as_deref())
        .add_when(options.single_branch == Some(true), "--single-branch")
        .add_when(options.single_branch == Some(false), "--no-single-branch")
        .add("--progress")
        .add_when(options.no_checkout, "--no-checkout")
        .add_when(!branch.is_empty(), "--branch")
        .add_when(!branch.is_empty(), branch)
        .add(js_trim(from_path))
        .add(js_trim(to_path));
    Ok(remote_command(b.to_argv(), true))
}

// ---------------------------------------------------------------------------
// Remote configuration: local config edits (no network), except `prune_remote`
// ---------------------------------------------------------------------------

/// `git remote add <name> <url>`.
pub fn add_remote(name: &str, url: &str) -> Result<GitCommand, ArgError> {
    reject_option_like("remote name", name)?;
    reject_option_like("remote URL", url)?;
    Ok(mutate_command(
        ["remote", "add", name, url]
            .iter()
            .map(|t| (*t).to_string())
            .collect(),
    ))
}

/// `git remote remove <name>`.
pub fn remove_remote(name: &str) -> Result<GitCommand, ArgError> {
    reject_option_like("remote name", name)?;
    Ok(mutate_command(
        ["remote", "remove", name]
            .iter()
            .map(|t| (*t).to_string())
            .collect(),
    ))
}

/// `git remote rename <name> <newName>`.
pub fn rename_remote(name: &str, new_name: &str) -> Result<GitCommand, ArgError> {
    reject_option_like("remote name", name)?;
    reject_option_like("remote name", new_name)?;
    Ok(mutate_command(
        ["remote", "rename", name, new_name]
            .iter()
            .map(|t| (*t).to_string())
            .collect(),
    ))
}

/// `git remote set-url [--push] <name> <url>`.
pub fn set_remote_url(name: &str, url: &str, push: bool) -> Result<GitCommand, ArgError> {
    reject_option_like("remote name", name)?;
    reject_option_like("remote URL", url)?;
    let mut b = ArgBuilder::new();
    b.add("remote")
        .add("set-url")
        .add_when(push, "--push")
        .add(name)
        .add(url);
    Ok(mutate_command(b.to_argv()))
}

/// `git remote prune <name>`: contacts the remote to drop stale tracking refs.
pub fn prune_remote(name: &str) -> Result<GitCommand, ArgError> {
    reject_option_like("remote name", name)?;
    Ok(remote_command(
        ["remote", "prune", name]
            .iter()
            .map(|t| (*t).to_string())
            .collect(),
        true,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::GitCommandKind;

    fn has(c: &GitCommand, t: &str) -> bool {
        c.argv.iter().any(|a| a == t)
    }

    fn plain_push(force: ForcePushMode) -> GitCommand {
        push(&PushOptions {
            remote: "origin".into(),
            from_branch: "main".into(),
            force,
            ..Default::default()
        })
        .expect("valid")
    }

    // Ported: $SRC test/git/commands/remote.test.ts
    #[test]
    fn remote_commands_access_the_remote() {
        let all = [
            fetch(&FetchOptions::default()).expect("valid"),
            pull(&PullOptions {
                remote: "origin".into(),
                ..Default::default()
            })
            .expect("valid"),
            plain_push(ForcePushMode::None),
            clone("u", "d", &CloneOptions::default()).expect("valid"),
        ];
        for c in all {
            assert!(c.accesses_remote, "{:?}", c.argv);
            assert_eq!(c.kind, GitCommandKind::Remote);
        }
    }

    #[test]
    fn remote_push_defaults_to_no_force_flag() {
        let c = plain_push(ForcePushMode::None);
        assert!(!has(&c, "--force") && !has(&c, "--force-with-lease"));
    }

    #[test]
    fn remote_push_force_with_lease_only_when_requested() {
        assert!(has(
            &plain_push(ForcePushMode::ForceWithLease),
            "--force-with-lease"
        ));
    }

    #[test]
    fn remote_push_plain_force_only_when_requested() {
        let c = plain_push(ForcePushMode::Force);
        assert!(has(&c, "--force") && !has(&c, "--force-with-lease"));
    }

    #[test]
    fn remote_push_builds_a_from_to_refspec() {
        let c = push(&PushOptions {
            remote: "origin".into(),
            from_branch: "main".into(),
            to_branch: Some("main".into()),
            ..Default::default()
        })
        .expect("valid");
        assert!(has(&c, "main:main"));
    }

    #[test]
    fn remote_pull_fetch_only_is_a_plain_fetch() {
        let c = pull(&PullOptions {
            remote: "origin".into(),
            branch: Some("main".into()),
            strategy: PullStrategy::FetchOnly,
            ..Default::default()
        })
        .expect("valid");
        assert_eq!(c.argv[0], "fetch");
        assert!(!has(&c, "--rebase"));
    }

    #[test]
    fn remote_pull_rebase_and_autostash() {
        let c = pull(&PullOptions {
            remote: "origin".into(),
            strategy: PullStrategy::Rebase,
            auto_stash: true,
            ..Default::default()
        })
        .expect("valid");
        assert!(has(&c, "--rebase") && has(&c, "--autostash"));
    }

    #[test]
    fn remote_push_all_adds_all_without_force() {
        let c = push_all("origin", &PushAllOptions::default()).expect("valid");
        assert!(has(&c, "--all") && !has(&c, "--force") && !has(&c, "--force-with-lease"));
    }

    #[test]
    fn remote_push_all_force_with_lease_only_when_requested() {
        let c = push_all(
            "origin",
            &PushAllOptions {
                force: ForcePushMode::ForceWithLease,
                ..Default::default()
            },
        )
        .expect("valid");
        assert!(has(&c, "--force-with-lease"));
    }

    #[test]
    fn remote_delete_branches_one_refspec_per_branch() {
        let c = delete_remote_branches("origin", &["a".into(), "b".into()]).expect("valid");
        assert_eq!(c.argv, ["push", "origin", ":refs/heads/a", ":refs/heads/b"]);
    }

    fn one_ref(r: PushRef) -> GitCommand {
        push_multiple("origin", &[r]).expect("valid")
    }

    #[test]
    fn remote_push_multiple_defaults_to_no_force() {
        let c = one_ref(PushRef {
            local_branch: "a".into(),
            remote_branch: Some("a".into()),
            ..Default::default()
        });
        assert!(!has(&c, "--force") && !has(&c, "--force-with-lease"));
    }

    #[test]
    fn remote_push_multiple_forces_only_the_ref_that_asks() {
        let c = one_ref(PushRef {
            local_branch: "a".into(),
            remote_branch: Some("a".into()),
            force: ForcePushMode::ForceWithLease,
            ..Default::default()
        });
        assert!(has(&c, "--force-with-lease"));
    }

    #[test]
    fn remote_push_multiple_deletes_a_branch_by_short_name() {
        let c = one_ref(PushRef {
            remote_branch: Some("old".into()),
            delete: true,
            ..Default::default()
        });
        assert!(has(&c, ":refs/heads/old"));
    }

    #[test]
    fn remote_push_multiple_deletes_a_tag_by_full_ref() {
        let c = one_ref(PushRef {
            remote_branch: Some("refs/tags/v1".into()),
            delete: true,
            ..Default::default()
        });
        assert!(has(&c, ":refs/tags/v1"));
        assert!(!c.argv.join(" ").contains("refs/heads/refs/tags"));
    }

    #[test]
    fn remote_clone_branch_and_no_checkout() {
        let with_branch = clone(
            "u",
            "d",
            &CloneOptions {
                branch: Some("main".into()),
                ..Default::default()
            },
        )
        .expect("valid");
        assert!(with_branch.argv.windows(2).any(|w| w == ["--branch", "main"]));
        let no_checkout = clone(
            "u",
            "d",
            &CloneOptions {
                no_checkout: true,
                ..Default::default()
            },
        )
        .expect("valid");
        assert!(has(&no_checkout, "--no-checkout"));
    }

    // Edge (P1-06, plan): option-looking remotes / URLs / clone paths are rejected in EVERY builder that takes one,
    // and the error never echoes the value (a URL may carry credentials).
    #[test]
    fn remote_edge_option_looking_values_are_rejected() {
        let bad = "--upload-pack=touch /tmp/pwned";
        let errs = [
            fetch(&FetchOptions {
                remote: Some("-x".into()),
                ..Default::default()
            })
            .unwrap_err(),
            pull(&PullOptions {
                remote: "-x".into(),
                ..Default::default()
            })
            .unwrap_err(),
            pull(&PullOptions {
                remote: "-x".into(),
                strategy: PullStrategy::FetchOnly,
                ..Default::default()
            })
            .unwrap_err(),
            push(&PushOptions {
                remote: "  -x".into(),
                from_branch: "main".into(),
                ..Default::default()
            })
            .unwrap_err(),
            push_all("-x", &PushAllOptions::default()).unwrap_err(),
            push_tag("-x", &PushTagOptions::default()).unwrap_err(),
            push_multiple("-x", &[]).unwrap_err(),
            delete_remote_branches("-x", &[]).unwrap_err(),
            clone(bad, "d", &CloneOptions::default()).unwrap_err(),
            clone("u", bad, &CloneOptions::default()).unwrap_err(),
            add_remote("-x", "u").unwrap_err(),
            add_remote("origin", bad).unwrap_err(),
            remove_remote("-x").unwrap_err(),
            rename_remote("origin", "-x").unwrap_err(),
            set_remote_url("origin", bad, false).unwrap_err(),
            prune_remote("-x").unwrap_err(),
        ];
        for e in errs {
            assert!(matches!(e, ArgError::OptionLikeValue(_)), "{e:?}");
            assert!(
                !e.to_string().contains("upload-pack") && !e.to_string().contains("-x\""),
                "{e}"
            );
        }
    }

    // Edge: a dash INSIDE a value is fine (only a leading dash is an option), as are unicode and spaces.
    #[test]
    fn remote_edge_dash_inside_values_is_accepted() {
        let c = add_remote("my-remote", "https://h/a-b.git").expect("valid");
        assert_eq!(c.argv, ["remote", "add", "my-remote", "https://h/a-b.git"]);
        assert!(clone("https://h/r.git", "dir with space/功能", &CloneOptions::default()).is_ok());
    }

    // Edge: the remote-config edits are local mutations; only `prune` talks to the network.
    #[test]
    fn remote_edge_config_edits_are_local_and_prune_is_remote() {
        assert_eq!(add_remote("o", "u").expect("valid").kind, GitCommandKind::Mutate);
        assert_eq!(
            set_remote_url("o", "u", true).expect("valid").kind,
            GitCommandKind::Mutate
        );
        let p = prune_remote("o").expect("valid");
        assert_eq!((p.kind, p.accesses_remote), (GitCommandKind::Remote, true));
    }
}
