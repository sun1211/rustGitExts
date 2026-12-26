//! Quick Look of a changed file (`$SRC` service-map `quickLookFile` and `quickLookRevision`): says which file on disk to preview. The
//! window shows it, because the system's panel belongs to the main thread.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gx_contracts::Origin;
use gx_git_engine::GitModule;
use gx_kernel::{Command, CommandError, CommandMeta, CommandRequest, Ctx, JobSpec, Pool, Slice};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{check_plain, invalid, session, target_path, working_dir, ORIGINS};

/// How long the copy of a committed file is kept for the panel.
pub const PREVIEW_KEPT_MS: u64 = 5 * 60_000;

/// What the last Quick Look came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preview {
    /// This file is ready to be shown.
    File(PathBuf),
    /// Why there is none.
    Failed(String),
}

/// The answers for the window.
#[derive(Clone, Default)]
pub struct ExternalState {
    /// The number of the last ask: the answer to an older one is not shown any more.
    asked: u64,
    /// Every answer has a higher number than the one before, so the window shows each once.
    answered: u64,
    preview: Option<Preview>,
    /// The folders made for copies; nothing else is ever removed.
    folders: BTreeSet<PathBuf>,
}

impl Slice for ExternalState {}

impl ExternalState {
    /// The last answer and its number.
    pub fn preview(&self) -> Option<(u64, &Preview)> {
        self.preview.as_ref().map(|p| (self.answered, p))
    }

    fn answer(&mut self, preview: Preview) {
        self.answered += 1;
        self.preview = Some(preview);
    }
}

/// `external.quickLook` params: a file of the repository, as it is on disk or as it is in `revision`.
#[derive(Debug, Deserialize)]
pub(crate) struct QuickLookParams {
    path: String,
    #[serde(default)]
    revision: Option<String>,
}

/// `external.quickLook`: makes the file ready for the preview.
pub(crate) struct QuickLook;

impl Command for QuickLook {
    const ID: &'static str = "external.quickLook";
    type Params = QuickLookParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            repo_scoped: true,
            ..CommandMeta::basic("external.quickLook")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: QuickLookParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        // 1. Only a file of the repository is shown.
        if Path::new(&p.path).is_absolute() {
            return Err(invalid(&p.path));
        }
        let target = target_path(ctx, &p.path)?;
        let state = ctx.slice_mut::<ExternalState>()?;
        state.asked += 1;
        let asked = state.asked;
        // 2. The file on disk is ready as it is.
        let Some(revision) = p.revision else {
            state.answer(Preview::File(target));
            return Ok(());
        };
        // 3. A committed one is copied to a folder of its own first: the panel needs a real file, with its name.
        check_plain(&revision)?;
        let name = target.file_name().ok_or_else(|| invalid(&p.path))?.to_owned();
        let cwd = working_dir(ctx, id)?;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: None,
            name: "quick-look",
            run: Box::new(move |env| {
                let answer = GitModule::new(Arc::clone(env.git), cwd)
                    .get_file_content(&revision, &p.path)
                    .map_err(|e| e.to_string())
                    .and_then(|content| {
                        let folder = private_folder().map_err(|e| e.to_string())?;
                        // The folder is reported even when the file cannot be written, so that it is removed.
                        let written = std::fs::write(folder.join(&name), content);
                        Ok((folder, written.err().map(|e| e.to_string())))
                    });
                let (folder, error) = match answer {
                    Ok((folder, error)) => (Some(folder), error),
                    Err(error) => (None, Some(error)),
                };
                let ready = ReadyParams {
                    asked,
                    file: folder.as_ref().map(|f| f.join(&name)),
                    folder,
                    error,
                };
                CommandRequest::new(QuickLookReady::ID, Origin::Job).with_params(json!(ready))
            }),
        });
        Ok(())
    }
}

/// A new empty folder that only this user can read (`mkdtemp`): what is copied is the repository's content.
fn private_folder() -> std::io::Result<PathBuf> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut last = std::io::ErrorKind::AlreadyExists.into();
    // `create` fails when the name is taken, so a folder of another program is never used; then the next name is tried.
    for _ in 0..100 {
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let folder = std::env::temp_dir().join(format!("gitext-quicklook-{n}-{nanos}"));
        #[allow(unused_mut)] // only Unix sets a mode
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// What the copying job reports.
#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct ReadyParams {
    asked: u64,
    folder: Option<PathBuf>,
    file: Option<PathBuf>,
    error: Option<String>,
}

/// `external.quickLookReady`: the job's answer (only a job sends it).
pub(crate) struct QuickLookReady;

impl Command for QuickLookReady {
    const ID: &'static str = "external.quickLookReady";
    type Params = ReadyParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..CommandMeta::basic("external.quickLookReady")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ReadyParams) -> Result<(), CommandError> {
        let state = ctx.slice_mut::<ExternalState>()?;
        // 1. Another file was asked for since: this one is not shown any more.
        if p.asked == state.asked {
            match (p.error, p.file) {
                (None, Some(file)) => state.answer(Preview::File(file)),
                (error, _) => state.answer(Preview::Failed(error.unwrap_or_default())),
            }
        }
        // 2. Shown or not, the copy goes after a while.
        if let Some(folder) = p.folder {
            state.folders.insert(folder.clone());
            let request = CommandRequest::new(PreviewExpired::ID, Origin::Timer)
                .with_params(json!({ "folder": folder }));
            let key = format!("external/quick-look/{}", folder.display());
            ctx.timer_after(&key, Duration::from_millis(PREVIEW_KEPT_MS), request);
        }
        Ok(())
    }
}

/// `external.previewExpired` params.
#[derive(Debug, Deserialize)]
pub(crate) struct ExpiredParams {
    folder: PathBuf,
}

/// `external.previewExpired`: removes a copy (only a timer sends it).
pub(crate) struct PreviewExpired;

impl Command for PreviewExpired {
    const ID: &'static str = "external.previewExpired";
    type Params = ExpiredParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Timer],
            ..CommandMeta::basic("external.previewExpired")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ExpiredParams) -> Result<(), CommandError> {
        // Only a folder this feature made is removed.
        if ctx.slice_mut::<ExternalState>()?.folders.remove(&p.folder) {
            ctx.effect("remove-preview", move |_| {
                let _ = std::fs::remove_dir_all(&p.folder);
                None
            });
        }
        Ok(())
    }
}
