//! The Scripts strip under the toolbar (P7-10b): one button per enabled script whose event is `ShowInUserMenuBar`, in the order of the
//! list; pressing one runs it in the open folder. Ported from `browse/toolbars.tsx` `ScriptsToolbar`; the strip is absent without such a
//! script. Sizes are the original's markup in headless Chromium, mac skin.
//!
//! Not built: the toolbar menu that hides the strip. Different on purpose: the original fills only `{WorkingDir}` and `{RepoName}`; the
//! plan asks for the revision tokens too, so they are filled from the commits that are loaded.

use std::collections::BTreeSet;

use egui::{Pos2, Rect, Stroke, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_feature_revisions::RevisionsState;
use gx_feature_scripts::ScriptsState;
use gx_git_model::models::refs::{GitRef, RefKind};
use gx_git_model::models::revision::GitRevision;
use gx_kernel::ReadView;
use gx_scripts_model::{ScriptDefinition, ScriptEvent};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::native::{button_auto_width, native_button_at, Tone};
use serde_json::{json, Value};

use crate::settings_scripts::{run_params, scripts_of};
use crate::submodules_dialog::action_spec;
use crate::toast::Tone as ToastTone;
use crate::Intent;

/// `.toolstrip-scripts { padding: 2px 12px }`, 6 px between buttons and between rows, 32 px buttons, a 1 px rule under the strip.
const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 2.0;
const GAP: f32 = 6.0;
const BUTTON: f32 = 32.0;
const RULE: f32 = 1.0;

/// The scripts that have a button: enabled and bound to the toolbar (`ShowInUserMenuBar`).
pub fn buttons_of(scripts: &[ScriptDefinition]) -> Vec<&ScriptDefinition> {
    scripts
        .iter()
        .filter(|script| script.enabled && script.event == Some(ScriptEvent::ShowInUserMenuBar))
        .collect()
}

/// Where buttons of these widths go in a strip `width` wide (relative to its top left), wrapping as `flex-wrap` does, and the strip's
/// height; no buttons is no strip at all.
pub fn layout(width: f32, widths: &[f32]) -> (Vec<Pos2>, f32) {
    if widths.is_empty() {
        return (Vec::new(), 0.0);
    }
    let mut places = Vec::new();
    let (mut x, mut y) = (PAD_X, PAD_Y);
    for &button in widths {
        // A button that does not fit starts the next row, unless it is alone on its row.
        if x > PAD_X && x + button > width - PAD_X {
            x = PAD_X;
            y += BUTTON + GAP;
        }
        places.push(Pos2::new(x, y));
        x += button + GAP;
    }
    (places, y + BUTTON + PAD_Y + RULE)
}

/// The token fields of one commit (`RevisionParams` of `scripts.run`); `branch` is the checked-out branch for the current commit.
fn revision_tokens(
    revision: &GitRevision,
    branch: Option<&str>,
    url_of: &dyn Fn(&str) -> Option<String>,
) -> Value {
    let first = |kind: RefKind| -> Option<&GitRef> { revision.refs.iter().find(|r| r.kind == kind) };
    let local = first(RefKind::Head).map(|r| r.name.as_str());
    let remote = first(RefKind::Remote);
    // `origin/feature/x` of the remote `origin` is the branch `feature/x`.
    let remote_name = remote.map(|r| r.name.strip_prefix(&format!("{}/", r.remote)).unwrap_or(&r.name));
    let time = |seconds: i64| {
        chrono::DateTime::from_timestamp(seconds, 0)
            .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
            .unwrap_or_default()
    };
    json!({
        "hash": revision.object_id,
        "tag": first(RefKind::Tag).map(|r| &r.name),
        "branch": branch.or(local).or(remote.map(|r| r.name.as_str())),
        "localBranch": branch.or(local),
        "remoteBranch": remote.map(|r| &r.name),
        "remoteBranchName": remote_name,
        "remote": remote.map(|r| &r.remote),
        "remoteUrl": remote.and_then(|r| url_of(&r.remote)),
        "subject": revision.subject,
        "message": revision.body.as_ref().unwrap_or(&revision.subject),
        "author": revision.author.as_deref().unwrap_or_default(),
        "committer": revision.committer.as_deref().unwrap_or_default(),
        "authorDate": time(revision.author_unix_time),
        "commitDate": time(revision.commit_unix_time),
    })
}

/// The params of a run from the strip: the folder, the selected commits in the grid's order (the first is `{sHash}`) and the checked-out
/// one. What is not loaded stays empty.
fn params_in_window(view: &ReadView<'_>, id: &str, dir: &str, selected: &BTreeSet<String>) -> Value {
    let mut params = run_params(id, dir);
    let session = view.active_session();
    let page = session.and_then(|s| view.session::<RevisionsState>(s)?.page());
    let Some(page) = page else {
        return params;
    };
    let overview = session.and_then(|s| view.session::<RefsState>(s)?.overview());
    let url_of = |name: &str| {
        let remotes = &overview?.remotes;
        remotes
            .iter()
            .find(|r| r.name == name)
            .map(|r| r.fetch_url.clone())
    };
    let chosen: Vec<&GitRevision> = page
        .revisions
        .iter()
        .map(|r| &**r)
        .filter(|r| selected.contains(r.object_id.as_str()))
        .collect();
    let head = page.head_id.as_deref();
    let current = page.revisions.iter().find(|r| Some(r.object_id.as_str()) == head);
    let branch = overview.and_then(|o| o.current_branch.as_deref());
    let context = &mut params["context"];
    context["selected"] = json!(chosen.first().map(|r| revision_tokens(r, None, &url_of)));
    context["selectedHashes"] = json!(chosen.iter().map(|r| r.object_id.as_str()).collect::<Vec<_>>());
    context["current"] = json!(current.map(|r| revision_tokens(r, branch, &url_of)));
    params
}

/// What the strip's run came to, once it ended (`commands.runScript`); `waiting` holds the number of runs before it.
pub fn finished(view: &ReadView<'_>, waiting: &mut Option<u64>) -> Option<(String, ToastTone)> {
    let state = view.slice::<ScriptsState>()?;
    waiting.take_if(|before| state.runs() > *before)?;
    Some(match state.last_run()?.exit_code {
        Some(0) => ("Script finished".to_owned(), ToastTone::Info),
        Some(code) => (format!("Script exited with code {code}"), ToastTone::Error),
        // It did not start, or a signal ended it.
        None => ("Script failed to run".to_owned(), ToastTone::Error),
    })
}

/// Draws the strip with its top at `top_left`, `width` wide, and returns its height (0 while there is nothing to show).
pub fn show(
    ui: &mut Ui,
    view: &ReadView<'_>,
    top_left: Pos2,
    width: f32,
    selected: &BTreeSet<String>,
    waiting: &mut Option<u64>,
    out: &mut Vec<Intent>,
) -> f32 {
    let scripts = scripts_of(view);
    let buttons = buttons_of(&scripts);
    // 1. Without a button there is no strip and nothing moves.
    if buttons.is_empty() {
        return 0.0;
    }
    let d = Design::of(ui.visuals().dark_mode);
    let ids: Vec<String> = buttons
        .iter()
        .map(|script| format!("toolbar-script-{}", script.id))
        .collect();
    let widths: Vec<f32> = buttons
        .iter()
        .zip(&ids)
        .map(|(script, id)| button_auto_width(ui, &action_spec(&script.name, None, Tone::Default, true, id)))
        .collect();
    let (places, height) = layout(width, &widths);
    // 2. The surface and the rule under it.
    let strip = Rect::from_min_size(top_left, Vec2::new(width, height));
    ui.painter().rect_filled(strip, 0.0, d.content);
    ui.painter().hline(
        strip.x_range(),
        strip.max.y - RULE / 2.0,
        Stroke::new(RULE, d.separator),
    );
    // 3. A press runs that script in the folder that is open.
    for (((script, id), size), place) in buttons.iter().zip(&ids).zip(&widths).zip(places) {
        let rect = Rect::from_min_size(top_left + place.to_vec2(), Vec2::new(*size, BUTTON));
        let spec = action_spec(&script.name, None, Tone::Default, true, id);
        if native_button_at(ui, rect, &spec).clicked() {
            if let Some(dir) = gx_feature_workspace::current_path(view) {
                let params = params_in_window(view, &script.id, &dir, selected);
                *waiting = Some(view.slice::<ScriptsState>().map_or(0, ScriptsState::runs));
                out.push(Intent::run("scripts.run", params));
            }
        }
    }
    height
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(name: &str, event: Option<ScriptEvent>, enabled: bool) -> ScriptDefinition {
        ScriptDefinition {
            id: name.to_owned(),
            name: name.to_owned(),
            command: "echo".to_owned(),
            arguments: String::new(),
            event,
            enabled,
            ask_confirmation: true,
            run_in_background: false,
            extra: Default::default(),
        }
    }

    // Spec (`ScriptsToolbar`): only enabled scripts of the user menu bar, in list order.
    #[test]
    fn only_enabled_scripts_of_the_menu_bar_have_a_button() {
        let all = [
            script("manual", None, true),
            script("first", Some(ScriptEvent::ShowInUserMenuBar), true),
            script("off", Some(ScriptEvent::ShowInUserMenuBar), false),
            script("commit", Some(ScriptEvent::BeforeCommit), true),
            script("second", Some(ScriptEvent::ShowInUserMenuBar), true),
        ];
        let names: Vec<&str> = buttons_of(&all).iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["first", "second"]);
    }

    // Spec (Chromium): one row is 37 high, buttons at 12 then 6 px apart, 2 px from the top; a row that is full wraps.
    #[test]
    fn the_strip_places_buttons_as_the_original_does() {
        assert_eq!(layout(1280.0, &[]), (Vec::new(), 0.0));
        let (places, height) = layout(1280.0, &[89.5, 80.0]);
        assert_eq!(places, [Pos2::new(12.0, 2.0), Pos2::new(107.5, 2.0)]);
        assert_eq!(height, 37.0);
        let (places, height) = layout(200.0, &[100.0, 100.0]);
        assert_eq!(places, [Pos2::new(12.0, 2.0), Pos2::new(12.0, 40.0)]);
        assert_eq!(height, 75.0);
        // A button wider than the strip stays on its own row and does not push an empty one before it.
        assert_eq!(layout(50.0, &[100.0]).1, 37.0);
    }
}
