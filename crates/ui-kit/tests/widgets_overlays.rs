//! Behaviour tests for dialog, list box, popover, tooltip, segmented control and tab control,
//! ported from `$SRC` packages/ui-dom/test/{dialog,list-box,popover,tooltip,segmented-control,tab-control}.test.tsx.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use egui_kittest::kittest::{Node, Queryable};
use egui_kittest::Harness;
use gx_ui_kit::widgets::dialog::*;
use gx_ui_kit::widgets::list_box::*;
use gx_ui_kit::widgets::popover::*;
use gx_ui_kit::widgets::segmented::*;
use gx_ui_kit::widgets::tabs::*;
use gx_ui_kit::widgets::tooltip::*;
use std::collections::BTreeSet;

fn by_id<'a>(h: &'a Harness<'_, impl Sized>, id: &'a str) -> Node<'a> {
    h.get_by(move |n| n.author_id() == Some(id))
}

/// True when the node is exposed as selected/checked (egui reports it as `toggled`).
fn is_on(node: &Node<'_>) -> bool {
    node.toggled() == Some(egui::accesskit::Toggled::True)
}

fn dialog_spec<'a>(id: &'a str, title: &'a str) -> DialogSpec<'a> {
    DialogSpec {
        id,
        title,
        ok_label: "OK",
        cancel_label: "Cancel",
        ok_disabled: false,
        busy: false,
        error: None,
        danger: false,
        hide_cancel: false,
    }
}

// ---- dialog -------------------------------------------------------------------------------

#[test]
fn dialog_closes_on_escape() {
    let mut stack = ModalStack::default();
    stack.open("a");
    let mut harness = Harness::new_state(
        |ctx, s: &mut (ModalStack, u32)| {
            let out = show_dialog(ctx, &mut s.0, &dialog_spec("a", "Alpha"), |ui| {
                ui.label("body");
            });
            s.1 += u32::from(out.closed);
        },
        (stack, 0),
    );
    harness.run();
    harness.press_key(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().1, 1);
    assert!(harness.state().0.is_empty());
}

#[test]
fn escape_closes_only_the_topmost_of_two_stacked_dialogs() {
    let mut stack = ModalStack::default();
    stack.open("a");
    stack.open("b");
    let mut harness = Harness::new_state(
        |ctx, s: &mut ModalStack| {
            for (id, title) in [("a", "Alpha"), ("b", "Beta")] {
                // draw "a" first, then "b" on top, as long as each is open
                if s.contains(id) {
                    let _ = show_dialog(ctx, s, &dialog_spec(id, title), |_| {});
                }
            }
        },
        stack,
    );
    harness.run();
    harness.press_key(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().len(), 1);
    assert_eq!(harness.state().top(), Some("a"));
}

#[test]
fn enter_submits_when_ok_enabled_and_not_when_disabled_or_busy() {
    for (disabled, busy, expected) in [(false, false, 1u32), (true, false, 0), (false, true, 0)] {
        let mut stack = ModalStack::default();
        stack.open("a");
        let mut harness = Harness::new_state(
            move |ctx, s: &mut (ModalStack, u32)| {
                let spec = DialogSpec {
                    ok_disabled: disabled,
                    busy,
                    ..dialog_spec("a", "Alpha")
                };
                s.1 += u32::from(show_dialog(ctx, &mut s.0, &spec, |_| {}).submitted);
            },
            (stack, 0),
        );
        harness.run();
        harness.press_key(egui::Key::Enter);
        harness.run();
        assert_eq!(harness.state().1, expected, "disabled={disabled} busy={busy}");
    }
}

#[test]
fn ok_is_disabled_until_valid_and_inline_error_is_shown() {
    let mut stack = ModalStack::default();
    stack.open("a");
    let mut harness = Harness::new_state(
        |ctx, s: &mut (ModalStack, u32)| {
            let spec = DialogSpec {
                ok_disabled: true,
                error: Some("Name is required"),
                ..dialog_spec("a", "Alpha")
            };
            s.1 += u32::from(show_dialog(ctx, &mut s.0, &spec, |_| {}).submitted);
        },
        (stack, 0),
    );
    harness.run();
    by_id(&harness, "dialog-ok").click();
    harness.run();
    assert_eq!(harness.state().1, 0);
    assert_eq!(
        by_id(&harness, "dialog-error").label().as_deref(),
        Some("Name is required")
    );
}

#[test]
fn cancel_button_closes_and_hide_cancel_removes_it() {
    let mut stack = ModalStack::default();
    stack.open("a");
    let mut harness = Harness::new_state(
        |ctx, s: &mut ModalStack| {
            let _ = show_dialog(ctx, s, &dialog_spec("a", "Alpha"), |_| {});
        },
        stack,
    );
    harness.run();
    by_id(&harness, "dialog-cancel").click();
    harness.run();
    assert!(harness.state().is_empty());
    let mut stack = ModalStack::default();
    stack.open("a");
    let mut harness = Harness::new_state(
        |ctx, s: &mut ModalStack| {
            let _ = show_dialog(
                ctx,
                s,
                &DialogSpec {
                    hide_cancel: true,
                    ..dialog_spec("a", "Alpha")
                },
                |_| {},
            );
        },
        stack,
    );
    harness.run();
    assert!(harness
        .query_by(|n| n.author_id() == Some("dialog-cancel"))
        .is_none());
}

#[test]
fn modal_stack_orders_and_reopen_moves_to_top() {
    let mut s = ModalStack::default();
    assert!(s.is_empty() && s.top().is_none() && s.escape().is_none());
    s.open("a");
    s.open("b");
    s.open("a");
    assert_eq!((s.len(), s.top()), (2, Some("a")));
    assert_eq!(s.escape().as_deref(), Some("a"));
    assert_eq!(s.top(), Some("b"));
    s.close("zzz");
    assert_eq!(s.len(), 1);
}

// ---- list box -----------------------------------------------------------------------------

fn items() -> Vec<ListItem> {
    vec![
        ListItem {
            id: "a".into(),
            text: "Alpha".into(),
            disabled: false,
        },
        ListItem {
            id: "b".into(),
            text: "Beta".into(),
            disabled: true,
        },
        ListItem {
            id: "c".into(),
            text: "Gamma".into(),
            disabled: false,
        },
    ]
}

fn set(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn list_selects_on_click_and_ignores_disabled() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut BTreeSet<String>| {
            if let Some(next) = list_box(ui, &items(), s, false, None, Some("list")).selected {
                *s = next.into_iter().collect();
            }
        },
        BTreeSet::new(),
    );
    harness.run();
    by_id(&harness, "list-c").click();
    harness.run();
    assert_eq!(harness.state(), &set(&["c"]));
    by_id(&harness, "list-b").click();
    harness.run();
    assert_eq!(harness.state(), &set(&["c"]), "disabled item ignored");
}

#[test]
fn ctrl_click_toggles_only_in_multi_select() {
    let it = items();
    let sel = set(&["a"]);
    assert_eq!(
        click_selection(&sel, &it[2], true, true),
        Some(vec!["a".into(), "c".into()])
    );
    assert_eq!(
        click_selection(&set(&["a", "c"]), &it[2], true, true),
        Some(vec!["a".into()])
    );
    assert_eq!(click_selection(&sel, &it[2], false, true), Some(vec!["c".into()]));
    assert_eq!(click_selection(&sel, &it[2], true, false), Some(vec!["c".into()]));
    assert_eq!(click_selection(&sel, &it[1], true, true), None);
}

#[test]
fn arrow_keys_move_active_row_and_clamp() {
    let it = items();
    assert_eq!(step_selection(&it, &set(&[]), 1).as_deref(), Some("a"));
    assert_eq!(step_selection(&it, &set(&["a"]), 1).as_deref(), Some("b"));
    assert_eq!(step_selection(&it, &set(&["c"]), 1).as_deref(), Some("c"));
    assert_eq!(step_selection(&it, &set(&["a"]), -1).as_deref(), Some("a"));
    assert_eq!(step_selection(&[], &set(&[]), 1), None);
}

#[test]
fn arrow_down_in_widget_moves_selection() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut BTreeSet<String>| {
            if let Some(next) = list_box(ui, &items(), s, false, None, Some("list")).selected {
                *s = next.into_iter().collect();
            }
        },
        set(&["a"]),
    );
    harness.run();
    by_id(&harness, "list-a").focus();
    harness.run();
    harness.press_key(egui::Key::ArrowDown);
    harness.run();
    assert_eq!(harness.state(), &set(&["b"]));
}

#[test]
fn double_click_activates_item() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut Option<String>| {
            if let Some(id) = list_box(ui, &items(), &BTreeSet::new(), false, None, Some("list")).activated {
                *s = Some(id);
            }
        },
        None,
    );
    harness.run();
    // two press/release pairs on the row centre inside one frame = a double click
    let bounds = by_id(&harness, "list-c").raw_bounds().expect("row has bounds");
    let pos = egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    harness.input_mut().events.push(egui::Event::PointerMoved(pos));
    for _ in 0..2 {
        for pressed in [true, false] {
            harness.input_mut().events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
    }
    harness.run();
    assert_eq!(harness.state().as_deref(), Some("c"));
}

#[test]
fn empty_message_only_when_no_items() {
    let mut harness = Harness::new_ui(|ui| {
        list_box(
            ui,
            &[],
            &BTreeSet::new(),
            false,
            Some("Nothing here"),
            Some("list"),
        );
    });
    harness.run();
    harness.get_by_label("Nothing here");
    let mut harness = Harness::new_ui(|ui| {
        list_box(
            ui,
            &items(),
            &BTreeSet::new(),
            false,
            Some("Nothing here"),
            Some("list"),
        );
    });
    harness.run();
    assert!(harness.query_by_label("Nothing here").is_none());
}

#[test]
fn selected_row_is_marked_for_assistive_tech() {
    let mut harness = Harness::new_ui(|ui| {
        list_box(ui, &items(), &set(&["a"]), false, None, Some("list"));
    });
    harness.run();
    assert!(is_on(&by_id(&harness, "list-a")));
    assert!(!is_on(&by_id(&harness, "list-c")));
}

// ---- popover ------------------------------------------------------------------------------

const VIEWPORT: Size2 = Size2 {
    width: 1000.0,
    height: 800.0,
};

#[test]
fn popover_sits_under_the_anchor_left_aligned() {
    let p = place_popover(
        AnchorEdge {
            left: 100.0,
            bottom: 50.0,
        },
        Size2 {
            width: 200.0,
            height: 100.0,
        },
        VIEWPORT,
    );
    assert_eq!(
        p,
        Pos2 {
            left: 100.0,
            top: 54.0
        }
    );
}

#[test]
fn popover_slides_back_inside_right_edge() {
    let p = place_popover(
        AnchorEdge {
            left: 950.0,
            bottom: 50.0,
        },
        Size2 {
            width: 200.0,
            height: 100.0,
        },
        VIEWPORT,
    );
    assert_eq!(p.left, 792.0);
}

#[test]
fn popover_flips_above_without_room_below() {
    let p = place_popover(
        AnchorEdge {
            left: 100.0,
            bottom: 780.0,
        },
        Size2 {
            width: 200.0,
            height: 300.0,
        },
        VIEWPORT,
    );
    assert!(p.top < 780.0);
}

#[test]
fn popover_never_leaves_the_left_or_top_margin() {
    let p = place_popover(
        AnchorEdge {
            left: -50.0,
            bottom: 5.0,
        },
        Size2 {
            width: 2000.0,
            height: 2000.0,
        },
        VIEWPORT,
    );
    assert!(p.left >= 8.0 && p.top >= 8.0);
}

#[test]
fn popover_renders_content_and_closes_on_escape() {
    let mut harness = Harness::new_state(
        |ctx, s: &mut u32| {
            let anchor = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(50.0, 20.0));
            let out = show_popover(ctx, "p", Some(anchor), "Pick one", |ui| {
                ui.label("content");
            });
            *s += u32::from(out.close);
        },
        0u32,
    );
    harness.run();
    harness.get_by_label("content");
    harness.press_key(egui::Key::Escape);
    harness.run();
    assert!(*harness.state() >= 1);
}

#[test]
fn popover_closes_on_outside_click_but_not_inside_or_on_anchor() {
    for (x, y, expect_close) in [(500.0, 500.0, true), (30.0, 20.0, false)] {
        let mut harness = Harness::new_state(
            |ctx, s: &mut u32| {
                let anchor = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(50.0, 20.0));
                *s += u32::from(
                    show_popover(ctx, "p", Some(anchor), "Pick", |ui| drop(ui.label("content"))).close,
                );
            },
            0u32,
        );
        harness.run();
        harness
            .input_mut()
            .events
            .push(egui::Event::PointerMoved(egui::pos2(x, y)));
        harness.input_mut().events.push(egui::Event::PointerButton {
            pos: egui::pos2(x, y),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        });
        harness.run();
        assert_eq!(*harness.state() > 0, expect_close, "click at {x},{y}");
    }
}

#[test]
fn popover_without_anchor_renders_nothing_and_keeps_escape_for_dialogs() {
    let mut harness = Harness::new_state(
        |ctx, s: &mut (u32, bool)| {
            let out = show_popover(ctx, "p", None, "Pick", |ui| drop(ui.label("content")));
            s.0 += u32::from(out.close);
            // Escape must still be available to whoever is below (a dialog)
            s.1 |= ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        },
        (0, false),
    );
    harness.run();
    harness.press_key(egui::Key::Escape);
    harness.run();
    assert!(harness.query_by_label("content").is_none());
    assert_eq!(*harness.state(), (0, true));
}

// ---- tooltip ------------------------------------------------------------------------------

const TV: Size2 = Size2 {
    width: 800.0,
    height: 600.0,
};
const TS: Size2 = Size2 {
    width: 100.0,
    height: 30.0,
};

#[test]
fn tooltip_sits_below_left_when_room() {
    assert_eq!(
        place_tooltip(
            AnchorBox {
                left: 200.0,
                top: 40.0,
                bottom: 60.0
            },
            TS,
            TV
        ),
        Pos2 {
            left: 194.0,
            top: 66.0
        }
    );
}

#[test]
fn tooltip_stays_inside_left_and_right_edges() {
    assert_eq!(
        place_tooltip(
            AnchorBox {
                left: 2.0,
                top: 10.0,
                bottom: 20.0
            },
            TS,
            TV
        )
        .left,
        8.0
    );
    assert!(
        place_tooltip(
            AnchorBox {
                left: 790.0,
                top: 10.0,
                bottom: 20.0
            },
            TV,
            TV
        )
        .left
            >= 8.0
    );
}

#[test]
fn tooltip_flips_above_without_room_underneath() {
    assert!(
        place_tooltip(
            AnchorBox {
                left: 200.0,
                top: 580.0,
                bottom: 585.0
            },
            TS,
            TV
        )
        .top < 585.0
    );
}

#[test]
fn tooltip_shows_only_after_the_hover_delay() {
    let mut t = TooltipState::default();
    t.hover(Some("save"), 1_000);
    assert_eq!(t.visible(1_000 + SHOW_DELAY_MS - 1), None);
    assert_eq!(t.visible(1_000 + SHOW_DELAY_MS), Some("save"));
}

#[test]
fn tooltip_restarts_delay_on_new_target_and_hides_on_dismiss() {
    let mut t = TooltipState::default();
    t.hover(Some("a"), 0);
    t.hover(Some("a"), 400); // same target: delay is not restarted
    assert_eq!(t.visible(500), Some("a"));
    t.hover(Some("b"), 600);
    assert_eq!(t.visible(700), None);
    t.hover(Some("b"), 1_200);
    assert_eq!(t.visible(1_200), Some("b"));
    t.dismiss(); // pointer-down, key, scroll or blur
    assert_eq!(t.visible(9_999), None);
}

#[test]
fn tooltip_hides_when_pointer_leaves() {
    let mut t = TooltipState::default();
    t.hover(Some("a"), 0);
    t.hover(None, 100);
    assert_eq!(t.visible(10_000), None);
}

// ---- segmented control --------------------------------------------------------------------

#[test]
fn segmented_is_a_labelled_group_and_marks_only_the_current_value() {
    let mut harness = Harness::new_ui(|ui| {
        segmented_control(
            ui,
            &[("a", "&Alpha"), ("b", "Beta")],
            "b",
            "View mode",
            Some("view"),
        );
    });
    harness.run();
    harness.get_by_label("View mode");
    harness.get_by_label("Alpha");
    assert!(is_on(&by_id(&harness, "view-b")));
    assert!(!is_on(&by_id(&harness, "view-a")));
}

#[test]
fn segmented_reports_clicked_option_id() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut String| {
            if let Some(v) = segmented_control(ui, &[("a", "Alpha"), ("b", "Beta")], s, "View", Some("view"))
            {
                *s = v;
            }
        },
        "a".to_owned(),
    );
    harness.run();
    by_id(&harness, "view-b").click();
    harness.run();
    assert_eq!(harness.state(), "b");
}

#[test]
fn segment_test_ids_derive_from_the_group() {
    assert_eq!(segment_test_id(Some("grp"), "opt").as_deref(), Some("grp-opt"));
    assert_eq!(segment_test_id(None, "opt"), None);
}

#[test]
fn segmented_without_group_id_has_no_derived_ids() {
    let mut harness = Harness::new_ui(|ui| {
        segmented_control(ui, &[("a", "Alpha")], "a", "View", None);
    });
    harness.run();
    assert!(harness
        .query_by(|n| n.author_id().is_some_and(|i| i.ends_with("-a")))
        .is_none());
}

// ---- tab control --------------------------------------------------------------------------

fn tabs() -> Vec<TabSpec> {
    vec![
        TabSpec {
            id: "one".into(),
            title: "&One".into(),
            hidden: false,
        },
        TabSpec {
            id: "two".into(),
            title: "Two".into(),
            hidden: true,
        },
        TabSpec {
            id: "three".into(),
            title: "Three".into(),
            hidden: false,
        },
    ]
}

#[test]
fn hidden_tab_is_not_rendered() {
    let mut harness = Harness::new_ui(|ui| {
        tab_strip(ui, &tabs(), "one", Some("tabs"));
    });
    harness.run();
    harness.get_by_label("One");
    assert!(harness.query_by_label("Two").is_none());
}

#[test]
fn clicking_a_tab_selects_it() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut String| {
            if let Some(v) = tab_strip(ui, &tabs(), s, Some("tabs")) {
                *s = v;
            }
        },
        "one".to_owned(),
    );
    harness.run();
    by_id(&harness, "tab-three").click();
    harness.run();
    assert_eq!(harness.state(), "three");
}

#[test]
fn arrows_skip_hidden_tabs_and_wrap() {
    let t = tabs();
    assert_eq!(step_tab(&t, "one", 1).as_deref(), Some("three"));
    assert_eq!(step_tab(&t, "three", 1).as_deref(), Some("one"));
    assert_eq!(step_tab(&t, "one", -1).as_deref(), Some("three"));
    assert_eq!(step_tab(&[], "one", 1), None);
}

#[test]
fn arrow_key_in_widget_moves_to_next_visible_tab() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut String| {
            if let Some(v) = tab_strip(ui, &tabs(), s, Some("tabs")) {
                *s = v;
            }
        },
        "one".to_owned(),
    );
    harness.run();
    by_id(&harness, "tab-one").focus();
    harness.run();
    harness.press_key(egui::Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state(), "three");
}

#[test]
fn only_selected_tab_is_marked_selected() {
    let mut harness = Harness::new_ui(|ui| {
        tab_strip(ui, &tabs(), "three", Some("tabs"));
    });
    harness.run();
    assert!(is_on(&by_id(&harness, "tab-three")));
    assert!(!is_on(&by_id(&harness, "tab-one")));
}

#[test]
fn visible_tabs_filters_hidden() {
    let t = tabs();
    let ids: Vec<_> = visible_tabs(&t).iter().map(|x| x.id.as_str()).collect();
    assert_eq!(ids, ["one", "three"]);
}
