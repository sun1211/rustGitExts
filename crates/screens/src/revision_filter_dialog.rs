//! The Advanced filter dialog (spec: `dialogs/misc-dialogs.tsx` `RevisionFilterDialog`, opened by the funnel button's "Advanced filter…" row,
//! `browse/toolbars.tsx`): a 460 px sheet "Advanced filter" with the funnel-pencil icon. Nine captioned boxes (Since, Until, Author, Committer,
//! Message, Diff contains, Limit, Path filter, Branches) and four check boxes (Show reflog, Show current branch only, Show only first parent,
//! Hide merge commits), then Cancel and OK. OK (and Enter) turns the fields into the grid's filter, reloads the history and closes; Cancel and
//! Escape change nothing.
//!
//! The boxes start with what the filter holds now. Dates are `YYYY-MM-DD` (the box's placeholder).

use egui::{Context, Pos2, Rect, Ui, Vec2};
use gx_ui_kit::widgets::form::{choice, text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};

use crate::browse_filter::{load_params, Advanced, Branches, BrowseFilter};
use crate::operation_dialog::{caption, BODY_GAP, CAPTION_GAP, CAPTION_LINE, CHOICE_ROW};
use crate::Intent;

/// `width={460}`; the body is that less the borders and the 20 px sides.
const WIDTH: f32 = 460.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;

/// The captioned boxes, top to bottom: the caption, the test id (`testId` of the original) and the placeholder.
const BOXES: [(&str, &str, &str); 9] = [
    ("Since", "filter-since", "YYYY-MM-DD"),
    ("Until", "filter-until", "YYYY-MM-DD"),
    ("Author", "filter-author", ""),
    ("Committer", "filter-committer", ""),
    ("Message", "filter-message", ""),
    ("Diff contains", "filter-diff", ""),
    ("Limit", "filter-limit", ""),
    ("Path filter", "filter-path", ""),
    ("Branches", "filter-branches", ""),
];

/// The check boxes, top to bottom: the label and the test id. The original gives only two of them a test id; the others are named after
/// their label.
const CHECKS: [(&str, &str); 4] = [
    ("Show reflog", "filter-reflog"),
    ("Show current branch only", "filter-current-only"),
    ("Show only first parent", "filter-first-parent"),
    ("Hide merge commits", "filter-hide-merges"),
];

/// Days from 1970-01-01 to a calendar day (Howard Hinnant's `days_from_civil`), no calendar library needed.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    // 1. The year starts in March, so the leap day is the last day of the year.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let year_of_era = y - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// How many days `month` of `year` has.
fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The milliseconds of midnight UTC of a `YYYY-MM-DD` day (`new Date("2024-01-05").getTime()`); `None` for anything else, a day the
/// calendar does not have included.
pub fn parse_date_ms(text: &str) -> Option<i64> {
    // 1. Exactly four digits, a dash, two digits, a dash, two digits.
    let bytes = text.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    if !shaped {
        return None;
    }
    let year: i64 = text[0..4].parse().ok()?;
    let month: i64 = text[5..7].parse().ok()?;
    let day: i64 = text[8..10].parse().ok()?;
    // 2. The day must exist (`new Date("2024-02-30")` is an invalid date).
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400_000)
}

/// `YYYY-MM-DD` of milliseconds since the epoch (`date.toISOString().slice(0, 10)`).
pub fn date_text(ms: i64) -> String {
    crate::browse::format_date(ms.div_euclid(1000))
        .chars()
        .take(10)
        .collect()
}

/// The page size a Limit box asks for: a number of one or more (`limit > 0 ? { maxCount: limit } : {}`). A fraction is cut to a whole
/// number, as `git log --max-count` takes one.
pub fn parse_limit(text: &str) -> Option<u64> {
    let number: f64 = text.trim().parse().ok()?;
    if !number.is_finite() || number < 1.0 {
        return None;
    }
    Some(number.floor() as u64)
}

/// `trimmed.length > 0 ? trimmed : nothing`.
fn trimmed(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// What the boxes and check boxes hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    /// The nine boxes, in [`BOXES`] order.
    pub boxes: [String; 9],
    /// The four check boxes, in [`CHECKS`] order.
    pub checks: [bool; 4],
}

impl Form {
    /// The dialog as it opens: what the filter holds now (`useState(initial…)`), an unset limit shown as 0.
    pub fn of(filter: &BrowseFilter) -> Self {
        let a = &filter.advanced;
        let text = |value: &Option<String>| value.clone().unwrap_or_default();
        Self {
            boxes: [
                a.since_ms.map(date_text).unwrap_or_default(),
                a.until_ms.map(date_text).unwrap_or_default(),
                text(&a.author),
                text(&a.committer),
                text(&a.message),
                text(&a.diff_contains),
                a.max_count.unwrap_or(0).to_string(),
                filter.path_filter.clone(),
                filter.branch_filter.clone(),
            ],
            checks: [
                filter.show_reflog,
                filter.branches == Branches::Current,
                filter.first_parent_only,
                a.hide_merges,
            ],
        }
    }

    /// The filter OK makes of the fields (`apply`): a box left blank sets nothing, the scope follows "current branch only" and the
    /// Branches box, and everything else the dialog does not show is kept.
    pub fn applied(&self, current: &BrowseFilter) -> BrowseFilter {
        let [since, until, author, committer, message, diff, limit, path, branches] = &self.boxes;
        let [reflog, current_only, first_parent, hide_merges] = self.checks;
        let named = branches.trim().to_owned();
        // 1. "Current branch only" wins; else a name makes it "Filtered branches"; else a leftover "current" goes back to all.
        let scope = if current_only {
            Branches::Current
        } else if !named.is_empty() {
            Branches::Filtered
        } else if current.branches == Branches::Current {
            Branches::All
        } else {
            current.branches
        };
        BrowseFilter {
            branches: scope,
            branch_filter: named,
            show_reflog: reflog,
            first_parent_only: first_parent,
            path_filter: path.trim().to_owned(),
            advanced: Advanced {
                since_ms: parse_date_ms(since),
                until_ms: parse_date_ms(until),
                author: trimmed(author),
                committer: trimmed(committer),
                message: trimmed(message),
                diff_contains: trimmed(diff),
                max_count: parse_limit(limit),
                hide_merges,
            },
            // OK empties the typed text (`textFilter: ""`).
            text_pattern: String::new(),
            ignore_case: false,
            text_kind: current.text_kind,
        }
    }
}

/// The open dialog.
#[derive(Clone, Debug)]
pub struct FilterDialog {
    form: Form,
    /// True until the first box has the keyboard (`autoFocus` of the first field).
    opening: bool,
}

/// Opens the dialog on what `filter` holds.
pub fn open(slot: &mut Option<FilterDialog>, filter: &BrowseFilter) {
    *slot = Some(FilterDialog {
        form: Form::of(filter),
        opening: true,
    });
}

/// Draws the dialog (if open). OK (or Enter) puts the fields into `filter`, reloads the history and closes; it returns `true` then, so
/// the window can empty the typed filter text (`textFilter: ""`).
pub fn show(
    ctx: &Context,
    session: u64,
    slot: &mut Option<FilterDialog>,
    filter: &mut BrowseFilter,
    out: &mut Vec<Intent>,
) -> bool {
    let Some(mut dialog) = slot.take() else {
        return false;
    };
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "OK",
            test_id: "dialog-ok",
            primary: true,
            enabled: true,
        },
    ];
    let spec = SheetSpec {
        test_id: "revision-filter-dialog",
        title: "Advanced filter",
        icon: "funnel-pencil",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut dialog));
    // 1. Cancel, Escape and the close control close it and change nothing.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return false;
    }
    // 2. OK and Enter apply: the filter becomes the fields' and the history is read again with it.
    if pressed == Some("dialog-ok") || outcome.enter {
        *filter = dialog.form.applied(filter);
        out.push(Intent::Run {
            id: "revisions.load".to_owned(),
            params: load_params(filter),
            repo: Some(session),
        });
        return true;
    }
    *slot = Some(dialog);
    false
}

/// The body: a caption over each box, 12 px apart, then the four check boxes.
fn draw(ui: &mut Ui, dialog: &mut FilterDialog) {
    let origin: Pos2 = ui.cursor().min;
    let mut y = 0.0;
    // 1. The boxes. The first takes the keyboard when the dialog opens.
    for (index, (label, test_id, hint)) in BOXES.iter().enumerate() {
        caption(ui, Pos2::new(origin.x, origin.y + y), BODY_WIDTH, label);
        let rect = Rect::from_min_size(
            Pos2::new(origin.x, origin.y + y + CAPTION_LINE + CAPTION_GAP),
            Vec2::new(BODY_WIDTH, FIELD_HEIGHT),
        );
        let response = text_box_hinted(ui, rect, &mut dialog.form.boxes[index], true, Some(test_id), hint);
        if index == 0 && dialog.opening {
            if response.has_focus() {
                dialog.opening = false;
            } else {
                response.request_focus();
            }
        }
        y += CAPTION_LINE + CAPTION_GAP + FIELD_HEIGHT + BODY_GAP;
    }
    // 2. The check boxes, each on its own 17.55 px line.
    for (index, (label, test_id)) in CHECKS.iter().enumerate() {
        let response = choice(
            ui,
            Pos2::new(origin.x, origin.y + y),
            label,
            dialog.form.checks[index],
            false,
            test_id,
        );
        if response.clicked() {
            dialog.form.checks[index] = !dialog.form.checks[index];
        }
        y += CHOICE_ROW + BODY_GAP;
    }
    // 3. The body ends with the last line: the gap after it is not part of it.
    ui.allocate_space(Vec2::new(BODY_WIDTH, y - BODY_GAP));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A filter with every field the dialog edits set to something.
    fn full() -> BrowseFilter {
        BrowseFilter {
            branches: Branches::Filtered,
            branch_filter: "feature".to_owned(),
            show_reflog: false,
            first_parent_only: true,
            path_filter: "src".to_owned(),
            advanced: Advanced {
                since_ms: parse_date_ms("2024-01-05"),
                until_ms: parse_date_ms("2024-03-09"),
                author: Some("Ann".to_owned()),
                committer: Some("Bob".to_owned()),
                message: Some("fix".to_owned()),
                diff_contains: Some("TODO".to_owned()),
                max_count: Some(25),
                hide_merges: true,
            },
            ..BrowseFilter::default()
        }
    }

    /// `new Date("YYYY-MM-DD")` is midnight UTC: the dates a person types are the days git is asked for.
    #[test]
    fn a_date_is_midnight_utc_of_that_day() {
        assert_eq!(parse_date_ms("1970-01-01"), Some(0));
        assert_eq!(parse_date_ms("2024-01-05"), Some(1_704_412_800_000));
        assert_eq!(parse_date_ms("2024-02-29"), Some(1_709_164_800_000), "a leap day");
        assert_eq!(date_text(1_704_412_800_000), "2024-01-05");
    }

    /// An invalid day is no day: the box sets nothing (the original would hand git an invalid date).
    #[test]
    fn a_date_that_is_not_a_day_sets_nothing() {
        for text in [
            "",
            "2024-1-5",
            "yesterday",
            "2024-02-30",
            "2023-02-29",
            "2024-13-01",
            "2024-00-10",
            "2024-01-5x",
            " 2024-01-05",
        ] {
            assert_eq!(parse_date_ms(text), None, "{text:?}");
        }
    }

    /// `limit > 0 ? { maxCount: limit } : {}`: zero, a negative, a blank and a word set no limit; a fraction is cut to a whole number.
    #[test]
    fn a_limit_of_one_or_more_is_the_page_size() {
        assert_eq!(parse_limit("25"), Some(25));
        assert_eq!(parse_limit(" 3 "), Some(3));
        assert_eq!(parse_limit("2.9"), Some(2));
        for text in ["0", "-4", "", "many", "0.5", "inf", "NaN"] {
            assert_eq!(parse_limit(text), None, "{text:?}");
        }
    }

    /// The dialog opens on what the filter holds (`useState(initial…)`), an unset limit as 0 and unset text as blanks.
    #[test]
    fn the_boxes_start_with_what_the_filter_holds() {
        let form = Form::of(&full());
        assert_eq!(
            form.boxes,
            [
                "2024-01-05",
                "2024-03-09",
                "Ann",
                "Bob",
                "fix",
                "TODO",
                "25",
                "src",
                "feature"
            ]
        );
        assert_eq!(form.checks, [false, false, true, true]);
        let empty = Form::of(&BrowseFilter::default());
        assert_eq!(empty.boxes, ["", "", "", "", "", "", "0", "", ""]);
        assert_eq!(empty.checks, [false; 4]);
    }

    /// "Show current branch only" starts ticked exactly when the scope is the current branch (`props.filter.branches === "current"`).
    #[test]
    fn current_branch_only_starts_ticked_for_that_scope() {
        let filter = BrowseFilter {
            branches: Branches::Current,
            ..BrowseFilter::default()
        };
        assert!(Form::of(&filter).checks[1]);
    }

    /// OK on an untouched dialog changes nothing: what it was opened on comes back.
    #[test]
    fn ok_without_a_change_gives_the_same_filter_back() {
        let filter = full();
        assert_eq!(Form::of(&filter).applied(&filter), filter);
        let none = BrowseFilter::default();
        assert_eq!(Form::of(&none).applied(&none), none);
    }

    /// Spec `apply`: every box is trimmed, a blank one sets nothing.
    #[test]
    fn boxes_are_trimmed_and_blank_ones_set_nothing() {
        let mut form = Form::of(&BrowseFilter::default());
        form.boxes[2] = "  Ann  ".to_owned();
        form.boxes[3] = "   ".to_owned();
        form.boxes[7] = " src/a.txt ".to_owned();
        let filter = form.applied(&BrowseFilter::default());
        assert_eq!(filter.advanced.author.as_deref(), Some("Ann"));
        assert_eq!(filter.advanced.committer, None);
        assert_eq!(filter.path_filter, "src/a.txt");
    }

    /// Spec `apply`: "current branch only" wins over a typed branch name; a name makes the scope "Filtered branches"; neither takes a
    /// leftover "current" back to all branches, and any other scope is kept.
    #[test]
    fn the_scope_follows_current_only_then_the_name() {
        let mut form = Form::of(&BrowseFilter::default());
        form.boxes[8] = " feature ".to_owned();
        assert_eq!(
            form.applied(&BrowseFilter::default()).branches,
            Branches::Filtered
        );
        assert_eq!(form.applied(&BrowseFilter::default()).branch_filter, "feature");
        form.checks[1] = true;
        assert_eq!(form.applied(&BrowseFilter::default()).branches, Branches::Current);
        form.checks[1] = false;
        form.boxes[8].clear();
        let was_current = BrowseFilter {
            branches: Branches::Current,
            ..BrowseFilter::default()
        };
        assert_eq!(form.applied(&was_current).branches, Branches::All);
        let was_filtered = BrowseFilter {
            branches: Branches::Filtered,
            ..BrowseFilter::default()
        };
        assert_eq!(form.applied(&was_filtered).branches, Branches::Filtered);
    }

    /// Spec `apply`: the check boxes are the reflog, first-parent and hide-merges switches.
    #[test]
    fn the_check_boxes_set_their_switches() {
        let mut form = Form::of(&BrowseFilter::default());
        form.checks = [true, false, true, true];
        let filter = form.applied(&BrowseFilter::default());
        assert!(filter.show_reflog);
        assert!(filter.first_parent_only);
        assert!(filter.advanced.hide_merges);
    }

    /// The ids the e2e suite and the screen reader use: nine boxes then four check boxes, as in the original.
    #[test]
    fn the_dialog_has_the_originals_fields_in_order() {
        let captions: Vec<&str> = BOXES.iter().map(|b| b.0).collect();
        assert_eq!(
            captions,
            [
                "Since",
                "Until",
                "Author",
                "Committer",
                "Message",
                "Diff contains",
                "Limit",
                "Path filter",
                "Branches"
            ]
        );
        let checks: Vec<&str> = CHECKS.iter().map(|c| c.0).collect();
        assert_eq!(
            checks,
            [
                "Show reflog",
                "Show current branch only",
                "Show only first parent",
                "Hide merge commits"
            ]
        );
    }
}
