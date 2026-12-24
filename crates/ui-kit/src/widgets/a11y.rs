//! Test ids and mnemonic stripping shared by every widget, plus the per-frame node registry
//! the control channel reads (`ui.inspect`).

use egui::accesskit::{Action, Node, Role, Toggled};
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

/// The spoken names of widgets that show none ([`set_names`]): test id and name.
#[derive(Clone, Copy, Default)]
struct Names(&'static [(&'static str, &'static str)]);

/// Gives the widgets with these test ids a fixed spoken name. What such a widget shows (the text typed into a field) is its value.
pub fn set_names(ctx: &Context, names: &'static [(&'static str, &'static str)]) {
    ctx.data_mut(|d| d.insert_temp(Id::NULL, Names(names)));
}

/// The fixed names, read before a node is touched (a node is written under the context's lock).
fn names(ctx: &Context) -> Names {
    ctx.data(|d| d.get_temp(Id::NULL)).unwrap_or_default()
}

/// Names a node: a widget with a fixed name keeps it and `shown` is its value, any other is called what it shows.
fn label_node(node: &mut Node, names: Names, shown: Option<String>) {
    let fixed = node
        .author_id()
        .and_then(|id| names.0.iter().find(|(known, _)| *known == id));
    match (fixed, shown) {
        (Some((_, name)), shown) => {
            if let Some(shown) = shown {
                node.set_value(shown);
            }
            node.set_label(*name);
        }
        (None, Some(shown)) => node.set_label(shown),
        (None, None) => {}
    }
}

/// Tells a screen reader what kind of widget this is.
pub fn role(ctx: &Context, response: &Response, role: Role) {
    ctx.accesskit_node_builder(response.id, |node| node.set_role(role));
}

/// [`role`] and a spoken name, for a widget without a test id (the control channel does not see it).
pub fn speak(ctx: &Context, response: &Response, role: Role, name: &str) {
    ctx.accesskit_node_builder(response.id, |node| {
        node.set_role(role);
        node.set_label(name.to_owned());
    });
}

/// Whether a row or tab is the chosen one (`aria-selected`).
pub fn chosen(ctx: &Context, response: &Response, on: bool) {
    ctx.accesskit_node_builder(response.id, |node| node.set_selected(on));
}

/// Whether a box or a toggle is on (`aria-checked`, `aria-pressed`).
pub fn toggled(ctx: &Context, response: &Response, on: bool) {
    let state = if on { Toggled::True } else { Toggled::False };
    ctx.accesskit_node_builder(response.id, |node| node.set_toggled(state));
}

/// The button that has the keyboard, noted by [`takes_enter`].
#[derive(Clone, Copy)]
struct FocusedButton(Id);

/// Notes a button that has the keyboard: Enter presses it, and a dialog around it does not take the key for its main button.
pub fn takes_enter(ctx: &Context, response: &Response) {
    if response.has_focus() {
        ctx.data_mut(|d| d.insert_temp(Id::NULL, FocusedButton(response.id)));
    }
}

/// Whether a button has the keyboard (the note counts only while that button still has it).
pub fn button_has_keyboard(ctx: &Context) -> bool {
    let noted = ctx.data(|d| d.get_temp::<FocusedButton>(Id::NULL));
    noted.is_some_and(|button| ctx.memory(|m| m.focused()) == Some(button.0))
}

/// An open dialog, the widget that had the keyboard before it opened, and the pass it was drawn in last.
#[derive(Clone, Copy)]
struct OpenDialog {
    id: Id,
    before: Option<Id>,
    pass: u64,
}

/// The open dialogs, the oldest first.
#[derive(Clone, Default)]
struct OpenDialogs(Vec<OpenDialog>);

/// Notes that the dialog `id` is drawn in this pass; a new one remembers who has the keyboard (`previouslyFocused` of `dialog.tsx`).
pub(crate) fn dialog_drawn(ctx: &Context, id: Id) {
    let pass = ctx.cumulative_pass_nr();
    let focused = ctx.memory(|m| m.focused());
    ctx.data_mut(|d| {
        let open = d.get_temp_mut_or_default::<OpenDialogs>(Id::NULL);
        match open.0.iter_mut().find(|dialog| dialog.id == id) {
            Some(dialog) => dialog.pass = pass,
            None => {
                open.0.push(OpenDialog {
                    id,
                    before: focused,
                    pass,
                });
                // The dialog's fields are drawn after this, some only when what they need was read.
                d.insert_temp(
                    Id::NULL,
                    FirstField {
                        opened: pass,
                        field: None,
                        before: focused,
                    },
                );
            }
        }
    });
}

/// A dialog that opened in the pass `opened` looks for its first field until the person does something; `before` had the keyboard when it opened.
#[derive(Clone, Copy, Default)]
struct FirstField {
    opened: u64,
    field: Option<Id>,
    before: Option<Id>,
}

/// A box of several lines counts only in the pass its dialog opens in: one that waits for its text comes too late (`edit-repo-file-dialog`).
pub(crate) fn area_drawn(ctx: &Context, area: &Response) {
    let opening = ctx
        .data(|d| d.get_temp::<FirstField>(Id::NULL))
        .is_some_and(|first| ctx.cumulative_pass_nr() == first.opened);
    if opening {
        field_drawn(ctx, area);
    }
}

/// Every text field and select says that it is drawn: the first one of a dialog that opens gets the keyboard (`focusFirstField`).
pub(crate) fn field_drawn(ctx: &Context, field: &Response) {
    // What lies in the window itself is behind the dialog.
    if !field.enabled() || field.layer_id.order == egui::Order::Background {
        return;
    }
    ctx.data_mut(|d| {
        if let Some(mut first) = d.get_temp::<FirstField>(Id::NULL) {
            if first.field.is_none() {
                first.field = Some(field.id);
                d.insert_temp(Id::NULL, first);
            }
        }
    });
}

/// The dialog that opens gives the keyboard to none of its fields.
pub fn no_first_field(ctx: &Context) {
    ctx.data_mut(|d| d.remove_temp::<FirstField>(Id::NULL));
}

/// At the end of a pass: the first field of a dialog that opened gets the keyboard, unless the dialog gave it to something itself.
fn focus_first_field(ctx: &Context) {
    let Some(first) = ctx.data(|d| d.get_temp::<FirstField>(Id::NULL)) else {
        return;
    };
    let focused = ctx.memory(|m| m.focused());
    let taken = focused.is_some() && focused != first.before;
    if let (Some(field), false) = (first.field, taken) {
        ctx.memory_mut(|m| m.request_focus(field));
    }
    // The key or press that opened the dialog is in its first pass.
    let acted = ctx.cumulative_pass_nr() > first.opened
        && ctx.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key { pressed: true, .. } | egui::Event::PointerButton { pressed: true, .. }
                )
            })
        });
    let closed = ctx.data_mut(|d| d.get_temp_mut_or_default::<OpenDialogs>(Id::NULL).0.is_empty());
    if taken || acted || closed || first.field.is_some() {
        ctx.data_mut(|d| d.remove_temp::<FirstField>(Id::NULL));
    }
}

/// At the end of a pass: a dialog that was not drawn any more is closed, and the keyboard goes back to where it was before it.
fn give_focus_back(ctx: &Context) {
    let pass = ctx.cumulative_pass_nr();
    // 1. The closed ones leave the list. When two closed at once, the older one's widget is the one that is still there.
    let back = ctx.data_mut(|d| {
        let open = d.get_temp_mut_or_default::<OpenDialogs>(Id::NULL);
        let closed = open.0.iter().find(|dialog| dialog.pass != pass).copied();
        open.0.retain(|dialog| dialog.pass == pass);
        // 2. A dialog that opened in its place keeps the keyboard, and gives it back later to the same widget.
        match (closed, open.0.last_mut()) {
            (Some(closed), Some(new)) if new.before.is_none() => {
                new.before = closed.before;
                None
            }
            (closed, _) => closed.and_then(|dialog| dialog.before),
        }
    });
    if let Some(id) = back {
        ctx.memory_mut(|m| m.request_focus(id));
    }
}

/// Whether the keyboard was moved by a key (`:focus-visible`): a press of the pointer hides where it is, Tab or an arrow shows it.
#[derive(Clone, Copy, Default)]
struct ByKey(bool);

/// The widget that has the keyboard and shows it in its own way.
#[derive(Clone, Copy)]
struct OwnRing(Id);

/// Whether the widget that has the keyboard should show it.
pub fn focus_visible(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<ByKey>(Id::NULL)).unwrap_or_default().0
}

/// Notes that this widget draws where the keyboard is by itself (a field's border and ring, a divider's line).
pub fn draws_own_ring(ctx: &Context, response: &Response) {
    if response.has_focus() {
        ctx.data_mut(|d| d.insert_temp(Id::NULL, OwnRing(response.id)));
    }
}

/// Shows on every screen which widget has the keyboard (`:focus-visible { outline: 3px solid var(--c-focus) }`).
pub fn install_focus_ring(ctx: &Context) {
    // 1. What moved the keyboard last: a key or the pointer.
    ctx.on_begin_pass(
        "focus-by-key",
        std::sync::Arc::new(|ctx: &Context| {
            let moved = ctx.input(|i| {
                i.events.iter().rev().find_map(|event| match event {
                    egui::Event::PointerButton { pressed: true, .. } => Some(false),
                    egui::Event::Key {
                        key, pressed: true, ..
                    } => is_moving_key(*key).then_some(true),
                    _ => None,
                })
            });
            if let Some(by_key) = moved {
                ctx.data_mut(|d| d.insert_temp(Id::NULL, ByKey(by_key)));
            }
        }),
    );
    // 1b. A closed dialog gives the keyboard back, before the ring is drawn.
    ctx.on_end_pass("focus-back", std::sync::Arc::new(give_focus_back));
    ctx.on_end_pass("focus-first-field", std::sync::Arc::new(focus_first_field));
    // 2. Once everything is drawn, the ring goes round the widget that has the keyboard, cut where the widget itself is cut.
    ctx.on_end_pass(
        "focus-ring",
        std::sync::Arc::new(|ctx: &Context| {
            let Some(id) = ctx.memory(|m| m.focused()) else {
                return;
            };
            let own = ctx.data(|d| d.get_temp::<OwnRing>(Id::NULL));
            let is_text = egui::TextEdit::load_state(ctx, id).is_some();
            if !focus_visible(ctx) || is_text || own.is_some_and(|own| own.0 == id) {
                return;
            }
            let Some(widget) = ctx.read_response(id) else {
                return;
            };
            let width = crate::widgets::native::FOCUS_RING_WIDTH;
            let radius = crate::theme::design::RADIUS_CONTROL + width as u8;
            let ring = crate::theme::design::Design::of(ctx.style().visuals.dark_mode).focus;
            ctx.layer_painter(widget.layer_id)
                .with_clip_rect(widget.interact_rect.expand(width))
                .rect_stroke(
                    widget.rect,
                    egui::CornerRadius::same(radius),
                    egui::Stroke::new(width, ring),
                    egui::StrokeKind::Outside,
                );
        }),
    );
}

/// The keys that move the keyboard from widget to widget or inside a list.
fn is_moving_key(key: egui::Key) -> bool {
    use egui::Key;
    matches!(
        key,
        Key::Tab | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::Home | Key::End
    )
}

/// The tab that gets the keyboard once it is the chosen one (`strip` and its index).
#[derive(Clone, Copy)]
struct NextTab(Id, usize);

/// The arrow keys of a strip of tabs (`TabControl`): with the keyboard on the chosen tab, Right and Left choose the next one round, and the
/// keyboard goes along. `chosen` is the chosen tab, `strip` names the strip. Returns the tab to choose.
pub fn tab_keys(ctx: &Context, strip: Id, chosen: &Response, index: usize, count: usize) -> Option<usize> {
    // 1. The tab chosen by the last key takes the keyboard now: before it was the chosen one it took none.
    let next = ctx.data(|d| d.get_temp::<NextTab>(Id::NULL));
    if next.is_some_and(|next| next.0 == strip && next.1 == index) {
        ctx.data_mut(|d| d.remove::<NextTab>(Id::NULL));
        // Unless the keyboard was moved elsewhere meanwhile.
        if ctx.memory(|m| m.focused()).is_none() {
            chosen.request_focus();
        }
    }
    if !chosen.has_focus() || count == 0 {
        return None;
    }
    // 2. The strip keeps the arrows that go along it, else they would move the keyboard to a neighbour.
    ctx.memory_mut(|m| {
        m.set_focus_lock_filter(
            chosen.id,
            egui::EventFilter {
                horizontal_arrows: true,
                ..Default::default()
            },
        );
    });
    // 3. One step, round at the ends.
    let pressed = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
    let next = if pressed(egui::Key::ArrowRight) {
        (index + 1) % count
    } else if pressed(egui::Key::ArrowLeft) {
        (index + count - 1) % count
    } else {
        return None;
    };
    chosen.surrender_focus();
    ctx.data_mut(|d| d.insert_temp(Id::NULL, NextTab(strip, next)));
    ctx.request_repaint();
    Some(next)
}

/// Leaves a surface out of what is read: it takes the pointer only for what lies on it, and the original gives it no role.
pub fn silent(ctx: &Context, response: &Response) {
    ctx.accesskit_node_builder(response.id, |node| node.set_hidden());
}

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
    let names = names(ctx);
    ctx.accesskit_node_builder(response.id, |node| {
        node.set_author_id(test_id.to_owned());
        // What takes a click is a button unless its widget says otherwise.
        if node.role() == Role::Unknown && node.supports_action(Action::Click) {
            node.set_role(Role::Button);
        }
        if !enabled {
            node.set_disabled();
        }
        let shown = node.label().map(str::to_owned);
        label_node(node, names, shown);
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
    let names = names(ctx);
    ctx.accesskit_node_builder(response.id, |node| {
        label_node(node, names, Some(label.to_owned()));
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

/// What a screen reader is told about one widget that can be pressed or typed in.
#[derive(Clone, Debug, PartialEq)]
pub struct SpokenNode {
    pub test_id: Option<String>,
    pub role: String,
    pub name: Option<String>,
    pub rect: [f64; 4],
    pub focusable: bool,
}

/// The list [`watch_spoken`] fills.
#[derive(Clone, Default)]
struct Spoken(Vec<SpokenNode>);

/// Keeps, from the next frame on, the list of every widget that takes a click (a test asks for it; nothing else does).
pub fn watch_spoken(ctx: &Context) {
    ctx.enable_accesskit();
    // The tree is handed to the system and dropped at the end of the frame, so it is read just before.
    ctx.on_end_pass(
        "a11y-spoken",
        std::sync::Arc::new(|ctx: &Context| {
            let spoken = ctx.viewport(|v| {
                let nodes = v.this_pass.accesskit_state.iter().flat_map(|s| s.nodes.values());
                nodes
                    .filter(|n| n.supports_action(Action::Click) && !n.is_disabled() && !n.is_hidden())
                    .map(|n| SpokenNode {
                        test_id: n.author_id().map(str::to_owned),
                        role: format!("{:?}", n.role()),
                        name: n.label().filter(|l| !l.trim().is_empty()).map(str::to_owned),
                        rect: n.bounds().map_or([0.0; 4], |b| [b.x0, b.y0, b.x1, b.y1]),
                        focusable: n.supports_action(Action::Focus),
                    })
                    .collect::<Vec<_>>()
            });
            ctx.data_mut(|d| d.insert_temp(Id::NULL, Spoken(spoken)));
        }),
    );
}

/// The list of the last whole frame; empty before [`watch_spoken`] saw one.
pub fn spoken(ctx: &Context) -> Vec<SpokenNode> {
    ctx.data(|d| d.get_temp::<Spoken>(Id::NULL)).unwrap_or_default().0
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
