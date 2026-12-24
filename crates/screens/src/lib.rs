//! Screens drawn from kernel state. A screen reads a `ReadView`, draws widgets and returns [`Intent`]s;
//! it never mutates state and never calls the platform.

use serde_json::Value;

pub mod about_dialogs;
pub mod alert_dialog;
pub mod app_commands;
pub mod archive_dialog;
pub mod blame_dialog;
pub mod branch_dialogs;
pub mod browse;
pub mod browse_filter;
pub mod browse_layout;
pub mod checkout_dialog;
pub mod checkout_revision_dialog;
pub mod cherry_pick_dialog;
pub mod choose_commit_dialog;
pub mod clone_dialog;
pub mod command_log_window;
pub mod commit_context;
pub mod commit_dialog;
pub mod commit_hover;
pub mod commit_info_menu;
pub mod commit_keys;
pub mod commit_messages;
pub mod commit_model;
pub mod commit_options;
pub mod commit_patch;
pub mod compare_branch_dialog;
pub mod compare_dialog;
pub mod confirm_dialog;
pub mod conflicts_dialog;
pub mod credential_dialog;
pub mod dashboard;
pub mod dashboard_menu;
pub mod delete_branch_dialog;
pub mod delete_remote_dialog;
pub mod delete_tag_dialog;
pub mod diff_file_menu;
pub mod diff_model;
pub mod diff_tab;
pub mod file_grouping;
pub mod file_history_dialog;
pub mod file_rows;
pub mod file_tree_model;
pub mod file_tree_tab;
pub mod file_viewer;
pub mod focus_check;
pub mod go_to_commit_dialog;
pub mod graph_paint;
pub mod grep_dialog;
pub mod grid_columns;
pub mod grid_menu;
pub mod grid_model;
pub mod head_jump;
pub mod hotkey_dispatch;
pub mod init_dialog;
pub mod left_menu;
pub mod left_panel;
pub mod load_burst;
pub(crate) mod loading;
pub mod lower_model;
pub mod lower_pane;
pub mod menu;
pub mod menu_dialogs;
pub mod merge_dialog;
pub mod native_toolbar;
pub mod native_window;
pub mod notes_dialog;
pub mod open_directory_dialog;
pub mod operation_dialog;
pub mod patch_apply;
pub mod patch_dialogs;
pub mod pick_dialog;
pub mod pick_model;
pub mod popovers;
pub mod process_sheet;
pub mod prompt_dialog;
pub mod pull_dialog;
pub mod pull_menu;
pub mod push_dialog;
pub mod rebase_dialog;
pub mod recent_settings_dialog;
pub mod refresh;
pub mod remotes_dialog;
pub mod rename_dialog;
pub mod repo_banner;
pub mod repo_tools_dialogs;
pub mod reset_changes_dialog;
pub mod reset_dialogs;
pub mod revision_filter_dialog;
pub mod revision_grid;
pub mod script_question;
pub mod scripts_strip;
pub mod search_panel;
pub mod settings_dialog;
pub mod settings_draft;
pub mod settings_git;
pub mod settings_hotkeys;
pub mod settings_links;
pub mod settings_pages;
pub mod settings_scripts;
pub mod sidebar_model;
pub mod splits;
pub mod spoken_names;
pub mod stash_dialog;
pub mod submodules_dialog;
pub mod tag_dialog;
pub mod templates_dialog;
pub mod toast;
pub mod tool_panel;
pub mod toolbar;
pub mod worktrees_dialog;

/// The boxes a dialog fills from a folder picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowseField {
    /// The Clone dialog's "Repository to clone".
    CloneFrom,
    /// The Clone dialog's "Destination".
    CloneTo,
    /// The "Open local repository" dialog's "Browse…".
    OpenDirectory,
    /// Format patch's folder, Apply patch's file or folder, View patch's file.
    PatchOutput,
    PatchFile,
    PatchDirectory,
    /// The Create new repository dialog's "Location".
    InitDirectory,
    /// The Create worktree sheet's "New worktree directory".
    WorktreeDirectory,
    /// A Browse button of the Settings dialog's pages (the path settings and the merge and diff tool rows): a file, not a folder.
    SettingsFile,
}

/// What a screen asks the app to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    /// Run a command (origin Ui), optionally on a repository session.
    Run {
        id: String,
        params: Value,
        repo: Option<u64>,
    },
    /// Ask the user for a folder, then run `command` with `{ "path": <folder> }`.
    PickFolder { command: String },
    /// Open the "Open local repository" dialog; `locate` when "Locate…" asked, whose answer goes to the Dashboard.
    OpenDirectory { locate: bool },
    /// Ask the user for a folder and hand it back to a box of the dialog that asked (the dialog's "Browse" buttons).
    Browse { field: BrowseField },
    /// Ask the user for a file to write, suggesting `name`; the answer (`None` when cancelled) goes back to the dialog that asked (the
    /// Archive dialog's "Save as…").
    SaveFile { name: String },
    /// Close the application.
    Quit,
}

impl Intent {
    /// A command without a repository.
    pub fn run(id: &str, params: Value) -> Self {
        Self::Run {
            id: id.to_owned(),
            params,
            repo: None,
        }
    }
}
