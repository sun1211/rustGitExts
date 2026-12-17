//! The store: app slices plus one set of slices per open repository (ARCHITECTURE section 6).
//!
//! Only a command running in the dispatcher can change it (invariant I1): [`Store`] has no public mutators, readers get a
//! [`ReadView`], and a command gets a [`crate::Ctx`], which records what it touched so a failing command can be undone (I2).

use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};

/// A piece of state owned by one feature. `Clone` lets the dispatcher keep the old value while a command runs.
pub trait Slice: Any + Clone + Send + Sync + 'static {}

/// The shared session slice declared in `gx-contracts` (the kernel is the one place that may implement `Slice` for it).
impl Slice for gx_contracts::RepoSessionInfo {}

/// Object-safe view of a slice.
pub(crate) trait AnySlice: Any + Send + Sync {
    fn clone_box(&self) -> Box<dyn AnySlice>;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: Slice> AnySlice for T {
    fn clone_box(&self) -> Box<dyn AnySlice> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Identifies one open repository (the GitExt counterpart of a ShareX "document").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct SessionId(pub u64);

pub(crate) type SliceMap = HashMap<TypeId, Box<dyn AnySlice>>;
/// Builds the initial value of a per-session slice.
pub(crate) type SliceFactory = fn() -> Box<dyn AnySlice>;

/// All state. Cloning is never needed; undo is per touched slice.
pub struct Store {
    pub(crate) version: u64,
    pub(crate) app: SliceMap,
    pub(crate) sessions: BTreeMap<SessionId, SliceMap>,
    pub(crate) active: Option<SessionId>,
    pub(crate) next_session: u64,
    /// Slices every new session starts with.
    pub(crate) session_factories: Vec<(TypeId, SliceFactory)>,
}

impl Store {
    pub(crate) fn new() -> Self {
        Self {
            version: 0,
            app: HashMap::new(),
            sessions: BTreeMap::new(),
            active: None,
            next_session: 1,
            session_factories: Vec::new(),
        }
    }

    pub(crate) fn new_session_slices(&self) -> SliceMap {
        self.session_factories
            .iter()
            .map(|(id, make)| (*id, make()))
            .collect()
    }
}

/// Read-only access to the store, for UI drawing, `enabled` checks and event handlers.
#[derive(Clone, Copy)]
pub struct ReadView<'a> {
    pub(crate) store: &'a Store,
}

impl<'a> ReadView<'a> {
    /// Increments on every committed command.
    pub fn version(&self) -> u64 {
        self.store.version
    }

    /// An app slice.
    pub fn slice<S: Slice>(&self) -> Option<&'a S> {
        self.store
            .app
            .get(&TypeId::of::<S>())
            .and_then(|b| b.as_any().downcast_ref::<S>())
    }

    /// A slice of one repository session.
    pub fn session<S: Slice>(&self, id: SessionId) -> Option<&'a S> {
        self.store
            .sessions
            .get(&id)?
            .get(&TypeId::of::<S>())
            .and_then(|b| b.as_any().downcast_ref::<S>())
    }

    /// The focused repository session.
    pub fn active_session(&self) -> Option<SessionId> {
        self.store.active
    }

    /// True when the session exists.
    pub fn has_session(&self, id: SessionId) -> bool {
        self.store.sessions.contains_key(&id)
    }

    /// The open sessions, in creation order.
    pub fn sessions(&self) -> Vec<SessionId> {
        self.store.sessions.keys().copied().collect()
    }
}
