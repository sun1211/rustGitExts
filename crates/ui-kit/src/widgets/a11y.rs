//! Test ids and mnemonic stripping shared by every widget, plus the per-frame node registry
//! the control channel reads (`ui.inspect`).

use egui::{Context, Id, Response};

/// One widget as the control channel sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct UiNode {
    /// `$SRC` `data-testid` value.
    pub id: String,
    /// Accessible name, when the widget set one.
    pub label: Option<String>,
    /// Screen rectangle `[min_x, min_y, max_x, max_y]` in points.
    pub rect: [f32; 4],
    pub enabled: bool,
    pub focused: bool,
}

/// Widgets tagged during the current frame.
#[derive(Clone, Default)]
struct FrameRegistry {
    nodes: Vec<(Id, UiNode)>,
}

/// Marker: the registries only fill while an inspector (the e2e control channel) asked for them.
#[derive(Clone, Copy)]
struct InspectOn;

/// Turns the per-frame node registry on (release builds never call this, so nothing accumulates).
pub fn enable_inspect(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(Id::NULL, InspectOn));
}

/// Labels set by [`name`], keyed by widget id (merged into nodes when the frame is taken).
#[derive(Clone, Default)]
struct LabelRegistry(Vec<(Id, String)>);

/// Writes the `$SRC` `data-testid` value into the widget's AccessKit node (`author_id`) and records it.
pub fn tag(ctx: &Context, response: &Response, test_id: Option<&str>) {
    tag_in(ctx, response, response.rect, test_id);
}

/// [`tag`] for a widget whose response covers less than what the test id names (a text edit's response excludes its margin; the
/// field's box is the margin included): `rect` is what `ui.inspect` reports.
pub fn tag_in(ctx: &Context, response: &Response, rect: egui::Rect, test_id: Option<&str>) {
    tag_with(ctx, response, rect, test_id, response.enabled());
}

/// [`tag_in`] for a widget that is disabled by its own state rather than by the `Ui` it sits in (a button drawn disabled keeps its own
/// colours, so it is not placed in a disabled `Ui`): `enabled` is what the node reports.
pub fn tag_with(ctx: &Context, response: &Response, rect: egui::Rect, test_id: Option<&str>, enabled: bool) {
    // 1. Widgets without a test id keep the default node.
    let Some(test_id) = test_id else {
        return;
    };
    // 2. Store the id on the node; kittest looks widgets up by it.
    ctx.accesskit_node_builder(response.id, |node| {
        node.set_author_id(test_id.to_owned());
    });
    // 3. Record it for `ui.inspect` (the control channel reads this list once per frame); off by default.
    if ctx.data(|d| d.get_temp::<InspectOn>(Id::NULL)).is_none() {
        return;
    }
    let node = UiNode {
        id: test_id.to_owned(),
        label: None,
        rect: [rect.min.x, rect.min.y, rect.max.x, rect.max.y],
        enabled,
        focused: response.has_focus(),
    };
    let id = response.id;
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<FrameRegistry>(Id::NULL)
            .nodes
            .push((id, node))
    });
}

/// Names a node with an explicit label (icon-only buttons are named by their title).
pub fn name(ctx: &Context, response: &Response, label: &str) {
    ctx.accesskit_node_builder(response.id, |node| {
        node.set_label(label.to_owned());
    });
    if ctx.data(|d| d.get_temp::<InspectOn>(Id::NULL)).is_none() {
        return;
    }
    let id = response.id;
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<LabelRegistry>(Id::NULL)
            .0
            .push((id, label.to_owned()))
    });
}

/// Takes the nodes tagged since the last call (the app calls it once per frame) with their labels merged in.
pub fn take_frame_nodes(ctx: &Context) -> Vec<UiNode> {
    let (frame, labels) = ctx.data_mut(|d| {
        (
            d.remove_temp::<FrameRegistry>(Id::NULL),
            d.remove_temp::<LabelRegistry>(Id::NULL),
        )
    });
    let labels = labels.unwrap_or_default();
    frame
        .unwrap_or_default()
        .nodes
        .into_iter()
        .map(|(id, mut node)| {
            node.label = labels
                .0
                .iter()
                .rev()
                .find(|(l, _)| *l == id)
                .map(|(_, text)| text.clone());
            node
        })
        .collect()
}

/// Strips the WinForms mnemonic marker (`"&Commit"` → `"Commit"`, `"&&"` → `"&"`), same as `$SRC`.
pub fn strip_mnemonic(label: &str) -> String {
    // 1. Walk the characters once; a doubled ampersand is a literal one.
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        // 2. `&&` → `&`; a lone `&` is the mnemonic marker and is dropped.
        if chars.peek() == Some(&'&') {
            chars.next();
            out.push('&');
        }
    }
    out
}
