//! Form controls (`$SRC` controls.tsx): button, link, check box, radio group, text box, text
//! area, number box, select, combo box, search field, spinner, banner, progress bar, group box.

use super::a11y::{name, strip_mnemonic, tag};
use egui::{Response, Ui};

/// Button look, same four variants as `$SRC`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ButtonVariant {
    #[default]
    Default,
    Primary,
    Danger,
    Flat,
}

/// Everything a button draws from.
#[derive(Clone, Debug, Default)]
pub struct ButtonSpec<'a> {
    pub label: Option<&'a str>,
    pub icon: Option<&'a str>,
    pub variant: ButtonVariant,
    pub small: bool,
    pub disabled: bool,
    pub loading: bool,
    pub title: Option<&'a str>,
    pub test_id: Option<&'a str>,
}

/// True when the button has an icon and no text (named by its title).
pub fn is_icon_only(spec: &ButtonSpec<'_>) -> bool {
    spec.icon.is_some() && spec.label.is_none()
}

/// A disabled or loading button never fires (a slow action cannot be raced by a second click).
pub fn is_button_disabled(spec: &ButtonSpec<'_>) -> bool {
    spec.disabled || spec.loading
}

/// Draws a button; returns true when it was clicked this frame.
pub fn button(ui: &mut Ui, spec: &ButtonSpec<'_>) -> bool {
    // 1. Visible text: the mnemonic-stripped label, a spinner mark while loading, else the icon.
    let mut text = String::new();
    if spec.loading {
        text.push_str("… ");
    }
    if let Some(label) = spec.label {
        text.push_str(&strip_mnemonic(label));
    } else if let Some(icon) = spec.icon {
        text.push_str(icon_glyph(icon));
    }
    // 2. Variant colours come from the visuals; danger/primary tint the text.
    let mut rich = egui::RichText::new(text);
    rich = match spec.variant {
        ButtonVariant::Danger => rich.color(ui.visuals().error_fg_color),
        ButtonVariant::Primary => rich.strong(),
        _ => rich,
    };
    if spec.small {
        rich = rich.size(11.0);
    }
    let mut widget = egui::Button::new(rich);
    if spec.variant == ButtonVariant::Flat {
        widget = widget.frame(false);
    }
    // 3. Disabled/loading buttons are drawn disabled so they cannot be clicked.
    let response = ui.add_enabled(!is_button_disabled(spec), widget);
    // 4. Icon-only buttons are named by their title; the test id goes on the node.
    if is_icon_only(spec) {
        if let Some(title) = spec.title {
            name(ui.ctx(), &response, title);
        }
    }
    if let Some(title) = spec.title {
        response.clone().on_hover_text(title);
    }
    tag(ui.ctx(), &response, spec.test_id);
    response.clicked()
}

/// Placeholder glyph for an icon name until the icon rasteriser lands (P4-01 icons NOT DONE).
fn icon_glyph(_name: &str) -> &'static str {
    "▫"
}

/// A button styled as a hyperlink (`LinkLabel`).
pub fn link(ui: &mut Ui, text: &str, test_id: Option<&str>) -> bool {
    let response = ui.add(egui::Link::new(text));
    tag(ui.ctx(), &response, test_id);
    response.clicked()
}

/// Check box; returns the next value when toggled.
pub fn check_box(
    ui: &mut Ui,
    label: &str,
    checked: bool,
    enabled: bool,
    test_id: Option<&str>,
) -> Option<bool> {
    // 1. Work on a copy so the caller's state only changes through the returned value.
    let mut value = checked;
    let response = ui.add_enabled(enabled, egui::Checkbox::new(&mut value, strip_mnemonic(label)));
    tag(ui.ctx(), &response, test_id);
    // 2. A disabled box never reports a change.
    if enabled && response.changed() {
        return Some(value);
    }
    None
}

/// One radio option.
#[derive(Clone, Debug)]
pub struct RadioOption<'a> {
    pub value: &'a str,
    pub label: &'a str,
    pub disabled: bool,
}

/// Labelled group of mutually exclusive radios; returns the newly chosen value.
pub fn radio_group(
    ui: &mut Ui,
    group_label: &str,
    options: &[RadioOption<'_>],
    current: &str,
    test_id: Option<&str>,
) -> Option<String> {
    let mut chosen = None;
    let inner = ui.vertical(|ui| {
        for option in options {
            // 1. A disabled option is drawn disabled and cannot be picked.
            let response = ui.add_enabled(
                !option.disabled,
                egui::RadioButton::new(option.value == current, strip_mnemonic(option.label)),
            );
            tag(
                ui.ctx(),
                &response,
                test_id.map(|id| format!("{id}-{}", option.value)).as_deref(),
            );
            if response.clicked() && option.value != current {
                chosen = Some(option.value.to_owned());
            }
        }
    });
    // 2. The container carries the group role and name.
    name(ui.ctx(), &inner.response, group_label);
    chosen
}

/// Single-line text field. Returns `(next value if changed, enter pressed)`.
pub fn text_box(ui: &mut Ui, value: &str, invalid: bool, test_id: Option<&str>) -> (Option<String>, bool) {
    let mut text = value.to_owned();
    let mut edit = egui::TextEdit::singleline(&mut text);
    // 1. A failed-validation field is outlined with the error colour.
    if invalid {
        edit = edit.text_color(ui.visuals().error_fg_color);
    }
    let response = ui.add(edit);
    tag(ui.ctx(), &response, test_id);
    // 2. Enter commits (lost focus + Enter key) and never adds a newline in a single-line field.
    let entered = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let changed = response.changed().then_some(text);
    (changed, entered)
}

/// Multi-line text field; returns the next value when edited.
pub fn text_area(ui: &mut Ui, value: &str, rows: usize, test_id: Option<&str>) -> Option<String> {
    let mut text = value.to_owned();
    let response = ui.add(egui::TextEdit::multiline(&mut text).desired_rows(rows));
    tag(ui.ctx(), &response, test_id);
    response.changed().then_some(text)
}

/// Parses number-box input: only finite numbers inside `min..=max` are reported.
pub fn parse_number(input: &str, min: Option<f64>, max: Option<f64>) -> Option<f64> {
    // 1. Empty or non-numeric input is not a number.
    let parsed: f64 = input.trim().parse().ok()?;
    // 2. NaN and infinities are rejected.
    if !parsed.is_finite() {
        return None;
    }
    // 3. Out-of-range values are rejected (the DOM only marks them; callers need valid numbers).
    if min.is_some_and(|m| parsed < m) || max.is_some_and(|m| parsed > m) {
        return None;
    }
    Some(parsed)
}

/// Number field backed by text; `text` is the caller's raw buffer, the return value the valid number.
pub fn number_box(
    ui: &mut Ui,
    text: &mut String,
    min: Option<f64>,
    max: Option<f64>,
    test_id: Option<&str>,
) -> Option<f64> {
    let response = ui.add(egui::TextEdit::singleline(text));
    tag(ui.ctx(), &response, test_id);
    if response.changed() {
        return parse_number(text, min, max);
    }
    None
}

/// Drop-down of fixed options; returns the newly chosen value.
pub fn select(
    ui: &mut Ui,
    id: &str,
    options: &[(&str, &str)],
    current: &str,
    test_id: Option<&str>,
) -> Option<String> {
    let shown = options
        .iter()
        .find(|(v, _)| *v == current)
        .map_or(current, |(_, l)| *l);
    let mut chosen = None;
    let combo = egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for (value, label) in options {
                if ui.selectable_label(*value == current, *label).clicked() {
                    chosen = Some((*value).to_owned());
                }
            }
        });
    tag(ui.ctx(), &combo.response, test_id);
    chosen
}

/// Free-text field offering `suggestions`; returns the next text.
pub fn combo_box(ui: &mut Ui, value: &str, suggestions: &[&str], test_id: Option<&str>) -> Option<String> {
    // 1. The text field is always editable.
    let mut text = value.to_owned();
    let response = ui.add(egui::TextEdit::singleline(&mut text));
    tag(ui.ctx(), &response, test_id);
    let mut next = response.changed().then(|| text.clone());
    // 2. Suggestions matching the typed text appear below while the field has focus.
    if response.has_focus() {
        let needle = text.to_lowercase();
        for suggestion in suggestions
            .iter()
            .filter(|s| s.to_lowercase().contains(&needle) && **s != text)
        {
            if ui.small_button(*suggestion).clicked() {
                next = Some((*suggestion).to_owned());
            }
        }
    }
    next
}

/// Search field; returns the next text while typing.
pub fn search_field(ui: &mut Ui, value: &str, hint: &str, test_id: Option<&str>) -> Option<String> {
    let mut text = value.to_owned();
    let response = ui.add(egui::TextEdit::singleline(&mut text).hint_text(hint));
    tag(ui.ctx(), &response, test_id);
    response.changed().then_some(text)
}

/// Labelled busy indicator.
pub fn spinner(ui: &mut Ui, label: &str) -> Response {
    let size = egui::Vec2::splat(ui.style().spacing.interact_size.y);
    let (_, rect) = ui.allocate_space(size);
    let response = crate::repaint::spinner_at(ui, rect);
    name(ui.ctx(), &response, label);
    response
}

/// Banner with a message and optional actions; returns the clicked action index.
pub fn banner(ui: &mut Ui, message: &str, actions: &[(&str, bool)], test_id: Option<&str>) -> Option<usize> {
    let mut clicked = None;
    let inner = ui.horizontal(|ui| {
        ui.label(message);
        for (index, (label, disabled)) in actions.iter().enumerate() {
            // 1. A disabled action is drawn disabled and cannot fire.
            if ui.add_enabled(!disabled, egui::Button::new(*label)).clicked() {
                clicked = Some(index);
            }
        }
    });
    tag(ui.ctx(), &inner.response, test_id);
    clicked
}

/// Clamped 0..=100 percent for a determinate bar; `None` stays indeterminate.
pub fn progress_percent(value: Option<f64>) -> Option<f64> {
    value.map(|v| if v.is_nan() { 0.0 } else { v.clamp(0.0, 100.0) })
}

/// Progress bar; `value` is a percent, `None` is indeterminate.
pub fn progress_bar(ui: &mut Ui, value: Option<f64>, label: &str) -> Response {
    let response = match progress_percent(value) {
        Some(p) => ui.add(egui::ProgressBar::new((p / 100.0) as f32)),
        None => ui.add(egui::ProgressBar::new(0.0).animate(true)),
    };
    name(ui.ctx(), &response, label);
    response
}

/// Titled group (`fieldset`).
pub fn group_box<R>(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.group(|ui| {
        ui.strong(title);
        body(ui)
    })
    .inner
}

/// Label + field row with an optional hint underneath.
pub fn form_row<R>(ui: &mut Ui, label: &str, hint: Option<&str>, field: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.label(strip_mnemonic(label));
        let out = field(ui);
        if let Some(hint) = hint {
            ui.weak(hint);
        }
        out
    })
    .inner
}
