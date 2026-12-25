//! The Dock badge, the title bar's folder and "edited" dot, and Quick Look, kept in step with the repository on screen
//! (`browse-window.tsx` `setWindowInfo` and `setAppBadge`; `diff-tab.tsx` `quickLook`).

use gx_contracts::RepoSessionInfo;
use gx_desktop_model::os_integration::{dock_badge_text, DockBadgeInput};
use gx_feature_external::{ExternalState, Preview};
use gx_feature_refs::RefsState;
use gx_feature_settings::SettingsState;
use gx_feature_status::StatusState;
use gx_kernel::ReadView;
use gx_settings_model::dock_badge_mode_of;

/// What the Dock icon and the title bar say about the repository on screen; on the Dashboard nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub badge: String,
    pub folder: String,
    pub edited: bool,
}

/// Reads [`Info`] from the store.
pub fn info(view: &ReadView<'_>) -> Info {
    let Some(session) = view.active_session() else {
        return Info::default();
    };
    // 1. The changed files, staged or not.
    let status = view.session::<StatusState>(session);
    let changed = status.and_then(|s| s.snapshot()).map_or(0, |s| s.files.len());
    // 2. How far the checked-out branch is ahead of its upstream.
    let branch = status.and_then(|s| s.branch());
    let ahead = view
        .session::<RefsState>(session)
        .and_then(RefsState::overview)
        .and_then(|o| o.tracking.iter().find(|t| Some(t.name.as_str()) == branch))
        .map_or(0, |t| t.ahead);
    let badge = view.slice::<SettingsState>().map_or_else(String::new, |s| {
        let input = DockBadgeInput {
            changed_files: i64::try_from(changed).unwrap_or(i64::MAX),
            ahead: ahead.into(),
        };
        dock_badge_text(dock_badge_mode_of(s.settings()), input)
    });
    Info {
        badge,
        folder: view
            .session::<RepoSessionInfo>(session)
            .map(|info| info.working_dir.clone())
            .unwrap_or_default(),
        edited: changed > 0,
    }
}

/// The window's side of it.
#[derive(Default)]
pub struct MacWindow {
    app: gx_platform::native::mac_app::MacApp,
    info: Info,
    /// The number of the last Quick Look answer that was dealt with.
    answered: u64,
    /// The file last given to the preview, for the e2e tests.
    #[cfg(feature = "e2e")]
    asked: Option<std::path::PathBuf>,
}

impl MacWindow {
    /// Brings the system up to date with the store; call it every frame. Returns the words of a Quick Look that failed.
    pub fn follow(&mut self, frame: &eframe::Frame, view: &ReadView<'_>) -> Option<String> {
        // 1. Without a window there is nothing to set; the next frame tries again.
        if !self.app.attach(frame) {
            return None;
        }
        // 2. The system is told of changes only.
        let info = info(view);
        if info != self.info {
            self.app.set_dock_badge(&info.badge);
            self.app.set_document(&info.folder, info.edited);
            self.info = info;
        }
        // 3. A preview that became ready, once.
        let (number, preview) = view.slice::<ExternalState>()?.preview()?;
        if number == self.answered {
            return None;
        }
        self.answered = number;
        match preview {
            Preview::File(file) => {
                #[cfg(feature = "e2e")]
                {
                    self.asked = Some(file.clone());
                    // A test run does not put the system's panel over the person's work, unless it is there to look at it.
                    if std::env::var("GITEXT_E2E_QUICK_LOOK").as_deref() != Ok("1") {
                        return None;
                    }
                }
                let shown = self.app.quick_look(file);
                (!shown).then(|| "Quick Look failed: the system has no preview".to_owned())
            }
            Preview::Failed(why) => Some(format!("Quick Look failed: {why}")),
        }
    }

    /// What the system says it shows, for `app.native`.
    #[cfg(feature = "e2e")]
    pub fn shown(&self) -> serde_json::Value {
        let shown = self.app.shown();
        serde_json::json!({
            "badge": shown.badge,
            "represented": shown.represented,
            "edited": shown.edited,
            "previewing": shown.previewing,
            "previewed": self.asked,
        })
    }
}
