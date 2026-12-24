//! Screen behaviour against a real kernel and a real repository.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::sync::{Arc, Mutex};

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use gx_contracts::Origin;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{CommandRequest, Kernel};
use gx_screens::browse::{browse, format_date, BrowseState};
use gx_screens::dashboard::{dashboard, filter_entries, DashboardState};
use gx_screens::Intent;
use gx_test_support::{TempRepo, TestKernel};

#[test]
fn filter_matches_case_insensitively_over_the_path_and_empty_shows_all() {
    let paths: Vec<String> = ["/work/Alpha", "/work/beta", "/play/alpha-two"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    assert_eq!(filter_entries(&paths, ""), paths);
    assert_eq!(filter_entries(&paths, "  "), paths);
    assert_eq!(
        filter_entries(&paths, "ALPHA"),
        vec!["/work/Alpha".to_owned(), "/play/alpha-two".to_owned()]
    );
    assert!(filter_entries(&paths, "zzz").is_empty());
}

#[test]
fn dates_are_formatted_in_utc() {
    assert_eq!(format_date(0), "1970-01-01 00:00");
    assert_eq!(format_date(1_700_000_000), "2023-11-14 22:13");
    assert_eq!(format_date(951_782_400), "2000-02-29 00:00", "leap day");
    assert_eq!(format_date(-86_400), "1969-12-31 00:00");
    assert_eq!(
        format_date(-1),
        "1969-12-31 23:59",
        "negative times keep the clock positive"
    );
}

/// Wraps a screen closure for a test harness. The app installs the kit's fonts and icons before its first frame; the
/// harness runs a frame inside its constructor, and egui applies new fonts one frame later, so the first frame only
/// installs them (and asks for another) and the screen draws from the second frame on.
fn with_kit<'a, S>(
    mut screen: impl FnMut(&mut egui::Ui, &mut S) + 'a,
) -> impl FnMut(&mut egui::Ui, &mut S) + 'a {
    let mut installed = false;
    move |ui, state| {
        if !installed {
            gx_ui_kit::fonts::install(ui.ctx());
            gx_ui_kit::icons::install(ui.ctx());
            installed = true;
            ui.ctx().request_repaint();
            return;
        }
        screen(ui, state);
    }
}

fn by_id<'a>(h: &'a Harness<'_, impl Sized>, id: &'a str) -> egui_kittest::kittest::Node<'a> {
    h.get_by(move |n| n.author_id() == Some(id))
}

#[test]
fn empty_dashboard_shows_start_links_and_the_empty_state_and_opens_the_folder_dialog() {
    let k = TestKernel::builder()
        .feature(gx_feature_recent_for_tests())
        .build()
        .unwrap();
    let kernel = Arc::new(Mutex::new(k));
    let intents: Arc<Mutex<Vec<Intent>>> = Arc::default();
    let mut harness = Harness::new_ui_state(
        with_kit(|ui, state: &mut DashboardState| {
            let k = kernel.lock().unwrap();
            let mut out = Vec::new();
            dashboard(ui, &k.kernel.view(), state, &mut out);
            intents.lock().unwrap().extend(out);
        }),
        DashboardState::default(),
    );
    harness.run();
    // Reference picture 001-dashboard-empty shows the full sentence.
    harness.get_by_label("No repositories yet. Open or clone one to get started.");
    by_id(&harness, "dashboard");
    by_id(&harness, "dashboard-list");
    by_id(&harness, "dashboard-search");
    by_id(&harness, "dashboard-open").click();
    harness.run();
    assert_eq!(
        intents.lock().unwrap().as_slice(),
        // `native-dashboard.test.ts` "Open … open their dialogs": "Open local repository".
        &[Intent::OpenDirectory { locate: false }]
    );
}

fn gx_feature_recent_for_tests() -> gx_feature_recent::RecentFeature {
    let store: Arc<dyn gx_platform::KeyValueStore> = Arc::new(MemStore::default());
    gx_feature_recent::RecentFeature::new(store)
}

#[derive(Default)]
struct MemStore(Mutex<std::collections::BTreeMap<String, String>>);
impl gx_platform::KeyValueStore for MemStore {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> std::io::Result<()> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) -> std::io::Result<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

fn open_repo(k: &mut Kernel, repo: &TempRepo) {
    k.dispatch(
        CommandRequest::new("workspace.open", Origin::Ui)
            .with_params(serde_json::json!({ "path": repo.path().to_string_lossy() })),
    )
    .unwrap();
    assert!(k.settle(std::time::Duration::from_secs(20)));
}

#[test]
fn recent_rows_open_their_repository_and_the_filter_hides_others() {
    let a = TempRepo::new().unwrap();
    a.commit_file("a.txt", "1", "one").unwrap();
    let b = TempRepo::new().unwrap();
    b.commit_file("b.txt", "1", "two").unwrap();
    let mut k = TestKernel::builder()
        .feature(gx_feature_recent_for_tests())
        .feature(WorkspaceFeature)
        .build()
        .unwrap();
    open_repo(&mut k.kernel, &a);
    open_repo(&mut k.kernel, &b);
    let kernel = Arc::new(Mutex::new(k));
    let intents: Arc<Mutex<Vec<Intent>>> = Arc::default();
    let mut harness = Harness::new_ui_state(
        with_kit(|ui, state: &mut DashboardState| {
            let k = kernel.lock().unwrap();
            let mut out = Vec::new();
            dashboard(ui, &k.kernel.view(), state, &mut out);
            intents.lock().unwrap().extend(out);
        }),
        DashboardState::default(),
    );
    harness.run();
    let a_path = a.path().to_string_lossy().into_owned();
    let rows = harness
        .get_all_by(|n| n.author_id() == Some("dashboard-repo"))
        .count();
    assert_eq!(rows, 2);
    // typing in the search field hides the other repository
    by_id(&harness, "dashboard-search").type_text(&a_path);
    harness.run();
    assert_eq!(
        harness
            .get_all_by(|n| n.author_id() == Some("dashboard-repo"))
            .count(),
        1
    );
    harness.get_by_label(&a_path).click();
    harness.run();
    assert_eq!(
        intents.lock().unwrap().last(),
        Some(&Intent::run(
            "workspace.open",
            serde_json::json!({ "path": a_path })
        ))
    );
}

#[test]
fn browse_requests_history_once_then_lists_the_subjects_newest_first() {
    let repo = TempRepo::new().unwrap();
    for subject in ["first", "second", "third"] {
        repo.commit_file(&format!("{subject}.txt"), subject, subject)
            .unwrap();
    }
    let mut k = TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(gx_feature_revisions::RevisionsFeature)
        .build()
        .unwrap();
    open_repo(&mut k.kernel, &repo);
    let session = k.kernel.view().active_session().unwrap();
    let kernel = Arc::new(Mutex::new(k));
    let requested = Arc::new(Mutex::new(0usize));
    let mut harness = Harness::new_ui_state(
        with_kit(|ui, state: &mut BrowseState| {
            let mut guard = kernel.lock().unwrap();
            let mut out = Vec::new();
            browse(ui, &guard.kernel.view(), session, state, &mut out);
            // the app would dispatch these; do the same so the page loads. This kernel has no status feature, so only
            // the history request is dispatched (the status request is checked in its own test).
            for intent in out {
                if let Intent::Run {
                    id,
                    params,
                    repo: Some(r),
                } = intent
                {
                    if id != "revisions.load" {
                        continue;
                    }
                    *requested.lock().unwrap() += 1;
                    guard
                        .kernel
                        .dispatch(
                            CommandRequest::new(id, Origin::Ui)
                                .with_params(params)
                                .on_repo(gx_kernel::SessionId(r)),
                        )
                        .unwrap();
                }
            }
        }),
        BrowseState::default(),
    );
    harness.run();
    kernel
        .lock()
        .unwrap()
        .kernel
        .settle(std::time::Duration::from_secs(20));
    harness.run();
    harness.run();
    assert_eq!(
        *requested.lock().unwrap(),
        1,
        "the history is requested exactly once"
    );
    let mut nodes: Vec<_> = harness
        .get_all_by(|n| n.author_id() == Some("row-commit"))
        .filter_map(|n| {
            n.label()
                .map(|l| (n.raw_bounds().map_or(0.0, |b| b.y0), l.to_string()))
        })
        .collect();
    nodes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let subjects: Vec<_> = nodes.into_iter().map(|(_, l)| l).collect();
    assert_eq!(subjects, ["third", "second", "first"]);
}

/// The browse window asks once for the history, the status (the toolbar's branch and Commit count need it) and the refs (the
/// left panel's tree needs them); drawing again asks for none of them.
#[test]
fn browse_requests_history_status_and_refs_once_per_session() {
    let k = TestKernel::builder().build().unwrap();
    let kernel = Arc::new(Mutex::new(k));
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut harness = Harness::new_ui_state(
        with_kit(|ui, state: &mut BrowseState| {
            let guard = kernel.lock().unwrap();
            let mut out = Vec::new();
            browse(ui, &guard.kernel.view(), gx_kernel::SessionId(1), state, &mut out);
            for intent in out {
                if let Intent::Run { id, .. } = intent {
                    asked.lock().unwrap().push(id);
                }
            }
        }),
        BrowseState::default(),
    );
    harness.run();
    harness.run();
    assert_eq!(
        asked.lock().unwrap().as_slice(),
        ["revisions.load", "status.refresh", "refs.load"]
    );
}

/// Spec (`grid-filter.ts` `defaultGridRevisionFilter`): the grid's first request is every branch (a stash entry and its index
/// commit are `--all` rows), merges included, one page of 1000 and message previews.
#[test]
fn the_history_is_requested_with_the_grids_default_query() {
    let k = TestKernel::builder().build().unwrap();
    let kernel = Arc::new(Mutex::new(k));
    let params: Arc<Mutex<Option<serde_json::Value>>> = Arc::default();
    let mut harness = Harness::new_ui_state(
        with_kit(|ui, state: &mut BrowseState| {
            let guard = kernel.lock().unwrap();
            let mut out = Vec::new();
            browse(ui, &guard.kernel.view(), gx_kernel::SessionId(1), state, &mut out);
            for intent in out {
                if let Intent::Run { id, params: p, .. } = intent {
                    if id == "revisions.load" {
                        *params.lock().unwrap() = Some(p);
                    }
                }
            }
        }),
        BrowseState::default(),
    );
    harness.run();
    assert_eq!(
        params.lock().unwrap().clone(),
        Some(serde_json::json!({
            "filter": {
                "allBranches": true,
                "firstParentOnly": false,
                "maxCount": 1000,
                "previewBodies": true
            }
        }))
    );
}
