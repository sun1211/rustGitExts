//! The Command log window (P7-11, owner decision 2026-12-24: a window of its own, as the original on macOS). Ported from
//! `utility/command-log-page.tsx`, `command-log-feed.ts` and `command-log-merge.ts`; sizes and colours from `mac.css`
//! `.util-command-log-*`. It lists every git process the app ran, oldest first, the chosen one's output below; it reads what changed
//! once a second while it is open.

use chrono::TimeZone;
use egui::{Align2, CentralPanel, FontId, Frame, Margin, Rect, Sense, Ui, Vec2, ViewportBuilder};
use gx_feature_command_log::{CommandLogChanges, CommandLogEntry, SharedCommandLog};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::native::{button_auto_width, native_button_at, Tone};

use crate::submodules_dialog::action_spec;

pub const TITLE: &str = "Git command log";
/// `utility-windows.ts`: 640 x 420, resizable.
pub const SIZE: Vec2 = Vec2::new(640.0, 420.0);
/// The most entries a view keeps: the same cap as the log itself.
const MAX_ENTRIES: usize = 1000;
/// A single command's output beyond this many characters is cut.
const MAX_OUTPUT_CHARS: usize = 200_000;
const POLL_S: f64 = 1.0;

/// The window's own state; closed until [`CommandLogState::ask`].
#[derive(Debug, Default)]
pub struct CommandLogState {
    open: bool,
    /// Asked again while open: bring it to the front.
    focus: bool,
    entries: Vec<CommandLogEntry>,
    revision: u64,
    read_at: Option<f64>,
    /// Whether the system window had the keyboard in the last frame.
    focused: bool,
    selected: Option<u64>,
}

impl CommandLogState {
    /// Opens the window, or brings the open one to the front.
    pub fn ask(&mut self) {
        self.focus = self.open;
        self.open = true;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn has_focus(&self) -> bool {
        self.open && self.focused
    }
}

/// Applies `changes` to `entries`: a shown id is replaced in place, a new one appended, the newest [`MAX_ENTRIES`] kept; after a Clear
/// the list is replaced.
pub fn merge(entries: &mut Vec<CommandLogEntry>, changes: CommandLogChanges) {
    if changes.cleared {
        entries.clear();
    }
    let index: std::collections::HashMap<u64, usize> =
        entries.iter().enumerate().map(|(at, e)| (e.id, at)).collect();
    for entry in changes.entries {
        match index.get(&entry.id) {
            Some(&at) => entries[at] = entry,
            None => entries.push(entry),
        }
    }
    if entries.len() > MAX_ENTRIES {
        entries.drain(..entries.len() - MAX_ENTRIES);
    }
}

/// The local time of day, as `toLocaleTimeString` gives it in the reference's locale.
fn time_of(unix_ms: i64) -> String {
    chrono::Local
        .timestamp_millis_opt(unix_ms)
        .single()
        .map_or_else(String::new, |t| t.format("%-I:%M:%S %p").to_string())
}

/// One row: time, command, and the result once there is one.
pub fn row_text(entry: &CommandLogEntry) -> String {
    let status = entry.exit_code.map_or_else(String::new, |code| {
        let seconds = entry.duration_ms.unwrap_or(0) as f64 / 1000.0;
        format!(" (exit {code}, {seconds:.1}s)")
    });
    format!("{}  {}{status}", time_of(entry.started_at), entry.command)
}

/// What the lower box shows for the chosen command.
pub fn output_text(entry: &CommandLogEntry) -> String {
    let status = entry.exit_code.map_or_else(
        || "running…".to_owned(),
        |code| format!("exit code {code} in {} ms", entry.duration_ms.unwrap_or(0)),
    );
    let mut text = format!(
        "{}\n{}\n{status}\n\n{}",
        entry.command, entry.working_dir, entry.stdout
    );
    if !entry.stderr.is_empty() {
        text.push_str("\n--- stderr ---\n");
        text.push_str(&entry.stderr);
    }
    let length = text.chars().count();
    if length > MAX_OUTPUT_CHARS {
        let kept: String = text.chars().take(MAX_OUTPUT_CHARS).collect();
        return format!(
            "{kept}\n\n… {} more characters not shown",
            length - MAX_OUTPUT_CHARS
        );
    }
    text
}

/// Draws the window when it is open. It is a window of the system; where the context embeds windows (the test build) it is drawn inside
/// the main one.
pub fn show(ctx: &egui::Context, log: &SharedCommandLog, state: &mut CommandLogState) {
    if !state.open {
        return;
    }
    // 1. Once a second, what changed since the last read.
    let now = ctx.input(|i| i.time);
    if state.read_at.is_none_or(|at| now - at >= POLL_S) {
        let changes = log.changes(state.revision);
        state.revision = changes.revision;
        merge(&mut state.entries, changes);
        state.read_at = Some(now);
    }
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(POLL_S));
    let id = egui::ViewportId::from_hash_of("command-log");
    if std::mem::take(&mut state.focus) {
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
    }
    let builder = ViewportBuilder::default().with_title(TITLE).with_inner_size(SIZE);
    let mut open = true;
    ctx.show_viewport_immediate(id, builder, |ctx, class| {
        let dark = ctx.style().visuals.dark_mode;
        let fill = Design::of(dark).window;
        let panel = Frame::new().fill(fill).inner_margin(Margin::ZERO);
        if class == egui::ViewportClass::Embedded {
            egui::Window::new(TITLE)
                .open(&mut open)
                .frame(Frame::window(&ctx.style()).fill(fill).inner_margin(Margin::ZERO))
                .fixed_size(SIZE)
                .show(ctx, |ui| body(ui, log, state));
            return;
        }
        state.focused = ctx.input(|i| i.viewport().focused == Some(true));
        CentralPanel::default()
            .frame(panel)
            .show(ctx, |ui| body(ui, log, state));
        // The window's close button, and ⌘W as the Window menu of a Mac gives it.
        let close = ctx.input_mut(|i| {
            i.viewport().close_requested() || i.consume_key(egui::Modifiers::COMMAND, egui::Key::W)
        });
        if close {
            open = false;
        }
    });
    if !open {
        // The next opening reads the log from its start.
        *state = CommandLogState::default();
    }
}

const TOOLBAR: f32 = 44.0;
const BUTTON: f32 = 28.0;

fn body(ui: &mut Ui, log: &SharedCommandLog, state: &mut CommandLogState) {
    let d = Design::of(ui.visuals().dark_mode);
    let area = ui.available_rect_before_wrap();
    // The body is painted, not laid out: without this the embedded window is as high as its title bar for egui, and the wheel goes to the page
    // behind it.
    ui.expand_to_include_rect(area);
    let node = ui.interact(area, ui.id().with("command-log-window"), Sense::hover());
    tag(ui.ctx(), &node, Some("command-log-window"));
    let selected = state
        .selected
        .and_then(|id| state.entries.iter().find(|e| e.id == id))
        .or_else(|| state.entries.last())
        .cloned();
    // 2. Output takes at most 40 % of the window; the list takes the rest above the toolbar.
    let output_height = selected.as_ref().map_or(0.0, |_| (area.height() * 0.4).round());
    let list = Rect::from_min_size(
        area.min,
        Vec2::new(area.width(), (area.height() - TOOLBAR - output_height).max(0.0)),
    );
    let mono = FontId::monospace(11.0);
    ui.painter().rect_filled(list, 0.0, d.window);
    let shown = ui.interact(list, ui.id().with("command-log-list"), Sense::hover());
    tag(ui.ctx(), &shown, Some("command-log-list"));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list.shrink2(Vec2::new(12.0, 10.0))));
    egui::ScrollArea::vertical()
        .id_salt("command-log-list")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for entry in &state.entries {
                let text = row_text(entry);
                let (row, response) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 19.0), Sense::click());
                gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
                let is_selected = selected.as_ref().is_some_and(|s| s.id == entry.id);
                if is_selected {
                    ui.painter().rect_filled(row, 0.0, d.accent_tint);
                }
                // No tone until there is an exit code: a running command is neither.
                let color = match entry.exit_code {
                    None => d.label,
                    Some(0) => d.success,
                    Some(_) => d.danger,
                };
                ui.painter()
                    .text(row.left_center(), Align2::LEFT_CENTER, &text, mono.clone(), color);
                tag(ui.ctx(), &response, Some("command-log-row"));
                name(ui.ctx(), &response, &text);
                if response.clicked() {
                    state.selected = Some(entry.id);
                }
            }
        });
    if let Some(entry) = &selected {
        let well = Rect::from_min_size(
            egui::pos2(area.min.x, list.max.y),
            Vec2::new(area.width(), output_height),
        );
        ui.painter().hline(
            well.x_range(),
            well.min.y,
            egui::Stroke::new(1.0_f32, d.separator),
        );
        let text = output_text(entry);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(well.shrink2(Vec2::new(12.0, 8.0))));
        egui::ScrollArea::vertical()
            .id_salt("command-log-output")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let shown = ui.add(
                    egui::Label::new(egui::RichText::new(&text).font(mono.clone()).color(d.label)).wrap(),
                );
                tag(ui.ctx(), &shown, Some("command-log-output"));
                name(ui.ctx(), &shown, &text);
            });
    }
    // 3. Copy command on the left, Clear on the right.
    let bar = Rect::from_min_max(egui::pos2(area.min.x, area.max.y - TOOLBAR), area.max);
    ui.painter()
        .hline(bar.x_range(), bar.min.y, egui::Stroke::new(1.0_f32, d.separator));
    let button = |ui: &mut Ui, label: &str, id: &str, enabled: bool, from_left: bool| {
        let spec = action_spec(label, None, Tone::Default, enabled, id);
        let width = button_auto_width(ui, &spec);
        let x = if from_left {
            bar.min.x + 12.0
        } else {
            bar.max.x - 12.0 - width
        };
        let rect = Rect::from_min_size(
            egui::pos2(x, bar.center().y - BUTTON / 2.0),
            Vec2::new(width, BUTTON),
        );
        native_button_at(ui, rect, &spec).clicked()
    };
    if button(ui, "Copy command", "command-log-copy", selected.is_some(), true) {
        if let Some(entry) = &selected {
            ui.ctx().copy_text(entry.command.clone());
        }
    }
    if button(ui, "Clear", "command-log-clear", true, false) {
        log.clear();
        state.entries.clear();
        state.selected = None;
        // Read again at once.
        state.read_at = None;
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, exit_code: Option<i32>) -> CommandLogEntry {
        CommandLogEntry {
            id,
            started_at: 0,
            duration_ms: exit_code.map(|_| 1_234),
            command: format!("git {id}"),
            working_dir: "/r".to_owned(),
            exit_code,
            stdout: String::new(),
            stderr: String::new(),
        }
    }
    fn changes(entries: Vec<CommandLogEntry>, cleared: bool) -> CommandLogChanges {
        CommandLogChanges {
            revision: 1,
            cleared,
            entries,
        }
    }
    fn ids(entries: &[CommandLogEntry]) -> Vec<u64> {
        entries.iter().map(|e| e.id).collect()
    }

    // Spec `command-log-merge.test.ts`: nothing changed; replace in place; append in order; both; the cap; after a Clear; empty after a
    // Clear; a Clear on an empty view.
    #[test]
    fn changes_are_merged_as_the_original_does() {
        let mut list = vec![entry(1, None), entry(2, None), entry(3, None)];
        merge(&mut list, changes(vec![], false));
        assert_eq!(ids(&list), [1, 2, 3]);
        merge(&mut list, changes(vec![entry(2, Some(0))], false));
        assert_eq!(ids(&list), [1, 2, 3]);
        assert_eq!(list[1].exit_code, Some(0));
        merge(
            &mut list,
            changes(vec![entry(1, Some(1)), entry(4, None), entry(5, None)], false),
        );
        assert_eq!(ids(&list), [1, 2, 3, 4, 5]);
        assert_eq!(list[0].exit_code, Some(1));
        let mut full: Vec<_> = (1..=1000).map(|id| entry(id, None)).collect();
        merge(
            &mut full,
            changes(vec![entry(1001, None), entry(1002, None)], false),
        );
        assert_eq!((full.len(), full[0].id, full[999].id), (1000, 3, 1002));
        merge(&mut list, changes(vec![entry(9, None)], true));
        assert_eq!(ids(&list), [9]);
        merge(&mut list, changes(vec![], true));
        assert!(list.is_empty());
        merge(&mut list, changes(vec![], true));
        assert!(list.is_empty());
    }

    // Spec `formatRow` and `renderOutput`.
    #[test]
    fn a_row_and_its_output_say_how_the_command_ended() {
        assert!(row_text(&entry(7, None)).ends_with("  git 7"));
        assert!(row_text(&entry(7, Some(1))).ends_with("  git 7 (exit 1, 1.2s)"));
        assert_eq!(output_text(&entry(7, None)), "git 7\n/r\nrunning…\n\n");
        let mut done = entry(7, Some(0));
        done.stdout = "out".to_owned();
        done.stderr = "err".to_owned();
        assert_eq!(
            output_text(&done),
            "git 7\n/r\nexit code 0 in 1234 ms\n\nout\n--- stderr ---\nerr"
        );
        done.stdout = "é".repeat(MAX_OUTPUT_CHARS);
        assert!(output_text(&done).ends_with("more characters not shown"));
    }

    // Asking again keeps the one window.
    #[test]
    fn asking_twice_focuses_the_open_window() {
        let mut state = CommandLogState::default();
        state.ask();
        assert!(state.is_open() && !state.focus);
        state.ask();
        assert!(state.is_open() && state.focus);
    }
}
