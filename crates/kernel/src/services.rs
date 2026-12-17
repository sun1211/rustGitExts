//! The platform pieces a job or an effect may use, registered once by the composition root (a type map).

use std::any::{Any, TypeId};
use std::collections::HashMap;

/// Services by type. Store cheap handles (`Arc<dyn Trait>`) and fetch them with the same type.
#[derive(Default)]
pub struct Services {
    map: HashMap<TypeId, Box<dyn Any + Send + Sync>>,
}

impl Services {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `value` under its own type (a second value of the same type replaces the first).
    pub fn insert<T: Clone + Send + Sync + 'static>(&mut self, value: T) {
        self.map.insert(TypeId::of::<T>(), Box::new(value));
    }

    /// A clone of the registered value, e.g. `get::<Arc<dyn KeyValueStore>>()`.
    pub fn get<T: Clone + Send + Sync + 'static>(&self) -> Option<T> {
        self.map
            .get(&TypeId::of::<T>())
            .and_then(|b| b.downcast_ref::<T>())
            .cloned()
    }
}
