//! The credential broker: connects a git prompt (raised through the askpass bridge) to the person who answers it.
//!
//! Ported: `$SRC` `apps/desktop/src/main/credential-bridge.ts`. Differences: prompts are keyed by the operation that
//! raised them (git asks one thing at a time per operation), and a waiting prompt ends when its operation is stopped
//! (the TS version waited forever).
//!
//! Flow: the operation job calls [`CredentialBroker::prompt`] from the bridge thread; a remembered answer returns at
//! once, otherwise the notifier tells the app (which shows the dialog) and the thread waits until
//! [`CredentialBroker::answer`] arrives, the operation is cancelled, or [`CredentialBroker::cancel`] is called.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::secure_store::SecureStore;

/// How often a waiting prompt looks at its stop flag.
const POLL: Duration = Duration::from_millis(50);

/// Tells the app a prompt waits for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptNotice {
    /// Which open repository (opaque to the platform).
    pub scope: u64,
    /// The operation that is blocked.
    pub operation: String,
    /// The text git printed ("Password for 'https://host': "), or the question asked.
    pub prompt: String,
    /// `credential` (git wants a text) or `script` (a yes or no before a script runs).
    pub kind: &'static str,
}

/// What the app does when a prompt must be shown.
pub type Notifier = Arc<dyn Fn(&PromptNotice) + Send + Sync>;

/// One prompt that waits: `answer` is `Some(Some(value))` when answered, `Some(None)` when given up.
struct Waiting {
    prompt: String,
    answer: Option<Option<String>>,
}

/// Shared by the operation jobs (which wait) and the answer command (which wakes them).
pub struct CredentialBroker {
    store: Arc<dyn SecureStore>,
    notifier: Mutex<Option<Notifier>>,
    pending: Mutex<HashMap<(u64, String), Waiting>>,
    /// Answers given during an operation, by prompt text: git (and the sub-commands it starts, e.g. push negotiation)
    /// may ask the same thing again within one run, and the person must not be asked twice. Dropped by `cancel`.
    given: Mutex<HashMap<(u64, String, String), String>>,
    /// The prompts whose answer is in the store and was used, or saved, by an operation that is still running: what to forget when the
    /// server refuses it. Dropped by `cancel`.
    saved: Mutex<HashSet<(u64, String, String)>>,
    wake: Condvar,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A thread that panicked while holding the lock leaves plain data behind: keep going.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl CredentialBroker {
    /// A broker that remembers answers in `store`.
    pub fn new(store: Arc<dyn SecureStore>) -> Self {
        Self {
            store,
            notifier: Mutex::new(None),
            pending: Mutex::new(HashMap::new()),
            given: Mutex::new(HashMap::new()),
            saved: Mutex::new(HashSet::new()),
            wake: Condvar::new(),
        }
    }

    /// Sets who is told about prompts (the composition root, once the kernel exists).
    pub fn set_notifier(&self, notifier: Notifier) {
        *lock(&self.notifier) = Some(notifier);
    }

    /// Asks for `prompt` on behalf of an operation; `None` = cancelled, so git fails the way it does without credentials.
    /// `stopped` is polled while waiting: a stopped operation must not leave a thread behind.
    pub fn prompt(
        &self,
        scope: u64,
        operation: &str,
        prompt: &str,
        stopped: &dyn Fn() -> bool,
    ) -> Option<String> {
        // 1. A remembered answer never asks again.
        if let Some(saved) = self.store.get(prompt) {
            lock(&self.saved).insert((scope, operation.to_owned(), prompt.to_owned()));
            return Some(saved);
        }
        // 1b. The same question again in the same operation gets the same answer.
        if let Some(again) = lock(&self.given).get(&(scope, operation.to_owned(), prompt.to_owned())) {
            return Some(again.clone());
        }
        self.wait(scope, operation, prompt, "credential", stopped)
    }

    /// Asks a yes or no on behalf of an operation. Never answered from the store or from an earlier answer; a cancel, a stop or
    /// nobody to ask is a no.
    pub fn confirm(&self, scope: u64, operation: &str, question: &str, stopped: &dyn Fn() -> bool) -> bool {
        let answer = self.wait(scope, operation, question, "script", stopped);
        // The answer is for this one question only.
        lock(&self.given).remove(&(scope, operation.to_owned(), question.to_owned()));
        answer.is_some()
    }

    /// Announces one question and waits for its answer.
    fn wait(
        &self,
        scope: u64,
        operation: &str,
        prompt: &str,
        kind: &'static str,
        stopped: &dyn Fn() -> bool,
    ) -> Option<String> {
        let key = (scope, operation.to_owned());
        // 2. Register before telling anyone, so an instant answer finds the entry.
        lock(&self.pending).insert(
            key.clone(),
            Waiting {
                prompt: prompt.to_owned(),
                answer: None,
            },
        );
        let notifier = lock(&self.notifier).clone();
        match notifier {
            Some(notify) => notify(&PromptNotice {
                scope,
                operation: operation.to_owned(),
                prompt: prompt.to_owned(),
                kind,
            }),
            // 3. Nobody to ask: behave as cancelled instead of hanging.
            None => {
                lock(&self.pending).remove(&key);
                return None;
            }
        }
        // 4. Wait for the answer, a stop, or a cancel.
        let mut guard = lock(&self.pending);
        loop {
            match guard.get(&key) {
                Some(Waiting {
                    answer: Some(done), ..
                }) => {
                    let done = done.clone();
                    let text = guard.get(&key).map(|w| w.prompt.clone()).unwrap_or_default();
                    guard.remove(&key);
                    if let Some(value) = &done {
                        lock(&self.given).insert((scope, operation.to_owned(), text), value.clone());
                    }
                    return done;
                }
                // `cancel` removed the entry.
                None => return None,
                Some(_) => {}
            }
            if stopped() {
                guard.remove(&key);
                return None;
            }
            guard = self
                .wake
                .wait_timeout(guard, POLL)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// The person answered (`None` = cancelled). Returns false when nothing waits for it (stale dialog).
    /// With `remember`, a given value goes to the secure store under the prompt text.
    pub fn answer(&self, scope: u64, operation: &str, value: Option<String>, remember: bool) -> bool {
        let mut pending = lock(&self.pending);
        let Some(waiting) = pending.get_mut(&(scope, operation.to_owned())) else {
            return false;
        };
        // 1. Remember first: the answer is on its way to git either way, and a store failure must not block it.
        if let (true, Some(value)) = (remember, value.as_ref()) {
            let _ = self.store.set(&waiting.prompt, value);
            lock(&self.saved).insert((scope, operation.to_owned(), waiting.prompt.clone()));
        }
        waiting.answer = Some(value);
        drop(pending);
        self.wake.notify_all();
        true
    }

    /// The server refused the sign-in of this operation: the saved answers it used are deleted, so that the person is asked again.
    pub fn forget_saved(&self, scope: u64, operation: &str) {
        for (s, o, prompt) in lock(&self.saved).iter() {
            if *s == scope && o == operation {
                // A store that cannot delete leaves the answer: the next attempt fails the same way and tries again.
                let _ = self.store.delete(prompt);
            }
        }
    }

    /// Drops what an operation still waits for (it ended).
    pub fn cancel(&self, scope: u64, operation: &str) {
        lock(&self.pending).remove(&(scope, operation.to_owned()));
        lock(&self.given).retain(|(s, o, _), _| !(*s == scope && o == operation));
        lock(&self.saved).retain(|(s, o, _)| !(*s == scope && o == operation));
        self.wake.notify_all();
    }
}

/// What a job needs to give git an askpass helper: the program git runs, and the broker its prompts go to.
#[derive(Clone)]
pub struct AskpassSetup {
    /// The `gitext` executable, which answers `GIT_ASKPASS` calls ([`crate::run_askpass_client`]).
    pub executable: PathBuf,
    /// Where prompts go.
    pub broker: Arc<CredentialBroker>,
}
