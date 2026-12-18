//! Feature `updates`: checks the release feed, keeps the update status, opens the download page.
//! Ported: $SRC `apps/desktop/src/main/updater.ts` (status machine, channel, weekly cadence) with the rules from
//! `libs/desktop-model/src/updates.rs`; service-map rows `getUpdateStatus`, `checkForUpdates`, `downloadUpdate`,
//! `installUpdate`.
//!
//! Decisions for review: (1) the native app has no in-app replacement of itself (that was `electron-updater`), so
//! "download" and "install" become one step, `updates.openDownloadPage`, which opens the page of the release; the
//! statuses `downloading` / `ready` therefore never occur here. (2) The feed is the generic one the Electron build used:
//! `<feed>/latest.yml` (or `rc.yml` for the release-candidate channel) with `version:` and `releaseNotes:`; a version
//! different from the running one is "available". (3) An error shown to the person never carries the feed URL
//! (`sanitize_update_error`). (4) Only an `http(s)` feed is read.

use std::sync::Arc;

use gx_contracts::Origin;
use gx_desktop_model::updates::{
    is_weekly_check_due, sanitize_update_error, update_channel, UpdateChannel, UpdateStatus,
};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, Slice,
};
use gx_platform::{HttpClient, HttpLimits, HttpRequest, OsIntegration};
use serde::Deserialize;
use serde_json::json;

/// Announced when the status changed (payload = the status).
pub const STATUS_EVENT: &str = "Updates.Status";

/// What the build knows about its releases.
#[derive(Clone, Debug)]
pub struct UpdateConfig {
    /// Base URL of the feed folder (`GITEXT_UPDATE_FEED` or the build's own).
    pub feed: String,
    /// The running version.
    pub current_version: String,
    /// Where the person downloads a release.
    pub download_page: String,
}

/// App-wide update state.
#[derive(Clone, Debug)]
pub struct UpdatesState {
    config: Option<UpdateConfig>,
    status: UpdateStatus,
    last_checked_at: Option<i64>,
}

impl Slice for UpdatesState {}

impl UpdatesState {
    /// Where the flow stands.
    pub fn status(&self) -> &UpdateStatus {
        &self.status
    }
    /// When the last check ended (ms), if one did.
    pub fn last_checked_at(&self) -> Option<i64> {
        self.last_checked_at
    }
}

/// The feature. `None` = this build cannot update itself (development, no feed).
pub struct UpdatesFeature {
    config: Option<UpdateConfig>,
}

impl UpdatesFeature {
    /// A feature for a build with (or without) a release feed.
    pub fn new(config: Option<UpdateConfig>) -> Self {
        Self { config }
    }
}

impl Feature for UpdatesFeature {
    fn id(&self) -> &'static str {
        "updates"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        // 1. Only an http(s) feed is accepted; anything else makes the build "unavailable" rather than reading a file.
        let config = self
            .config
            .clone()
            .filter(|c| c.feed.starts_with("http://") || c.feed.starts_with("https://"));
        let status = if config.is_some() {
            UpdateStatus::Idle
        } else {
            UpdateStatus::Unavailable {
                reason: "Automatic updates are not configured for this build.".to_owned(),
            }
        };
        installer.slice(UpdatesState {
            config,
            status,
            last_checked_at: None,
        })?;
        installer.command::<Check>()?;
        installer.command::<Checked>()?;
        installer.command::<CheckIfDue>()?;
        installer.command::<OpenDownloadPage>()?;
        Ok(())
    }
}

const ORIGINS: &[Origin] = &[
    Origin::Ui,
    Origin::Shortcut,
    Origin::Menu,
    Origin::Launch,
    Origin::Control,
    Origin::Event,
];

fn set_status(ctx: &mut Ctx<'_>, status: UpdateStatus) -> Result<(), CommandError> {
    ctx.slice_mut::<UpdatesState>()?.status = status.clone();
    ctx.emit(
        STATUS_EVENT,
        None,
        serde_json::to_value(&status).unwrap_or(serde_json::Value::Null),
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// the feed
// ---------------------------------------------------------------------------------------------------------------

/// What a feed file says.
#[derive(Debug, PartialEq, Eq)]
pub struct Feed {
    /// `version:`.
    pub version: String,
    /// `releaseNotes:` when given as text.
    pub notes: Option<String>,
}

/// Reads the two keys of an electron-builder generic feed (`latest.yml`). Not a YAML parser: only these two top-level
/// keys, as a plain or quoted scalar or a `|` / `>` block.
pub fn parse_feed(text: &str) -> Option<Feed> {
    let mut version = None;
    let mut notes: Option<String> = None;
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        // 1. Top-level keys only (an indented line belongs to a block).
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "version" => version = Some(unquote(value)).filter(|v| !v.is_empty()),
            "releaseNotes" => {
                if value.starts_with('|') || value.starts_with('>') {
                    // 2. A block: the indented lines that follow.
                    let mut block = Vec::new();
                    while i < lines.len()
                        && (lines[i].starts_with(' ') || lines[i].starts_with('\t') || lines[i].is_empty())
                    {
                        block.push(lines[i].trim());
                        i += 1;
                    }
                    let joined = block.join("\n").trim().to_owned();
                    notes = Some(joined).filter(|n| !n.is_empty());
                } else {
                    notes = Some(unquote(value)).filter(|n| !n.is_empty());
                }
            }
            _ => {}
        }
    }
    Some(Feed {
        version: version?,
        notes,
    })
}

fn unquote(value: &str) -> String {
    let v = value.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = v.strip_prefix(quote).and_then(|r| r.strip_suffix(quote)) {
            return inner.to_owned();
        }
    }
    v.to_owned()
}

// ---------------------------------------------------------------------------------------------------------------
// commands
// ---------------------------------------------------------------------------------------------------------------

/// `updates.check` params.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckParams {
    #[serde(default)]
    allow_release_candidates: bool,
    /// Now, in ms (the caller's clock; the state keeps it for the weekly rule).
    #[serde(default)]
    now: i64,
}

/// `updates.check`: reads the feed in a job.
struct Check;

impl Command for Check {
    const ID: &'static str = "updates.check";
    type Params = CheckParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("updates.check")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: CheckParams) -> Result<(), CommandError> {
        let state = ctx.slice::<UpdatesState>()?;
        // 1. A build without a feed has nothing to check; a check already running is not started twice.
        let Some(config) = state.config.clone() else {
            return Ok(());
        };
        if state.status == UpdateStatus::Checking {
            return Ok(());
        }
        set_status(ctx, UpdateStatus::Checking)?;
        // 2. The channel decides the file: `latest.yml`, or `rc.yml` for people who opted into release candidates.
        let file = match update_channel(p.allow_release_candidates) {
            UpdateChannel::Latest => "latest.yml",
            UpdateChannel::Rc => "rc.yml",
        };
        let url = format!("{}/{file}", config.feed.trim_end_matches('/'));
        let now = p.now;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new("updates.check")),
            name: "update-check",
            run: Box::new(move |env| {
                let result = match env.services.get::<Arc<dyn HttpClient>>() {
                    None => Err("No HTTP client".to_owned()),
                    Some(http) => http
                        .request(
                            &HttpRequest::get(url),
                            &HttpLimits {
                                max_body_bytes: 256 * 1024,
                                ..HttpLimits::default()
                            },
                            env.cancel,
                        )
                        .map_err(|e| e.to_string())
                        .and_then(|r| {
                            if r.status / 100 == 2 {
                                Ok(String::from_utf8_lossy(&r.body).into_owned())
                            } else {
                                Err(format!("The server answered {}", r.status))
                            }
                        })
                        .and_then(|text| {
                            parse_feed(&text).ok_or_else(|| "The release feed is not readable".to_owned())
                        })
                        .map(|feed| json!({ "version": feed.version, "notes": feed.notes })),
                };
                let (ok, error) = match &result {
                    Ok(_) => (true, None),
                    Err(e) => (false, Some(e.clone())),
                };
                CommandRequest::new(Checked::ID, Origin::Job).with_params(json!({
                    "now": now,
                    "feed": result.ok(),
                    "ok": ok,
                    "error": error,
                }))
            }),
        });
        Ok(())
    }
}

/// What the check job reports.
#[derive(Debug, Deserialize)]
struct CheckedParams {
    now: i64,
    ok: bool,
    #[serde(default)]
    feed: Option<serde_json::Value>,
    #[serde(default)]
    error: Option<String>,
}

/// `updates.checked`: the job's answer (only a job sends it).
struct Checked;

impl Command for Checked {
    const ID: &'static str = "updates.checked";
    type Params = CheckedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..CommandMeta::basic("updates.checked")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: CheckedParams) -> Result<(), CommandError> {
        let current = ctx
            .slice::<UpdatesState>()?
            .config
            .as_ref()
            .map(|c| c.current_version.clone())
            .unwrap_or_default();
        ctx.slice_mut::<UpdatesState>()?.last_checked_at = Some(p.now);
        let status = match (p.ok, p.feed) {
            (true, Some(feed)) => {
                let version = feed["version"].as_str().unwrap_or_default().to_owned();
                if version.is_empty() || version == current {
                    UpdateStatus::UpToDate { current }
                } else {
                    UpdateStatus::Available {
                        version,
                        notes: feed["notes"].as_str().map(str::to_owned),
                    }
                }
            }
            // The message may echo the feed URL (which can carry a token): it never gets past this line.
            _ => UpdateStatus::Error {
                message: sanitize_update_error(&p.error.unwrap_or_default()),
            },
        };
        set_status(ctx, status)
    }
}

/// `updates.checkIfDue` params.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DueParams {
    /// The person's "check weekly" setting.
    enabled: bool,
    #[serde(default)]
    allow_release_candidates: bool,
    now: i64,
    /// When the last check ran according to the caller's saved state (a restart forgets ours).
    #[serde(default)]
    last_checked_at: Option<i64>,
}

/// `updates.checkIfDue`: the weekly check, called at startup.
struct CheckIfDue;

impl Command for CheckIfDue {
    const ID: &'static str = "updates.checkIfDue";
    type Params = DueParams;
    type Output = bool;
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("updates.checkIfDue")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: DueParams) -> Result<bool, CommandError> {
        let state = ctx.slice::<UpdatesState>()?;
        let last = state.last_checked_at.or(p.last_checked_at);
        // Off, unavailable, or checked within the week: nothing happens.
        if !p.enabled || state.config.is_none() || !is_weekly_check_due(last, p.now) {
            return Ok(false);
        }
        ctx.enqueue(CommandRequest::new(Check::ID, Origin::Event).with_params(json!({
            "allowReleaseCandidates": p.allow_release_candidates,
            "now": p.now,
        })));
        Ok(true)
    }
}

/// `updates.openDownloadPage`: shows the release page, when an update is available.
struct OpenDownloadPage;

impl Command for OpenDownloadPage {
    const ID: &'static str = "updates.openDownloadPage";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("updates.openDownloadPage")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let state = ctx.slice::<UpdatesState>()?;
        // Only an available update has a page worth opening (the same rule `download` had).
        let (UpdateStatus::Available { .. }, Some(config)) = (&state.status, &state.config) else {
            return Ok(());
        };
        let page = config.download_page.clone();
        if !(page.starts_with("https://") || page.starts_with("http://")) {
            return Ok(());
        }
        ctx.effect("open-download-page", move |services| {
            if let Some(os) = services.get::<Arc<dyn OsIntegration>>() {
                let _ = os.open_external(&page);
            }
            None
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_version_and_notes() {
        let feed = parse_feed(
            "version: 1.3.0
files:
  - url: x
    sha512: y
releaseNotes: |
  Fixed a bug
  Added more
path: x
",
        )
        .unwrap();
        assert_eq!(feed.version, "1.3.0");
        assert_eq!(
            feed.notes.as_deref(),
            Some(
                "Fixed a bug
Added more"
            )
        );
        let quoted = parse_feed("version: \"2.0.0-rc.1\"\nreleaseNotes: 'short'\n").unwrap();
        assert_eq!(
            (quoted.version.as_str(), quoted.notes.as_deref()),
            ("2.0.0-rc.1", Some("short"))
        );
    }

    #[test]
    fn a_feed_without_a_version_is_not_a_feed() {
        assert_eq!(
            parse_feed(
                "files:
  - url: x
"
            ),
            None
        );
        assert_eq!(
            parse_feed(
                "version:
"
            ),
            None
        );
        assert_eq!(parse_feed("<html>not yaml</html>"), None);
    }
}
