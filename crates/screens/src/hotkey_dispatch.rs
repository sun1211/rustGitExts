//! The browse window's keyboard shortcuts: a key press of the Browse and RevisionGrid scopes runs its command the way the button or the row
//! that has the same command does.
//!
//! Spec: `use-hotkeys.ts` (a press resolves in the scope's keymap; in a text field only a function key or a binding that opts in with
//! `allowInTextFields` runs), `menu-spec.md` §5 and §6 (on a Mac the native menu owns the keys of its items and those fire even in a text
//! field, because no default key of the menu has a text-editing meaning; the first key of a command that has a menu item is the menu's),
//! `browse-command-handlers.ts` and `browse-window.tsx` `runHotkey` (what each command does), `hotkeys.test.ts` and `hotkeys-defaults.test.ts`.
//!
//! The dispatcher plays both parts: the rule of the menu for the keys the menu bar owns (on macOS the system takes those presses first; the
//! test build has no real menu presses), the rule of the page for the others.
//!
//! Adaptations, each from what the window is made of and not from the original:
//! - While a dialog is open only Refresh runs. The original lets every key through behind a dialog (its dialogs are plain elements of the
//!   page); here a dialog opened by a key would be drawn under the one already open (they are drawn in a fixed order) and Escape would
//!   belong to the wrong one. Refresh opens nothing, and the original's own test needs it ("F5 keeps working in a text field, it
//!   refreshes the window behind the dialog").
//! - While the Hotkeys page's recorder has the keyboard no shortcut runs: the page says every press is a chord for the box (the original
//!   also refreshes on F5 there, because its recorder does not stop the event).

use std::collections::HashSet;

use egui::{Context, Event};
use gx_feature_hotkeys::HotkeyState;
use gx_hotkeys_model::{
    default_hotkeys_for, resolve_hotkey_definition, HotkeyCommand, HotkeyDefinition, HotkeyPlatform,
    HotkeyScope, KeyInput,
};
use gx_kernel::{ReadView, SessionId};
use gx_menu_model::{is_handled_by_native_menu, mac_menu_spec, menu_hotkey_commands};

use crate::browse::BrowseState;
use crate::revision_grid::KeyCommand;
use crate::Intent;

/// What the keyboard is in the middle of when a key is pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Around {
    /// A dialog (a sheet or a panel) is open.
    pub dialog_open: bool,
    /// A text box has the keyboard.
    pub typing: bool,
    /// The Hotkeys page's recorder has the keyboard.
    pub captured: bool,
}

/// `FUNCTION_KEY = /^F\d{1,2}$/`.
fn is_function_key(key: &str) -> bool {
    key.strip_prefix('F')
        .is_some_and(|digits| (1..=2).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// The command a key press runs under `keymap`, or `None` when it runs nothing in this state.
pub fn decide(
    event: &KeyInput,
    platform: HotkeyPlatform,
    keymap: &[HotkeyDefinition],
    around: &Around,
    menu_commands: &HashSet<HotkeyCommand>,
) -> Option<HotkeyCommand> {
    // 1. The recorder takes every press.
    if around.captured {
        return None;
    }
    // 2. The window's two scopes are both live whatever has the focus (`useHotkeys("Browse")` and `useHotkeys("RevisionGrid")`).
    let definition = [HotkeyScope::Browse, HotkeyScope::RevisionGrid]
        .into_iter()
        .find_map(|scope| resolve_hotkey_definition(event, scope, platform, keymap))?;
    // 3. Behind a dialog only Refresh runs (see the module's adaptations).
    if around.dialog_open && definition.command != HotkeyCommand::Refresh {
        return None;
    }
    // 4. A text box keeps its editing keys: only a function key, a binding that opts in, or a key the native menu would have owned runs.
    if around.typing {
        let menus_key =
            platform == HotkeyPlatform::Mac && is_handled_by_native_menu(definition, keymap, menu_commands);
        if !menus_key && !is_function_key(&event.key) && !definition.binding.allow_in_text_fields {
            return None;
        }
    }
    Some(definition.command)
}

/// Where a command goes in this window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The toolbar's Refresh.
    Refresh,
    /// The system folder picker, then the folder opens ("Open…").
    OpenRepository,
    /// The toolbar's gear.
    Settings,
    /// The Command log window.
    CommandLog,
    /// The repository folder is shown in Finder.
    FileExplorer,
    /// A terminal in the repository folder.
    OpenTerminal,
    /// The toolbar's Commit button.
    Commit,
    /// The toolbar's Fetch button.
    Fetch,
    /// The Fetch drop-down's "Open pull dialog…".
    Pull,
    /// The toolbar's Push button.
    Push,
    /// The left panel's "Stash changes".
    Stash,
    /// The newest stash is applied and dropped.
    PopStash,
    /// The branch menu's "New Branch…".
    NewBranch,
    /// The branch menu's "Checkout…".
    CheckoutBranch,
    /// The Merge branches sheet with nothing typed.
    Merge,
    /// The Go to commit sheet.
    GoToCommit,
    /// The branch menu's "Dashboard" row.
    Dashboard,
    /// The toolbar's sidebar toggle.
    ToggleSidebar,
    /// The lower pane shows or hides.
    ToggleDetails,
    /// The toolbar's filter field takes the keyboard.
    FilterCommits,
    /// The Close repository question the repository tab asks.
    CloseRepository,
    /// A command of the revision grid.
    Grid(KeyCommand),
    /// There is nothing in this window to run: the reason says what is missing.
    Absent(&'static str),
}

/// What `command` does in the browse window (`hotkeyToAppCommand`, then the entry of the command in this window).
pub fn target(command: HotkeyCommand) -> Target {
    use HotkeyCommand as C;
    match command {
        C::Refresh => Target::Refresh,
        C::OpenSettings | C::OpenTools => Target::Settings,
        C::Commit => Target::Commit,
        C::Fetch => Target::Fetch,
        C::Pull => Target::Pull,
        C::Push => Target::Push,
        C::Stash => Target::Stash,
        C::NewBranch => Target::NewBranch,
        C::CheckoutBranch => Target::CheckoutBranch,
        C::MergeBranch => Target::Merge,
        C::GoToCommit => Target::GoToCommit,
        C::ShowDashboard => Target::Dashboard,
        C::ToggleSidebar => Target::ToggleSidebar,
        C::FilterCommits => Target::FilterCommits,
        C::CloseRepository => Target::CloseRepository,
        C::GoToCurrentRevision => Target::Grid(KeyCommand::GoToCurrent),
        C::GoToParent => Target::Grid(KeyCommand::GoToParent),
        C::GoToChild => Target::Grid(KeyCommand::GoToChild),
        C::CherryPick => Target::Grid(KeyCommand::CherryPick),
        C::RevertCommit => Target::Grid(KeyCommand::Revert),
        C::CheckoutRevision => Target::Grid(KeyCommand::CheckoutRevision),
        C::PopStash => Target::PopStash,
        C::OpenRepository => Target::OpenRepository,
        C::NewRepository => {
            Target::Absent("the menu bar's item owns the key and opens the dialog (apps/gitext main.rs)")
        }
        C::CloneRepository => {
            Target::Absent("the menu bar's item owns the key and opens the dialog (apps/gitext main.rs)")
        }
        C::CommandLog => Target::CommandLog,
        C::FileExplorer => Target::FileExplorer,
        C::OpenTerminal => Target::OpenTerminal,
        C::FindInList => Target::Absent("the find bar of the revision grid is not built"),
        C::ToggleDetails => Target::ToggleDetails,
        // The Commit scope's two live in the Commit dialog (`commit_keys`), the FileViewer's two in the diff tab.
        C::CommitCurrent | C::AmendCommit => Target::Absent("a key of the Commit dialog (commit_keys)"),
        C::NextHunk | C::PreviousHunk => Target::Absent("a key of the diff viewers (commit_keys)"),
    }
}

/// The menu's commands, worked out once.
fn menu_commands() -> &'static HashSet<HotkeyCommand> {
    static COMMANDS: std::sync::OnceLock<HashSet<HotkeyCommand>> = std::sync::OnceLock::new();
    COMMANDS.get_or_init(|| menu_hotkey_commands(mac_menu_spec()))
}

/// Whether a text box has the keyboard. `Context::wants_keyboard_input` is true for any focused widget (a grid row, a button), so the
/// focused widget is asked whether it keeps the state of a text edit.
fn typing(ctx: &Context) -> bool {
    ctx.memory(|memory| memory.focused())
        .is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some())
}

/// The platform whose keys the keymap is read for (the one the app runs on).
fn platform() -> HotkeyPlatform {
    crate::commit_keys::platform()
}

/// Takes the first press of this frame that runs a command out of the input (so nothing else reads it) and returns the command.
pub fn take_command(ctx: &Context, view: &ReadView<'_>) -> Option<HotkeyCommand> {
    // 1. Most frames have no key press at all: nothing to work out then.
    let any_press = ctx.input(|input| {
        input.events.iter().any(|event| {
            matches!(
                event,
                Event::Key {
                    pressed: true,
                    repeat: false,
                    ..
                }
            )
        })
    });
    if !any_press {
        return None;
    }
    // 2. The effective keymap (defaults and what the Hotkeys page changed) and what the keyboard is in the middle of.
    let platform = platform();
    let keymap = view
        .slice::<HotkeyState>()
        .map_or_else(|| default_hotkeys_for(platform).to_vec(), HotkeyState::keymap);
    let around = Around {
        dialog_open: gx_ui_kit::widgets::sheet::dialog_is_open(ctx),
        typing: typing(ctx),
        captured: gx_ui_kit::widgets::form::key_box_has_keyboard(ctx),
    };
    // 3. The first press that means a command is taken out of the frame's events.
    ctx.input_mut(|input| {
        let (at, command) = input.events.iter().enumerate().find_map(|(at, event)| {
            let Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = event
            else {
                return None;
            };
            let press = gx_shell::hotkeys::key_input(*key, *modifiers, platform);
            decide(&press, platform, &keymap, &around, menu_commands()).map(|command| (at, command))
        })?;
        input.events.remove(at);
        Some(command)
    })
}

/// What the Open repository command asks for (`app-commands.tsx` `repo.open`): "macOS: the system folder picker as a sheet; elsewhere the
/// app's own folder browser".
pub fn open_repository() -> Intent {
    match platform() {
        HotkeyPlatform::Mac => Intent::PickFolder {
            command: "workspace.open".to_owned(),
        },
        HotkeyPlatform::Other => Intent::OpenDirectory { locate: false },
    }
}

/// Runs `command` in the window of `session`; `false` when there is nothing to run it with ([`Target::Absent`]).
pub fn run(
    command: HotkeyCommand,
    state: &mut BrowseState,
    view: &ReadView<'_>,
    session: SessionId,
    out: &mut Vec<Intent>,
) -> bool {
    let repo_path = gx_feature_workspace::current_path(view);
    match target(command) {
        Target::Refresh => state.toolbar.refresh_pressed = true,
        Target::OpenRepository => out.push(open_repository()),
        Target::Settings => {
            crate::settings_dialog::open(&mut state.toolbar.settings, view, repo_path.as_deref(), out)
        }
        Target::CommandLog => state.toolbar.command_log_asked = true,
        Target::FileExplorer => {
            if let Some(path) = &repo_path {
                out.push(crate::native_toolbar::reveal_intent(path, session));
            }
        }
        Target::OpenTerminal => out.push(crate::native_toolbar::terminal_intent(view, session)),
        Target::Commit => crate::commit_dialog::open(
            &mut state.toolbar.commit_dialog,
            repo_path.as_deref(),
            view,
            session,
            out,
        ),
        Target::Fetch => crate::native_toolbar::start_fetch(&mut state.toolbar, view, session, out),
        Target::Pull => crate::pull_dialog::open(
            &mut state.toolbar.pull,
            view,
            session,
            None,
            repo_path.as_deref(),
            out,
        ),
        Target::Push => crate::push_dialog::open(&mut state.toolbar.push, view, session),
        Target::Stash => out.push(crate::left_panel::stash_changes_intent(session)),
        Target::PopStash => out.push(crate::left_panel::stash_pop_intent(session)),
        Target::NewBranch => {
            // `createBranchDialog(primary()?.objectId)`: the sheet starts from the selected commit, else from HEAD.
            let start =
                crate::revision_grid::primary_commit(&state.grid).unwrap_or_else(|| "HEAD".to_owned());
            state
                .toolbar
                .branch_dialogs
                .open(crate::branch_dialogs::Request::Create { start });
        }
        Target::CheckoutBranch => {
            state
                .toolbar
                .branch_dialogs
                .open(crate::branch_dialogs::Request::Checkout(
                    crate::checkout_dialog::Opening {
                        branch: String::new(),
                        source: crate::checkout_dialog::Source::Local,
                    },
                ));
        }
        Target::Merge => state
            .toolbar
            .branch_dialogs
            .open(crate::branch_dialogs::Request::Merge {
                branch: String::new(),
            }),
        Target::GoToCommit => state
            .toolbar
            .branch_dialogs
            .open(crate::branch_dialogs::Request::GoToCommit),
        // Every tab stays open behind the Dashboard.
        Target::Dashboard => out.push(Intent::run("workspace.clearCurrent", serde_json::Value::Null)),
        Target::ToggleSidebar => crate::native_toolbar::toggle_left_panel(&mut state.toolbar, out),
        Target::ToggleDetails => out.push(state.layout.shown.toggle_details()),
        Target::FilterCommits => state.toolbar.focus_filter = true,
        Target::CloseRepository => {
            state
                .left
                .asks
                .push(crate::left_panel::LeftAsk::CloseRepository(session));
        }
        Target::Grid(key) => crate::revision_grid::run_key(&mut state.grid, view, session, key),
        Target::Absent(_) => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_hotkeys_model::{default_hotkeys_mac, HotkeyBinding};

    /// A press as the keymap reads it: `key` with the modifiers named by their letters (m = ⌘, s = ⇧, a = ⌥).
    fn press(key: &str, flags: &str) -> KeyInput {
        KeyInput {
            key: key.to_owned(),
            ctrl_key: false,
            meta_key: flags.contains('m'),
            shift_key: flags.contains('s'),
            alt_key: flags.contains('a'),
        }
    }

    fn mac(event: &KeyInput, around: Around) -> Option<HotkeyCommand> {
        decide(
            event,
            HotkeyPlatform::Mac,
            default_hotkeys_mac(),
            &around,
            menu_commands(),
        )
    }

    /// Spec (`hotkeys-defaults.test.ts`, on the mac keymap): outside a text box each Browse key runs its command, and the grid's keys run
    /// theirs for the selected commit.
    #[test]
    fn outside_a_text_box_every_default_key_runs_its_command() {
        let free = Around::default();
        assert_eq!(mac(&press("ArrowDown", "ma"), free), Some(HotkeyCommand::Pull));
        assert_eq!(mac(&press("ArrowUp", "ma"), free), Some(HotkeyCommand::Push));
        assert_eq!(mac(&press("B", "ma"), free), Some(HotkeyCommand::CheckoutBranch));
        assert_eq!(mac(&press("G", "ms"), free), Some(HotkeyCommand::GoToCommit));
        assert_eq!(mac(&press(",", "m"), free), Some(HotkeyCommand::OpenSettings));
        assert_eq!(mac(&press("F", "ms"), free), Some(HotkeyCommand::Fetch));
        assert_eq!(mac(&press("S", "ms"), free), Some(HotkeyCommand::Stash));
        assert_eq!(mac(&press("C", "ma"), free), Some(HotkeyCommand::Commit));
        assert_eq!(
            mac(&press("H", "ms"), free),
            Some(HotkeyCommand::GoToCurrentRevision)
        );
        assert_eq!(mac(&press("C", "ms"), free), Some(HotkeyCommand::CherryPick));
        assert_eq!(mac(&press("R", "ms"), free), Some(HotkeyCommand::RevertCommit));
        assert_eq!(
            mac(&press("K", "ms"), free),
            Some(HotkeyCommand::CheckoutRevision)
        );
        // Refresh has two keys.
        assert_eq!(mac(&press("R", "m"), free), Some(HotkeyCommand::Refresh));
        assert_eq!(mac(&press("F5", ""), free), Some(HotkeyCommand::Refresh));
        // A key nothing is bound to, a key with another modifier, and the Commit and FileViewer scopes' keys run nothing here.
        assert_eq!(mac(&press("ArrowDown", "m"), free), None);
        assert_eq!(mac(&press("ArrowDown", "a"), free), None);
        assert_eq!(mac(&press("Enter", "m"), free), None);
    }

    /// Spec (`menu-spec.md` §5): the menu's accelerators fire even while a text box has the keyboard, since none of them is an editing key;
    /// the one key that is not the menu's (the second Refresh key, F5) is a function key and runs too.
    #[test]
    fn in_a_text_box_the_keys_of_the_menu_and_the_function_keys_run() {
        let typing = Around {
            typing: true,
            ..Around::default()
        };
        assert_eq!(mac(&press("ArrowDown", "ma"), typing), Some(HotkeyCommand::Pull));
        assert_eq!(mac(&press("F", "ms"), typing), Some(HotkeyCommand::Fetch));
        assert_eq!(mac(&press("F5", ""), typing), Some(HotkeyCommand::Refresh));
    }

    /// Spec (`use-hotkeys.ts`): in a text box a key that is not the menu's runs only when it is a function key or opts in; a modified arrow
    /// there is text editing (⌘↓ is the end of the text), never Pull. Here a user binding of a command without a menu item stands for it.
    #[test]
    fn in_a_text_box_a_key_without_a_menu_item_runs_only_if_it_opts_in_or_is_a_function_key() {
        let typing = Around {
            typing: true,
            ..Around::default()
        };
        let key = |binding: HotkeyBinding, command| {
            vec![HotkeyDefinition {
                scope: HotkeyScope::Browse,
                command,
                binding,
            }]
        };
        let decide_in = |keymap: &[HotkeyDefinition], event: &KeyInput| {
            decide(event, HotkeyPlatform::Mac, keymap, &typing, menu_commands())
        };
        // Pop stash has no menu item.
        let arrow = key(
            HotkeyBinding::new("ArrowDown").with_mod(),
            HotkeyCommand::PopStash,
        );
        assert_eq!(decide_in(&arrow, &press("ArrowDown", "m")), None);
        let opted_in = key(
            HotkeyBinding::new("ArrowDown").with_mod().in_text_fields(),
            HotkeyCommand::PopStash,
        );
        assert_eq!(
            decide_in(&opted_in, &press("ArrowDown", "m")),
            Some(HotkeyCommand::PopStash)
        );
        let function = key(HotkeyBinding::new("F7"), HotkeyCommand::PopStash);
        assert_eq!(
            decide_in(&function, &press("F7", "")),
            Some(HotkeyCommand::PopStash)
        );
        // The other platform has no native menu: the same key of a command with a menu item is blocked there.
        let other = key(HotkeyBinding::new("ArrowDown").with_mod(), HotkeyCommand::Pull);
        assert_eq!(
            decide(
                &KeyInput {
                    key: "ArrowDown".to_owned(),
                    ctrl_key: true,
                    meta_key: false,
                    shift_key: false,
                    alt_key: false
                },
                HotkeyPlatform::Other,
                &other,
                &typing,
                menu_commands()
            ),
            None
        );
    }

    /// `FUNCTION_KEY = /^F\d{1,2}$/`.
    #[test]
    fn a_function_key_is_f_and_one_or_two_digits() {
        for key in ["F1", "F5", "F12", "F24"] {
            assert!(is_function_key(key), "{key}");
        }
        for key in ["F", "F123", "Fa", "f5", "5", "Enter", "F5x", ""] {
            assert!(!is_function_key(key), "{key}");
        }
    }

    /// Adaptation (dialogs are drawn in a fixed order): behind a dialog only Refresh runs, in a text box or not.
    #[test]
    fn behind_a_dialog_only_refresh_runs() {
        for typing in [false, true] {
            let behind = Around {
                dialog_open: true,
                typing,
                ..Around::default()
            };
            assert_eq!(mac(&press("F5", ""), behind), Some(HotkeyCommand::Refresh));
            assert_eq!(mac(&press("R", "m"), behind), Some(HotkeyCommand::Refresh));
            assert_eq!(mac(&press("ArrowDown", "ma"), behind), None);
            assert_eq!(mac(&press("F", "ms"), behind), None);
        }
    }

    /// Adaptation (the Hotkeys page's recorder): while it has the keyboard no key runs a command, F5 and ⌘R included.
    #[test]
    fn while_the_recorder_has_the_keyboard_nothing_runs() {
        let recording = Around {
            dialog_open: true,
            typing: false,
            captured: true,
        };
        assert_eq!(mac(&press("F5", ""), recording), None);
        assert_eq!(mac(&press("R", "m"), recording), None);
        assert_eq!(
            mac(
                &press("F", "ms"),
                Around {
                    captured: true,
                    ..Around::default()
                }
            ),
            None
        );
    }

    /// Spec (`isTypingTarget`): a text box that has the keyboard is "typing", a button or a grid row that has it is not, and nothing focused
    /// is not either (`Context::wants_keyboard_input` is true for all three, so it cannot tell).
    #[test]
    fn typing_is_a_text_box_that_has_the_keyboard() {
        /// Runs two frames (egui hands the focus over in the next one) with `focus` asking for the keyboard, and says what `typing` read.
        fn read(focus: Option<&str>) -> bool {
            let ctx = egui::Context::default();
            let mut text = String::from("abc");
            let mut result = false;
            for pass in 0..3 {
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let edit = ui.text_edit_singleline(&mut text);
                        let button = ui.button("Press");
                        match (pass, focus) {
                            (0, Some("edit")) => edit.request_focus(),
                            (0, Some("button")) => button.request_focus(),
                            _ => {}
                        }
                    });
                    if pass == 2 {
                        result = typing(ctx);
                    }
                });
            }
            result
        }
        assert!(read(Some("edit")), "a text box with the keyboard");
        assert!(!read(Some("button")), "a button with the keyboard");
        assert!(!read(None), "nothing with the keyboard");
    }

    /// Spec (`HotkeyService.setBinding` stores an empty key as it is): a cleared command has a row without a key, and no press matches it.
    #[test]
    fn a_cleared_command_runs_on_no_key() {
        let mut keymap = default_hotkeys_mac().to_vec();
        keymap.retain(|d| d.command != HotkeyCommand::Pull);
        keymap.push(HotkeyDefinition {
            scope: HotkeyScope::Browse,
            command: HotkeyCommand::Pull,
            binding: HotkeyBinding::new(""),
        });
        let event = press("ArrowDown", "ma");
        assert_eq!(
            decide(
                &event,
                HotkeyPlatform::Mac,
                &keymap,
                &Around::default(),
                menu_commands()
            ),
            None
        );
        // And a key that is bound runs as before.
        assert_eq!(
            decide(
                &press("ArrowUp", "ma"),
                HotkeyPlatform::Mac,
                &keymap,
                &Around::default(),
                menu_commands()
            ),
            Some(HotkeyCommand::Push)
        );
    }

    /// Spec (`browse-command-handlers.ts`, `hotkeyToAppCommand`): the commands the window can run have a target, and each one that cannot says
    /// why; the Commit dialog's and the diff tab's keys are not the browse window's.
    #[test]
    fn every_command_has_a_place_or_a_reason() {
        use HotkeyCommand as C;
        let runs = [
            C::Refresh,
            C::OpenSettings,
            C::OpenTools,
            C::Commit,
            C::Fetch,
            C::Pull,
            C::Push,
            C::Stash,
            C::NewBranch,
            C::CheckoutBranch,
            C::MergeBranch,
            C::GoToCommit,
            C::ShowDashboard,
            C::ToggleSidebar,
            C::FilterCommits,
            C::CloseRepository,
            C::GoToCurrentRevision,
            C::GoToParent,
            C::GoToChild,
            C::CherryPick,
            C::RevertCommit,
            C::CheckoutRevision,
            C::OpenRepository,
            C::CommandLog,
            C::FileExplorer,
            C::OpenTerminal,
            C::PopStash,
            C::ToggleDetails,
        ];
        for command in runs {
            assert!(!matches!(target(command), Target::Absent(_)), "{command:?}");
        }
        let absent = [
            C::NewRepository,
            C::CloneRepository,
            C::FindInList,
            C::CommitCurrent,
            C::AmendCommit,
            C::NextHunk,
            C::PreviousHunk,
        ];
        for command in absent {
            assert!(
                matches!(target(command), Target::Absent(reason) if !reason.is_empty()),
                "{command:?}"
            );
        }
        // The settings key is the same command whichever way it is named (`hotkeyToAppCommand`: OpenTools and OpenSettings are `app.settings`).
        assert_eq!(target(C::OpenTools), target(C::OpenSettings));
    }
}
