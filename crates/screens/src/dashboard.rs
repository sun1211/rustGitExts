//! The dashboard: start links, search, and the recent repositories (`$SRC` dashboard.tsx, walking-skeleton part).

use egui::Ui;
use gx_feature_recent::RecentState;
use gx_kernel::ReadView;
use gx_menu_model::recent_label;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::controls::{button, search_field, ButtonSpec};

use crate::Intent;

/// How many recent repositories the list shows.
const LIST_LIMIT: usize = 100;

/// UI-only state of the dashboard.
#[derive(Clone, Debug, Default)]
pub struct DashboardState {
    pub filter: String,
}

/// Entries matching the filter (case-insensitive, over the path), in list order.
pub fn filter_entries(paths: &[String], filter: &str) -> Vec<String> {
    let needle = filter.trim().to_lowercase();
    paths
        .iter()
        .filter(|p| needle.is_empty() || p.to_lowercase().contains(&needle))
        .cloned()
        .collect()
}

/// Draws the dashboard.
pub fn dashboard(ui: &mut Ui, view: &ReadView<'_>, state: &mut DashboardState, out: &mut Vec<Intent>) {
    let root = ui.vertical(|ui| {
        ui.heading("Recent repositories");
        // 1. The three start links.
        ui.horizontal(|ui| {
            for (id, label, command) in [
                ("dashboard-create", "Create new repository…", "workspace.init"),
                ("dashboard-open", "Open repository…", "workspace.open"),
                ("dashboard-clone", "Clone repository…", "remote.clone"),
            ] {
                if button(
                    ui,
                    &ButtonSpec {
                        label: Some(label),
                        variant: gx_ui_kit::widgets::controls::ButtonVariant::Flat,
                        test_id: Some(id),
                        ..Default::default()
                    },
                ) {
                    out.push(Intent::PickFolder {
                        command: command.to_owned(),
                    });
                }
            }
        });
        // 2. Search over the list.
        if let Some(next) = search_field(
            ui,
            &state.filter,
            "Search repositories…",
            Some("dashboard-search"),
        ) {
            state.filter = next;
        }
        // 3. The list: one row per entry, favourites first (the feature already orders them).
        let paths: Vec<String> = view
            .slice::<RecentState>()
            .map(|r| r.recent(LIST_LIMIT).into_iter().map(|e| e.path).collect())
            .unwrap_or_default();
        let shown = filter_entries(&paths, &state.filter);
        let list = ui.vertical(|ui| {
            if paths.is_empty() {
                ui.label("No repositories yet");
            }
            for path in &shown {
                let label = recent_label(path);
                let response = ui.selectable_label(false, &label);
                tag(ui.ctx(), &response, Some("dashboard-repo"));
                name(ui.ctx(), &response, path);
                if response.clicked() {
                    out.push(Intent::run("workspace.open", serde_json::json!({ "path": path })));
                }
            }
        });
        tag(ui.ctx(), &list.response, Some("dashboard-list"));
    });
    tag(ui.ctx(), &root.response, Some("dashboard"));
}
