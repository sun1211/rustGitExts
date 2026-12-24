//! "Recent repositories settings" (`RecentReposSettingsDialog` of `dialogs/misc-dialogs.tsx`), from File › Open Recent › "Configure this
//! menu…" (owner decision 2026-12-24; the original's entry is the classic toolbar's menu).
//!
//! The options at the left are only kept (`recent.prefs`): nothing in the original reads them either. Not built: the resize corner.

use egui::{Context, Pos2, Rect, Ui, Vec2};
use gx_feature_recent::RecentState;
use gx_feature_ui_prefs::UiPrefsState;
use gx_kernel::ReadView;
use gx_ui_kit::widgets::form::{choice, text_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton};
use gx_ui_kit::widgets::sheet::{sheet_height, show_sheet};
use serde_json::{json, Value};

use crate::operation_dialog::{caption, CHOICE_ROW};
use crate::patch_dialogs::{button, closed, line, list, list_row, sheet, CAPTION, LINE, SIDES};
use crate::Intent;

const WIDTH: f32 = 800.0;
const HEIGHT: f32 = 520.0;
/// The options' column, and the space before the lists.
const LEFT: f32 = 360.0;
const GAP: f32 = 16.0;
const PREFS_KEY: &str = "recent.prefs";
const SHORTENING: [(&str, &str); 3] = [
    ("none", "Do not shorten"),
    ("middle", "Replace middle part with dots"),
    ("significant", "The most significant directory"),
];

/// `DEFAULT_RECENT_PREFS` under what was kept.
fn prefs_of(kept: Option<&Value>) -> Value {
    let mut prefs = json!({
        "hideTopFromRecent": true, "maxTop": 20, "maxRecent": 20,
        "sortTop": false, "sortRecent": false, "shortening": "none",
    });
    if let (Some(all), Some(kept)) = (prefs.as_object_mut(), kept.and_then(Value::as_object)) {
        all.extend(kept.iter().map(|(key, value)| (key.clone(), value.clone())));
    }
    prefs
}

/// The open dialog.
#[derive(Clone, Debug, Default)]
pub struct RecentSettings {
    /// What is shown at the left; read once, when it opens.
    prefs: Option<Value>,
    /// The two number boxes' raw text.
    numbers: [String; 2],
    selected: Option<String>,
}

/// Draws the dialog; `false` once it is done.
pub fn show(ctx: &Context, view: &ReadView<'_>, st: &mut RecentSettings, out: &mut Vec<Intent>) -> bool {
    // 1. It opens with what was kept.
    let mut prefs = st.prefs.take().unwrap_or_else(|| {
        let kept = view.slice::<UiPrefsState>().and_then(|p| p.get(PREFS_KEY));
        let prefs = prefs_of(kept);
        st.numbers = ["maxTop", "maxRecent"].map(|key| prefs[key].to_string());
        prefs
    });
    let before = prefs.clone();
    let entries = view
        .slice::<RecentState>()
        .map(RecentState::all)
        .unwrap_or_default();
    let paths = |favorite: bool| -> Vec<String> {
        let of = entries.iter().filter(|entry| entry.is_favorite == favorite);
        of.map(|entry| entry.path.clone()).collect()
    };
    let (top, recent) = (paths(true), paths(false));
    // A repository that left both lists is no longer selected.
    st.selected
        .take_if(|path| !top.contains(path) && !recent.contains(path));
    let buttons = [button("OK", "dialog-ok", true, true)];
    let spec = sheet(
        "recent-settings-dialog",
        "Recent repositories settings",
        "settings",
        WIDTH,
        &buttons,
    );
    let outcome = show_sheet(ctx, &spec, |ui| {
        let o = ui.cursor().min;
        let room = HEIGHT - sheet_height(0.0);
        draw_options(ui, o, &mut prefs, &mut st.numbers);
        let right = Rect::from_min_size(
            Pos2::new(o.x + LEFT + GAP, o.y),
            Vec2::new(WIDTH - SIDES - LEFT - GAP, room),
        );
        draw_lists(ui, right, &top, &recent, &mut st.selected, out);
        ui.allocate_space(Vec2::new(WIDTH - SIDES, room));
    });
    // 2. Every change is kept at once, as in the original.
    if prefs != before {
        out.push(Intent::run(
            "uiPrefs.set",
            json!({ "key": PREFS_KEY, "value": prefs }),
        ));
    }
    st.prefs = Some(prefs);
    !(closed(&outcome) || outcome.enter || outcome.pressed.is_some())
}

fn draw_options(ui: &mut Ui, o: Pos2, prefs: &mut Value, numbers: &mut [String; 2]) {
    let mut y = 0.0;
    let mut tick = |ui: &mut Ui, y: &mut f32, key: &str, label: &str, id: &str| {
        let on = prefs[key] == json!(true);
        if choice(ui, Pos2::new(o.x, o.y + *y), label, on, false, id).clicked() {
            prefs[key] = json!(!on);
        }
        *y += CHOICE_ROW + 8.0;
    };
    tick(
        ui,
        &mut y,
        "hideTopFromRecent",
        "Hide top repositories from recent repositories list",
        "recent-hide-top",
    );
    // The number boxes stand between the check boxes: their place is left free here.
    let numbers_at = y;
    y += 2.0 * (CAPTION + FIELD_HEIGHT + 10.0);
    tick(
        ui,
        &mut y,
        "sortTop",
        "Sort top repositories alphabetically",
        "recent-sort-top",
    );
    tick(
        ui,
        &mut y,
        "sortRecent",
        "Sort recent repositories alphabetically",
        "recent-sort-recent",
    );
    let mut at = numbers_at;
    for (text, (key, label, id)) in numbers.iter_mut().zip([
        ("maxTop", "Maximum number of top repositories", "recent-max-top"),
        (
            "maxRecent",
            "Maximum number of recent repositories",
            "recent-max-recent",
        ),
    ]) {
        caption(ui, Pos2::new(o.x, o.y + at), LEFT, label);
        let field = Rect::from_min_size(Pos2::new(o.x, o.y + at + CAPTION), Vec2::new(110.0, FIELD_HEIGHT));
        text_box(ui, field, text, true, Some(id));
        // Only a whole number of zero or more is kept (`min={0}`).
        if let Ok(number) = text.trim().parse::<u32>() {
            prefs[key] = json!(number);
        }
        at += CAPTION + FIELD_HEIGHT + 10.0;
    }
    y += 4.0;
    line(
        ui,
        Pos2::new(o.x, o.y + y),
        LEFT,
        "Shortening strategy",
        true,
        None,
    );
    y += LINE + 6.0;
    for (value, label) in SHORTENING {
        let on = prefs["shortening"] == json!(value);
        let id = format!("recent-shorten-{value}");
        if choice(ui, Pos2::new(o.x, o.y + y), label, on, true, &id).clicked() {
            prefs["shortening"] = json!(value);
        }
        y += CHOICE_ROW + 6.0;
    }
}

/// "Top repositories", "Recent repositories" and the buttons under them.
fn draw_lists(
    ui: &mut Ui,
    area: Rect,
    top: &[String],
    recent: &[String],
    selected: &mut Option<String>,
    out: &mut Vec<Intent>,
) {
    const BUTTON: f32 = 28.0;
    let each = (area.height() - BUTTON - 12.0) / 2.0;
    let favorite =
        |path: &str, on: bool| Intent::run("recent.setFavorite", json!({ "path": path, "favorite": on }));
    for (index, (title, paths, empty, id, row)) in [
        (
            "Top repositories",
            top,
            "No top repositories.",
            "recent-top-list",
            "recent-top-row",
        ),
        (
            "Recent repositories",
            recent,
            "No recent repositories.",
            "recent-list",
            "recent-row",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = area.min.y + each * index as f32;
        line(ui, Pos2::new(area.min.x, y), area.width(), title, false, None);
        let place = Rect::from_min_size(
            Pos2::new(area.min.x, y + LINE + 4.0),
            Vec2::new(area.width(), each - LINE - 10.0),
        );
        if paths.is_empty() {
            line(ui, place.min, area.width(), empty, true, Some(id));
            continue;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
        list(&mut child, id, place.size(), paths.len(), |ui, at| {
            let path = &paths[at];
            let row = list_row(ui, area.width(), path, selected.as_ref() == Some(path), row);
            if row.clicked() {
                *selected = Some(path.clone());
            }
            // A double click moves it to the other list.
            if row.double_clicked() {
                out.push(favorite(path, index == 1));
            }
        });
    }
    let mut x = area.min.x;
    for (label, id, width) in [
        ("Anchor to top", "recent-anchor", 112.0),
        ("Remove anchor", "recent-unanchor", 118.0),
        ("Remove from recent", "recent-remove", 146.0),
    ] {
        let rect = Rect::from_min_size(Pos2::new(x, area.max.y - BUTTON), Vec2::new(width, BUTTON));
        let spec = NativeButton {
            label: Some(label),
            height: BUTTON,
            enabled: selected.is_some(),
            test_id: Some(id),
            ..NativeButton::default()
        };
        let clicked = native_button_at(ui, rect, &spec).clicked();
        if let (true, Some(path)) = (clicked, selected.as_deref()) {
            out.push(match id {
                "recent-remove" => Intent::run("recent.remove", json!(path)),
                _ => favorite(path, id == "recent-anchor"),
            });
        }
        x += width + 6.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_kept_lies_over_the_defaults() {
        assert_eq!(prefs_of(None)["maxTop"], 20);
        let kept = json!({ "maxTop": 3, "shortening": "middle" });
        let prefs = prefs_of(Some(&kept));
        assert_eq!(prefs["maxTop"], 3);
        assert_eq!(prefs["shortening"], "middle");
        assert_eq!(prefs["hideTopFromRecent"], true);
    }
}
