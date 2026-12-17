//! Features: the unit of installation. A feature declares its slices, commands, subscriptions, contributions and
//! strings in `install`; the kernel refuses duplicates (invariant I4: features never reference each other, only command
//! ids and events).

use std::any::TypeId;
use std::marker::PhantomData;
use std::sync::Arc;

use serde_json::Value;

use crate::command::{Command, CommandRequest, Event, Registered, Typed};
use crate::error::InstallError;
use crate::kernel::Kernel;
use crate::store::{ReadView, Slice};

/// Core features hold app-wide data; domain features hold repository data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureKind {
    /// settings, hotkeys, scripts, recent, command-log, appearance.
    Core,
    /// workspace, revisions, commit, remote...
    Domain,
}

/// A feature.
pub trait Feature: Send + Sync + 'static {
    /// Unique id, such as `commit`.
    fn id(&self) -> &'static str;
    /// Core or domain.
    fn kind(&self) -> FeatureKind;
    /// Declares everything the feature contributes.
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError>;
}

/// Reacts to an event after its commit; returns commands to run next (origin `Event`).
pub type EventHandler = Arc<dyn Fn(&ReadView<'_>, &Event) -> Vec<CommandRequest> + Send + Sync>;

pub(crate) struct Subscription {
    pub(crate) event: String,
    pub(crate) handler: EventHandler,
}

/// What a feature uses to declare itself.
pub struct Installer<'a> {
    pub(crate) kernel: &'a mut Kernel,
}

impl Installer<'_> {
    /// An app slice with its initial value.
    pub fn slice<S: Slice>(&mut self, initial: S) -> Result<(), InstallError> {
        let tid = TypeId::of::<S>();
        if self.kernel.store.app.contains_key(&tid) {
            return Err(InstallError::DuplicateSlice(std::any::type_name::<S>()));
        }
        self.kernel.store.app.insert(tid, Box::new(initial));
        Ok(())
    }

    /// A slice every repository session starts with, built with `S::default()`.
    pub fn session_slice<S: Slice + Default>(&mut self) -> Result<(), InstallError> {
        fn factory<S: Slice + Default>() -> Box<dyn crate::store::AnySlice> {
            Box::new(S::default())
        }
        let tid = TypeId::of::<S>();
        if self.kernel.store.session_factories.iter().any(|(t, _)| *t == tid) {
            return Err(InstallError::DuplicateSlice(std::any::type_name::<S>()));
        }
        self.kernel.store.session_factories.push((tid, factory::<S>));
        Ok(())
    }

    /// A command; its id must be unique.
    pub fn command<C: Command>(&mut self) -> Result<(), InstallError> {
        if self.kernel.registry.contains_key(C::ID) {
            return Err(InstallError::DuplicateCommand(C::ID.to_owned()));
        }
        self.kernel
            .registry
            .insert(C::ID.to_owned(), Registered(Arc::new(Typed::<C>(PhantomData))));
        Ok(())
    }

    /// Reacts to an event after its commit. Handlers run in install order.
    pub fn subscribe(&mut self, event: &str, handler: EventHandler) {
        self.kernel.subscriptions.push(Subscription {
            event: event.to_owned(),
            handler,
        });
    }

    /// Adds metadata to a contribution point (`menu`, `panel`, `settings-page`...); the UI layer reads it.
    pub fn contribute(&mut self, point: &'static str, item: Value) {
        self.kernel.contributions.entry(point).or_default().push(item);
    }

    /// Registers catalogue strings (English).
    pub fn strings(&mut self, entries: &[(&str, &str)]) {
        for (key, text) in entries {
            self.kernel.i18n.add(key, text);
        }
    }
}
