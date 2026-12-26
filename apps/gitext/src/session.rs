//! Coming back to where the person was (`index.ts`, `window-state.ts`): the repository that was open, and where the window was.

use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui::{ViewportBuilder, ViewportInfo};
use gx_desktop_model::window_chrome::{
    decode_window_state, fit_window_state, DisplayArea, SavedWindowState, DEFAULT_WINDOW_SIZE,
};
use gx_feature_recent::RecentState;
use gx_feature_settings::SettingsState;
use gx_kernel::ReadView;
use gx_platform::paths::Paths;
use gx_screens::Intent;
use gx_shell::viewports::MIN_WINDOW_SIZE;
use serde_json::{Map, Value};

/// The shortest wake-up the frame loop asks for while a write waits. egui takes one frame time (about 17 ms) off every delay it is asked
/// for, and a delay used up that way becomes "repaint now": near the deadline each frame would ask for a shorter time and be answered
/// by another frame at once, a burst of 4 or 5 frames in an app that should be idle. The write then comes at most [`MIN_WAKE`] after
/// its 400 ms.
pub const MIN_WAKE: Duration = Duration::from_millis(50);

/// How long a window that keeps changing is left alone before its place is written (`SAVE_DEBOUNCE_MS`).
pub const SAVE_DEBOUNCE: Duration = Duration::from_millis(400);

/// "Open last working directory on startup" is on only when the stored value is exactly `true`.
pub fn start_with_recent(values: &Map<String, Value>) -> bool {
    // `=== true`: a string, a number or a missing key is off.
    values.get("general.startWithRecent") == Some(&Value::Bool(true))
}

/// The repository to open before the first frame (`index.ts`): none when the command line named one (that one is opened instead),
/// when the setting is off, when nothing was opened yet, or when the newest repository's folder is gone.
pub fn startup_open(
    invoked_with_path: bool,
    start_with_recent: bool,
    newest: Option<&str>,
    exists: &dyn Fn(&str) -> bool,
) -> Option<String> {
    // 1. A path on the command line is opened instead (by its own launch), and a setting that is off restores nothing.
    if invoked_with_path || !start_with_recent {
        return None;
    }
    // 2. The newest repository, when its folder is still there; a folder that is no longer a repository is the open's refusal.
    let newest = newest?;
    exists(newest).then(|| newest.to_owned())
}

/// The `workspace.open` that brings the last repository back, from what the kernel loaded (the setting, the history); quiet, so a
/// folder that is no longer a repository leaves the Dashboard without an alert.
pub fn restore_intent(view: &ReadView<'_>, invoked_with_path: bool) -> Option<Intent> {
    // 1. The setting (off when the settings could not be read) and the newest entry of the history (favourites first, then the
    //    last opened, as `getRecent(1)`).
    let on = view
        .slice::<SettingsState>()
        .is_some_and(|s| start_with_recent(&s.settings().values));
    let newest = view
        .slice::<RecentState>()
        .and_then(|r| r.recent(1).into_iter().next())
        .map(|e| e.path);
    // 2. The rule, then the quiet open of what it names.
    let path = startup_open(invoked_with_path, on, newest.as_deref(), &|p| {
        Path::new(p).exists()
    })?;
    Some(Intent::run(
        "workspace.open",
        serde_json::json!({ "path": path, "quiet": true }),
    ))
}

/// The window's title (`windowTitleFor`): the repository and its branch, or the program's name over the Dashboard.
pub fn window_title(view: &ReadView<'_>) -> String {
    let Some(session) = view.active_session() else {
        return "GitExt".to_owned();
    };
    let repo = gx_screens::left_panel::repo_name_of(view, session);
    let branch = view
        .session::<gx_feature_status::StatusState>(session)
        .and_then(|status| status.branch());
    match (repo.is_empty(), branch) {
        (true, _) => "GitExt".to_owned(),
        (false, Some(branch)) if !branch.is_empty() => format!("{repo} — {branch}"),
        _ => repo,
    }
}

/// A window's place as the window system reports it, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The app's icon: `docs/gitextensions_v2.svg` drawn at 256 × 256 beforehand, so that a start does not spend time on it.
const APP_ICON: &[u8] = include_bytes!("../assets/app-icon.png");

/// The stored place corrected for the displays that are there (`initialBounds`): a place on a display that is gone is dropped. Without a
/// list of displays the place stays as it is: on macOS the window system itself brings such a window back.
pub fn on_a_display(stored: Option<SavedWindowState>, displays: &[[f64; 4]]) -> Option<SavedWindowState> {
    let saved = stored?;
    if displays.is_empty() {
        return stored;
    }
    let areas: Vec<DisplayArea> = displays
        .iter()
        .map(|&[x, y, width, height]| DisplayArea { x, y, width, height })
        .collect();
    let fitted = fit_window_state(stored, &areas);
    Some(SavedWindowState {
        x: fitted.x,
        y: fitted.y,
        width: fitted.width,
        height: fitted.height,
        ..saved
    })
}

/// The window to open: where and how large it was (`initial_bounds`), else the default size and the place the OS chooses. A window
/// is never smaller than its minimum, whatever was stored.
pub fn viewport(stored: Option<SavedWindowState>) -> ViewportBuilder {
    let mut base = ViewportBuilder::default()
        .with_title("GitExt")
        .with_min_inner_size([MIN_WINDOW_SIZE.0, MIN_WINDOW_SIZE.1]);
    // The app's icon (the Dock on macOS). A picture that cannot be read leaves the toolkit's icon; the window still opens.
    if let Ok(icon) = eframe::icon_data::from_png_bytes(APP_ICON) {
        base = base.with_icon(icon);
    }
    // 1. Nothing stored: the default size, centred by the OS.
    let Some(saved) = stored else {
        return base.with_inner_size([DEFAULT_WINDOW_SIZE.0 as f32, DEFAULT_WINDOW_SIZE.1 as f32]);
    };
    // 2. The stored size; a position only when the file has both coordinates.
    let mut window = base.with_inner_size([saved.width as f32, saved.height as f32]);
    if let (Some(x), Some(y)) = (saved.x, saved.y) {
        window = window.with_position([x as f32, y as f32]);
    }
    // 3. Maximized and full screen come back as they were.
    if saved.is_maximized {
        window = window.with_maximized(true);
    }
    if saved.is_full_screen {
        window = window.with_fullscreen(true);
    }
    window
}

/// Where the window is, from what the window system reported: the corner of its frame (that is where `with_position` puts a window,
/// measured on macOS: a window moved to a frame top of 70 came back with a frame top of 70) and the size of its content (what
/// `with_inner_size` takes). Without a frame reported, the content's corner is the best there is.
pub fn place_of(info: &ViewportInfo) -> Option<Geometry> {
    let inner = info.inner_rect?;
    let corner = info.outer_rect.map_or(inner.min, |outer| outer.min);
    Some(Geometry {
        x: f64::from(corner.x),
        y: f64::from(corner.y),
        width: f64::from(inner.width()),
        height: f64::from(inner.height()),
    })
}

/// What to store about the window: whole numbers like the original's bounds; a maximized or full-screen window keeps the place it
/// had before (`getNormalBounds`), so leaving that state goes back to it.
pub fn observed(
    geometry: Option<Geometry>,
    maximized: bool,
    full_screen: bool,
    normal: Option<SavedWindowState>,
) -> Option<SavedWindowState> {
    // 1. Where the window is: its own place, or (maximized, full screen) the place it had before; none known, nothing to store.
    let place = match (maximized || full_screen, normal) {
        (true, Some(before)) => (before.x, before.y, before.width, before.height),
        _ => {
            let g = geometry?;
            (
                Some(g.x.round()),
                Some(g.y.round()),
                g.width.round(),
                g.height.round(),
            )
        }
    };
    Some(SavedWindowState {
        x: place.0,
        y: place.1,
        width: place.2,
        height: place.3,
        is_maximized: maximized,
        is_full_screen: full_screen,
    })
}

/// Decides when the window's place is written: once it stopped changing for [`SAVE_DEBOUNCE`], and at once when the window closes.
#[derive(Debug, Default)]
pub struct BoundsSaver {
    /// What the file holds.
    written: Option<SavedWindowState>,
    /// What the window looked like the last time it was looked at.
    seen: Option<SavedWindowState>,
    /// When it last became what it is.
    changed_at: Option<Instant>,
}

impl BoundsSaver {
    /// A saver that knows what the file holds.
    pub fn new(written: Option<SavedWindowState>) -> Self {
        Self {
            written,
            seen: None,
            changed_at: None,
        }
    }

    /// Looks at the window once per frame; returns the place to write when it is time.
    pub fn frame(&mut self, now: Instant, current: SavedWindowState) -> Option<SavedWindowState> {
        // 1. A window that is not what it was the last frame starts the wait over.
        if self.seen != Some(current) {
            self.seen = Some(current);
            self.changed_at = Some(now);
        }
        // 2. It is the file's content again: nothing waits.
        if self.written == self.seen {
            self.changed_at = None;
            return None;
        }
        // 3. A different window that rested long enough is written (once: the file then has it).
        let rested = self
            .changed_at
            .is_some_and(|at| now.saturating_duration_since(at) >= SAVE_DEBOUNCE);
        if !rested {
            return None;
        }
        self.written = self.seen;
        self.changed_at = None;
        self.seen
    }

    /// The window closes: what differs from the file is written now.
    pub fn closing(&mut self) -> Option<SavedWindowState> {
        // Nothing seen, or what the file has already: nothing to add.
        if self.seen.is_none() || self.seen == self.written {
            return None;
        }
        self.written = self.seen;
        self.changed_at = None;
        self.seen
    }

    /// What the frame loop asks the window system for: [`Self::wake_in`], but never less than [`MIN_WAKE`] (see there why).
    pub fn wake_delay(&self, now: Instant) -> Option<Duration> {
        self.wake_in(now).map(|left| left.max(MIN_WAKE))
    }

    /// How long until a pending write is due (so the frame loop wakes up for it); `None` when nothing waits.
    pub fn wake_in(&self, now: Instant) -> Option<Duration> {
        // Only a change that is waiting for its 400 ms has a time.
        let at = self.changed_at?;
        Some(SAVE_DEBOUNCE.saturating_sub(now.saturating_duration_since(at)))
    }
}

/// The text stored in `window-state.json`.
pub fn window_file_text(state: &SavedWindowState) -> String {
    // The state is plain numbers and flags: serialising it cannot fail; an empty text reads back as "nothing stored".
    serde_json::to_string(state).unwrap_or_default()
}

/// What `window-state.json` holds, if it can be read.
pub fn read_window_state(paths: &Paths) -> Option<String> {
    std::fs::read_to_string(paths.window_state_file()).ok()
}

/// Writes the window's place; losing it is not worth telling anyone (the original ignores the error too).
pub fn write_window_state(paths: &Paths, state: &SavedWindowState) {
    // 1. The data folder exists after the first run; a first write may be the one that makes it.
    let file = paths.window_state_file();
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    // 2. Losing the window's place is not worth surfacing.
    let _ = std::fs::write(file, window_file_text(state));
}

/// The window's place from the stored text (`None` for nothing, garbage or a window smaller than 200 x 200).
pub fn stored(paths: &Paths) -> Option<SavedWindowState> {
    decode_window_state(read_window_state(paths).as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn exists(_: &str) -> bool {
        true
    }
    fn gone(_: &str) -> bool {
        false
    }
    fn saved(x: f64, y: f64, width: f64, height: f64) -> SavedWindowState {
        SavedWindowState {
            x: Some(x),
            y: Some(y),
            width,
            height,
            is_maximized: false,
            is_full_screen: false,
        }
    }
    fn at(ms: u64, base: Instant) -> Instant {
        base + Duration::from_millis(ms)
    }

    // ---- `index.ts`: the repository that was open
    // Spec (owner, 2026-12-25): `docs/gitextensions_v2.svg` is the app's icon, not the toolkit's default, however the window opens.
    #[test]
    fn the_window_has_the_apps_own_icon() {
        let stored = saved(10.0, 20.0, 1000.0, 700.0);
        for window in [viewport(None), viewport(Some(stored))] {
            let icon = window.icon.unwrap();
            assert_eq!((icon.width, icon.height), (256, 256));
            let pixel = |x: usize, y: usize| &icon.rgba[(y * 256 + x) * 4..][..4];
            // The green arrow at the top right, the red bar at the top left, and nothing behind them.
            assert_eq!(pixel(187, 45), [0x4f, 0xb8, 0x50, 0xff]);
            assert_eq!(pixel(57, 65), [0xd9, 0x3a, 0x2c, 0xff]);
            assert_eq!(pixel(2, 2)[3], 0);
        }
    }

    #[test]
    fn the_setting_counts_only_when_it_is_exactly_true() {
        let on: Map<String, Value> =
            serde_json::from_value(json!({ "general.startWithRecent": true })).unwrap();
        let off: Map<String, Value> =
            serde_json::from_value(json!({ "general.startWithRecent": false })).unwrap();
        let text: Map<String, Value> =
            serde_json::from_value(json!({ "general.startWithRecent": "true" })).unwrap();
        assert!(start_with_recent(&on));
        assert!(!start_with_recent(&off));
        assert!(!start_with_recent(&text), "a string is not `true`");
        assert!(!start_with_recent(&Map::new()), "unset is off (the default)");
    }

    #[test]
    fn the_newest_repository_comes_back_when_the_setting_is_on() {
        assert_eq!(
            startup_open(false, true, Some("/p/app"), &exists).as_deref(),
            Some("/p/app")
        );
    }

    #[test]
    fn the_setting_off_starts_on_the_dashboard() {
        assert_eq!(startup_open(false, false, Some("/p/app"), &exists), None);
    }

    #[test]
    fn a_path_on_the_command_line_is_opened_instead_of_the_restore() {
        assert_eq!(startup_open(true, true, Some("/p/app"), &exists), None);
    }

    #[test]
    fn nothing_opened_yet_starts_on_the_dashboard() {
        assert_eq!(startup_open(false, true, None, &exists), None);
    }

    #[test]
    fn a_folder_that_is_gone_starts_on_the_dashboard() {
        assert_eq!(startup_open(false, true, Some("/p/app"), &gone), None);
    }

    // ---- the window that is opened
    #[test]
    fn a_window_with_nothing_stored_has_the_default_size_and_no_position() {
        let window = viewport(None);
        assert_eq!(window.inner_size.map(|s| (s.x, s.y)), Some((1280.0, 800.0)));
        assert_eq!(window.position, None, "the OS places it");
        assert_eq!(window.min_inner_size.map(|s| (s.x, s.y)), Some((900.0, 560.0)));
    }

    #[test]
    fn a_stored_window_comes_back_with_its_size_and_position() {
        let window = viewport(Some(saved(60.0, 70.0, 1010.0, 690.0)));
        assert_eq!(window.inner_size.map(|s| (s.x, s.y)), Some((1010.0, 690.0)));
        assert_eq!(window.position.map(|p| (p.x, p.y)), Some((60.0, 70.0)));
        assert_eq!(window.maximized, None);
        assert_eq!(window.fullscreen, None);
    }

    #[test]
    fn a_stored_window_without_a_position_is_placed_by_the_os() {
        let state = SavedWindowState {
            x: None,
            y: Some(70.0),
            ..saved(0.0, 0.0, 1010.0, 690.0)
        };
        assert_eq!(viewport(Some(state)).position, None, "half a position is none");
    }

    #[test]
    fn maximized_and_full_screen_come_back_as_they_were() {
        let state = SavedWindowState {
            is_maximized: true,
            is_full_screen: true,
            ..saved(60.0, 70.0, 1010.0, 690.0)
        };
        let window = viewport(Some(state));
        assert_eq!(window.maximized, Some(true));
        assert_eq!(window.fullscreen, Some(true));
    }

    /// The window comes back where `with_position` puts it: by the corner of its frame, not of its content (the title bar is above it).
    #[test]
    fn the_stored_corner_is_the_frames_and_the_size_is_the_contents() {
        use eframe::egui::{pos2, vec2, Rect};
        let info = ViewportInfo {
            outer_rect: Some(Rect::from_min_size(pos2(60.0, 70.0), vec2(1010.0, 722.0))),
            inner_rect: Some(Rect::from_min_size(pos2(60.0, 102.0), vec2(1010.0, 690.0))),
            ..Default::default()
        };
        let place = place_of(&info).unwrap();
        assert_eq!(
            (place.x, place.y, place.width, place.height),
            (60.0, 70.0, 1010.0, 690.0)
        );
        // No frame reported: the content's corner.
        let no_frame = ViewportInfo {
            outer_rect: None,
            ..info
        };
        assert_eq!(place_of(&no_frame).map(|p| (p.x, p.y)), Some((60.0, 102.0)));
        assert_eq!(place_of(&ViewportInfo::default()), None, "nothing reported yet");
    }

    // ---- `window-state.ts`: the window's place

    /// `initialBounds`: the place is checked against the displays that are there; where they are not known it stays.
    #[test]
    fn a_place_on_a_display_that_is_gone_is_dropped() {
        let one = [[0.0, 0.0, 1600.0, 1200.0]];
        let here = Some(saved(40.0, 50.0, 1010.0, 690.0));
        assert_eq!(on_a_display(here, &one), here);
        let far = Some(saved(90_000.0, 90_000.0, 1010.0, 690.0));
        let fitted = on_a_display(far, &one).unwrap();
        assert_eq!((fitted.x, fitted.y), (None, None));
        assert_eq!((fitted.width, fitted.height), (1010.0, 690.0));
        assert_eq!(on_a_display(far, &[]), far);
        assert_eq!(on_a_display(None, &one), None);
    }
    fn geometry(x: f64, y: f64, width: f64, height: f64) -> Option<Geometry> {
        Some(Geometry { x, y, width, height })
    }

    #[test]
    fn a_normal_window_is_stored_as_whole_numbers() {
        assert_eq!(
            observed(geometry(60.4, 69.6, 1010.2, 689.5), false, false, None),
            Some(saved(60.0, 70.0, 1010.0, 690.0))
        );
    }

    #[test]
    fn a_maximized_or_full_screen_window_keeps_the_place_it_had_before() {
        let before = saved(60.0, 70.0, 1010.0, 690.0);
        let big = geometry(0.0, 0.0, 1728.0, 1117.0);
        let maximized = observed(big, true, false, Some(before)).unwrap();
        assert_eq!(
            (
                maximized.x,
                maximized.width,
                maximized.is_maximized,
                maximized.is_full_screen
            ),
            (Some(60.0), 1010.0, true, false)
        );
        let full = observed(big, false, true, Some(before)).unwrap();
        assert_eq!(
            (full.height, full.is_maximized, full.is_full_screen),
            (690.0, false, true)
        );
        // Started maximized, nothing before it: the size it has is the best there is.
        assert_eq!(observed(big, true, false, None).unwrap().width, 1728.0);
        // Nothing known at all.
        assert_eq!(observed(None, false, false, None), None);
    }

    #[test]
    fn a_window_that_looks_as_the_file_says_is_not_written() {
        let on_disk = saved(60.0, 70.0, 1010.0, 690.0);
        let mut saver = BoundsSaver::new(Some(on_disk));
        let t = Instant::now();
        assert_eq!(saver.frame(t, on_disk), None);
        assert_eq!(saver.frame(at(5_000, t), on_disk), None);
        assert_eq!(saver.wake_in(at(5_000, t)), None, "nothing waits");
        assert_eq!(saver.closing(), None, "and closing has nothing to add");
    }

    #[test]
    fn a_change_is_written_when_the_window_stopped_changing_for_400_ms() {
        let mut saver = BoundsSaver::new(None);
        let t = Instant::now();
        let a = saved(60.0, 70.0, 1010.0, 690.0);
        assert_eq!(saver.frame(t, a), None, "just changed");
        assert_eq!(saver.wake_in(t), Some(SAVE_DEBOUNCE));
        assert_eq!(saver.frame(at(399, t), a), None, "399 ms is not yet");
        assert_eq!(saver.wake_in(at(399, t)), Some(Duration::from_millis(1)));
        assert_eq!(saver.frame(at(400, t), a), Some(a), "400 ms is");
        assert_eq!(saver.frame(at(900, t), a), None, "written once");
        assert_eq!(saver.wake_in(at(900, t)), None);
    }

    /// Spec (`ARCHITECTURE`: an idle app draws no frames). egui takes one frame time (about 17 ms) off every delay it is asked for and a
    /// delay that is used up that way is "repaint now"; the frame then asks for a still shorter delay, and the last 15 ms of the 400 ms
    /// are drawn as 4 or 5 frames in a row (measured: the idle-frames case of the harness saw 5 to 7 extra frames in the second after
    /// start-up). A wake-up is never asked for with less than [`MIN_WAKE`], and the write is made by the first frame after the deadline.
    #[test]
    fn a_wake_up_is_never_shorter_than_a_few_frames() {
        let mut saver = BoundsSaver::new(None);
        let t = Instant::now();
        let a = saved(60.0, 70.0, 1010.0, 690.0);
        assert_eq!(saver.frame(t, a), None);
        // Far from the deadline the time left is asked for as it is.
        assert_eq!(saver.wake_delay(t), Some(SAVE_DEBOUNCE));
        assert_eq!(saver.wake_delay(at(300, t)), Some(Duration::from_millis(100)));
        // Close to it (a frame or less, or just under a few): at least MIN_WAKE.
        for ms in [350, 385, 399] {
            assert_eq!(saver.wake_delay(at(ms, t)), Some(MIN_WAKE), "{ms} ms");
        }
        // The frame that comes after the deadline makes the write, and nothing waits then.
        assert_eq!(saver.frame(at(430, t), a), Some(a));
        assert_eq!(saver.wake_delay(at(430, t)), None);
    }

    #[test]
    fn a_window_that_keeps_moving_is_not_written_until_it_rests() {
        let mut saver = BoundsSaver::new(None);
        let t = Instant::now();
        let (a, b, c) = (
            saved(10.0, 10.0, 1000.0, 700.0),
            saved(20.0, 10.0, 1000.0, 700.0),
            saved(30.0, 10.0, 1000.0, 700.0),
        );
        assert_eq!(saver.frame(t, a), None);
        assert_eq!(
            saver.frame(at(300, t), b),
            None,
            "moved again: the wait starts over"
        );
        assert_eq!(saver.frame(at(600, t), c), None, "and again");
        assert_eq!(saver.frame(at(900, t), c), None, "300 ms after the last move");
        assert_eq!(
            saver.frame(at(1_000, t), c),
            Some(c),
            "400 ms after the last move"
        );
    }

    #[test]
    fn closing_writes_a_change_that_is_still_waiting() {
        let mut saver = BoundsSaver::new(Some(saved(1.0, 1.0, 900.0, 600.0)));
        let t = Instant::now();
        let a = saved(60.0, 70.0, 1010.0, 690.0);
        assert_eq!(saver.frame(t, a), None);
        assert_eq!(
            saver.closing(),
            Some(a),
            "no waiting when the window is going away"
        );
        assert_eq!(saver.closing(), None, "once");
    }

    #[test]
    fn a_change_back_to_what_the_file_has_writes_nothing() {
        let on_disk = saved(60.0, 70.0, 1010.0, 690.0);
        let mut saver = BoundsSaver::new(Some(on_disk));
        let t = Instant::now();
        assert_eq!(saver.frame(t, saved(70.0, 70.0, 1010.0, 690.0)), None);
        assert_eq!(saver.frame(at(100, t), on_disk), None);
        assert_eq!(saver.frame(at(900, t), on_disk), None);
        assert_eq!(saver.closing(), None);
    }

    #[test]
    fn the_stored_text_reads_back_as_the_same_window() {
        let with_flags = SavedWindowState {
            x: Some(60.0),
            y: Some(70.0),
            width: 1010.0,
            height: 690.0,
            is_maximized: true,
            is_full_screen: true,
        };
        let no_position = SavedWindowState {
            x: None,
            y: None,
            ..with_flags
        };
        for state in [saved(60.0, 70.0, 1010.0, 690.0), with_flags, no_position] {
            assert_eq!(
                decode_window_state(Some(&window_file_text(&state))),
                Some(state),
                "{state:?}"
            );
        }
    }

    #[test]
    fn the_file_is_written_and_read_in_the_data_folder() {
        let dir = gx_e2e_client::temp_dir("session").unwrap();
        let paths = Paths::under(&dir);
        assert_eq!(stored(&paths), None, "no file yet");
        let state = saved(60.0, 70.0, 1010.0, 690.0);
        write_window_state(&paths, &state);
        assert_eq!(stored(&paths), Some(state));
        assert!(Path::new(&paths.window_state_file()).is_file());
        // Garbage in the file reads as nothing.
        std::fs::write(paths.window_state_file(), "{ not json").unwrap();
        assert_eq!(stored(&paths), None);
    }
}
