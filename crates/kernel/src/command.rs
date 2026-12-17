//! Commands: the only way state changes (invariant I1). A command validates its parameters, changes its own slices,
//! emits events, records effects and requests jobs; it never does I/O (I6).

use std::any::{Any, TypeId};
use std::sync::Arc;

use gx_contracts::{Message, Origin};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::error::CommandError;
use crate::jobs::JobSpec;
use crate::store::{AnySlice, ReadView, SessionId, Slice, SliceMap, Store};

/// A request to run a command, from any entry point (UI, watcher, timer, askpass, job completion, control channel).
#[derive(Debug, Clone, PartialEq)]
pub struct CommandRequest {
    /// Command id, such as `commit.create`.
    pub id: String,
    /// Parameters as JSON (decoded into the command's own type).
    pub params: Value,
    /// Where the request came from.
    pub origin: Origin,
    /// The repository session it targets; `None` means the active one for repo-scoped commands.
    pub repo: Option<SessionId>,
}

impl CommandRequest {
    /// A request with no parameters and no explicit repository.
    pub fn new(id: impl Into<String>, origin: Origin) -> Self {
        Self {
            id: id.into(),
            params: Value::Null,
            origin,
            repo: None,
        }
    }

    /// Sets the parameters.
    #[must_use]
    pub fn with_params(mut self, params: Value) -> Self {
        self.params = params;
        self
    }

    /// Targets a repository session.
    #[must_use]
    pub fn on_repo(mut self, repo: SessionId) -> Self {
        self.repo = Some(repo);
        self
    }
}

/// What the rest of the app may know about a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandMeta {
    /// Catalogue key of its label.
    pub label_key: &'static str,
    /// Origins allowed to run it; empty means every origin.
    pub origins: &'static [Origin],
    /// Needs a repository session (the request's, or the active one).
    pub repo_scoped: bool,
    /// Throws away work that cannot be recovered; the UI asks first.
    pub destructive: bool,
    /// Changes the repository's state (an operation).
    pub changes_repo: bool,
}

impl CommandMeta {
    /// Allowed from every origin, not repo-scoped, not destructive.
    pub const fn basic(label_key: &'static str) -> Self {
        Self {
            label_key,
            origins: &[],
            repo_scoped: false,
            destructive: false,
            changes_repo: false,
        }
    }
}

/// A side effect that runs after the commit (write a file, open a path, launch a tool). It may return a command that
/// reports its result.
pub type EffectFn = Box<dyn FnOnce(&crate::services::Services) -> Option<CommandRequest> + Send>;

/// A recorded effect.
pub struct Effect {
    /// Name for logs and tests.
    pub name: &'static str,
    /// The work.
    pub run: EffectFn,
}

/// A fact about a committed change; handlers react after the commit.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Event name, such as `RepoOpened`.
    pub name: String,
    /// The repository it is about, if any.
    pub repo: Option<SessionId>,
    /// Details.
    pub payload: Value,
}

/// A command. `run` writes only its own slices.
pub trait Command: Send + Sync + 'static {
    /// Unique, namespaced id.
    const ID: &'static str;
    /// Decoded parameters.
    type Params: DeserializeOwned + Send + 'static;
    /// Result, returned to the caller.
    type Output: Serialize;
    /// Metadata for menus, hotkeys and policy.
    fn metadata() -> CommandMeta;
    /// Why the command cannot run now (RepoState gating lives here).
    fn enabled(
        _view: &ReadView<'_>,
        _repo: Option<SessionId>,
        _params: &Self::Params,
    ) -> Result<(), Message> {
        Ok(())
    }
    /// Does the work in the store. No I/O.
    fn run(ctx: &mut Ctx<'_>, params: Self::Params) -> Result<Self::Output, CommandError>;
}

/// The object-safe form the registry stores.
pub(crate) trait DynCommand: Send + Sync {
    fn meta(&self) -> CommandMeta;
    fn decode(&self, params: &Value) -> Result<Box<dyn Any + Send>, CommandError>;
    fn enabled(&self, view: &ReadView<'_>, repo: Option<SessionId>, params: &dyn Any) -> Result<(), Message>;
    fn run(&self, ctx: &mut Ctx<'_>, params: Box<dyn Any + Send>) -> Result<Value, CommandError>;
}

pub(crate) struct Typed<C: Command>(pub(crate) std::marker::PhantomData<C>);

impl<C: Command> DynCommand for Typed<C> {
    fn meta(&self) -> CommandMeta {
        C::metadata()
    }
    fn decode(&self, params: &Value) -> Result<Box<dyn Any + Send>, CommandError> {
        // A command without parameters accepts `null` as the unit/empty value.
        let decoded: C::Params =
            serde_json::from_value(params.clone()).map_err(|e| CommandError::InvalidParams(e.to_string()))?;
        Ok(Box::new(decoded))
    }
    fn enabled(&self, view: &ReadView<'_>, repo: Option<SessionId>, params: &dyn Any) -> Result<(), Message> {
        match params.downcast_ref::<C::Params>() {
            Some(p) => C::enabled(view, repo, p),
            None => Ok(()),
        }
    }
    fn run(&self, ctx: &mut Ctx<'_>, params: Box<dyn Any + Send>) -> Result<Value, CommandError> {
        let params = params
            .downcast::<C::Params>()
            .map_err(|_| CommandError::Internal("params type".into()))?;
        let output = C::run(ctx, *params)?;
        serde_json::to_value(output).map_err(|e| CommandError::Internal(e.to_string()))
    }
}

/// Where a slice lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Scope {
    App,
    Session(SessionId),
}

/// What undoes one change.
enum Undo {
    Slice(Scope, TypeId, Box<dyn AnySlice>),
    SessionCreated(SessionId),
    SessionClosed(SessionId, SliceMap),
    Active(Option<SessionId>),
}

/// The context a command runs in: the store (with undo), and the recorders for events, effects, jobs and follow-ups.
pub struct Ctx<'a> {
    pub(crate) store: &'a mut Store,
    undo: Vec<Undo>,
    touched: Vec<(Scope, TypeId)>,
    pub(crate) events: Vec<Event>,
    pub(crate) effects: Vec<Effect>,
    pub(crate) jobs: Vec<JobSpec>,
    pub(crate) follow_ups: Vec<CommandRequest>,
    pub(crate) timers: Vec<TimerOp>,
    origin: Origin,
    repo: Option<SessionId>,
    now_ms: i64,
}

/// Everything a finished command leaves behind, applied only if it succeeded.
pub(crate) struct Outbox {
    pub(crate) events: Vec<Event>,
    pub(crate) effects: Vec<Effect>,
    pub(crate) jobs: Vec<JobSpec>,
    pub(crate) follow_ups: Vec<CommandRequest>,
    pub(crate) timers: Vec<TimerOp>,
}

/// A timer change a command asked for; applied after the commit, in order.
pub(crate) enum TimerOp {
    /// Set (or replace) the timer named `key`.
    Set {
        key: String,
        after_ms: i64,
        every_ms: Option<i64>,
        request: CommandRequest,
    },
    /// Cancel the timer named `key`.
    Cancel { key: String },
}

impl<'a> Ctx<'a> {
    pub(crate) fn new(store: &'a mut Store, origin: Origin, repo: Option<SessionId>, now_ms: i64) -> Self {
        Self {
            store,
            undo: Vec::new(),
            touched: Vec::new(),
            events: Vec::new(),
            effects: Vec::new(),
            jobs: Vec::new(),
            follow_ups: Vec::new(),
            timers: Vec::new(),
            origin,
            repo,
            now_ms,
        }
    }

    /// Restores every touched slice, session and the active session; drops events, effects, jobs and follow-ups.
    pub(crate) fn rollback(mut self) {
        while let Some(undo) = self.undo.pop() {
            match undo {
                Undo::Slice(Scope::App, tid, old) => {
                    self.store.app.insert(tid, old);
                }
                Undo::Slice(Scope::Session(id), tid, old) => {
                    if let Some(map) = self.store.sessions.get_mut(&id) {
                        map.insert(tid, old);
                    }
                }
                Undo::SessionCreated(id) => {
                    self.store.sessions.remove(&id);
                    self.store.next_session = self.store.next_session.min(id.0);
                }
                Undo::SessionClosed(id, map) => {
                    self.store.sessions.insert(id, map);
                }
                Undo::Active(previous) => self.store.active = previous,
            }
        }
    }

    /// Takes what the command recorded (after a successful run).
    pub(crate) fn into_outbox(self) -> Outbox {
        Outbox {
            events: self.events,
            effects: self.effects,
            jobs: self.jobs,
            follow_ups: self.follow_ups,
            timers: self.timers,
        }
    }

    /// Where the request came from.
    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// The session the request targets (its own, or the active one).
    pub fn repo(&self) -> Option<SessionId> {
        self.repo
    }

    /// The clock reading at dispatch (commands never read the clock themselves).
    pub fn now_ms(&self) -> i64 {
        self.now_ms
    }

    /// A read view of the current (possibly half-changed) state.
    pub fn view(&self) -> ReadView<'_> {
        ReadView { store: self.store }
    }

    fn missing(name: &str) -> CommandError {
        CommandError::Internal(format!("slice not installed: {name}"))
    }

    /// Reads an app slice.
    pub fn slice<S: Slice>(&self) -> Result<&S, CommandError> {
        self.view()
            .slice::<S>()
            .ok_or_else(|| Self::missing(std::any::type_name::<S>()))
    }

    /// Changes an app slice (the old value is kept until the command succeeds).
    pub fn slice_mut<S: Slice>(&mut self) -> Result<&mut S, CommandError> {
        let tid = TypeId::of::<S>();
        self.touch(Scope::App, tid)?;
        self.store
            .app
            .get_mut(&tid)
            .and_then(|b| b.as_any_mut().downcast_mut::<S>())
            .ok_or_else(|| Self::missing(std::any::type_name::<S>()))
    }

    /// Reads a slice of a repository session.
    pub fn session<S: Slice>(&self, id: SessionId) -> Result<&S, CommandError> {
        self.view()
            .session::<S>(id)
            .ok_or_else(|| Self::missing(std::any::type_name::<S>()))
    }

    /// Changes a slice of a repository session.
    pub fn session_mut<S: Slice>(&mut self, id: SessionId) -> Result<&mut S, CommandError> {
        let tid = TypeId::of::<S>();
        self.touch(Scope::Session(id), tid)?;
        self.store
            .sessions
            .get_mut(&id)
            .and_then(|m| m.get_mut(&tid))
            .and_then(|b| b.as_any_mut().downcast_mut::<S>())
            .ok_or_else(|| Self::missing(std::any::type_name::<S>()))
    }

    /// Keeps a copy of the slice the first time this command changes it.
    fn touch(&mut self, scope: Scope, tid: TypeId) -> Result<(), CommandError> {
        if self.touched.contains(&(scope, tid)) {
            return Ok(());
        }
        let existing = match scope {
            Scope::App => self.store.app.get(&tid),
            Scope::Session(id) => self.store.sessions.get(&id).and_then(|m| m.get(&tid)),
        };
        let Some(existing) = existing else {
            return Err(CommandError::Internal("slice or session not found".into()));
        };
        let copy = existing.clone_box();
        self.undo.push(Undo::Slice(scope, tid, copy));
        self.touched.push((scope, tid));
        Ok(())
    }

    /// Opens a repository session with every session slice at its initial value; it becomes the active one.
    pub fn create_session(&mut self) -> SessionId {
        let id = SessionId(self.store.next_session);
        self.store.next_session += 1;
        let slices = self.store.new_session_slices();
        self.store.sessions.insert(id, slices);
        self.undo.push(Undo::SessionCreated(id));
        self.set_active(Some(id));
        id
    }

    /// Drops a repository session. The active session falls back to `None` when it was this one.
    pub fn close_session(&mut self, id: SessionId) -> bool {
        let Some(slices) = self.store.sessions.remove(&id) else {
            return false;
        };
        self.undo.push(Undo::SessionClosed(id, slices));
        if self.store.active == Some(id) {
            self.set_active(None);
        }
        true
    }

    /// Focuses a session.
    pub fn set_active(&mut self, id: Option<SessionId>) {
        self.undo.push(Undo::Active(self.store.active));
        self.store.active = id;
    }

    /// Emits an event; handlers see it after the commit, never when the command fails.
    pub fn emit(&mut self, name: &str, repo: Option<SessionId>, payload: Value) {
        self.events.push(Event {
            name: name.to_owned(),
            repo,
            payload,
        });
    }

    /// Records an effect to run after the commit.
    pub fn effect(
        &mut self,
        name: &'static str,
        run: impl FnOnce(&crate::services::Services) -> Option<CommandRequest> + Send + 'static,
    ) {
        self.effects.push(Effect {
            name,
            run: Box::new(run),
        });
    }

    /// Requests a job; it starts after the commit.
    pub fn spawn(&mut self, job: JobSpec) {
        self.jobs.push(job);
    }

    /// Queues a follow-up command, run after this one commits (same pipeline and policy).
    pub fn enqueue(&mut self, request: CommandRequest) {
        self.follow_ups.push(request);
    }

    /// Runs `request` (origin forced to `Timer`) once, `after` from now. A timer with the same `key` is replaced.
    /// Applied after the commit: a failed command sets no timer.
    pub fn timer_after(&mut self, key: &str, after: std::time::Duration, request: CommandRequest) {
        // 1. Milliseconds, saturating (a huge duration never wraps to a negative, i.e. "already due", time).
        let after_ms = i64::try_from(after.as_millis()).unwrap_or(i64::MAX);
        // 2. Recorded, not applied: the kernel applies it once the command committed.
        self.timers.push(TimerOp::Set {
            key: key.to_owned(),
            after_ms,
            every_ms: None,
            request,
        });
    }

    /// Runs `request` every `every` (first run after one period). A timer with the same `key` is replaced.
    pub fn timer_every(&mut self, key: &str, every: std::time::Duration, request: CommandRequest) {
        // 1. Milliseconds (the scheduler clamps a zero period to 1 ms, so it cannot spin).
        let every_ms = i64::try_from(every.as_millis()).unwrap_or(i64::MAX);
        // 2. Recorded, not applied.
        self.timers.push(TimerOp::Set {
            key: key.to_owned(),
            after_ms: every_ms,
            every_ms: Some(every_ms),
            request,
        });
    }

    /// Cancels the timer named `key` (nothing happens when there is none).
    pub fn cancel_timer(&mut self, key: &str) {
        self.timers.push(TimerOp::Cancel { key: key.to_owned() });
    }
}

/// A registered command with its metadata.
#[derive(Clone)]
pub(crate) struct Registered(pub(crate) Arc<dyn DynCommand>);
