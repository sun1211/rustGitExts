//! Modal stack + dialog (`$SRC` dialog.tsx): Escape closes only the top modal, Enter submits,
//! OK is disabled until valid.

use super::controls::{button, ButtonSpec, ButtonVariant};
use egui::{Context, Key};

/// Stack of open modals in one window; ids are caller-chosen, unique per dialog.
#[derive(Clone, Debug, Default)]
pub struct ModalStack {
    open: Vec<String>,
}

impl ModalStack {
    /// Opens a dialog on top; re-opening an id moves it to the top once.
    pub fn open(&mut self, id: &str) {
        self.open.retain(|x| x != id);
        self.open.push(id.to_owned());
    }
    /// Closes one dialog wherever it is in the stack.
    pub fn close(&mut self, id: &str) {
        self.open.retain(|x| x != id);
    }
    /// The topmost id (the only one allowed to react to Escape/Enter).
    pub fn top(&self) -> Option<&str> {
        self.open.last().map(String::as_str)
    }
    /// True when `id` is open anywhere in the stack.
    pub fn contains(&self, id: &str) -> bool {
        self.open.iter().any(|x| x == id)
    }
    /// How many modals are open.
    pub fn len(&self) -> usize {
        self.open.len()
    }
    /// True when no modal is open.
    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }
    /// Escape (or Cmd+.) pressed: closes only the top modal and returns its id.
    pub fn escape(&mut self) -> Option<String> {
        self.open.pop()
    }
}

/// What the user did in a dialog this frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DialogOutcome {
    pub closed: bool,
    pub submitted: bool,
}

/// Dialog spec: title, optional inline error, OK gating.
#[derive(Clone, Debug)]
pub struct DialogSpec<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub ok_label: &'a str,
    pub cancel_label: &'a str,
    pub ok_disabled: bool,
    pub busy: bool,
    pub error: Option<&'a str>,
    pub danger: bool,
    pub hide_cancel: bool,
}

/// Draws a modal dialog if `stack.top() == spec.id`-aware; `body` draws the content.
pub fn show_dialog(
    ctx: &Context,
    stack: &mut ModalStack,
    spec: &DialogSpec<'_>,
    body: impl FnOnce(&mut egui::Ui),
) -> DialogOutcome {
    let mut outcome = DialogOutcome::default();
    // 1. Only the topmost dialog reacts to keys.
    let is_top = stack.top() == Some(spec.id);
    if is_top {
        // 2. Escape closes only this (top) dialog.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            stack.close(spec.id);
            outcome.closed = true;
            return outcome;
        }
        // 3. Enter submits when OK is enabled (the default button).
        if !spec.ok_disabled
            && !spec.busy
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter))
        {
            outcome.submitted = true;
        }
    }
    egui::Window::new(spec.title)
        .id(egui::Id::new(("dialog", spec.id)))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            body(ui);
            // 4. Inline error shown under the body (`dialog-error`).
            if let Some(error) = spec.error {
                let r = ui.colored_label(ui.visuals().error_fg_color, error);
                super::a11y::tag(ui.ctx(), &r, Some("dialog-error"));
                super::a11y::name(ui.ctx(), &r, error);
            }
            ui.horizontal(|ui| {
                // 5. OK is disabled until valid and while busy.
                let variant = if spec.danger {
                    ButtonVariant::Danger
                } else {
                    ButtonVariant::Primary
                };
                let ok = ButtonSpec {
                    label: Some(spec.ok_label),
                    variant,
                    disabled: spec.ok_disabled,
                    loading: spec.busy,
                    test_id: Some("dialog-ok"),
                    ..ButtonSpec::default()
                };
                if button(ui, &ok) {
                    outcome.submitted = true;
                }
                if !spec.hide_cancel {
                    let cancel = ButtonSpec {
                        label: Some(spec.cancel_label),
                        test_id: Some("dialog-cancel"),
                        ..ButtonSpec::default()
                    };
                    if button(ui, &cancel) {
                        stack.close(spec.id);
                        outcome.closed = true;
                    }
                }
            });
        });
    outcome
}
