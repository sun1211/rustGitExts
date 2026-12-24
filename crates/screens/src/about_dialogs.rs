//! "About GitExt", "Changelog" and "Check for updates" (`dialogs/misc-dialogs.tsx`), over whatever screen shows. Owner decisions
//! 2026-12-24: dialogs only (no windows of their own); About lists the version and git; an update opens its download page, so the
//! original's Download and "Restart and update" are one button. Not built: the app picture in About (no PNG decoder in the app).

use egui::{Context, FontId, Pos2, Rect, Stroke, Ui, Vec2};
use gx_desktop_model::updates::{describe_update_status, UpdateStatus};
use gx_feature_settings::SettingsState;
use gx_feature_updates::UpdatesState;
use gx_kernel::ReadView;
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::sheet::{sheet_height, show_sheet, FooterButton, SheetSpec, Tint};

use crate::Intent;

/// The sheet's borders and 20 px sides.
const SIDES: f32 = 42.0;
/// The running version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    About,
    Changelog,
    Updates,
}

/// The dialog that is open, if one is.
#[derive(Clone, Debug, Default)]
pub struct AboutState {
    open: Option<Which>,
}

/// Opens `which`; About asks for git's version (the settings' effective view carries it).
pub fn open(state: &mut AboutState, which: Which, out: &mut Vec<Intent>) {
    state.open = Some(which);
    if which == Which::About {
        out.push(Intent::run(
            "settings.loadConfig",
            serde_json::json!({ "scope": "effective" }),
        ));
    }
}

/// `CHANGELOG` of `utility/changelog-data.ts`.
const CHANGELOG: [(&str, &[&str]); 1] = [(
    "Desktop UI",
    &[
        "Main window rebuilt after Git Extensions: menu bar, toolbars, left panel, revision grid with graph and ref labels, commit info, Diff and File tree tabs.",
        "Commit window with staged/unstaged lists, line and hunk staging, amend, templates and message history.",
        "Branch, tag, merge, rebase (with a built-in interactive todo editor), cherry-pick, revert, reset, stash, bisect and patch dialogs.",
        "Pull, push (branches, tags, multiple), clone and remotes management with a process output window.",
        "File history, blame, reflog, compare, git grep and a Git command log.",
        "Submodules, worktrees, sparse checkout, archive, recover-lost-objects and cleanup tools.",
        "Settings dialog with the original's page tree, plus a dashboard with categories.",
    ],
)];

/// The button beside Close for a status (`renderUpdateAction`): its id, its label and whether it can be pressed.
pub fn update_action(status: &UpdateStatus) -> Option<(&'static str, &'static str, bool)> {
    match status {
        UpdateStatus::Unavailable { .. } => None,
        UpdateStatus::Available { .. } | UpdateStatus::Ready { .. } => {
            Some(("update-download", "Open download page", true))
        }
        UpdateStatus::Checking | UpdateStatus::Downloading { .. } => {
            Some(("update-check", "Check now", false))
        }
        _ => Some(("update-check", "Check now", true)),
    }
}

/// Draws the open dialog.
pub fn show(ctx: &Context, view: &ReadView<'_>, state: &mut AboutState, out: &mut Vec<Intent>) {
    let Some(which) = state.open else {
        return;
    };
    let status = view
        .slice::<UpdatesState>()
        .map(|updates| updates.status().clone());
    let action = status
        .as_ref()
        .filter(|_| which == Which::Updates)
        .and_then(update_action);
    // 1. The footer: the update's own button, then OK or Close.
    let mut buttons = Vec::with_capacity(2);
    if let Some((test_id, label, enabled)) = action {
        buttons.push(FooterButton {
            label,
            test_id,
            primary: false,
            enabled,
        });
    }
    buttons.push(FooterButton {
        label: if which == Which::About { "OK" } else { "Close" },
        test_id: "dialog-ok",
        primary: true,
        enabled: true,
    });
    let (test_id, title, icon, width) = match which {
        Which::About => ("about-dialog", "About GitExt", "information", 480.0),
        Which::Changelog => ("changelog-dialog", "Changelog", "scroll-text", 640.0),
        Which::Updates => ("updates-dialog", "Check for updates", "cloud-download", 440.0),
    };
    let spec = SheetSpec {
        test_id,
        title,
        icon,
        tint: Tint::Accent,
        width,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let git = view
        .slice::<SettingsState>()
        .and_then(|settings| settings.config().git_version.clone());
    let outcome = show_sheet(ctx, &spec, |ui| match which {
        Which::About => about(ui, width - SIDES, git.as_deref()),
        Which::Changelog => changelog(ui, width - SIDES),
        Which::Updates => updates(ui, width - SIDES, status.as_ref()),
    });
    // 2. What was pressed.
    let pressed = outcome.pressed.as_deref();
    match pressed {
        Some("update-check") => out.push(Intent::run("updates.check", serde_json::json!({}))),
        Some("update-download") => out.push(Intent::run("updates.openDownloadPage", serde_json::Value::Null)),
        _ => {}
    }
    if outcome.escape || outcome.close || outcome.enter || pressed == Some("dialog-ok") {
        state.open = None;
    }
}

/// Text wrapped at `width` with its corner at `at`; its height.
fn text(ui: &Ui, at: Pos2, width: f32, words: &str, size: f32, weight: u16, color: egui::Color32) -> f32 {
    let galley = ui.painter().layout(
        words.to_owned(),
        FontId::new(size, weight_family(weight)),
        color,
        width,
    );
    let height = galley.size().y;
    ui.painter().galley(at, galley, color);
    height
}

/// [`text`] with every line centred.
fn centred(ui: &Ui, top: Pos2, width: f32, words: &str, size: f32, weight: u16, color: egui::Color32) -> f32 {
    let font = FontId::new(size, weight_family(weight));
    let mut job = egui::text::LayoutJob::simple(words.to_owned(), font, color, width);
    job.halign = egui::Align::Center;
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y;
    ui.painter()
        .galley(Pos2::new(top.x + width / 2.0, top.y), galley, color);
    height
}

fn node(ui: &Ui, rect: Rect, id: &str, label: &str) {
    let response = ui.interact(rect, ui.id().with(id), egui::Sense::hover());
    tag(ui.ctx(), &response, Some(id));
    name(ui.ctx(), &response, label);
}

fn about(ui: &mut Ui, width: f32, git: Option<&str>) {
    let d = Design::of(ui.visuals().dark_mode);
    let o = ui.cursor().min;
    let at = |y: f32| Pos2::new(o.x, o.y + y);
    let mut y = centred(ui, at(0.0), width, "GitExt", 20.0, 600, d.label) + 6.0;
    let what = "A cross-platform rebuild of Git Extensions, sharing one core across desktop, web and mobile.";
    y += centred(ui, at(y), width, what, 13.0, 400, d.label) + 10.0;
    // `.about-table`: a 120 px label column, 6 px above and below each row, a line between the rows.
    let rows = [
        ("Version", VERSION, "about-version"),
        ("Git", git.unwrap_or("…"), "about-git"),
    ];
    for (index, (label, value, id)) in rows.into_iter().enumerate() {
        if index > 0 {
            let line = o.y + y + 0.5;
            ui.painter()
                .hline(o.x..=o.x + width, line, Stroke::new(1.0_f32, d.separator));
            y += 1.0;
        }
        text(ui, at(y + 6.0), 120.0, label, 12.0, 400, d.label_2);
        let value_at = Pos2::new(o.x + 130.0, o.y + y + 6.0);
        let height = text(ui, value_at, width - 130.0, value, 12.0, 400, d.label);
        node(
            ui,
            Rect::from_min_size(value_at, Vec2::new(width - 130.0, height)),
            id,
            value,
        );
        y += height + 12.0;
    }
    y += 10.0;
    let license = "Licensed under GPL-3.0. Icons and design derive from Git Extensions (GPL-3.0).";
    y += centred(ui, at(y), width, license, 13.0, 400, d.label_2);
    ui.allocate_space(Vec2::new(width, y));
}

fn changelog(ui: &mut Ui, width: f32) {
    let d = Design::of(ui.visuals().dark_mode);
    let height = 460.0 - sheet_height(0.0);
    egui::ScrollArea::vertical()
        .id_salt("changelog")
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (section, items) in CHANGELOG {
                let o = ui.cursor().min;
                let mut y = text(ui, o, width, section, 14.0, 600, d.label) + 8.0;
                for (index, item) in items.iter().enumerate() {
                    let at = Pos2::new(o.x + 20.0, o.y + y);
                    ui.painter()
                        .circle_filled(Pos2::new(o.x + 10.0, at.y + 8.0), 2.0, d.label);
                    let tall = text(ui, at, width - 34.0, item, 13.0, 400, d.label);
                    let rect = Rect::from_min_size(at, Vec2::new(width - 34.0, tall));
                    let response = ui.interact(
                        rect,
                        ui.id().with(("changelog", section, index)),
                        egui::Sense::hover(),
                    );
                    tag(ui.ctx(), &response, Some("changelog-item"));
                    name(ui.ctx(), &response, item);
                    y += tall + 6.0;
                }
                ui.allocate_space(Vec2::new(width, y + 8.0));
            }
        });
}

fn updates(ui: &mut Ui, width: f32, status: Option<&UpdateStatus>) {
    let d = Design::of(ui.visuals().dark_mode);
    let o = ui.cursor().min;
    let running = format!("You are running GitExt {VERSION}.");
    let y = text(ui, o, width, &running, 13.0, 400, d.label) + 12.0;
    let words = status.map_or_else(|| "Checking update status…".to_owned(), describe_update_status);
    let at = Pos2::new(o.x, o.y + y);
    let tall = text(ui, at, width, &words, 13.0, 400, d.label).max(16.0);
    node(
        ui,
        Rect::from_min_size(at, Vec2::new(width, tall)),
        "update-status",
        &words,
    );
    ui.allocate_space(Vec2::new(width, y + tall));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_button_follows_the_status() {
        let id = |status: UpdateStatus| update_action(&status).map(|(id, _, enabled)| (id, enabled));
        assert_eq!(id(UpdateStatus::Unavailable { reason: "x".into() }), None);
        assert_eq!(id(UpdateStatus::Idle), Some(("update-check", true)));
        assert_eq!(id(UpdateStatus::Checking), Some(("update-check", false)));
        let available = UpdateStatus::Available {
            version: "2".into(),
            notes: None,
        };
        assert_eq!(id(available), Some(("update-download", true)));
    }
}
