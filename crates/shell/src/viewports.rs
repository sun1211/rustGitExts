//! Viewport registry: one browse window per repository session, utility windows by key,
//! window bounds from the saved `window-state.json`.

use gx_desktop_model::window_chrome::{decode_window_state, fit_window_state, DisplayArea, WindowBounds};

/// Minimum window size (`$SRC`): 900 x 560.
pub const MIN_WINDOW_SIZE: (f32, f32) = (900.0, 560.0);

/// What a window shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ViewportKind {
    /// The dashboard window (no repository).
    Dashboard,
    /// A browse window for one repository session.
    Browse(u64),
    /// A utility window (settings, command log, ...), unique per key.
    Utility(String),
}

/// One open window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewportEntry {
    pub kind: ViewportKind,
    pub id: egui::ViewportId,
}

/// Result of asking to open a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenResult {
    /// A new window must be created.
    Created(egui::ViewportId),
    /// It already exists; focus it instead of opening a second one.
    Focus(egui::ViewportId),
}

/// All open windows.
#[derive(Default, Debug)]
pub struct ViewportRegistry {
    open: Vec<ViewportEntry>,
}

impl ViewportRegistry {
    /// Opens (or finds) the window of `kind`.
    pub fn open(&mut self, kind: ViewportKind) -> OpenResult {
        // 1. One window per kind: asking again focuses the existing one.
        if let Some(entry) = self.open.iter().find(|e| e.kind == kind) {
            return OpenResult::Focus(entry.id);
        }
        // 2. Stable id derived from the kind, so egui keeps its state across frames.
        let id = egui::ViewportId::from_hash_of(&kind);
        self.open.push(ViewportEntry { kind, id });
        OpenResult::Created(id)
    }

    /// Closes the window of `kind`; true when it was open.
    pub fn close(&mut self, kind: &ViewportKind) -> bool {
        let before = self.open.len();
        self.open.retain(|e| &e.kind != kind);
        self.open.len() != before
    }

    /// Open windows in creation order.
    pub fn entries(&self) -> &[ViewportEntry] {
        &self.open
    }

    /// The browse window of a session, if open.
    pub fn browse_of(&self, session: u64) -> Option<&ViewportEntry> {
        self.open.iter().find(|e| e.kind == ViewportKind::Browse(session))
    }
}

/// Bounds to open a window with, from `window-state.json` text and the connected displays.
pub fn initial_bounds(saved_json: Option<&str>, displays: &[DisplayArea]) -> WindowBounds {
    fit_window_state(decode_window_state(saved_json), displays)
}
