//! Feature `branches`: checkout (branch or revision, with a local-changes action), create, rename and delete
//! branches, create and delete tags. Ported: $SRC `checkout-service.ts`, `branch-service.ts` (`BranchService`,
//! `TagService`) and service-map `checkoutBranch`, `checkoutRevision`, `createBranch`, `renameBranch`,
//! `deleteBranches`, `createTag`, `deleteTags`.
//!
//! Every command builds its argv with `libs/git-commands` and hands the run to the `operations` feature.
//!
//! Decisions (for review): (1) the local-changes action `stash` is three steps of one operation: stash (only when
//! tracked files are dirty), checkout, pop (same condition). `$SRC` checked `getStatus().length`, which also counts
//! untracked files: with only an untracked file the stash saved nothing and the pop then took an OLDER stash back
//! into the tree. The check here ignores untracked files; (2) a new checkout/branch operation is refused while
//! another operation (merge, rebase ...) is in progress (`CanStartOperation`, ARCHITECTURE §12); (3) deleting the
//! current branch or a branch checked out in another worktree is refused by git itself, even with force: the
//! operation fails with git's words and nothing is deleted; an unmerged branch needs `force` (git refuses `-d`), and
//! the UI asks before it sends `force`; (4) an annotated or signed tag needs a message (git would open an editor);
//! it goes in on stdin (`tag -F -`).

use gx_contracts::Origin;
use gx_git_commands::commands::local::{
    checkout_branch, checkout_revision, create_branch, create_orphan_branch, create_tag, delete_branches,
    delete_tags, rename_branch, stash_pop, stash_save, CheckoutBranchOptions, CreateTagOptions,
    DeleteBranchesOptions, LocalChangesAction, StashSaveOptions, TagOperation,
};
use gx_git_commands::operation::{Guard, Hooks, OperationSpec, Step};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
};
use serde::Deserialize;

/// The feature.
pub struct BranchesFeature;

impl Feature for BranchesFeature {
    fn id(&self) -> &'static str {
        "branches"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.command::<CheckoutBranch>()?;
        installer.command::<CheckoutRevision>()?;
        installer.command::<CreateBranch>()?;
        installer.command::<CreateOrphan>()?;
        installer.command::<RenameBranch>()?;
        installer.command::<DeleteBranches>()?;
        installer.command::<CreateTag>()?;
        installer.command::<DeleteTags>()?;
        installer.strings(&[
            ("branches.checkout", "Checkout"),
            ("branches.badName", "That is not a valid name"),
            ("branches.tagMessage", "A tag with a message needs the message"),
        ]);
        Ok(())
    }
}

/// Who may start a repository change.
const ORIGINS: &[Origin] = &[
    Origin::Ui,
    Origin::Shortcut,
    Origin::Menu,
    Origin::Launch,
    Origin::Control,
    Origin::Event,
];

fn meta(label: &'static str) -> CommandMeta {
    CommandMeta {
        origins: ORIGINS,
        repo_scoped: true,
        changes_repo: true,
        ..CommandMeta::basic(label)
    }
}

/// Hands the operation to the `operations` feature.
fn run(ctx: &mut Ctx<'_>, spec: &OperationSpec) -> Result<(), CommandError> {
    let id = ctx
        .repo()
        .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))?;
    ctx.enqueue(
        CommandRequest::new("operations.start", Origin::Event)
            .on_repo(id)
            .with_params(spec.to_params()),
    );
    Ok(())
}

/// A name or revision that is empty, starts with `-` (git would read an option) or holds a line break never reaches git.
fn check_name(name: &str) -> Result<(), CommandError> {
    if name.trim().is_empty() || name.starts_with('-') || name.contains(['\n', '\r', '\0']) {
        return Err(CommandError::Failed {
            key: "branches.badName".into(),
            detail: name.into(),
        });
    }
    Ok(())
}

/// The three steps of a checkout with the `stash` action; the other actions are one step.
fn with_local_changes(action: LocalChangesAction, checkout: Step) -> Vec<Step> {
    if action != LocalChangesAction::Stash {
        return vec![checkout];
    }
    // 1. Save the dirty tracked files, 2. switch, 3. put them back. A pop that conflicts leaves the stash entry in
    //    place, so nothing is lost; its failure is the operation's result.
    vec![
        Step::from(stash_save(&StashSaveOptions::default()))
            .when_dirty()
            .with_undo(stash_pop(None)),
        checkout,
        Step::from(stash_pop(None)).when_dirty(),
    ]
}

fn checkout_spec(label: String, steps: Vec<Step>, hooks: Hooks) -> OperationSpec {
    OperationSpec {
        label,
        steps,
        guard: Some(Guard::CanStartOperation),
        hooks,
        ..OperationSpec::default()
    }
}

// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct CheckoutBranchParams {
    name: String,
    #[serde(default)]
    options: CheckoutBranchOptions,
    #[serde(default)]
    hooks: Hooks,
}

/// `branches.checkoutBranch`.
struct CheckoutBranch;

impl Command for CheckoutBranch {
    const ID: &'static str = "branches.checkoutBranch";
    type Params = CheckoutBranchParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("branches.checkout")
    }
    fn run(ctx: &mut Ctx<'_>, p: CheckoutBranchParams) -> Result<(), CommandError> {
        check_name(&p.name)?;
        if let Some(new_name) = &p.options.new_branch_name {
            check_name(new_name)?;
        }
        let step = Step::from(checkout_branch(&p.name, &p.options));
        let steps = with_local_changes(p.options.local_changes, step);
        run(
            ctx,
            &checkout_spec(format!("Checkout {}", p.name), steps, p.hooks),
        )
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckoutRevisionParams {
    revision: String,
    #[serde(default)]
    local_changes: LocalChangesAction,
    #[serde(default)]
    hooks: Hooks,
}

/// `branches.checkoutRevision`: a detached HEAD at `revision`.
struct CheckoutRevision;

impl Command for CheckoutRevision {
    const ID: &'static str = "branches.checkoutRevision";
    type Params = CheckoutRevisionParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("branches.checkout")
    }
    fn run(ctx: &mut Ctx<'_>, p: CheckoutRevisionParams) -> Result<(), CommandError> {
        check_name(&p.revision)?;
        let step = Step::from(checkout_revision(&p.revision, p.local_changes));
        let steps = with_local_changes(p.local_changes, step);
        run(
            ctx,
            &checkout_spec(format!("Checkout {}", p.revision), steps, p.hooks),
        )
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateBranchParams {
    name: String,
    start_point: String,
    #[serde(default)]
    checkout: bool,
    #[serde(default)]
    force: bool,
}

/// `branches.createBranch`.
struct CreateBranch;

impl Command for CreateBranch {
    const ID: &'static str = "branches.createBranch";
    type Params = CreateBranchParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("branches.createBranch")
    }
    fn run(ctx: &mut Ctx<'_>, p: CreateBranchParams) -> Result<(), CommandError> {
        check_name(&p.name)?;
        check_name(&p.start_point)?;
        let command = create_branch(&p.name, &p.start_point, p.checkout, p.force);
        let mut spec = OperationSpec::single(format!("Create branch {}", p.name), command);
        // Creating AND switching is a checkout: refused during a merge or rebase; a plain `branch` is harmless.
        spec.guard = p.checkout.then_some(Guard::CanStartOperation);
        run(ctx, &spec)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateOrphanParams {
    name: String,
    #[serde(default)]
    start_point: Option<String>,
}

/// `branches.createOrphan`: a branch with no history.
struct CreateOrphan;

impl Command for CreateOrphan {
    const ID: &'static str = "branches.createOrphan";
    type Params = CreateOrphanParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("branches.createBranch")
    }
    fn run(ctx: &mut Ctx<'_>, p: CreateOrphanParams) -> Result<(), CommandError> {
        check_name(&p.name)?;
        if let Some(start) = &p.start_point {
            check_name(start)?;
        }
        let mut spec = OperationSpec::single(
            format!("Create branch {}", p.name),
            create_orphan_branch(&p.name, p.start_point.as_deref()),
        );
        spec.guard = Some(Guard::CanStartOperation);
        run(ctx, &spec)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RenameParams {
    name: String,
    new_name: String,
}

/// `branches.renameBranch`.
struct RenameBranch;

impl Command for RenameBranch {
    const ID: &'static str = "branches.renameBranch";
    type Params = RenameParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("branches.renameBranch")
    }
    fn run(ctx: &mut Ctx<'_>, p: RenameParams) -> Result<(), CommandError> {
        check_name(&p.name)?;
        check_name(&p.new_name)?;
        run(
            ctx,
            &OperationSpec::single(format!("Rename {}", p.name), rename_branch(&p.name, &p.new_name)),
        )
    }
}

#[derive(Debug, Deserialize)]
struct DeleteParams {
    names: Vec<String>,
    #[serde(flatten)]
    options: DeleteBranchesOptions,
}

/// `branches.deleteBranches`.
struct DeleteBranches;

impl Command for DeleteBranches {
    const ID: &'static str = "branches.deleteBranches";
    type Params = DeleteParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            destructive: true,
            ..meta("branches.deleteBranches")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: DeleteParams) -> Result<(), CommandError> {
        if p.names.is_empty() {
            return Err(CommandError::Failed {
                key: "branches.badName".into(),
                detail: String::new(),
            });
        }
        p.names.iter().try_for_each(|n| check_name(n))?;
        run(
            ctx,
            &OperationSpec::single("Delete branches", delete_branches(&p.names, &p.options)),
        )
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateTagParams {
    name: String,
    object_id: String,
    #[serde(default)]
    options: CreateTagOptions,
    /// The tag message (annotated and signed tags).
    #[serde(default)]
    message: Option<String>,
}

/// `branches.createTag`.
struct CreateTag;

impl Command for CreateTag {
    const ID: &'static str = "branches.createTag";
    type Params = CreateTagParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("branches.createTag")
    }
    fn run(ctx: &mut Ctx<'_>, p: CreateTagParams) -> Result<(), CommandError> {
        check_name(&p.name)?;
        check_name(&p.object_id)?;
        let mut options = p.options;
        let step = if options.operation == TagOperation::Lightweight {
            options.message_file = None;
            Step::from(create_tag(&p.name, &p.object_id, &options))
        } else {
            // 1. An annotated or signed tag always has a message; without one git would wait for an editor.
            let message = p
                .message
                .filter(|m| !m.trim().is_empty())
                .ok_or_else(|| CommandError::Failed {
                    key: "branches.tagMessage".into(),
                    detail: String::new(),
                })?;
            options.message_file = Some("-".into());
            Step::from(create_tag(&p.name, &p.object_id, &options)).with_stdin(message)
        };
        run(
            ctx,
            &OperationSpec {
                label: format!("Create tag {}", p.name),
                steps: vec![step],
                ..OperationSpec::default()
            },
        )
    }
}

#[derive(Debug, Deserialize)]
struct DeleteTagsParams {
    names: Vec<String>,
}

/// `branches.deleteTags`.
struct DeleteTags;

impl Command for DeleteTags {
    const ID: &'static str = "branches.deleteTags";
    type Params = DeleteTagsParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            destructive: true,
            ..meta("branches.deleteTags")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: DeleteTagsParams) -> Result<(), CommandError> {
        if p.names.is_empty() {
            return Err(CommandError::Failed {
                key: "branches.badName".into(),
                detail: String::new(),
            });
        }
        p.names.iter().try_for_each(|n| check_name(n))?;
        run(ctx, &OperationSpec::single("Delete tags", delete_tags(&p.names)))
    }
}
