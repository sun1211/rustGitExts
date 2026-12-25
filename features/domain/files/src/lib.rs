//! Feature `files`: what the lower pane and the diff views read about files: commit files, file diffs, diff stats,
//! trees, file content, blame, grep, reflog and raw objects. Ported: $SRC `apps/desktop/src/main/service-map.ts`
//! (`getCommitFiles`, `getFileDiff`, `getCommitFileDiff`, `getDiffBetween`, `getFilesBetween`, `getDiffStat`,
//! `getTree`, `getFileContent`, `getBlame`, `getReflog`, `grep`, `showObject`) and `repository-info-service.ts`.
//!
//! One command, `files.read{request}`, carries all of them as a tagged [`Request`]; its answer lands in the session
//! slice under the request's kind (`FilesState::answer("commitFiles")`). Latest request of a kind wins, so scrolling
//! through commits never shows an older commit's files. Different kinds do not cancel each other.
//!
//! DEVIATIONS (for review): (1) one tagged command instead of one command per method (same behaviours, one key
//! per kind); (2) a patch or file larger than [`SIZE_LIMIT_BYTES`] answers [`Output::TooLarge`] instead of its text
//! ($SRC had no limit; ARCHITECTURE P8 "input is hostile"); (3) binary patches and files are flagged, not decoded;
//! (4) `quickLookFile`/`quickLookRevision` are OS actions, they belong to the shell (P4-04), not here; (5) the File history dialog
//! (P7-04) reads on channels of its own, `fileHistory`, `historyDiff` and `historyContent`: its Diff and View tabs ask for
//! another commit's file than the lower pane shows behind it, and one channel per kind would replace the pane's answer.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use gx_contracts::{Origin, RepoSessionInfo};
use gx_git_commands::commands::read::{
    DiffFileOptions, DiffOptions, DiffWhitespaceMode, GrepOptions, LogOptions, LsTreeOptions,
};
use gx_git_engine::GitModule;
use gx_git_model::{BlameLine, GitExtError, GitItemStatus, GitRevision};
use gx_git_parsers::{parse_grep_output, text::decode, DiffNumstatEntry, GrepMatch, ReflogEntry, TreeEntry};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, SessionId, Slice,
};
use serde::Deserialize;
use serde_json::json;

/// Largest patch or file the pane receives as text; beyond it the answer names this limit.
pub const SIZE_LIMIT_BYTES: usize = 8 * 1024 * 1024;
/// Git's well-known empty tree: the "parent" of a root commit.
pub const EMPTY_TREE_OBJECT_ID: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
/// The most commits the File history dialog lists (`getRevisions({ …, maxCount: 1000 })`).
pub const HISTORY_LIMIT: u64 = 1000;
/// Announced when an answer arrived (payload `{kind}`; `repo` = the session).
pub const ANSWER_EVENT: &str = "Files.Answered";

/// Text options of a diff (`DiffTextOptions`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct TextOptions {
    /// `eol`, `change` or `all`.
    pub whitespace: Option<DiffWhitespaceMode>,
    pub context_lines: Option<u32>,
}

/// What `getDiffStat` counted.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "target", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum StatTarget {
    Worktree,
    Index,
    Compare { from: String, to: String },
    Commit { object_id: String },
}

/// One read the pane asks for.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Request {
    CommitFiles {
        object_id: String,
    },
    FileDiff {
        path: String,
        #[serde(default)]
        staged: bool,
        #[serde(default)]
        untracked: bool,
        #[serde(flatten)]
        text: TextOptions,
    },
    CommitFileDiff {
        object_id: String,
        path: String,
        #[serde(flatten)]
        text: TextOptions,
    },
    DiffBetween {
        from: String,
        to: String,
        path: String,
        #[serde(flatten)]
        text: TextOptions,
    },
    FilesBetween {
        from: String,
        to: String,
    },
    DiffStat {
        stat: StatTarget,
    },
    Tree {
        revision: String,
        path: Option<String>,
    },
    FileContent {
        revision: String,
        path: String,
    },
    Blame {
        path: String,
        revision: Option<String>,
    },
    Grep {
        pattern: String,
        #[serde(default)]
        ignore_case: bool,
        revision: Option<String>,
    },
    Reflog {
        reference: Option<String>,
    },
    ShowObject {
        object_id: String,
    },
    /// The commits of the checked-out branch that touched `path` (the File history dialog's list), at most [`HISTORY_LIMIT`].
    FileHistory {
        path: String,
        /// `--follow`: go on through renames.
        #[serde(default)]
        follow: bool,
    },
    /// [`Request::CommitFileDiff`] on the File history dialog's own channel.
    HistoryDiff {
        object_id: String,
        path: String,
        #[serde(flatten)]
        text: TextOptions,
    },
    /// [`Request::FileContent`] on the File history dialog's own channel.
    HistoryContent {
        revision: String,
        path: String,
    },
}

impl Request {
    /// The channel of the answer: the newest request of a kind replaces the older one.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::CommitFiles { .. } => "commitFiles",
            Self::FileDiff { .. } => "fileDiff",
            Self::CommitFileDiff { .. } => "commitFileDiff",
            Self::DiffBetween { .. } => "diffBetween",
            Self::FilesBetween { .. } => "filesBetween",
            Self::DiffStat { .. } => "diffStat",
            Self::Tree { .. } => "tree",
            Self::FileContent { .. } => "fileContent",
            Self::Blame { .. } => "blame",
            Self::Grep { .. } => "grep",
            Self::Reflog { .. } => "reflog",
            Self::ShowObject { .. } => "showObject",
            Self::FileHistory { .. } => "fileHistory",
            Self::HistoryDiff { .. } => "historyDiff",
            Self::HistoryContent { .. } => "historyContent",
        }
    }

    /// Every revision-like argument; a leading dash would be read by git as an option, never as a revision.
    fn revisions(&self) -> Vec<&str> {
        match self {
            Self::CommitFiles { object_id }
            | Self::CommitFileDiff { object_id, .. }
            | Self::HistoryDiff { object_id, .. }
            | Self::ShowObject { object_id } => {
                vec![object_id]
            }
            Self::DiffBetween { from, to, .. } | Self::FilesBetween { from, to } => vec![from, to],
            Self::DiffStat {
                stat: StatTarget::Compare { from, to },
            } => vec![from, to],
            Self::DiffStat {
                stat: StatTarget::Commit { object_id },
            } => vec![object_id],
            Self::Tree { revision, .. }
            | Self::FileContent { revision, .. }
            | Self::HistoryContent { revision, .. } => vec![revision],
            Self::Blame {
                revision: Some(revision),
                ..
            }
            | Self::Grep {
                revision: Some(revision),
                ..
            } => {
                vec![revision]
            }
            Self::Reflog {
                reference: Some(reference),
            } => vec![reference],
            _ => Vec::new(),
        }
    }
}

/// A patch or a file's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    /// Git says the file is binary (a patch of "Binary files differ", or content with a NUL).
    pub is_binary: bool,
}

/// The answer of one read.
#[derive(Clone, Debug)]
pub enum Output {
    Files(Vec<GitItemStatus>),
    Stat(Vec<DiffNumstatEntry>),
    Patch(Text),
    Content(Text),
    Tree(Vec<TreeEntry>),
    Blame(Vec<BlameLine>),
    Grep(Vec<GrepMatch>),
    Reflog(Vec<ReflogEntry>),
    /// The commits of a file's history, newest first, each with its full message.
    History(Vec<GitRevision>),
    Object(String),
    /// Bigger than [`SIZE_LIMIT_BYTES`]; the text is not sent.
    TooLarge {
        limit: usize,
        size: usize,
    },
}

/// The newest answer of one kind.
#[derive(Clone, Debug)]
pub struct Answer {
    pub request: Request,
    pub result: Result<Output, String>,
}

type Slot = Arc<Mutex<HashMap<(&'static str, u64), Result<Output, String>>>>;

/// Per-session state.
#[derive(Clone, Default)]
pub struct FilesState {
    seqs: HashMap<&'static str, u64>,
    /// Shared, so that the kernel's copy of this state before a command does not copy a text of many megabytes.
    answers: HashMap<&'static str, Arc<Answer>>,
    requests: HashMap<&'static str, Request>,
    slot: Slot,
}

impl Slice for FilesState {}

impl FilesState {
    /// The newest answer of `kind` (see [`Request::kind`]).
    pub fn answer(&self, kind: &str) -> Option<&Answer> {
        self.answers.get(kind).map(Arc::as_ref)
    }
}

/// The feature.
pub struct FilesFeature;

impl Feature for FilesFeature {
    fn id(&self) -> &'static str {
        "files"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.session_slice::<FilesState>()?;
        installer.command::<Read>()?;
        installer.command::<Answered>()?;
        Ok(())
    }
}

fn session(ctx: &Ctx<'_>) -> Result<SessionId, CommandError> {
    // The kernel refuses a repo-scoped command without a session, so this is a bug, not a user error.
    ctx.repo()
        .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Deserialize)]
struct ReadParams {
    request: Request,
}

/// `files.read`: starts one read; the answer arrives through `files.answered`.
struct Read;

impl Command for Read {
    const ID: &'static str = "files.read";
    type Params = ReadParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            repo_scoped: true,
            ..CommandMeta::basic("files.read")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ReadParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = std::path::PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir);
        let request = p.request;
        // 1. Input is hostile: a revision that looks like an option never reaches git.
        if let Some(bad) = request
            .revisions()
            .into_iter()
            .find(|r| r.is_empty() || r.starts_with('-'))
        {
            return Err(CommandError::InvalidParams(format!("not a revision: {bad:?}")));
        }
        // 2. Number the request of this kind; an older answer is dropped when it arrives.
        let kind = request.kind();
        let state = ctx.session_mut::<FilesState>(id)?;
        let seq = state.seqs.entry(kind).or_insert(0);
        *seq += 1;
        let seq = *seq;
        state.requests.insert(kind, request.clone());
        let slot = Arc::clone(&state.slot);
        // 3. The read runs on the Io pool, one key per kind (latest wins).
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("files/{kind}/{}", id.0))),
            name: "files-read",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let result = read(&module, &request).map_err(|e| e.to_string());
                lock(&slot).insert((kind, seq), result);
                CommandRequest::new(Answered::ID, Origin::Job)
                    .with_params(json!({ "kind": kind, "seq": seq }))
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct AnsweredParams {
    kind: String,
    seq: u64,
}

/// `files.answered`: a read finished.
struct Answered;

impl Command for Answered {
    const ID: &'static str = "files.answered";
    type Params = AnsweredParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            repo_scoped: true,
            ..CommandMeta::basic("files.answered")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: AnsweredParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<FilesState>(id)?;
        let Some((&kind, &current)) = state.seqs.get_key_value(p.kind.as_str()) else {
            return Ok(());
        };
        // 1. Superseded by a newer request of the same kind: nothing to show. Its result is forgotten too.
        let taken = lock(&state.slot).remove(&(kind, p.seq));
        if p.seq != current {
            return Ok(());
        }
        let (Some(result), Some(request)) = (taken, state.requests.get(kind).cloned()) else {
            return Ok(());
        };
        state.answers.insert(kind, Arc::new(Answer { request, result }));
        ctx.emit(ANSWER_EVENT, Some(id), json!({ "kind": kind }));
        Ok(())
    }
}

/// Diff options of one patch read.
fn file_options(text: &TextOptions) -> DiffFileOptions {
    DiffFileOptions {
        diff: DiffOptions {
            whitespace: text.whitespace,
            ..DiffOptions::default()
        },
        context_lines: text.context_lines,
        no_index: false,
    }
}

/// A patch as text, flagged when binary, or `TooLarge`.
fn patch_output(bytes: Vec<u8>) -> Output {
    if bytes.len() > SIZE_LIMIT_BYTES {
        return Output::TooLarge {
            limit: SIZE_LIMIT_BYTES,
            size: bytes.len(),
        };
    }
    let text = decode(&bytes).into_owned();
    let is_binary = text
        .lines()
        .any(|l| l.starts_with("Binary files ") || l.starts_with("GIT binary patch"));
    Output::Patch(Text { text, is_binary })
}

/// `from` -> `to` first against the commit's parent; a root commit has none, so the empty tree stands in.
///
/// The original falls back to the empty tree after any failure, which shows a file whose old text cannot be read as added; the owner chose
/// the error (2026-12-25).
fn with_parent<T>(
    module: &GitModule,
    object_id: &str,
    mut read: impl FnMut(&str) -> Result<T, GitExtError>,
) -> Result<T, GitExtError> {
    let error = match read(&format!("{object_id}^")) {
        Ok(answer) => return Ok(answer),
        Err(error) => error,
    };
    // Git names no parent: this is a first commit.
    let own = LogOptions {
        extra_args: vec![object_id.to_owned()],
        max_count: Some(1),
        ..LogOptions::default()
    };
    match module.get_revisions(&own)?.first() {
        Some(commit) if commit.parent_ids.as_ref().is_some_and(Vec::is_empty) => read(EMPTY_TREE_OBJECT_ID),
        _ => Err(error),
    }
}

fn range(from: &str, to: &str) -> DiffOptions {
    DiffOptions {
        from_revision: Some(from.to_owned()),
        to_revision: Some(to.to_owned()),
        ..DiffOptions::default()
    }
}

/// The log of the File history dialog: the checked-out branch's commits that touched `path` (given after `--`, so a name that looks
/// like an option is a name), newest first, at most [`HISTORY_LIMIT`], with `--follow` when asked.
pub fn history_options(path: &str, follow: bool) -> LogOptions {
    LogOptions {
        paths: vec![path.to_owned()],
        follow,
        max_count: Some(HISTORY_LIMIT),
        ..LogOptions::default()
    }
}

/// The git work of one request.
fn read(module: &GitModule, request: &Request) -> Result<Output, GitExtError> {
    Ok(match request {
        Request::CommitFiles { object_id } => Output::Files(with_parent(module, object_id, |from| {
            module.get_diff_files(&range(from, object_id))
        })?),
        Request::FilesBetween { from, to } => Output::Files(module.get_diff_files(&range(from, to))?),
        Request::FileDiff {
            path,
            staged,
            untracked,
            text,
        } => {
            let mut options = file_options(text);
            options.diff.staged = *staged;
            options.no_index = *untracked;
            patch_output(module.get_diff_content(path, &options)?)
        }
        Request::CommitFileDiff {
            object_id,
            path,
            text,
        }
        | Request::HistoryDiff {
            object_id,
            path,
            text,
        } => patch_output(with_parent(module, object_id, |from| {
            let mut options = file_options(text);
            options.diff = DiffOptions {
                whitespace: text.whitespace,
                ..range(from, object_id)
            };
            module.get_diff_content(path, &options)
        })?),
        Request::DiffBetween { from, to, path, text } => {
            let mut options = file_options(text);
            options.diff = DiffOptions {
                whitespace: text.whitespace,
                ..range(from, to)
            };
            patch_output(module.get_diff_content(path, &options)?)
        }
        Request::DiffStat { stat } => Output::Stat(match stat {
            StatTarget::Worktree => module.get_diff_numstat(&DiffOptions::default())?,
            StatTarget::Index => module.get_diff_numstat(&DiffOptions {
                staged: true,
                ..DiffOptions::default()
            })?,
            StatTarget::Compare { from, to } => module.get_diff_numstat(&range(from, to))?,
            StatTarget::Commit { object_id } => with_parent(module, object_id, |from| {
                module.get_diff_numstat(&range(from, object_id))
            })?,
        }),
        Request::Tree { revision, path } => Output::Tree(module.get_tree(
            revision,
            &LsTreeOptions {
                recursive: false,
                path: path.clone(),
            },
        )?),
        Request::FileContent { revision, path } | Request::HistoryContent { revision, path } => {
            let bytes = module.get_file_content(revision, path)?;
            if bytes.len() > SIZE_LIMIT_BYTES {
                return Ok(Output::TooLarge {
                    limit: SIZE_LIMIT_BYTES,
                    size: bytes.len(),
                });
            }
            // A NUL byte is how git itself tells binary from text.
            let is_binary = bytes.contains(&0);
            let text = if is_binary {
                String::new()
            } else {
                decode(&bytes).into_owned()
            };
            Output::Content(Text { text, is_binary })
        }
        Request::FileHistory { path, follow } => {
            Output::History(module.get_revisions(&history_options(path, *follow))?)
        }
        Request::Blame { path, revision } => Output::Blame(module.get_blame(path, revision.as_deref())?),
        Request::Grep {
            pattern,
            ignore_case,
            revision,
        } => {
            // 1. An empty pattern matches everything: nothing is searched.
            if pattern.trim().is_empty() {
                return Ok(Output::Grep(Vec::new()));
            }
            // 2. `git grep` takes the pattern positionally, so a leading dash would be read as an option (some run a
            //    program: `--open-files-in-pager`). `[-]` matches the same dash in every regex flavour git uses.
            let safe = match pattern.strip_prefix('-') {
                Some(rest) => format!("[-]{rest}"),
                None => pattern.clone(),
            };
            let options = GrepOptions {
                ignore_case: *ignore_case,
                revision: revision.clone(),
            };
            // 3. Exit 1 is git grep's "nothing found"; anything else non-zero (a bad regex) is a real failure.
            let result = module.execute(
                &gx_git_commands::commands::read::grep(&safe, &options),
                &gx_git_engine::ExecuteOptions {
                    accept_exit_codes: vec![1],
                    ..Default::default()
                },
            )?;
            Output::Grep(parse_grep_output(&result.stdout))
        }
        Request::Reflog { reference } => {
            Output::Reflog(module.get_reflog(reference.as_deref().unwrap_or("HEAD"))?)
        }
        Request::ShowObject { object_id } => {
            let result = module.execute(
                &gx_git_commands::commands::read::cat_file(object_id),
                &gx_git_engine::ExecuteOptions::default(),
            )?;
            match patch_output(result.stdout) {
                Output::Patch(text) => Output::Object(text.text),
                other => other,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Spec (RES-L3): the kernel copies this state before every command that changes it; a text of 5 MB is not copied with it.
    #[test]
    fn a_copy_of_the_state_shares_the_text() {
        let mut state = FilesState::default();
        let request = Request::CommitFiles {
            object_id: "a".repeat(40),
        };
        let result = Err("x".repeat(5_000_000));
        state
            .answers
            .insert("patch", Arc::new(Answer { request, result }));
        let copy = state.clone();
        let (Some(a), Some(b)) = (state.answer("patch"), copy.answer("patch")) else {
            panic!("no answer")
        };
        assert!(std::ptr::eq(a, b));
    }

    #[test]
    fn a_patch_at_the_limit_is_text_and_one_byte_more_is_too_large() {
        assert!(matches!(
            patch_output(vec![b'a'; SIZE_LIMIT_BYTES]),
            Output::Patch(_)
        ));
        assert!(matches!(
            patch_output(vec![b'a'; SIZE_LIMIT_BYTES + 1]),
            Output::TooLarge { limit: SIZE_LIMIT_BYTES, size } if size == SIZE_LIMIT_BYTES + 1
        ));
    }

    #[test]
    fn only_git_binary_markers_flag_a_patch() {
        let flagged =
            |text: &str| matches!(patch_output(text.as_bytes().to_vec()), Output::Patch(t) if t.is_binary);
        assert!(flagged("diff --git a/x b/x\nBinary files a/x and b/x differ\n"));
        assert!(flagged("GIT binary patch\nliteral 3\n"));
        assert!(!flagged("+Binary files are mentioned in this added line\n"));
    }
}
