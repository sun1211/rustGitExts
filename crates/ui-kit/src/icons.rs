//! Icons: lucide (ISC, `assets/icons/LICENSE-lucide.txt`) as SVG, drawn through egui_extras's SVG loader. Each icon is a
//! stroke drawn with `currentColor`; it is made white here and tinted by the caller, so one file serves every colour.

use egui::{Color32, Image, Ui, Vec2};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// Every icon a screen may ask for: (name, SVG text).
const ICONS: &[(&str, &str)] = &[
    ("archive", include_str!("../../../assets/icons/archive.svg")),
    (
        "file-archive",
        include_str!("../../../assets/icons/file-archive.svg"),
    ),
    // The original's own glyphs (`icons-mac/CherryPick.svg`, `RevertCommit.svg`), their black stroke made `currentColor`.
    (
        "cherry-pick",
        include_str!("../../../assets/icons/cherry-pick.svg"),
    ),
    (
        "revert-commit",
        include_str!("../../../assets/icons/revert-commit.svg"),
    ),
    // `icons-mac/StatusBadgeError.svg`: the banner's icon while a merge has conflicts (its black stroke made `currentColor`).
    (
        "status-badge-error",
        include_str!("../../../assets/icons/status-badge-error.svg"),
    ),
    // `icons-mac/SolveMerge.svg` (lucide git-merge): the Resolve merge conflicts dialog's icon.
    (
        "solve-merge",
        include_str!("../../../assets/icons/solve-merge.svg"),
    ),
    // The glyphs of the ref pills (`mac.css` `.ref-label-tag`, `.ref-label-head-pointer`).
    ("pill-tag", include_str!("../../../assets/icons/pill-tag.svg")),
    (
        "pill-arrow-up",
        include_str!("../../../assets/icons/pill-arrow-up.svg"),
    ),
    ("arrow-down", include_str!("../../../assets/icons/arrow-down.svg")),
    ("arrow-up", include_str!("../../../assets/icons/arrow-up.svg")),
    ("clone", include_str!("../../../assets/icons/clone.svg")),
    (
        "dialog-close",
        include_str!("../../../assets/icons/dialog-close.svg"),
    ),
    ("pull-fetch", include_str!("../../../assets/icons/pull-fetch.svg")),
    (
        "pull-fetch-all",
        include_str!("../../../assets/icons/pull-fetch-all.svg"),
    ),
    (
        "pull-fetch-prune-all",
        include_str!("../../../assets/icons/pull-fetch-prune-all.svg"),
    ),
    ("pull-merge", include_str!("../../../assets/icons/pull-merge.svg")),
    (
        "pull-rebase",
        include_str!("../../../assets/icons/pull-rebase.svg"),
    ),
    ("pull", include_str!("../../../assets/icons/pull.svg")),
    // The Remotes dialog's own icons (`icons-mac/Remotes.svg`, `RemoteAdd.svg`, `RemoteDelete.svg`, `Save.svg`).
    ("remotes", include_str!("../../../assets/icons/remotes.svg")),
    ("remote-add", include_str!("../../../assets/icons/remote-add.svg")),
    (
        "remote-delete",
        include_str!("../../../assets/icons/remote-delete.svg"),
    ),
    ("save", include_str!("../../../assets/icons/save.svg")),
    ("push", include_str!("../../../assets/icons/push.svg")),
    (
        "status-waiting",
        include_str!("../../../assets/icons/status-waiting.svg"),
    ),
    (
        "case-sensitive",
        include_str!("../../../assets/icons/case-sensitive.svg"),
    ),
    ("check", include_str!("../../../assets/icons/check.svg")),
    (
        "check-check",
        include_str!("../../../assets/icons/check-check.svg"),
    ),
    ("locate", include_str!("../../../assets/icons/locate.svg")),
    (
        "sliders-horizontal",
        include_str!("../../../assets/icons/sliders-horizontal.svg"),
    ),
    ("eye", include_str!("../../../assets/icons/eye.svg")),
    ("x", include_str!("../../../assets/icons/x.svg")),
    (
        "skip-forward",
        include_str!("../../../assets/icons/skip-forward.svg"),
    ),
    ("square", include_str!("../../../assets/icons/square.svg")),
    ("download", include_str!("../../../assets/icons/download.svg")),
    (
        "folder-git-2",
        include_str!("../../../assets/icons/folder-git-2.svg"),
    ),
    (
        "delete-file",
        include_str!("../../../assets/icons/delete-file.svg"),
    ),
    // The "?" beside a Settings source (`HelpIcon` in `generic-page.tsx`): a ring, a hook and a dot.
    (
        "help-circle",
        include_str!("../../../assets/icons/help-circle.svg"),
    ),
    (
        "file-history",
        include_str!("../../../assets/icons/file-history.svg"),
    ),
    (
        "text-search",
        include_str!("../../../assets/icons/text-search.svg"),
    ),
    (
        "funnel-pencil",
        include_str!("../../../assets/icons/funnel-pencil.svg"),
    ),
    (
        "locate-fixed",
        include_str!("../../../assets/icons/locate-fixed.svg"),
    ),
    (
        "chevron-down",
        include_str!("../../../assets/icons/chevron-down.svg"),
    ),
    (
        "chevron-right",
        include_str!("../../../assets/icons/chevron-right.svg"),
    ),
    ("chevron-up", include_str!("../../../assets/icons/chevron-up.svg")),
    ("circle-dot", include_str!("../../../assets/icons/circle-dot.svg")),
    ("clock", include_str!("../../../assets/icons/clock.svg")),
    ("cloud", include_str!("../../../assets/icons/cloud.svg")),
    ("copy", include_str!("../../../assets/icons/copy.svg")),
    ("ellipsis", include_str!("../../../assets/icons/ellipsis.svg")),
    ("file", include_str!("../../../assets/icons/file.svg")),
    ("file-text", include_str!("../../../assets/icons/file-text.svg")),
    ("filter", include_str!("../../../assets/icons/filter.svg")),
    ("folder", include_str!("../../../assets/icons/folder.svg")),
    (
        "select-chevron",
        include_str!("../../../assets/icons/select-chevron.svg"),
    ),
    (
        "dashboard-folder-git",
        include_str!("../../../assets/icons/dashboard-folder-git.svg"),
    ),
    (
        "folder-down",
        include_str!("../../../assets/icons/folder-down.svg"),
    ),
    (
        "folder-open",
        include_str!("../../../assets/icons/folder-open.svg"),
    ),
    (
        "folder-plus",
        include_str!("../../../assets/icons/folder-plus.svg"),
    ),
    (
        "folder-search",
        include_str!("../../../assets/icons/folder-search.svg"),
    ),
    (
        "folder-tree",
        include_str!("../../../assets/icons/folder-tree.svg"),
    ),
    ("git-branch", include_str!("../../../assets/icons/git-branch.svg")),
    ("layers", include_str!("../../../assets/icons/layers.svg")),
    ("list-tree", include_str!("../../../assets/icons/list-tree.svg")),
    ("panel-left", include_str!("../../../assets/icons/panel-left.svg")),
    ("plus", include_str!("../../../assets/icons/plus.svg")),
    ("refresh-cw", include_str!("../../../assets/icons/refresh-cw.svg")),
    ("rotate-cw", include_str!("../../../assets/icons/rotate-cw.svg")),
    (
        "sparkle-solid",
        include_str!("../../../assets/icons/sparkle-solid.svg"),
    ),
    ("search", include_str!("../../../assets/icons/search.svg")),
    ("settings", include_str!("../../../assets/icons/settings.svg")),
    ("sparkles", include_str!("../../../assets/icons/sparkles.svg")),
    ("star", include_str!("../../../assets/icons/star.svg")),
    ("table-2", include_str!("../../../assets/icons/table-2.svg")),
    ("tag", include_str!("../../../assets/icons/tag.svg")),
    ("x", include_str!("../../../assets/icons/x.svg")),
    ("diff", include_str!("../../../assets/icons/diff.svg")),
    (
        "file-status-added",
        include_str!("../../../assets/icons/file-status-added.svg"),
    ),
    (
        "file-status-copied",
        include_str!("../../../assets/icons/file-status-copied.svg"),
    ),
    (
        "file-status-modified",
        include_str!("../../../assets/icons/file-status-modified.svg"),
    ),
    (
        "file-status-removed",
        include_str!("../../../assets/icons/file-status-removed.svg"),
    ),
    (
        "file-status-renamed",
        include_str!("../../../assets/icons/file-status-renamed.svg"),
    ),
    ("minus", include_str!("../../../assets/icons/minus.svg")),
    (
        "branch-create",
        include_str!("../../../assets/icons/branch-create.svg"),
    ),
    (
        "branch-checkout",
        include_str!("../../../assets/icons/branch-checkout.svg"),
    ),
    (
        "command-log",
        include_str!("../../../assets/icons/command-log.svg"),
    ),
    ("console", include_str!("../../../assets/icons/console.svg")),
    ("check-bold", include_str!("../../../assets/icons/check-bold.svg")),
    (
        "check-white",
        include_str!("../../../assets/icons/check-white.svg"),
    ),
    (
        "checklist-ok",
        include_str!("../../../assets/icons/checklist-ok.svg"),
    ),
    (
        "checklist-bad",
        include_str!("../../../assets/icons/checklist-bad.svg"),
    ),
    (
        "theme-system",
        include_str!("../../../assets/icons/theme-system.svg"),
    ),
    (
        "external-link",
        include_str!("../../../assets/icons/external-link.svg"),
    ),
    (
        "information",
        include_str!("../../../assets/icons/information.svg"),
    ),
    ("commit", include_str!("../../../assets/icons/commit.svg")),
    ("key", include_str!("../../../assets/icons/key.svg")),
    ("warning", include_str!("../../../assets/icons/warning.svg")),
    // The original's "Lock" (`mac-design-icons.mjs`: a 14×9 body under a shackle, stroke 1.8).
    ("lock", include_str!("../../../assets/icons/lock.svg")),
    (
        "reset-current-branch-to-here",
        include_str!("../../../assets/icons/reset-current-branch-to-here.svg"),
    ),
    (
        "circle-plus",
        include_str!("../../../assets/icons/circle-plus.svg"),
    ),
    (
        "circle-minus",
        include_str!("../../../assets/icons/circle-minus.svg"),
    ),
    ("eye-off", include_str!("../../../assets/icons/eye-off.svg")),
    ("file-pen", include_str!("../../../assets/icons/file-pen.svg")),
    (
        "scroll-text",
        include_str!("../../../assets/icons/scroll-text.svg"),
    ),
    (
        "cloud-download",
        include_str!("../../../assets/icons/cloud-download.svg"),
    ),
    ("book-open", include_str!("../../../assets/icons/book-open.svg")),
    ("eraser", include_str!("../../../assets/icons/eraser.svg")),
    ("split", include_str!("../../../assets/icons/split.svg")),
    ("file-check", include_str!("../../../assets/icons/file-check.svg")),
    (
        "file-output",
        include_str!("../../../assets/icons/file-output.svg"),
    ),
    (
        "file-search",
        include_str!("../../../assets/icons/file-search.svg"),
    ),
    ("life-buoy", include_str!("../../../assets/icons/life-buoy.svg")),
    ("pencil", include_str!("../../../assets/icons/pencil.svg")),
    (
        "clipboard-list",
        include_str!("../../../assets/icons/clipboard-list.svg"),
    ),
    ("rotate-ccw", include_str!("../../../assets/icons/rotate-ccw.svg")),
    (
        "settings-gear",
        include_str!("../../../assets/icons/settings-gear.svg"),
    ),
    (
        "key-command",
        include_str!("../../../assets/icons/key-command.svg"),
    ),
    ("key-option", include_str!("../../../assets/icons/key-option.svg")),
    ("key-shift", include_str!("../../../assets/icons/key-shift.svg")),
    ("file-tree", include_str!("../../../assets/icons/file-tree.svg")),
    (
        "show-entire-file",
        include_str!("../../../assets/icons/show-entire-file.svg"),
    ),
    (
        "whitespace-ignore",
        include_str!("../../../assets/icons/whitespace-ignore.svg"),
    ),
    ("wrap", include_str!("../../../assets/icons/wrap.svg")),
    ("zoom-in", include_str!("../../../assets/icons/zoom-in.svg")),
    ("zoom-out", include_str!("../../../assets/icons/zoom-out.svg")),
    (
        "branch-local",
        include_str!("../../../assets/icons/branch-local.svg"),
    ),
    (
        "branch-remote",
        include_str!("../../../assets/icons/branch-remote.svg"),
    ),
    (
        "tag-horizontal",
        include_str!("../../../assets/icons/tag-horizontal.svg"),
    ),
    ("stash", include_str!("../../../assets/icons/stash.svg")),
    ("worktree", include_str!("../../../assets/icons/worktree.svg")),
    (
        "folder-submodule",
        include_str!("../../../assets/icons/folder-submodule.svg"),
    ),
    ("repo-open", include_str!("../../../assets/icons/repo-open.svg")),
    (
        "chevron-right-thick",
        include_str!("../../../assets/icons/chevron-right-thick.svg"),
    ),
    (
        "chevron-down-thick",
        include_str!("../../../assets/icons/chevron-down-thick.svg"),
    ),
];

/// The white-stroked SVG bytes of every icon, made once.
fn white_svgs() -> &'static HashMap<&'static str, Arc<[u8]>> {
    static CACHE: OnceLock<HashMap<&'static str, Arc<[u8]>>> = OnceLock::new();
    CACHE.get_or_init(|| {
        ICONS
            .iter()
            .map(|(name, svg)| {
                (
                    *name,
                    Arc::from(svg.replace("currentColor", "white").into_bytes()),
                )
            })
            .collect()
    })
}

/// Names of every available icon.
pub fn names() -> Vec<&'static str> {
    ICONS.iter().map(|(name, _)| *name).collect()
}

/// Installs the image loaders the icons need (call once per context).
pub fn install(ctx: &egui::Context) {
    egui_extras::install_image_loaders(ctx);
}

/// The image of icon `name`, `size` points square, drawn in `tint`; `None` for an unknown name.
pub fn image(name: &str, size: f32, tint: Color32) -> Option<Image<'static>> {
    let bytes = white_svgs().get(name)?;
    Some(
        Image::from_bytes(
            // Why the size: egui keeps one texture per address, so without it the first size drawn is stretched to all others.
            format!("bytes://icon-{name}-{size}.svg"),
            egui::load::Bytes::Shared(bytes.clone()),
        )
        .tint(tint)
        .fit_to_exact_size(Vec2::splat(size)),
    )
}

/// Draws icon `name` at the cursor; an unknown name reserves the same space and draws nothing (a typo is caught by
/// the `every_used_name_exists` test, not by a crash).
pub fn show(ui: &mut Ui, name: &str, size: f32, tint: Color32) -> egui::Response {
    match image(name, size, tint) {
        Some(img) => ui.add(img),
        None => ui.allocate_response(Vec2::splat(size), egui::Sense::hover()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec: every icon is a valid lucide-style SVG (24x24 view box, `currentColor` stroke) and becomes white.
    #[test]
    fn every_icon_is_a_stroked_svg_that_becomes_white() {
        for (name, svg) in ICONS {
            assert!(svg.contains("viewBox=\"0 0 24 24\""), "{name}");
            assert!(svg.contains("currentColor"), "{name}");
            let white = String::from_utf8(white_svgs()[name].to_vec()).unwrap();
            assert!(
                !white.contains("currentColor") && white.contains("white"),
                "{name}"
            );
        }
    }

    /// Spec: the icons the Electron toolbar and left panel show all exist.
    #[test]
    fn every_name_the_reference_pictures_use_exists() {
        for name in [
            "panel-left",
            "folder",
            "dashboard-folder-git",
            "select-chevron",
            "git-branch",
            "search",
            "arrow-down",
            "arrow-up",
            "check",
            "refresh-cw",
            "download",
            "folder-git-2",
            "delete-file",
            "help-circle",
            "rotate-cw",
            "sparkle-solid",
            "folder-search",
            "filter",
            "settings",
            "ellipsis",
            "chevron-down",
            "chevron-right",
            "x",
            "plus",
            "cloud",
            "tag",
            "archive",
            "cherry-pick",
            "revert-commit",
            "solve-merge",
            "status-badge-error",
            "copy",
            "table-2",
            "star",
            "folder-plus",
            "folder-down",
            "folder-open",
            "sparkles",
            "case-sensitive",
            "pull-fetch",
            "pull-fetch-all",
            "pull-fetch-prune-all",
            "pull-merge",
            "pull-rebase",
            "pull",
            "push",
            "remotes",
            "remote-add",
            "remote-delete",
            "save",
            "clone",
            "status-waiting",
            "dialog-close",
        ] {
            assert!(names().contains(&name), "{name} is missing");
            assert!(image(name, 14.0, Color32::BLACK).is_some(), "{name}");
        }
        assert!(image("no-such-icon", 14.0, Color32::BLACK).is_none());
    }

    /// Spec: an icon is drawn as a rectangle textured with the rasterised SVG and filled with the tint colour (the SVG
    /// loader rasterised it and the tint is not lost). The font atlas is texture 0, so the icon is any other texture.
    #[test]
    fn an_icon_draws_a_textured_rect_in_the_tint_colour() {
        let ctx = egui::Context::default();
        install(&ctx);
        let tint = Color32::from_rgb(220, 20, 60);
        let mut found = false;
        // The loader may answer on the second frame; look at the shapes of three.
        for _ in 0..3 {
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    show(ui, "git-branch", 32.0, tint);
                });
            });
            for clipped in &output.shapes {
                if let egui::epaint::Shape::Rect(rect) = &clipped.shape {
                    found |= rect.fill == tint && rect.fill_texture_id() != egui::TextureId::default();
                }
            }
        }
        assert!(found, "no icon rect tinted {tint:?}");
    }
}
