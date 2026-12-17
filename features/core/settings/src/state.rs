//! The settings slice.

use std::sync::Arc;

use gx_kernel::Slice;
use gx_platform::KeyValueStore;
use gx_settings_model::AppSettings;

use crate::config::ConfigView;

/// App settings, load/save problems and the last loaded git config entries.
#[derive(Clone)]
pub struct SettingsState {
    settings: AppSettings,
    load_error: Option<String>,
    save_error: Option<String>,
    store: Arc<dyn KeyValueStore>,
    config: ConfigView,
}

impl Slice for SettingsState {}

impl SettingsState {
    pub(crate) fn new(
        settings: AppSettings,
        load_error: Option<String>,
        store: Arc<dyn KeyValueStore>,
    ) -> Self {
        Self {
            settings,
            load_error,
            save_error: None,
            store,
            config: ConfigView::default(),
        }
    }

    /// The current settings.
    pub fn settings(&self) -> &AppSettings {
        &self.settings
    }

    /// Why the stored settings could not be read (they were replaced by defaults in memory; the file is untouched).
    pub fn load_error(&self) -> Option<&str> {
        self.load_error.as_deref()
    }

    /// Why the last save failed.
    pub fn save_error(&self) -> Option<&str> {
        self.save_error.as_deref()
    }

    /// The git config entries last loaded for the settings dialog.
    pub fn config(&self) -> &ConfigView {
        &self.config
    }

    pub(crate) fn store(&self) -> Arc<dyn KeyValueStore> {
        Arc::clone(&self.store)
    }

    pub(crate) fn set_settings(&mut self, settings: AppSettings) {
        self.settings = settings;
        // A new update starts clean: an old save error no longer applies.
        self.save_error = None;
    }

    pub(crate) fn set_save_error(&mut self, error: Option<String>) {
        self.save_error = error;
    }

    pub(crate) fn set_config(&mut self, config: ConfigView) {
        self.config = config;
    }
}
