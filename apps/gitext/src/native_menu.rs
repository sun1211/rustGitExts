//! The menu bar. macOS (owner decision 2026-12-24): the ported menu model (`gx_menu_model::mac_menu_spec`) as a system menu (`muda`);
//! Windows and Linux: `windows_menu_spec` as a strip inside the window.
//! A command the window has nothing to run for is greyed out. The system's Edit, zoom and developer items are left out: they would
//! take ⌘C, ⌘V and ⌘A before the app's own text boxes see them.

use std::sync::mpsc::{channel, Receiver, Sender};

use gx_contracts::{AppCommand, AppCommandArg};
use gx_feature_hotkeys::HotkeyState;
use gx_feature_recent::RecentState;
use gx_feature_status::StatusState;
use gx_kernel::ReadView;
use gx_menu_model::windows_menu_spec;
use gx_menu_model::{
    build_menu_model, derive_menu_context, mac_menu_spec, tidy_separators, BranchesMode, MenuContext,
    MenuContextInput, MenuFilterInput, MenuLayoutInput, MenuModelMenu, MenuModelNode, MenuRole, NodeKind,
    RecentSource,
};
use gx_screens::browse::BrowseState;
use gx_screens::browse_filter::Branches;

/// What the menu shows for the window as it is now.
pub fn context(view: &ReadView<'_>, browse: &BrowseState) -> MenuContext {
    let session = view.active_session();
    let status = session.and_then(|s| view.session::<StatusState>(s));
    let filter = &browse.toolbar.filter;
    let input = MenuContextInput {
        platform: crate::compose::current_git_platform(),
        repo_state: status.and_then(StatusState::repo_state),
        has_repo: session.is_some(),
        // Unknown until the status was read: a branch command is not greyed out for that moment.
        is_detached: status.is_some_and(|s| s.repo_state().is_some() && s.branch().is_none()),
        selected_count: u32::try_from(browse.grid.selected.len()).unwrap_or(u32::MAX),
        has_file_selected: browse.lower.selected_file().is_some(),
        filter: MenuFilterInput {
            branches: match filter.branches {
                Branches::All => BranchesMode::All,
                Branches::Current => BranchesMode::Current,
                Branches::Filtered => BranchesMode::Filtered,
            },
            show_reflog: filter.show_reflog,
            first_parent_only: filter.first_parent_only,
        },
        layout: MenuLayoutInput {
            show_left_panel: !browse.toolbar.left_hidden,
            show_split_view: browse.layout.shown.details,
            commit_info_position: browse.layout.shown.position,
            columns: browse.layout.shown.columns,
        },
        recents: view
            .slice::<RecentState>()
            .map(|recent| {
                recent
                    .all()
                    .into_iter()
                    .map(|e| RecentSource {
                        path: e.path,
                        is_favorite: e.is_favorite,
                    })
                    .collect()
            })
            .unwrap_or_default(),
        can_check_for_updates: false,
        is_dev: false,
        is_full_screen: false,
    };
    derive_menu_context(&input)
}

/// The system supplies what these do; the other roles are left out.
fn kept_role(role: MenuRole) -> bool {
    use MenuRole as R;
    matches!(
        role,
        R::Services
            | R::Hide
            | R::HideOthers
            | R::Unhide
            | R::Quit
            | R::ToggleFullScreen
            | R::Minimize
            | R::Zoom
            | R::Front
    )
}

fn first_text(command: &AppCommand) -> Option<&str> {
    match command.args.as_ref()?.first()? {
        AppCommandArg::Text(text) => Some(text),
        _ => None,
    }
}

/// Whether choosing this command does something: with no repository open only the Dashboard's own do.
fn runs(command: &AppCommand, has_repo: bool) -> bool {
    match command.id.as_str() {
        "repo.configureRecent"
        | "repo.open"
        | "repo.openRecent"
        | "repo.openFavorite"
        | "app.commandLog"
        | "app.about"
        | "app.changelog"
        | "app.checkUpdates"
        | "app.settings"
        | "app.shortcuts"
        | "repo.clone"
        | "repo.create" => true,
        id => has_repo && gx_screens::app_commands::action_of(id, first_text(command)).is_some(),
    }
}

fn restrict(nodes: Vec<MenuModelNode>, has_repo: bool) -> Vec<MenuModelNode> {
    let kept = nodes
        .into_iter()
        .filter_map(|mut node| {
            if node.role.is_some_and(|role| !kept_role(role)) {
                return None;
            }
            if let Some(mut children) = node.children.take() {
                // The classic toolbar's repository menu ends with this entry; here it ends Open Recent.
                if node.id == "recent" {
                    let label = "Configure this menu…".to_owned();
                    let mut configure = MenuModelNode::item("configure".to_owned(), label, true);
                    configure.command = Some(AppCommand {
                        id: "repo.configureRecent".to_owned(),
                        args: None,
                    });
                    children.extend([MenuModelNode::separator("configure-rule"), configure]);
                }
                let children = restrict(children, has_repo);
                if children.is_empty() {
                    return None;
                }
                node.enabled = node.enabled && children.iter().any(|c| c.enabled);
                node.children = Some(children);
            } else if node.kind == NodeKind::Item && node.role.is_none() {
                node.enabled = node.enabled && node.command.as_ref().is_some_and(|c| runs(c, has_repo));
            }
            Some(node)
        })
        .collect();
    tidy_separators(kept)
}

/// The system reports a chosen item by its id alone, and the original's specification uses `reflog` in two menus: an id that an earlier
/// menu already has gets its menu's name in front.
fn with_own_ids(mut menus: Vec<MenuModelMenu>) -> Vec<MenuModelMenu> {
    fn walk(menu: &str, nodes: &mut [MenuModelNode], seen: &mut std::collections::HashSet<String>) {
        for node in nodes {
            if node.kind == NodeKind::Item && !seen.insert(node.id.clone()) {
                node.id = format!("{menu}.{}", node.id);
            }
            walk(menu, node.children.as_deref_mut().unwrap_or_default(), seen);
        }
    }
    let mut seen = std::collections::HashSet::new();
    for menu in &mut menus {
        let id = menu.id.clone();
        walk(&id, &mut menu.items, &mut seen);
    }
    menus
}

/// The menu bar for `context` with the person's own shortcuts.
pub fn model(view: &ReadView<'_>, context: &MenuContext) -> Vec<MenuModelMenu> {
    let keymap = view
        .slice::<HotkeyState>()
        .map(HotkeyState::keymap)
        .unwrap_or_default();
    // A Mac has its own menu bar; Windows and Linux get the original's menu, drawn inside the window.
    let spec = if cfg!(target_os = "macos") {
        mac_menu_spec()
    } else {
        windows_menu_spec()
    };
    with_own_ids(build_menu_model(spec, context, &keymap))
        .into_iter()
        .filter_map(|mut menu| {
            menu.items = restrict(menu.items, context.has_repo);
            (!menu.items.is_empty()).then_some(menu)
        })
        .collect()
}

fn find<'a>(nodes: &'a [MenuModelNode], id: &str) -> Option<&'a MenuModelNode> {
    nodes.iter().find_map(|node| {
        if node.id == id {
            return Some(node);
        }
        find(node.children.as_deref().unwrap_or_default(), id)
    })
}

/// What a chosen item asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chosen {
    Quit,
    Command { id: String, arg: Option<String> },
}

/// The menu bar as installed, and the items chosen since the last frame.
pub struct MenuBar {
    shown: Vec<MenuModelMenu>,
    chosen: Receiver<String>,
    choose: Sender<String>,
    /// The system menu; it must live as long as it is shown.
    #[cfg(target_os = "macos")]
    system: Option<muda::Menu>,
}

impl MenuBar {
    pub fn new(ctx: &eframe::egui::Context) -> Self {
        let (choose, chosen) = channel();
        // The system calls this on the main thread when an item is chosen; the window is woken to run it.
        #[cfg(target_os = "macos")]
        {
            let sender = std::sync::Mutex::new(choose.clone());
            let ctx = ctx.clone();
            let on_choose = move |event: muda::MenuEvent| {
                if let Ok(sender) = sender.lock() {
                    let _ = sender.send(event.id.0);
                    ctx.request_repaint();
                }
            };
            muda::MenuEvent::set_event_handler(Some(std::sync::Arc::new(on_choose)));
        }
        #[cfg(not(target_os = "macos"))]
        let _ = ctx;
        Self {
            shown: Vec::new(),
            chosen,
            choose,
            #[cfg(target_os = "macos")]
            system: None,
        }
    }

    /// Installs `menus` when they differ from what is shown.
    pub fn show(&mut self, menus: Vec<MenuModelMenu>) {
        if menus == self.shown {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            self.system = system::install(&menus);
        }
        self.shown = menus;
    }

    /// The menus now shown.
    pub fn shown(&self) -> &[MenuModelMenu] {
        &self.shown
    }

    /// The menu strip inside the window, where the system has no menu bar of its own (Windows and Linux).
    pub fn strip(&self, ctx: &eframe::egui::Context) {
        eframe::egui::TopBottomPanel::top("menu-strip").show(ctx, |ui| {
            if let Some(id) = gx_shell::menu_strip::menu_strip(ui, &self.shown, &|_| None) {
                // Run by the next frame's `take`, as an item of the system's menu is.
                if self.choose(&id) {
                    ui.ctx().request_repaint();
                }
            }
        });
    }

    /// Chooses the item `node` as the system does (the control channel of e2e builds); false when it is absent or greyed out.
    pub fn choose(&self, node: &str) -> bool {
        let enabled = self
            .shown
            .iter()
            .find_map(|m| find(&m.items, node))
            .is_some_and(|n| n.enabled);
        enabled && self.choose.send(node.to_owned()).is_ok()
    }

    /// The items chosen since the last call.
    pub fn take(&mut self) -> Vec<Chosen> {
        self.chosen
            .try_iter()
            .filter_map(|id| {
                let node = self.shown.iter().find_map(|m| find(&m.items, &id))?;
                if node.role == Some(MenuRole::Quit) {
                    return Some(Chosen::Quit);
                }
                let command = node.command.as_ref()?;
                Some(Chosen::Command {
                    id: command.id.clone(),
                    arg: first_text(command).map(str::to_owned),
                })
            })
            .collect()
    }
}

#[cfg(target_os = "macos")]
mod system {
    use gx_menu_model::{MenuModelMenu, MenuModelNode, MenuRole, MenuTopRole, NodeKind};
    use muda::accelerator::Accelerator;
    use muda::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

    fn accelerator(node: &MenuModelNode) -> Option<Accelerator> {
        node.accelerator.as_deref().and_then(|text| text.parse().ok())
    }

    fn item(node: &MenuModelNode) -> Option<Box<dyn IsMenuItem>> {
        use MenuRole as R;
        if node.kind == NodeKind::Separator {
            return Some(Box::new(PredefinedMenuItem::separator()));
        }
        if let Some(role) = node.role {
            let made = match role {
                R::Services => PredefinedMenuItem::services(None),
                R::Hide => PredefinedMenuItem::hide(None),
                R::HideOthers => PredefinedMenuItem::hide_others(None),
                R::Unhide => PredefinedMenuItem::show_all(None),
                R::ToggleFullScreen => PredefinedMenuItem::fullscreen(None),
                R::Minimize => PredefinedMenuItem::minimize(None),
                R::Zoom => PredefinedMenuItem::maximize(Some("Zoom")),
                R::Front => PredefinedMenuItem::bring_all_to_front(None),
                // Not the system's Quit, which ends the process without the window's own closing (its place is saved there).
                R::Quit => {
                    return Some(Box::new(MenuItem::with_id(
                        node.id.as_str(),
                        &node.label,
                        true,
                        "CommandOrControl+Q".parse().ok(),
                    )));
                }
                _ => return None,
            };
            return Some(Box::new(made));
        }
        if let Some(children) = &node.children {
            let submenu = Submenu::new(&node.label, node.enabled);
            append(&submenu, children);
            return Some(Box::new(submenu));
        }
        if let Some(checked) = node.checked {
            return Some(Box::new(CheckMenuItem::with_id(
                node.id.as_str(),
                &node.label,
                node.enabled,
                checked,
                accelerator(node),
            )));
        }
        Some(Box::new(MenuItem::with_id(
            node.id.as_str(),
            &node.label,
            node.enabled,
            accelerator(node),
        )))
    }

    fn append(menu: &Submenu, nodes: &[MenuModelNode]) {
        for made in nodes.iter().filter_map(item) {
            // Fails only for an item of another platform: that row is then missing.
            let _ = menu.append(made.as_ref());
        }
    }

    pub fn install(menus: &[MenuModelMenu]) -> Option<Menu> {
        let bar = Menu::new();
        for menu in menus {
            let submenu = Submenu::new(&menu.label, true);
            append(&submenu, &menu.items);
            bar.append(&submenu).ok()?;
            if menu.role == Some(MenuTopRole::Window) {
                submenu.set_as_windows_menu_for_nsapp();
            }
        }
        bar.init_for_nsapp();
        Some(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_menu_model::empty_menu_context;

    fn menus(has_repo: bool) -> Vec<MenuModelMenu> {
        let mut context = empty_menu_context(gx_git_model::PlatformName::Mac);
        context.has_repo = has_repo;
        build_menu_model(mac_menu_spec(), &context, &[])
            .into_iter()
            .filter_map(|mut m| {
                m.items = restrict(m.items, has_repo);
                (!m.items.is_empty()).then_some(m)
            })
            .collect()
    }

    // Two items with one id would both run the first one's command.
    #[test]
    fn every_item_has_an_id_of_its_own() {
        let mut context = empty_menu_context(gx_git_model::PlatformName::Mac);
        context.has_repo = true;
        let menus = with_own_ids(build_menu_model(mac_menu_spec(), &context, &[]));
        let command = |id: &str| {
            let node = menus.iter().find_map(|m| find(&m.items, id)).unwrap();
            node.command.as_ref().unwrap().id.clone()
        };
        assert_eq!(command("reflog"), "view.toggleReflog");
        let other = menus.iter().map(|m| format!("{}.reflog", m.id));
        let found: Vec<String> = other
            .filter(|id| menus.iter().any(|m| find(&m.items, id).is_some()))
            .collect();
        assert_eq!(found.len(), 1);
        assert_eq!(command(&found[0]), "history.reflog");
    }

    // Spec: repository items are greyed out with none open; an item with nothing behind it is greyed out; the Edit roles are left out.
    #[test]
    fn only_what_can_run_is_enabled() {
        let enabled = |menus: &[MenuModelMenu], id: &str| {
            menus.iter().find_map(|m| find(&m.items, id)).map(|n| n.enabled)
        };
        let dashboard = menus(false);
        assert_eq!(enabled(&dashboard, "open"), Some(true));
        assert_eq!(enabled(&dashboard, "clone"), Some(true));
        assert_eq!(enabled(&dashboard, "refresh"), Some(false));
        let open = menus(true);
        assert_eq!(enabled(&open, "refresh"), Some(true));
        // The original puts no condition on Clone and New: they are on over a repository too.
        assert_eq!(enabled(&open, "clone"), Some(true));
        assert_eq!(enabled(&open, "about"), Some(true));
        assert_eq!(enabled(&open, "blame"), Some(false));
        assert_eq!(enabled(&open, "copy"), None);
        assert_eq!(enabled(&open, "quit"), Some(true));
    }
}
