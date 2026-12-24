//! P3-10 `integration`. `$SRC` has no unit file for the call sites (the parsers are tested in `libs/desktop-model`):
//! written from the spec - each entry point opens the repository and announces the verb, and nothing from outside is
//! executed or opens a path it should not.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use gx_contracts::Origin;
use gx_feature_integration::{IntegrationFeature, INTENT_EVENT};
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{
    Command, CommandError, CommandMeta, Ctx, Feature, FeatureKind, InstallError, Installer, Slice,
};
use gx_test_support::{TempRepo, TestKernel};
use serde_json::{json, Value};

/// Records `Integration.Intent` events.
#[derive(Clone, Default)]
struct Seen(Vec<Value>);
impl Slice for Seen {}

struct Spy;
struct Record;
impl Command for Record {
    const ID: &'static str = "spy.record";
    type Params = Value;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..CommandMeta::basic("spy.record")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: Value) -> Result<(), CommandError> {
        ctx.slice_mut::<Seen>()?.0.push(p);
        Ok(())
    }
}
impl Feature for Spy {
    fn id(&self) -> &'static str {
        "spy"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.slice(Seen::default())?;
        installer.command::<Record>()?;
        installer.subscribe(
            INTENT_EVENT,
            Arc::new(|_view, event| {
                vec![gx_kernel::CommandRequest::new("spy.record", Origin::Event)
                    .with_params(event.payload.clone())]
            }),
        );
        Ok(())
    }
}

fn kernel() -> TestKernel {
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(IntegrationFeature)
        .feature(Spy)
        .build()
        .unwrap()
}

fn run(k: &mut TestKernel, command: &str, params: Value) -> Result<Value, CommandError> {
    let r = k.run_as(Origin::Launch, command, params);
    k.settle();
    r
}

fn intents(k: &TestKernel) -> Vec<Value> {
    k.kernel.view().slice::<Seen>().unwrap().0.clone()
}

fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("sub/a.txt", "x\n", "first").unwrap();
    repo
}

#[test]
fn a_cli_verb_opens_the_repository_and_announces_the_verb() {
    let repo = repo();
    let path = repo.path().to_string_lossy().into_owned();
    let mut k = kernel();
    run(&mut k, "integration.cli", json!({ "args": ["commit", path] })).unwrap();
    assert!(k.kernel.view().active_session().is_some());
    assert_eq!(intents(&k), [json!({ "verb": "commit", "path": path })]);
}

#[test]
fn a_bare_path_browses_and_no_path_does_nothing() {
    let repo = repo();
    let path = repo.path().to_string_lossy().into_owned();
    let mut k = kernel();
    run(
        &mut k,
        "integration.secondInstance",
        json!({ "args": ["--no-sandbox", path] }),
    )
    .unwrap();
    assert_eq!(intents(&k)[0], json!({ "verb": "browse", "path": path }));
    let mut k2 = kernel();
    run(&mut k2, "integration.cli", json!({ "args": [] })).unwrap();
    assert!(k2.kernel.view().active_session().is_none());
    // With no path there is nothing to act on (`$SRC` `second.path !== undefined`).
    assert!(intents(&k2).is_empty());
}

#[test]
fn a_relative_path_is_resolved_against_the_callers_folder_and_refused_without_one() {
    let repo = repo();
    let parent = repo.path().parent().unwrap().to_string_lossy().into_owned();
    let mut k = kernel();
    run(
        &mut k,
        "integration.cli",
        json!({ "args": ["browse", "repo"], "cwd": parent }),
    )
    .unwrap();
    assert!(k.kernel.view().active_session().is_some());
    let err = run(&mut k, "integration.cli", json!({ "args": ["browse", "repo"] })).unwrap_err();
    assert!(matches!(err, CommandError::Failed { ref key, .. } if key == "integration.invalid"));
    let err = run(
        &mut k,
        "integration.cli",
        json!({ "args": ["browse", "a\nb"], "cwd": parent }),
    )
    .unwrap_err();
    assert!(matches!(err, CommandError::Failed { ref key, .. } if key == "integration.invalid"));
    assert_eq!(intents(&k).len(), 1);
}

#[test]
fn clone_with_a_path_opens_it_like_any_verb() {
    let existing = repo();
    let path = existing.path().to_string_lossy().into_owned();
    let mut k = kernel();
    let asked = run(&mut k, "integration.cli", json!({ "args": ["clone", path] })).unwrap();
    assert!(k.kernel.view().active_session().is_some());
    assert_eq!(asked, json!({ "verb": "clone", "path": path }));
    assert_eq!(intents(&k), [json!({ "verb": "clone", "path": path })]);
}

#[test]
fn a_gitext_link_opens_an_absolute_folder_with_a_known_verb_only() {
    let repo = repo();
    let path = repo.path().to_string_lossy().into_owned();
    let mut k = kernel();
    run(
        &mut k,
        "integration.openUrl",
        json!({ "url": format!("gitext://open?path={path}&verb=push") }),
    )
    .unwrap();
    assert_eq!(intents(&k), [json!({ "verb": "push", "path": path })]);
    for url in [
        "gitext://open?path=relative/dir",
        "gitext://open?path=/tmp&verb=rm-rf",
        "gitext://open?verb=browse",
        "gitext://open?path=%E0%A4%A",
        "https://example.com",
        "gitext://exec?path=/tmp",
    ] {
        let err = run(&mut k, "integration.openUrl", json!({ "url": url })).unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "integration.invalid"),
            "{url}: {err:?}"
        );
    }
    assert_eq!(intents(&k).len(), 1);
}

#[test]
fn opening_a_file_opens_the_repository_it_is_in() {
    let repo = repo();
    let file = repo.path().join("sub/a.txt").to_string_lossy().into_owned();
    let mut k = kernel();
    run(&mut k, "integration.openFile", json!({ "path": file })).unwrap();
    assert!(k.kernel.view().active_session().is_some());
    assert_eq!(
        intents(&k)[0]["path"],
        json!(repo.path().join("sub").to_string_lossy())
    );
}

#[test]
fn the_ui_and_jobs_cannot_use_the_os_entry_points() {
    let mut k = kernel();
    for origin in [Origin::Ui, Origin::Job, Origin::Askpass, Origin::Timer] {
        let err = k
            .run_as(origin, "integration.cli", json!({ "args": [] }))
            .unwrap_err();
        assert_eq!(err, CommandError::Forbidden, "{origin:?}");
    }
}
