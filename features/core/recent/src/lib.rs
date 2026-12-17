//! L3 core feature `recent`: recent and favourite repositories, with dashboard categories (`repositories.json`, key
//! `gitext.repoHistory`). Ported: `$SRC` `packages/core/src/services/repo-history-service.ts` and the service-map
//! methods `getRecentRepos`, `removeRecentRepo`, `setRepoFavorite`, `setRepoCategory`, `renameRepoCategory`,
//! `clearRecentRepos`. `recordOpened` is called by the workspace feature when a repository opens.
//!
//! Decisions (recorded for review): reading is [`RecentState::recent`] (a selector); clearing everything also emits
//! `Recent.Cleared` so the shell can clear the OS "recent documents" list (the `clearRecentDocuments` hook of
//! `$SRC`); a command that changes nothing (unknown path) writes nothing.

use std::sync::Arc;

use gx_contracts::Origin;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    Slice,
};
use gx_platform::KeyValueStore;
use gx_repo_model::history::{
    decode_repo_history, encode_repo_history, get_recent_repos, record_repo_opened, remove_repo_from_history,
    rename_repo_category, set_repo_category, set_repo_favorite, RepoHistoryEntry,
};
use serde::Deserialize;
use serde_json::{Number, Value};

/// The key of the history inside `repositories.json` (as in `$SRC`).
pub const STORAGE_KEY: &str = "gitext.repoHistory";
/// Emitted after the list changed.
pub const CHANGED_EVENT: &str = "Recent.Changed";
/// Emitted after every non-pinned repository was forgotten (the shell clears the OS recent-documents list).
pub const CLEARED_EVENT: &str = "Recent.Cleared";

/// The feature.
pub struct RecentFeature {
    store: Arc<dyn KeyValueStore>,
}

impl RecentFeature {
    /// Reads the stored history now; nothing is written until the first change.
    pub fn new(store: Arc<dyn KeyValueStore>) -> Self {
        Self { store }
    }
}

/// The history list and the store handle.
#[derive(Clone)]
pub struct RecentState {
    entries: Vec<RepoHistoryEntry>,
    save_error: Option<String>,
    store: Arc<dyn KeyValueStore>,
}

impl Slice for RecentState {}

impl RecentState {
    /// Favourites first, then by last opened (newest first), at most `limit` entries.
    pub fn recent(&self, limit: usize) -> Vec<RepoHistoryEntry> {
        get_recent_repos(&self.entries, limit)
    }

    /// Every entry, in the same order as `recent`.
    pub fn all(&self) -> Vec<RepoHistoryEntry> {
        get_recent_repos(&self.entries, usize::MAX)
    }

    /// Why the last save failed.
    pub fn save_error(&self) -> Option<&str> {
        self.save_error.as_deref()
    }
}

impl Feature for RecentFeature {
    fn id(&self) -> &'static str {
        "recent"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Core
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        // Missing, malformed or not an array gives an empty list; malformed entries are dropped (the model decides).
        let entries = decode_repo_history(self.store.get(STORAGE_KEY).as_deref());
        installer.slice(RecentState {
            entries,
            save_error: None,
            store: Arc::clone(&self.store),
        })?;
        installer.command::<RecordOpened>()?;
        installer.command::<Remove>()?;
        installer.command::<SetFavorite>()?;
        installer.command::<SetCategory>()?;
        installer.command::<RenameCategory>()?;
        installer.command::<Clear>()?;
        installer.command::<SaveFailed>()?;
        // The workspace feature announces a repository that opened; `$SRC` `WorkspaceService.openRepository` called
        // `history.recordOpened` itself. Only the event name and its `path` payload are shared (I4).
        installer.subscribe(
            "Workspace.RepoOpened",
            Arc::new(|_view, event| {
                // 1. No usable path in the payload: nothing to record.
                let Some(path) = event.payload.get("path").and_then(Value::as_str) else {
                    return Vec::new();
                };
                // 2. Record it first in the list.
                vec![CommandRequest::new(RecordOpened::ID, Origin::Event).with_params(Value::from(path))]
            }),
        );
        Ok(())
    }
}

/// Replaces the list; writes only when it changed.
fn replace(ctx: &mut Ctx<'_>, next: Vec<RepoHistoryEntry>) -> Result<bool, CommandError> {
    let state = ctx.slice_mut::<RecentState>()?;
    if state.entries == next {
        return Ok(false);
    }
    state.entries = next;
    state.save_error = None;
    let (text, store) = (encode_repo_history(&state.entries), Arc::clone(&state.store));
    ctx.effect("recent.persist", move |_services| {
        match store.set(STORAGE_KEY, &text) {
            Ok(()) => None,
            Err(error) => Some(
                CommandRequest::new(SaveFailed::ID, Origin::Event)
                    .with_params(Value::String(error.to_string())),
            ),
        }
    });
    ctx.emit(CHANGED_EVENT, None, Value::Null);
    Ok(true)
}

/// `recent.recordOpened`: puts the repository first with the current time.
struct RecordOpened;

impl Command for RecordOpened {
    const ID: &'static str = "recent.recordOpened";
    type Params = String;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("recent.recordOpened")
    }
    fn run(ctx: &mut Ctx<'_>, path: String) -> Result<(), CommandError> {
        let now = Number::from(ctx.now_ms());
        let next = record_repo_opened(&ctx.slice::<RecentState>()?.entries, &path, now);
        replace(ctx, next)?;
        Ok(())
    }
}

/// `recent.remove` (`removeRecentRepo`).
struct Remove;

impl Command for Remove {
    const ID: &'static str = "recent.remove";
    type Params = String;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("recent.remove")
    }
    fn run(ctx: &mut Ctx<'_>, path: String) -> Result<(), CommandError> {
        let next = remove_repo_from_history(&ctx.slice::<RecentState>()?.entries, &path);
        replace(ctx, next)?;
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FavoriteParams {
    path: String,
    favorite: bool,
}

/// `recent.setFavorite` (`setRepoFavorite`).
struct SetFavorite;

impl Command for SetFavorite {
    const ID: &'static str = "recent.setFavorite";
    type Params = FavoriteParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("recent.setFavorite")
    }
    fn run(ctx: &mut Ctx<'_>, p: FavoriteParams) -> Result<(), CommandError> {
        let next = set_repo_favorite(&ctx.slice::<RecentState>()?.entries, &p.path, p.favorite);
        replace(ctx, next)?;
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct CategoryParams {
    path: String,
    /// `None` or empty puts the repository back to "ungrouped".
    #[serde(default)]
    category: Option<String>,
}

/// `recent.setCategory` (`setRepoCategory`).
struct SetCategory;

impl Command for SetCategory {
    const ID: &'static str = "recent.setCategory";
    type Params = CategoryParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("recent.setCategory")
    }
    fn run(ctx: &mut Ctx<'_>, p: CategoryParams) -> Result<(), CommandError> {
        let next = set_repo_category(
            &ctx.slice::<RecentState>()?.entries,
            &p.path,
            p.category.as_deref(),
        );
        replace(ctx, next)?;
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct RenameParams {
    from: String,
    to: String,
}

/// `recent.renameCategory` (`renameRepoCategory`).
struct RenameCategory;

impl Command for RenameCategory {
    const ID: &'static str = "recent.renameCategory";
    type Params = RenameParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("recent.renameCategory")
    }
    fn run(ctx: &mut Ctx<'_>, p: RenameParams) -> Result<(), CommandError> {
        let next = rename_repo_category(&ctx.slice::<RecentState>()?.entries, &p.from, &p.to);
        replace(ctx, next)?;
        Ok(())
    }
}

/// `recent.clear` (`clearRecentRepos`): with a category, forgets that group; without, forgets every repository that
/// is not pinned.
struct Clear;

impl Command for Clear {
    const ID: &'static str = "recent.clear";
    type Params = Option<String>;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            destructive: true,
            ..CommandMeta::basic("recent.clear")
        }
    }
    fn run(ctx: &mut Ctx<'_>, category: Option<String>) -> Result<(), CommandError> {
        let next: Vec<RepoHistoryEntry> = ctx
            .slice::<RecentState>()?
            .entries
            .iter()
            .filter(|entry| match &category {
                None => entry.is_favorite,
                Some(name) => entry.category.as_deref() != Some(name.as_str()),
            })
            .cloned()
            .collect();
        replace(ctx, next)?;
        // The OS list follows only a full clear (as in `$SRC`).
        if category.is_none() {
            ctx.emit(CLEARED_EVENT, None, Value::Null);
        }
        Ok(())
    }
}

/// `recent.saveFailed`: only the persist effect sends it.
struct SaveFailed;

impl Command for SaveFailed {
    const ID: &'static str = "recent.saveFailed";
    type Params = String;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..CommandMeta::basic("recent.saveFailed")
        }
    }
    fn run(ctx: &mut Ctx<'_>, reason: String) -> Result<(), CommandError> {
        ctx.slice_mut::<RecentState>()?.save_error = Some(reason);
        Ok(())
    }
}
