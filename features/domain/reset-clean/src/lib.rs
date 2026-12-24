//! Feature `reset-clean`: reset (soft, mixed, hard, keep, merge), reset another branch, and clean (preview, then run).
//! Ported: $SRC `reset-clean-service.ts` (`ResetService.reset`, `CleanService.clean`) and the service-map reset and
//! clean rows.
//!
//! Safety (ARCHITECTURE §12, convention §11.4): `reset --hard` and `--merge`, and `clean`, lose work that git cannot
//! bring back. They are refused until the caller says `confirmed: true`; `clean` additionally never runs without
//! the list of what it would remove (`cleanPreview`) being asked for first by the person's flow, and the preview
//! uses the same flags as the run, so it lists exactly what the run deletes.
//!
//! Decisions (for review): (1) "reset another branch" is `git branch -f <branch> <commit>`: git itself refuses to
//! move the branch that is checked out (here or in another worktree), so the current branch can only be reset with
//! `reset`; (2) `clean` has no "dry run" flag on the run command: the preview is its own command, and the run always
//! uses `-f` (git refuses to clean without it).

use std::path::PathBuf;
use std::sync::Arc;

use gx_contracts::{Origin, RepoSessionInfo};
use gx_git_commands::commands::local::{
    clean, create_branch, reset, CleanMode, CleanOptions, ResetMode, ResetOptions,
};
use gx_git_commands::operation::{Guard, Hooks, OperationSpec, Step};
use gx_git_engine::{ExecuteOptions, GitModule};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, SessionId, Slice,
};
use serde::Deserialize;
use serde_json::json;

/// Announced when a clean preview arrived (`repo` = the session).
pub const PREVIEW_EVENT: &str = "ResetClean.PreviewLoaded";

/// Per-session state: the last clean preview.
#[derive(Clone, Default)]
pub struct ResetCleanState {
    seq: u64,
    preview: Option<Vec<String>>,
    error: Option<String>,
    answers: u64,
}

impl Slice for ResetCleanState {}

impl ResetCleanState {
    /// What the last preview said clean would remove, as git prints the paths; `None` before any preview.
    pub fn preview(&self) -> Option<&[String]> {
        self.preview.as_deref()
    }

    /// How many previews have been answered, to tell a new answer from an equal old one.
    pub fn answers(&self) -> u64 {
        self.answers
    }

    /// Why the last preview failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

/// The feature.
pub struct ResetCleanFeature;

impl Feature for ResetCleanFeature {
    fn id(&self) -> &'static str {
        "reset-clean"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.session_slice::<ResetCleanState>()?;
        installer.command::<Reset>()?;
        installer.command::<ResetBranch>()?;
        installer.command::<CleanPreview>()?;
        installer.command::<PreviewLoaded>()?;
        installer.command::<Clean>()?;
        installer.strings(&[
            ("resetClean.reset", "Reset"),
            (
                "resetClean.confirmReset",
                "This reset throws away uncommitted changes. They cannot be recovered.",
            ),
            (
                "resetClean.confirmClean",
                "Delete these files? They cannot be recovered.",
            ),
            ("resetClean.badName", "That is not a valid name or revision"),
        ]);
        Ok(())
    }
}

/// Who may change the repository.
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

fn session(ctx: &Ctx<'_>) -> Result<SessionId, CommandError> {
    // The kernel refuses a repo-scoped command without a session, so this is a bug, not a user error.
    ctx.repo()
        .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))
}

fn run(ctx: &mut Ctx<'_>, spec: &OperationSpec) -> Result<(), CommandError> {
    let id = session(ctx)?;
    ctx.enqueue(
        CommandRequest::new("operations.start", Origin::Event)
            .on_repo(id)
            .with_params(spec.to_params()),
    );
    Ok(())
}

fn check_name(name: &str) -> Result<(), CommandError> {
    if name.trim().is_empty() || name.starts_with('-') || name.contains(['\n', '\r', '\0']) {
        return Err(CommandError::Failed {
            key: "resetClean.badName".into(),
            detail: name.into(),
        });
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ResetParams {
    mode: ResetMode,
    #[serde(default)]
    options: ResetOptions,
    /// The person said yes to losing uncommitted changes (hard and merge).
    #[serde(default)]
    confirmed: bool,
    #[serde(default)]
    hooks: Hooks,
}

/// `reset.reset`.
struct Reset;

impl Command for Reset {
    const ID: &'static str = "resetClean.reset";
    type Params = ResetParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            destructive: true,
            ..meta("resetClean.reset")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ResetParams) -> Result<(), CommandError> {
        for name in [&p.options.commit, &p.options.path].into_iter().flatten() {
            // A path may start with a dot or a letter; only an option-looking or empty value is refused.
            check_name(name)?;
        }
        // 1. Hard and merge overwrite the working tree; soft, mixed and keep keep every change.
        if matches!(p.mode, ResetMode::Hard | ResetMode::Merge) && !p.confirmed {
            return Err(CommandError::NeedsConfirm(gx_contracts::Message::new(
                "resetClean.confirmReset",
            )));
        }
        let mut spec = OperationSpec::single("Reset", reset(p.mode, &p.options));
        spec.guard = Some(Guard::CanStartOperation);
        spec.hooks = p.hooks;
        run(ctx, &spec)
    }
}

#[derive(Debug, Deserialize)]
struct ResetBranchParams {
    branch: String,
    commit: String,
}

/// `resetClean.resetBranch`: moves a branch that is not checked out to `commit`.
struct ResetBranch;

impl Command for ResetBranch {
    const ID: &'static str = "resetClean.resetBranch";
    type Params = ResetBranchParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("resetClean.reset")
    }
    fn run(ctx: &mut Ctx<'_>, p: ResetBranchParams) -> Result<(), CommandError> {
        check_name(&p.branch)?;
        check_name(&p.commit)?;
        // `git branch -f` refuses a branch that is checked out, so no work in a tree is touched.
        let spec = OperationSpec::single(
            format!("Reset {}", p.branch),
            create_branch(&p.branch, &p.commit, false, true),
        );
        run(ctx, &spec)
    }
}

// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct CleanParams {
    #[serde(default)]
    mode: CleanMode,
    #[serde(default)]
    directories: bool,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    confirmed: bool,
}

impl CleanParams {
    fn options(&self, dry_run: bool) -> CleanOptions {
        CleanOptions {
            dry_run,
            directories: self.directories,
            paths: self.paths.clone(),
            exclude: self.exclude.clone(),
        }
    }
}

/// `resetClean.cleanPreview`: lists what `clean` would remove; the newest request wins.
struct CleanPreview;

impl Command for CleanPreview {
    const ID: &'static str = "resetClean.cleanPreview";
    type Params = CleanParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            repo_scoped: true,
            ..CommandMeta::basic("resetClean.cleanPreview")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: CleanParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir);
        let command = clean(p.mode, &p.options(true));
        let state = ctx.session_mut::<ResetCleanState>(id)?;
        state.seq += 1;
        let seq = state.seq;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("resetClean/preview/{}", id.0))),
            name: "clean-preview",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let result = module
                    .execute(&command, &ExecuteOptions::default())
                    .map(|r| {
                        // `Would remove <path>` per line; the prefix is git's, the rest is the path as printed.
                        r.stdout_text()
                            .lines()
                            .filter_map(|line| line.strip_prefix("Would remove ").map(unquote_c_style))
                            .collect::<Vec<_>>()
                    })
                    .map_err(|e| e.to_string());
                CommandRequest::new(PreviewLoaded::ID, Origin::Job)
                    .on_repo(id)
                    .with_params(json!({ "seq": seq, "result": result }))
            }),
        });
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct PreviewParams {
    seq: u64,
    result: Result<Vec<String>, String>,
}

/// `resetClean.previewLoaded`: the job's answer (only a job sends it).
struct PreviewLoaded;

impl Command for PreviewLoaded {
    const ID: &'static str = "resetClean.previewLoaded";
    type Params = PreviewParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            repo_scoped: true,
            ..CommandMeta::basic("resetClean.previewLoaded")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: PreviewParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<ResetCleanState>(id)?;
        // A newer request is on its way: this answer is old.
        if p.seq != state.seq {
            return Ok(());
        }
        state.answers += 1;
        match p.result {
            Ok(list) => {
                state.preview = Some(list);
                state.error = None;
            }
            Err(message) => state.error = Some(message),
        }
        ctx.emit(PREVIEW_EVENT, Some(id), serde_json::Value::Null);
        Ok(())
    }
}

/// `resetClean.clean`: removes the files; cannot be undone, so it asks first.
struct Clean;

impl Command for Clean {
    const ID: &'static str = "resetClean.clean";
    type Params = CleanParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            destructive: true,
            ..meta("resetClean.clean")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: CleanParams) -> Result<(), CommandError> {
        if !p.confirmed {
            return Err(CommandError::NeedsConfirm(gx_contracts::Message::new(
                "resetClean.confirmClean",
            )));
        }
        // The same flags as the preview, with `-f` instead of `--dry-run`.
        let step = Step::from(clean(p.mode, &p.options(false)));
        run(
            ctx,
            &OperationSpec {
                label: "Clean".into(),
                steps: vec![step],
                ..OperationSpec::default()
            },
        )
    }
}

/// Git prints a path with a space-free but unusual name (non-ASCII, tab, quote, backslash) C-quoted:
/// `"with \342\230\225.txt"`. This gives the real name back; an unquoted path is returned as it is.
fn unquote_c_style(text: &str) -> String {
    // 1. Only a text wrapped in double quotes is quoted.
    let Some(inner) = text.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) else {
        return text.to_owned();
    };
    let mut bytes: Vec<u8> = Vec::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        // 2. Anything but a backslash is itself.
        if c != '\\' {
            let mut buf = [0_u8; 4];
            bytes.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            continue;
        }
        // 3. A backslash starts a one-letter escape or three octal digits (one byte of a UTF-8 sequence).
        match chars.next() {
            Some('a') => bytes.push(7),
            Some('b') => bytes.push(8),
            Some('f') => bytes.push(12),
            Some('n') => bytes.push(b'\n'),
            Some('r') => bytes.push(b'\r'),
            Some('t') => bytes.push(b'\t'),
            Some('v') => bytes.push(11),
            Some(d @ '0'..='3') => {
                let mut value = d.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    if let Some(next) = chars.next_if(|n| n.is_digit(8)) {
                        value = value * 8 + next.to_digit(8).unwrap_or(0);
                    }
                }
                bytes.push(u8::try_from(value).unwrap_or(b'?'));
            }
            // `\\` and `\"` stand for themselves.
            Some(other) => {
                let mut buf = [0_u8; 4];
                bytes.extend_from_slice(other.encode_utf8(&mut buf).as_bytes());
            }
            None => bytes.push(b'\\'),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::unquote_c_style;

    #[test]
    fn gives_the_real_name_back() {
        assert_eq!(unquote_c_style("plain.txt"), "plain.txt");
        assert_eq!(
            unquote_c_style("\"with space \\342\\230\\225.txt\""),
            "with space ☕.txt"
        );
        assert_eq!(unquote_c_style("\"tab\\there\""), "tab\there");
        assert_eq!(unquote_c_style("\"quote\\\"and\\\\slash\""), "quote\"and\\slash");
        assert_eq!(unquote_c_style("\"nl\\n\""), "nl\n");
        // A name that merely starts with a quote is not a quoted name.
        assert_eq!(unquote_c_style("\"half"), "\"half");
    }
}
