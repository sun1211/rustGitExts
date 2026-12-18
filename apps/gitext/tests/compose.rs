//! Composition root behaviour: mode decision, real composition, single-instance and askpass end to end.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::sync::Arc;

use gitext::cli::{decide_mode, Mode};
use gitext::compose::{compose, ComposeOptions};
use gx_contracts::Origin;
use gx_desktop_model::cli_verbs::CliVerb;
use gx_kernel::CommandRequest;

fn no_env(_: &str) -> Option<String> {
    None
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn askpass_mode_needs_port_token_and_a_prompt() {
    let env = |name: &str| match name {
        "GITEXT_ASKPASS_PORT" => Some("1234".to_owned()),
        "GITEXT_ASKPASS_TOKEN" => Some("tok".to_owned()),
        _ => None,
    };
    assert_eq!(
        decide_mode(&args(&["Password for 'https://x': "]), &env),
        Mode::Askpass {
            prompt: "Password for 'https://x': ".into(),
            port: "1234".into(),
            token: "tok".into()
        }
    );
    // without a prompt argument it is the app, even with the variables set
    assert!(matches!(decide_mode(&[], &env), Mode::App { .. }));
    // a flag is not a prompt
    assert!(matches!(
        decide_mode(&args(&["--smoke-exit"]), &env),
        Mode::App { smoke_exit: true, .. }
    ));
    // without the variables a positional argument is a repository path
    assert!(matches!(
        decide_mode(&args(&["Password:"]), &no_env),
        Mode::App { .. }
    ));
}

#[test]
fn app_mode_parses_verb_and_smoke_flag() {
    let Mode::App { cli, smoke_exit, .. } =
        decide_mode(&args(&["commit", "/work/repo", "--smoke-exit"]), &no_env)
    else {
        panic!("app mode")
    };
    assert_eq!(cli.verb, CliVerb::Commit);
    assert_eq!(cli.path.as_deref(), Some("/work/repo"));
    assert!(smoke_exit);
    let Mode::App { cli, smoke_exit, .. } = decide_mode(&[], &no_env) else {
        panic!("app mode")
    };
    assert_eq!((cli.verb, cli.path, smoke_exit), (CliVerb::Browse, None, false));
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("gitext-compose-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn options(dir: &std::path::Path) -> ComposeOptions {
    ComposeOptions {
        config_dir: Some(dir.to_path_buf()),
        memory_secure_store: true,
        updates: None,
    }
}

#[test]
fn compose_builds_a_kernel_that_opens_a_real_repository_and_records_it() {
    let dir = temp_dir("open");
    let repo = gx_test_support::TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one", "first").unwrap();
    let mut composed = compose(&options(&dir)).unwrap();
    let opened = composed.kernel.dispatch(
        CommandRequest::new("workspace.open", Origin::Ui)
            .with_params(serde_json::json!({ "path": repo.path().to_string_lossy() })),
    );
    assert!(opened.is_ok(), "{opened:?}");
    assert!(composed.kernel.settle(std::time::Duration::from_secs(20)));
    // the recent list is persisted in repositories.json under the isolated config folder
    let saved = std::fs::read_to_string(composed.paths.repositories_file()).unwrap();
    assert!(saved.contains(&*repo.path().to_string_lossy()), "{saved}");
}

#[test]
fn compose_hands_out_an_inbox_for_platform_threads() {
    // platform threads (watcher, askpass, single instance) post requests through this handle
    let dir = temp_dir("askpass");
    let composed = compose(&options(&dir)).unwrap();
    let inbox = composed.inbox.clone();
    inbox.post(
        CommandRequest::new("integration.cli", Origin::Askpass)
            .with_params(serde_json::json!({ "args": [] })),
    );
    drop(composed);
}

#[test]
fn single_instance_second_launch_forwards_its_arguments() {
    let dir = temp_dir("single");
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let on_second: gx_platform::single_instance::OnSecondInstance = Arc::new(move |a| {
        let _ = tx.lock().unwrap().send(a);
    });
    let gx_platform::single_instance::Acquired::Primary(primary) =
        gx_platform::single_instance::acquire(&dir, on_second.clone()).unwrap()
    else {
        panic!("first is primary")
    };
    assert!(matches!(
        gx_platform::single_instance::acquire(&dir, on_second).unwrap(),
        gx_platform::single_instance::Acquired::Secondary
    ));
    gx_platform::single_instance::forward_to_primary(
        &dir,
        &args(&["browse", "/x"]),
        std::time::Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap(),
        args(&["browse", "/x"])
    );
    drop(primary);
}
