//! P3-09 credential broker. `$SRC` `credential-bridge.ts` has no unit file (it is covered by the desktop e2e), so these
//! are written from the spec: remembered answers never ask, an answer reaches the waiting prompt, cancel/stop/no-notifier
//! never hang, remember saves only when asked and only a given value.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gx_platform::{CredentialBroker, MemorySecureStore, PromptNotice, SecureStore};

fn setup() -> (
    Arc<CredentialBroker>,
    Arc<MemorySecureStore>,
    Arc<Mutex<Vec<PromptNotice>>>,
) {
    let store = Arc::new(MemorySecureStore::default());
    let broker = Arc::new(CredentialBroker::new(Arc::clone(&store) as Arc<dyn SecureStore>));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    broker.set_notifier(Arc::new(move |n| sink.lock().unwrap().push(n.clone())));
    (broker, store, seen)
}

/// Waits (bounded) until a prompt was announced.
fn wait_announced(seen: &Arc<Mutex<Vec<PromptNotice>>>) {
    let end = Instant::now() + Duration::from_secs(5);
    while seen.lock().unwrap().is_empty() {
        assert!(Instant::now() < end, "no prompt announced");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn ask(broker: &Arc<CredentialBroker>, op: &str, text: &str) -> std::thread::JoinHandle<Option<String>> {
    let broker = Arc::clone(broker);
    let (op, text) = (op.to_owned(), text.to_owned());
    std::thread::spawn(move || broker.prompt(7, &op, &text, &|| false))
}

#[test]
fn an_answer_reaches_the_waiting_prompt_and_the_app_was_told_who_asks() {
    let (broker, _store, seen) = setup();
    let waiting = ask(&broker, "op-1", "Password for 'https://h': ");
    wait_announced(&seen);
    assert_eq!(
        seen.lock().unwrap()[0],
        PromptNotice {
            scope: 7,
            operation: "op-1".into(),
            prompt: "Password for 'https://h': ".into(),
            kind: "credential",
        }
    );
    assert!(broker.answer(7, "op-1", Some("s3cret".into()), false));
    assert_eq!(waiting.join().unwrap(), Some("s3cret".into()));
}

#[test]
fn giving_up_ends_the_prompt_with_nothing() {
    let (broker, store, seen) = setup();
    let waiting = ask(&broker, "op-1", "Password: ");
    wait_announced(&seen);
    // Remember is ignored when there is no value.
    assert!(broker.answer(7, "op-1", None, true));
    assert_eq!(waiting.join().unwrap(), None);
    assert_eq!(store.get("Password: "), None);
}

#[test]
fn remember_saves_the_value_and_the_next_prompt_does_not_ask() {
    let (broker, store, seen) = setup();
    let waiting = ask(&broker, "op-1", "Password: ");
    wait_announced(&seen);
    broker.answer(7, "op-1", Some("pw".into()), true);
    waiting.join().unwrap();
    assert_eq!(store.get("Password: "), Some("pw".into()));
    // Same text again: answered from the store, the app is not told again.
    assert_eq!(
        broker.prompt(7, "op-2", "Password: ", &|| false),
        Some("pw".into())
    );
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[test]
fn without_remember_nothing_is_saved() {
    let (broker, store, seen) = setup();
    let waiting = ask(&broker, "op-1", "Password: ");
    wait_announced(&seen);
    broker.answer(7, "op-1", Some("pw".into()), false);
    waiting.join().unwrap();
    assert_eq!(store.get("Password: "), None);
}

#[test]
fn an_answer_for_nothing_that_waits_is_reported_stale() {
    let (broker, _store, _seen) = setup();
    assert!(!broker.answer(7, "op-9", Some("x".into()), false));
}

#[test]
fn an_answer_goes_only_to_its_own_repository_and_operation() {
    let (broker, _store, seen) = setup();
    let waiting = ask(&broker, "op-1", "Password: ");
    wait_announced(&seen);
    // Same operation id in another repository, or another operation: not this prompt.
    assert!(!broker.answer(8, "op-1", Some("x".into()), false));
    assert!(!broker.answer(7, "op-2", Some("x".into()), false));
    broker.answer(7, "op-1", Some("right".into()), false);
    assert_eq!(waiting.join().unwrap(), Some("right".into()));
}

#[test]
fn a_stopped_operation_does_not_leave_the_prompt_waiting() {
    let (broker, _store, seen) = setup();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let b = Arc::clone(&broker);
    let waiting =
        std::thread::spawn(move || b.prompt(7, "op-1", "Password: ", &|| flag.load(Ordering::SeqCst)));
    wait_announced(&seen);
    stop.store(true, Ordering::SeqCst);
    assert_eq!(waiting.join().unwrap(), None);
    // Nothing is left behind to answer.
    assert!(!broker.answer(7, "op-1", Some("late".into()), false));
}

#[test]
fn cancel_frees_a_waiting_prompt() {
    let (broker, _store, seen) = setup();
    let waiting = ask(&broker, "op-1", "Password: ");
    wait_announced(&seen);
    broker.cancel(7, "op-1");
    assert_eq!(waiting.join().unwrap(), None);
}

#[test]
fn with_nobody_to_ask_a_prompt_fails_fast() {
    let broker = CredentialBroker::new(Arc::new(MemorySecureStore::default()));
    let start = Instant::now();
    assert_eq!(broker.prompt(1, "op-1", "Password: ", &|| false), None);
    assert!(start.elapsed() < Duration::from_secs(2));
}
