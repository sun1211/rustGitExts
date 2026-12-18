//! Behaviour tests for P4-02 controls, ported from `$SRC` packages/ui-dom/test/controls.test.tsx.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use gx_ui_kit::widgets::a11y::strip_mnemonic;
use gx_ui_kit::widgets::controls::*;

fn by_id<'a>(h: &'a Harness<'_, impl Sized>, id: &'a str) -> egui_kittest::kittest::Node<'a> {
    h.get_by(move |n| n.author_id() == Some(id))
}

#[test]
fn strip_mnemonic_removes_marker_keeps_literal_ampersand() {
    assert_eq!(strip_mnemonic("&Commit..."), "Commit...");
    assert_eq!(strip_mnemonic("Fish && Chips"), "Fish & Chips");
    assert_eq!(strip_mnemonic("No marker"), "No marker");
    assert_eq!(strip_mnemonic("&&&A"), "&A");
    assert_eq!(strip_mnemonic(""), "");
}

#[test]
fn button_calls_on_click_and_not_when_disabled() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut (u32, u32)| {
            if button(
                ui,
                &ButtonSpec {
                    label: Some("&Go"),
                    test_id: Some("go"),
                    ..Default::default()
                },
            ) {
                s.0 += 1;
            }
            if button(
                ui,
                &ButtonSpec {
                    label: Some("Off"),
                    disabled: true,
                    test_id: Some("off"),
                    ..Default::default()
                },
            ) {
                s.1 += 1;
            }
        },
        (0, 0),
    );
    harness.run();
    // the mnemonic is stripped from the visible/accessible label
    harness.get_by_label("Go").click();
    by_id(&harness, "off").click();
    harness.run();
    assert_eq!(*harness.state(), (1, 0));
}

#[test]
fn loading_button_is_disabled_and_keeps_label() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut u32| {
            if button(
                ui,
                &ButtonSpec {
                    label: Some("Save"),
                    loading: true,
                    test_id: Some("save"),
                    ..Default::default()
                },
            ) {
                *s += 1;
            }
        },
        0u32,
    );
    harness.run();
    by_id(&harness, "save").click();
    harness.run();
    assert_eq!(*harness.state(), 0);
    assert!(harness.get_by_label_contains("Save").is_disabled());
}

#[test]
fn icon_only_button_is_named_by_its_title() {
    let mut harness = Harness::new_ui(|ui| {
        button(
            ui,
            &ButtonSpec {
                icon: Some("x"),
                title: Some("Close panel"),
                ..Default::default()
            },
        );
    });
    harness.run();
    harness.get_by_label("Close panel");
    assert!(is_icon_only(&ButtonSpec {
        icon: Some("x"),
        ..Default::default()
    }));
    assert!(!is_icon_only(&ButtonSpec {
        icon: Some("x"),
        label: Some("a"),
        ..Default::default()
    }));
}

#[test]
fn button_disabled_rules() {
    assert!(!is_button_disabled(&ButtonSpec::default()));
    assert!(is_button_disabled(&ButtonSpec {
        disabled: true,
        ..Default::default()
    }));
    assert!(is_button_disabled(&ButtonSpec {
        loading: true,
        ..Default::default()
    }));
}

#[test]
fn link_calls_on_click() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut u32| *s += u32::from(link(ui, "Docs", Some("docs"))),
        0u32,
    );
    harness.run();
    by_id(&harness, "docs").click();
    harness.run();
    assert_eq!(*harness.state(), 1);
}

#[test]
fn check_box_reports_next_state_and_blocks_when_disabled() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut (bool, bool)| {
            if let Some(v) = check_box(ui, "&Enable", s.0, true, Some("on")) {
                s.0 = v;
            }
            if let Some(v) = check_box(ui, "Locked", s.1, false, Some("locked")) {
                s.1 = v;
            }
        },
        (false, false),
    );
    harness.run();
    by_id(&harness, "on").click();
    by_id(&harness, "locked").click();
    harness.run();
    assert_eq!(*harness.state(), (true, false));
    by_id(&harness, "on").click();
    harness.run();
    assert!(!harness.state().0);
}

#[test]
fn radio_group_reports_chosen_value_and_skips_disabled() {
    let mut harness = Harness::new_ui_state(
        |ui, cur: &mut String| {
            let options = [
                RadioOption {
                    value: "a",
                    label: "A",
                    disabled: false,
                },
                RadioOption {
                    value: "b",
                    label: "B",
                    disabled: false,
                },
                RadioOption {
                    value: "c",
                    label: "C",
                    disabled: true,
                },
            ];
            if let Some(v) = radio_group(ui, "Mode", &options, cur, Some("mode")) {
                *cur = v;
            }
        },
        "a".to_owned(),
    );
    harness.run();
    by_id(&harness, "mode-c").click();
    harness.run();
    assert_eq!(harness.state(), "a");
    by_id(&harness, "mode-b").click();
    harness.run();
    assert_eq!(harness.state(), "b");
    harness.get_by_label("Mode");
}

#[test]
fn text_box_reports_value_while_typing() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut String| {
            if let (Some(v), _) = text_box(ui, s, false, Some("name")) {
                *s = v;
            }
        },
        String::new(),
    );
    harness.run();
    by_id(&harness, "name").type_text("abc");
    harness.run();
    assert_eq!(harness.state(), "abc");
}

#[test]
fn text_box_enter_is_reported() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut (String, u32)| {
            let (next, entered) = text_box(ui, &s.0, false, Some("f"));
            if let Some(v) = next {
                s.0 = v;
            }
            s.1 += u32::from(entered);
        },
        (String::new(), 0),
    );
    harness.run();
    by_id(&harness, "f").focus();
    harness.run();
    harness.press_key(egui::Key::Enter);
    harness.run();
    assert_eq!(harness.state().1, 1);
    assert_eq!(harness.state().0, "", "no newline is added");
}

#[test]
fn text_area_reports_value_and_accepts_newline() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut String| {
            if let Some(v) = text_area(ui, s, 3, Some("msg")) {
                *s = v;
            }
        },
        String::new(),
    );
    harness.run();
    by_id(&harness, "msg").type_text("hi");
    harness.run();
    assert_eq!(harness.state(), "hi");
}

#[test]
fn number_parsing_reports_only_finite_in_range() {
    assert_eq!(parse_number("42", None, None), Some(42.0));
    assert_eq!(parse_number(" 3.5 ", None, None), Some(3.5));
    assert_eq!(parse_number("", None, None), None);
    assert_eq!(parse_number("abc", None, None), None);
    assert_eq!(parse_number("NaN", None, None), None);
    assert_eq!(parse_number("inf", None, None), None);
    assert_eq!(parse_number("5", Some(10.0), None), None);
    assert_eq!(parse_number("50", None, Some(10.0)), None);
    assert_eq!(parse_number("10", Some(10.0), Some(10.0)), Some(10.0));
}

#[test]
fn number_box_reports_number_while_typing() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut (String, Option<f64>)| {
            if let Some(n) = number_box(ui, &mut s.0, Some(0.0), Some(100.0), Some("n")) {
                s.1 = Some(n);
            }
        },
        (String::new(), None),
    );
    harness.run();
    by_id(&harness, "n").type_text("7");
    harness.run();
    assert_eq!(harness.state().1, Some(7.0));
}

#[test]
fn select_lists_options_and_reports_choice() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut String| {
            if let Some(v) = select(ui, "sel", &[("a", "Alpha"), ("b", "Beta")], s, Some("sel")) {
                *s = v;
            }
        },
        "a".to_owned(),
    );
    harness.run();
    by_id(&harness, "sel").click();
    harness.run();
    harness.get_by_label("Beta").click();
    harness.run();
    assert_eq!(harness.state(), "b");
}

#[test]
fn combo_box_is_free_text_with_suggestions() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut String| {
            if let Some(v) = combo_box(ui, s, &["origin", "upstream"], Some("remote")) {
                *s = v;
            }
        },
        String::new(),
    );
    harness.run();
    by_id(&harness, "remote").type_text("custom");
    harness.run();
    assert_eq!(harness.state(), "custom");
    // suggestions that do not match the text are hidden
    assert!(harness.query_by_label("upstream").is_none());
}

#[test]
fn combo_box_offers_matching_suggestion() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut String| {
            if let Some(v) = combo_box(ui, s, &["origin", "upstream"], Some("remote")) {
                *s = v;
            }
        },
        String::new(),
    );
    harness.run();
    by_id(&harness, "remote").focus();
    harness.run();
    harness.get_by_label("upstream").click();
    harness.run();
    assert_eq!(harness.state(), "upstream");
}

#[test]
fn search_field_reports_value() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut String| {
            if let Some(v) = search_field(ui, s, "Search", Some("q")) {
                *s = v;
            }
        },
        String::new(),
    );
    harness.run();
    by_id(&harness, "q").type_text("fix");
    harness.run();
    assert_eq!(harness.state(), "fix");
}

#[test]
fn spinner_is_a_labelled_indicator() {
    let mut harness = Harness::new_ui(|ui| {
        spinner(ui, "Loading branches");
    });
    // a spinner repaints forever, so step instead of run
    harness.step();
    harness.get_by_label("Loading branches");
}

#[test]
fn banner_shows_message_runs_action_and_blocks_disabled_action() {
    let mut harness = Harness::new_ui_state(
        |ui, s: &mut Vec<usize>| {
            if let Some(i) = banner(
                ui,
                "Update available",
                &[("Install", false), ("Later", true)],
                Some("banner"),
            ) {
                s.push(i);
            }
        },
        Vec::new(),
    );
    harness.run();
    harness.get_by_label("Update available");
    harness.get_by_label("Later").click();
    harness.run();
    assert!(harness.state().is_empty());
    harness.get_by_label("Install").click();
    harness.run();
    assert_eq!(harness.state(), &vec![0]);
}

#[test]
fn progress_percent_is_clamped_or_indeterminate() {
    assert_eq!(progress_percent(None), None);
    assert_eq!(progress_percent(Some(-5.0)), Some(0.0));
    assert_eq!(progress_percent(Some(150.0)), Some(100.0));
    assert_eq!(progress_percent(Some(42.0)), Some(42.0));
    assert_eq!(progress_percent(Some(f64::NAN)), Some(0.0));
}

#[test]
fn progress_bar_is_named() {
    let mut harness = Harness::new_ui(|ui| {
        progress_bar(ui, Some(30.0), "Fetching");
    });
    harness.run();
    harness.get_by_label("Fetching");
}

#[test]
fn group_box_and_form_row_render_title_label_and_hint() {
    let mut harness = Harness::new_ui(|ui| {
        group_box(ui, "Identity", |ui| {
            form_row(ui, "&Name", Some("Shown in commits"), |ui| {
                ui.label("field");
            });
        });
    });
    harness.run();
    harness.get_by_label("Identity");
    harness.get_by_label("Name");
    harness.get_by_label("Shown in commits");
}

#[test]
fn node_registry_fills_only_when_inspection_is_on_and_is_taken_once_per_frame() {
    use gx_ui_kit::widgets::a11y::{enable_inspect, take_frame_nodes};
    // off: nothing is recorded (release builds must not accumulate)
    let mut harness = Harness::new_ui(|ui| {
        button(
            ui,
            &ButtonSpec {
                label: Some("Go"),
                test_id: Some("go"),
                ..Default::default()
            },
        );
    });
    harness.run();
    let ctx = harness.ctx.clone();
    assert!(take_frame_nodes(&ctx).is_empty());
    // on: the tagged widget shows up with its rect, state and label
    enable_inspect(&ctx);
    let mut harness = Harness::new_ui(|ui| {
        enable_inspect(ui.ctx());
        button(
            ui,
            &ButtonSpec {
                icon: Some("x"),
                title: Some("Close"),
                disabled: true,
                test_id: Some("close"),
                ..Default::default()
            },
        );
    });
    harness.run();
    let nodes = take_frame_nodes(&harness.ctx.clone());
    let close = nodes
        .iter()
        .find(|n| n.id == "close")
        .expect("tagged node recorded");
    assert!(!close.enabled);
    assert_eq!(close.label.as_deref(), Some("Close"));
    assert!(close.rect[2] > close.rect[0] && close.rect[3] > close.rect[1]);
    assert!(
        take_frame_nodes(&harness.ctx.clone()).is_empty(),
        "taking clears the registry"
    );
}
