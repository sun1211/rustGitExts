//! The declarative menu description shared by every platform. Ported: $SRC `features/app-menu/spec.ts`.
//!
//! A spec says *what* the menu is; [`crate::build_menu_model`] turns it plus a [`MenuContext`] into a serializable tree.
//! Deviation: `$SRC` holds arbitrary closures for predicates and labels; here they are the closed enums [`Pred`] and
//! [`Label`], so a spec is plain comparable data (and a rule is tested once, in [`Pred::eval`]).

use crate::context::{BranchesMode, InfoPosition, MenuContext, RepoStateKind};
use gx_hotkeys_model::{HotkeyCommand, HotkeyScope};
use serde::Serialize;

/// System roles: the OS supplies the label, shortcut and behavior (macOS native menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum MenuRole {
    #[serde(rename = "about")]
    About,
    #[serde(rename = "services")]
    Services,
    #[serde(rename = "hide")]
    Hide,
    #[serde(rename = "hideOthers")]
    HideOthers,
    #[serde(rename = "unhide")]
    Unhide,
    #[serde(rename = "quit")]
    Quit,
    #[serde(rename = "undo")]
    Undo,
    #[serde(rename = "redo")]
    Redo,
    #[serde(rename = "cut")]
    Cut,
    #[serde(rename = "copy")]
    Copy,
    #[serde(rename = "paste")]
    Paste,
    #[serde(rename = "pasteAndMatchStyle")]
    PasteAndMatchStyle,
    #[serde(rename = "delete")]
    Delete,
    #[serde(rename = "selectAll")]
    SelectAll,
    #[serde(rename = "resetZoom")]
    ResetZoom,
    #[serde(rename = "zoomIn")]
    ZoomIn,
    #[serde(rename = "zoomOut")]
    ZoomOut,
    #[serde(rename = "togglefullscreen")]
    ToggleFullScreen,
    #[serde(rename = "minimize")]
    Minimize,
    #[serde(rename = "zoom")]
    Zoom,
    #[serde(rename = "front")]
    Front,
    #[serde(rename = "window")]
    Window,
    #[serde(rename = "help")]
    Help,
    #[serde(rename = "reload")]
    Reload,
    #[serde(rename = "toggleDevTools")]
    ToggleDevTools,
}

impl MenuRole {
    /// The wire name (also the label fallback of a role item with no label).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::About => "about",
            Self::Services => "services",
            Self::Hide => "hide",
            Self::HideOthers => "hideOthers",
            Self::Unhide => "unhide",
            Self::Quit => "quit",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::Cut => "cut",
            Self::Copy => "copy",
            Self::Paste => "paste",
            Self::PasteAndMatchStyle => "pasteAndMatchStyle",
            Self::Delete => "delete",
            Self::SelectAll => "selectAll",
            Self::ResetZoom => "resetZoom",
            Self::ZoomIn => "zoomIn",
            Self::ZoomOut => "zoomOut",
            Self::ToggleFullScreen => "togglefullscreen",
            Self::Minimize => "minimize",
            Self::Zoom => "zoom",
            Self::Front => "front",
            Self::Window => "window",
            Self::Help => "help",
            Self::Reload => "reload",
            Self::ToggleDevTools => "toggleDevTools",
        }
    }
}

/// A top-level system role (`window`, `help`): the OS appends its own entries (window list, search field).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MenuTopRole {
    Window,
    Help,
}

/// A history-grid column a View item toggles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnName {
    Graph,
    Author,
    Date,
    Id,
}

/// Named predicates so specs read like sentences and each rule is tested once (`when.*` in `$SRC`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pred {
    HasRepo,
    NoRepo,
    /// Nothing in progress: the repo is clean (or none is open).
    CanOperate,
    RepoAndCanOperate,
    IsBisecting,
    CanStartBisect,
    HasConflicts,
    /// A merge/rebase/cherry-pick/revert/am is in progress (bisect does not count).
    InOperation,
    CanContinue,
    CanSkip,
    /// A repository is open and exactly this many commits are selected.
    Selected(u32),
    /// Exactly this many commits are selected, repository or not (the classic menu's inline check).
    SelectedCountIs(u32),
    HasFileSelected,
    NotDetached,
    Not(Box<Pred>),
    All(Vec<Pred>),
    IsDev,
    CanCheckForUpdates,
    BranchesIs(BranchesMode),
    ShowReflog,
    FirstParentOnly,
    ColumnShown(ColumnName),
    ShowLeftPanel,
    ShowLowerPane,
    InfoPositionIs(InfoPosition),
}

impl std::ops::Not for Pred {
    type Output = Pred;
    /// `!self`: true exactly when `self` is false.
    fn not(self) -> Pred {
        Pred::Not(Box::new(self))
    }
}

impl Pred {
    /// Evaluates the predicate over `c`.
    pub fn eval(&self, c: &MenuContext) -> bool {
        use RepoStateKind as K;
        let kind = c.repo_state_kind;
        match self {
            Pred::HasRepo => c.has_repo,
            Pred::NoRepo => !c.has_repo,
            Pred::CanOperate => kind.is_none() || kind == Some(K::Clean),
            Pred::RepoAndCanOperate => c.has_repo && kind == Some(K::Clean),
            Pred::IsBisecting => kind == Some(K::Bisecting),
            Pred::CanStartBisect => c.has_repo && kind != Some(K::Bisecting),
            Pred::HasConflicts => c.has_conflicts,
            Pred::InOperation => {
                c.has_repo && kind.is_some() && kind != Some(K::Clean) && kind != Some(K::Bisecting)
            }
            Pred::CanContinue => Pred::InOperation.eval(c) && !c.has_conflicts,
            Pred::CanSkip => matches!(
                kind,
                Some(K::Rebasing | K::RebasingInteractive | K::ApplyingMailbox)
            ),
            Pred::Selected(count) => c.has_repo && c.selected_count == *count,
            Pred::SelectedCountIs(count) => c.selected_count == *count,
            Pred::HasFileSelected => c.has_repo && c.has_file_selected,
            Pred::NotDetached => c.has_repo && !c.is_detached,
            Pred::Not(inner) => !inner.eval(c),
            Pred::All(all) => all.iter().all(|p| p.eval(c)),
            Pred::IsDev => c.is_dev,
            Pred::CanCheckForUpdates => c.can_check_for_updates,
            Pred::BranchesIs(mode) => c.filter_branches == *mode,
            Pred::ShowReflog => c.show_reflog,
            Pred::FirstParentOnly => c.first_parent_only,
            Pred::ColumnShown(column) => match column {
                ColumnName::Graph => c.columns.graph,
                ColumnName::Author => c.columns.author,
                ColumnName::Date => c.columns.date,
                ColumnName::Id => c.columns.id,
            },
            Pred::ShowLeftPanel => c.show_left_panel,
            Pred::ShowLowerPane => c.show_lower_pane,
            Pred::InfoPositionIs(position) => c.info_position == *position,
        }
    }
}

/// Name of the in-progress operation for labels like "Continue Rebase".
pub fn operation_name(context: &MenuContext) -> Option<&'static str> {
    use RepoStateKind as K;
    match context.repo_state_kind {
        Some(K::Merging) => Some("Merge"),
        Some(K::Rebasing | K::RebasingInteractive) => Some("Rebase"),
        Some(K::CherryPicking) => Some("Cherry Pick"),
        Some(K::Reverting) => Some("Revert"),
        Some(K::ApplyingMailbox) => Some("Patch"),
        _ => None,
    }
}

/// An item label: fixed text or one computed from the context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Label {
    Text(&'static str),
    /// "Hide Sidebar" / "Show Sidebar".
    ToggleSidebar,
    /// "Hide Details" / "Show Details".
    ToggleDetails,
    /// "Continue Rebase" (or "Continue Operation").
    ContinueOperation,
    /// "Skip Rebase" (or "Skip Commit").
    SkipOperation,
    /// "Abort Rebase" (or "Abort Operation").
    AbortOperation,
}

impl Label {
    /// The label text for `c`.
    pub fn resolve(&self, c: &MenuContext) -> String {
        let named = |verb: &str, fallback: &str| format!("{verb} {}", operation_name(c).unwrap_or(fallback));
        match self {
            Label::Text(text) => (*text).to_string(),
            Label::ToggleSidebar => (if c.show_left_panel {
                "Hide Sidebar"
            } else {
                "Show Sidebar"
            })
            .to_string(),
            Label::ToggleDetails => (if c.show_lower_pane {
                "Hide Details"
            } else {
                "Show Details"
            })
            .to_string(),
            Label::ContinueOperation => named("Continue", "Operation"),
            Label::SkipOperation => named("Skip", "Commit"),
            Label::AbortOperation => named("Abort", "Operation"),
        }
    }
}

/// The dynamic lists a menu item can expand into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicList {
    Recent,
    Favorites,
}

/// Checkbox or radio presentation of a checked item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemType {
    Normal,
    Checkbox,
    Radio,
}

/// One entry of a menu spec.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuSpecItem {
    pub id: &'static str,
    pub label: Option<Label>,
    pub separator: bool,
    pub icon: Option<&'static str>,
    pub command: Option<&'static str>,
    pub args: Option<&'static [&'static str]>,
    /// Keymap command whose binding is shown (and, natively, becomes the accelerator).
    pub hotkey: Option<HotkeyCommand>,
    pub hotkey_scope: Option<HotkeyScope>,
    /// Display-only shortcut text for items that are not in the keymap.
    pub static_shortcut: Option<&'static str>,
    pub role: Option<MenuRole>,
    pub enabled: Option<Pred>,
    pub hidden: Option<Pred>,
    pub checked: Option<Pred>,
    pub radio: bool,
    pub children: Option<Vec<MenuSpecItem>>,
    pub dynamic: Option<DynamicList>,
}

impl MenuSpecItem {
    /// An item with just an id.
    pub fn new(id: &'static str) -> Self {
        Self {
            id,
            label: None,
            separator: false,
            icon: None,
            command: None,
            args: None,
            hotkey: None,
            hotkey_scope: None,
            static_shortcut: None,
            role: None,
            enabled: None,
            hidden: None,
            checked: None,
            radio: false,
            children: None,
            dynamic: None,
        }
    }
    pub fn label(mut self, text: &'static str) -> Self {
        self.label = Some(Label::Text(text));
        self
    }
    pub fn computed_label(mut self, label: Label) -> Self {
        self.label = Some(label);
        self
    }
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn cmd(mut self, command: &'static str) -> Self {
        self.command = Some(command);
        self
    }
    pub fn args(mut self, args: &'static [&'static str]) -> Self {
        self.args = Some(args);
        self
    }
    pub fn hotkey(mut self, command: HotkeyCommand) -> Self {
        self.hotkey = Some(command);
        self
    }
    pub fn scope(mut self, scope: HotkeyScope) -> Self {
        self.hotkey_scope = Some(scope);
        self
    }
    pub fn shortcut(mut self, text: &'static str) -> Self {
        self.static_shortcut = Some(text);
        self
    }
    pub fn role(mut self, role: MenuRole) -> Self {
        self.role = Some(role);
        self
    }
    pub fn enabled(mut self, pred: Pred) -> Self {
        self.enabled = Some(pred);
        self
    }
    pub fn hidden(mut self, pred: Pred) -> Self {
        self.hidden = Some(pred);
        self
    }
    pub fn checked(mut self, pred: Pred) -> Self {
        self.checked = Some(pred);
        self
    }
    pub fn radio(mut self) -> Self {
        self.radio = true;
        self
    }
    pub fn children(mut self, children: Vec<MenuSpecItem>) -> Self {
        self.children = Some(children);
        self
    }
    pub fn dynamic(mut self, list: DynamicList) -> Self {
        self.dynamic = Some(list);
        self
    }
}

/// A separator entry.
pub fn sep(id: &'static str) -> MenuSpecItem {
    let mut item = MenuSpecItem::new(id);
    item.separator = true;
    item
}

/// One top-level menu.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuSpecMenu {
    pub id: &'static str,
    pub label: &'static str,
    pub role: Option<MenuTopRole>,
    pub items: Vec<MenuSpecItem>,
    pub hidden: Option<Pred>,
}

impl MenuSpecMenu {
    /// A menu with items and no role / hidden rule.
    pub fn new(id: &'static str, label: &'static str, items: Vec<MenuSpecItem>) -> Self {
        Self {
            id,
            label,
            role: None,
            items,
            hidden: None,
        }
    }
    pub fn role(mut self, role: MenuTopRole) -> Self {
        self.role = Some(role);
        self
    }
    pub fn hidden(mut self, pred: Pred) -> Self {
        self.hidden = Some(pred);
        self
    }
}

/// A whole menu bar.
pub type MenuSpec = Vec<MenuSpecMenu>;
