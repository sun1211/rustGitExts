//! L1 library menu-model: the declarative menu specs (macOS and classic), the context snapshot and the builder that
//! turns them into a serializable menu tree (architect §4.3 `features/app-menu`). Ported: $SRC
//! packages/core/src/features/app-menu/*. Pure: no UI, no windowing; shells render the tree it returns.

mod context;
mod hotkey_map;
mod mac_spec;
mod model;
mod spec;
mod windows_spec;

pub use context::{
    derive_menu_context, empty_menu_context, menu_context_equals, recent_label, to_menu_recents,
    BranchesMode, InfoPosition, MenuColumns, MenuContext, MenuContextInput, MenuFilterInput, MenuLayoutInput,
    MenuRecentEntry, RecentSource, RepoStateKind,
};
pub use hotkey_map::{hotkey_to_app_command, is_handled_by_native_menu, menu_hotkey_commands};
pub use mac_spec::mac_menu_spec;
pub use model::{build_menu_model, flatten_model, tidy_separators, MenuModelMenu, MenuModelNode, NodeKind};
pub use spec::{
    operation_name, sep, ColumnName, DynamicList, ItemType, Label, MenuRole, MenuSpec, MenuSpecItem,
    MenuSpecMenu, MenuTopRole, Pred,
};
pub use windows_spec::windows_menu_spec;
