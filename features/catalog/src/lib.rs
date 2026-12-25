//! L3 feature install order: the one place that knows every feature (invariant I4 exempts it).

use std::sync::Arc;

pub use gx_feature_appearance::PlatformName;
use gx_kernel::{InstallError, Kernel};
use gx_platform::KeyValueStore;
use gx_settings_model::InterfaceStyle;

pub use gx_feature_updates::UpdateConfig;

/// Everything the features need from the composition root.
pub struct CatalogDeps {
    /// `settings.json`.
    pub settings: Arc<dyn KeyValueStore>,
    /// `hotkeys.json`.
    pub hotkeys: Arc<dyn KeyValueStore>,
    /// `repositories.json`.
    pub recent: Arc<dyn KeyValueStore>,
    /// `scripts.json`.
    pub scripts: Arc<dyn KeyValueStore>,
    /// `ui.json`: what the screens remember between runs.
    pub ui: Arc<dyn KeyValueStore>,
    /// Running OS.
    pub platform: PlatformName,
    /// Running inside the Windows Subsystem for Linux.
    pub is_wsl: bool,
    /// `GITEXT_INTERFACE_STYLE` override.
    pub style_override: Option<InterfaceStyle>,
    /// Update feed, when the build has one.
    pub updates: Option<UpdateConfig>,
}

/// Installs every feature in dependency-free order (core first, then domain by area).
pub fn install_all(kernel: &mut Kernel, deps: &CatalogDeps) -> Result<(), InstallError> {
    // 1. Core: settings and look first, then keys, recent repositories, scripts, screen preferences, command log.
    kernel.install(&gx_feature_settings::SettingsFeature::new(deps.settings.clone()))?;
    kernel.install(&gx_feature_appearance::AppearanceFeature::new(
        deps.settings.clone(),
        deps.platform,
        deps.style_override,
    ))?;
    let hotkey_platform = if deps.platform == PlatformName::Mac {
        gx_hotkeys_model::HotkeyPlatform::Mac
    } else {
        gx_hotkeys_model::HotkeyPlatform::Other
    };
    kernel.install(&gx_feature_hotkeys::HotkeysFeature::new(
        deps.hotkeys.clone(),
        hotkey_platform,
    ))?;
    kernel.install(&gx_feature_recent::RecentFeature::new(deps.recent.clone()))?;
    kernel.install(&gx_feature_scripts::ScriptsFeature::new(deps.scripts.clone()))?;
    kernel.install(&gx_feature_ui_prefs::UiPrefsFeature::new(deps.ui.clone()))?;
    kernel.install(&gx_feature_command_log::CommandLogFeature)?;
    // 2. Domain: workspace owns sessions, so it goes before everything that reads a repository.
    kernel.install(&gx_feature_workspace::WorkspaceFeature)?;
    // File notifications are unreliable on WSL, so the status is read more often there.
    kernel.install(&if deps.is_wsl {
        gx_feature_status::StatusFeature::for_wsl()
    } else {
        gx_feature_status::StatusFeature::new()
    })?;
    kernel.install(&gx_feature_revisions::RevisionsFeature)?;
    kernel.install(&gx_feature_refs::RefsFeature)?;
    kernel.install(&gx_feature_branches::BranchesFeature)?;
    kernel.install(&gx_feature_files::FilesFeature)?;
    kernel.install(&gx_feature_commit::CommitFeature)?;
    kernel.install(&gx_feature_stash::StashFeature)?;
    kernel.install(&gx_feature_search::SearchFeature)?;
    kernel.install(&gx_feature_history_ops::HistoryOpsFeature)?;
    kernel.install(&gx_feature_reset_clean::ResetCleanFeature)?;
    kernel.install(&gx_feature_repo_tools::RepoToolsFeature)?;
    // 3. Operations before the features that start them.
    kernel.install(&gx_feature_operations::OperationsFeature)?;
    kernel.install(&gx_feature_remote::RemoteFeature)?;
    kernel.install(&gx_feature_external::ExternalFeature)?;
    kernel.install(&gx_feature_updates::UpdatesFeature::new(deps.updates.clone()))?;
    kernel.install(&gx_feature_integration::IntegrationFeature)?;
    Ok(())
}
