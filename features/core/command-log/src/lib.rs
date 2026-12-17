//! L3 core feature `command-log`: every git process with redacted argv, duration, exit code and bounded output
//! (Ported: `$SRC` `apps/desktop/src/main/command-log.ts`; service-map `getCommandLog`, `getCommandLogChanges`,
//! `clearCommandLog`). Reads are selectors on [`SharedCommandLog`]; clearing is the command `commandLog.clear`.

mod capture;
mod log;
mod runner;

pub use capture::{CapturedOutput, OutputCapture, CAPTURE_LIMIT, MAX_OUTPUT_CHARS, REDACT_MARGIN};
pub use log::{
    to_since_revision, CommandLog, CommandLogChanges, CommandLogEntry, MAX_ENTRIES, MAX_STORED_OUTPUT_CHARS,
    OUTPUT_DROPPED_MARKER, TRUNCATION_MARKER,
};
pub use runner::{LoggingGitRunner, SharedCommandLog};

use gx_kernel::{Command, CommandError, CommandMeta, Ctx, Feature, FeatureKind, InstallError, Installer};

/// Clears the log. The log lives outside the store (jobs write it from pool threads), so the work is an effect.
struct ClearCommandLog;

impl Command for ClearCommandLog {
    const ID: &'static str = "commandLog.clear";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("commandLog.clear")
    }
    fn run(ctx: &mut Ctx<'_>, _params: ()) -> Result<(), CommandError> {
        // Clear after the commit, so a failed command never loses the log; the handle is a service the composition
        // root registered (a missing one means nothing to clear).
        ctx.effect("commandLog.clear", move |services| {
            if let Some(handle) = services.get::<SharedCommandLog>() {
                handle.clear();
            }
            None
        });
        Ok(())
    }
}

/// The feature.
pub struct CommandLogFeature;

impl Feature for CommandLogFeature {
    fn id(&self) -> &'static str {
        "command-log"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Core
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.command::<ClearCommandLog>()?;
        installer.strings(&[("commandLog.title", "Git command log")]);
        Ok(())
    }
}
