//! `gitext` binary: askpass helper, or the app window. `--smoke-exit` closes it after the first frame.

// Why: a released app is not a console program, so opening it from Explorer brings no console window with it. Debug builds
//      keep the console for messages.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use gitext::cli::{decide_mode, Mode};
use gitext::compose::{compose, ComposeOptions};
use gx_screens::about_dialogs::Which;
use gx_shell::app::ShellApp;

#[cfg(all(feature = "alloc-trace", target_os = "macos"))]
#[global_allocator]
static ALLOCATOR: gx_platform::native::alloc_trace::AllocTrace =
    gx_platform::native::alloc_trace::AllocTrace::new();

/// The eframe adapter around the shell.
struct GitExtApp {
    shell: ShellApp,
    dashboard: gx_screens::dashboard::DashboardState,
    browse: gx_screens::browse::BrowseState,
    /// The views of the other open repositories.
    tabs: gx_screens::browse::BrowseTabs,
    /// The alert that tells the person an open was refused; it belongs to the window, not to a screen (the Dashboard has no toolbar).
    alert: gx_screens::alert_dialog::AlertState,
    /// The dialog that offers the repositories found in a folder that is not one itself, and the opening of the ones ticked.
    pick: gx_screens::pick_dialog::PickState,
    /// The question git asks while an operation waits for a password; also the window's, whatever screen shows.
    credential: gx_screens::credential_dialog::CredentialState,
    open_directory: gx_screens::open_directory_dialog::OpenDirectoryState,
    exit_after_first_frame: bool,
    git: gx_platform::LateGitRunner,
    /// Where the window's place is kept (`window-state.json`), and when it is written.
    paths: gx_platform::paths::Paths,
    bounds: gitext::session::BoundsSaver,
    /// The place the window had the last time it was neither maximized nor full screen.
    normal: Option<gx_desktop_model::window_chrome::SavedWindowState>,
    /// The native layout (the default); `GITEXT_INTERFACE_STYLE=classic` keeps the menu strip and flat toolbar.
    native: bool,
    /// Whether the design's dark tokens are installed now (the window starts light; the theme setting changes it).
    dark: bool,
    /// The window's title now.
    title: String,
    /// The git calls made so far, and the window that lists them.
    log: gx_feature_command_log::SharedCommandLog,
    command_log: gx_screens::command_log_window::CommandLogState,
    /// About, Changelog and Check for updates.
    about: gx_screens::about_dialogs::AboutState,
    /// "Recent repositories settings", while it is open.
    recent_settings: Option<gx_screens::recent_settings_dialog::RecentSettings>,
    /// The Dock badge, the title bar's document state and Quick Look.
    #[cfg(target_os = "macos")]
    mac: gitext::mac_window::MacWindow,
    /// The macOS menu bar.
    menu: gitext::native_menu::MenuBar,
    /// The one-instance lock and what later launches send (`None` when the lock could not be taken, and in a smoke run).
    instance: Option<gitext::launch::Instance>,
    /// The verb of a launch, waiting for its repository.
    pending: Option<gitext::launch::Pending>,
    /// A test run's window stays behind the other programs: a second launch does not bring it forward.
    stays_behind: bool,
    /// The performance marks of what the window has shown.
    marks: gitext::perf::Watch,
    /// The control channel exists only in e2e builds.
    #[cfg(feature = "e2e")]
    control: Option<(gx_control::ControlServer, gitext::e2e::Pump)>,
}

impl GitExtApp {
    /// The browse view is the current repository's own.
    fn follow_tab(&mut self, ctx: &eframe::egui::Context) {
        let dialog = gx_ui_kit::widgets::sheet::dialog_is_open(ctx);
        self.tabs
            .follow(&mut self.browse, &self.shell.kernel.view(), dialog);
    }

    /// Remembers where the window is (`window-state.ts`): the place is written once it stopped changing for 400 ms.
    fn remember_window(&mut self, ctx: &eframe::egui::Context) {
        // 1. What the window system says about the window now.
        let (place, maximized, full_screen) = ctx.input(|i| {
            let info = i.viewport();
            (
                gitext::session::place_of(info),
                info.maximized.unwrap_or(false),
                info.fullscreen.unwrap_or(false),
            )
        });
        let Some(current) = gitext::session::observed(place, maximized, full_screen, self.normal) else {
            return;
        };
        // 2. A window that is neither maximized nor full screen is the place to come back to after leaving those.
        if !current.is_maximized && !current.is_full_screen {
            self.normal = Some(current);
        }
        // 3. Write when it is time, and wake up for the write when a change is waiting for it.
        let now = std::time::Instant::now();
        if let Some(write) = self.bounds.frame(now, current) {
            gitext::session::write_window_state(&self.paths, &write);
        }
        if let Some(wait) = self.bounds.wake_delay(now) {
            ctx.request_repaint_after(wait);
        }
    }
}

impl GitExtApp {
    /// Runs what was chosen in the menu bar. While a dialog is open only Quit does anything.
    fn run_menu(
        &mut self,
        ctx: &eframe::egui::Context,
        chosen: gitext::native_menu::Chosen,
        intents: &mut Vec<gx_screens::Intent>,
    ) {
        let (id, arg) = match chosen {
            gitext::native_menu::Chosen::Quit => {
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                return;
            }
            gitext::native_menu::Chosen::Command { id, arg } => (id, arg),
        };
        ctx.request_repaint();
        // ⌘W belongs to the front window: with the Command log in front it closes that, not the repository.
        if id == "repo.close" && self.command_log.has_focus() {
            self.command_log = Default::default();
            return;
        }
        if id == "app.commandLog" {
            self.command_log.ask();
            return;
        }
        if gx_ui_kit::widgets::sheet::dialog_is_open(ctx) {
            return;
        }
        match (id.as_str(), arg.as_deref()) {
            ("repo.openRecent" | "repo.openFavorite", Some(path)) => intents.push(gx_screens::Intent::run(
                "workspace.open",
                serde_json::json!({ "path": path }),
            )),
            ("repo.configureRecent", _) => self.recent_settings = Some(Default::default()),
            ("app.about", _) => gx_screens::about_dialogs::open(&mut self.about, Which::About, intents),
            ("app.changelog", _) => {
                gx_screens::about_dialogs::open(&mut self.about, Which::Changelog, intents)
            }
            ("app.checkUpdates", _) => {
                gx_screens::about_dialogs::open(&mut self.about, Which::Updates, intents)
            }
            // The same two dialogs over the Dashboard and over a repository.
            ("repo.clone", _) => gx_screens::clone_dialog::open(&mut self.dashboard.clone),
            ("repo.create", _) => gx_screens::init_dialog::open(&mut self.dashboard.init),
            _ => {
                let view = self.shell.kernel.view();
                match view.active_session() {
                    Some(session) => {
                        gx_screens::app_commands::run(
                            &id,
                            arg.as_deref(),
                            &mut self.browse,
                            &view,
                            session,
                            ctx,
                            intents,
                        );
                    }
                    // Settings opens over the Dashboard too, without a repository's own pages.
                    None if id == "app.settings" => gx_screens::settings_dialog::open(
                        &mut self.browse.toolbar.settings,
                        &view,
                        None,
                        intents,
                    ),
                    None if id == "app.shortcuts" => gx_screens::settings_dialog::open_shortcuts(
                        &mut self.browse.toolbar.settings,
                        &view,
                        None,
                        intents,
                    ),
                    None if id == "repo.open" => {
                        intents.push(gx_screens::hotkey_dispatch::open_repository());
                    }
                    None => {}
                }
            }
        }
    }
}

impl GitExtApp {
    /// What came from outside the window this frame: a second launch and a drop; then the verb that was waiting.
    fn outside(&mut self, ctx: &eframe::egui::Context, intents: &mut Vec<gx_screens::Intent>) {
        use gx_contracts::Origin;
        // 1. A second launch: this window comes forward (the original restores and focuses it), then its path opens.
        let second: Vec<_> = self
            .instance
            .as_ref()
            .map(|i| i.second.try_iter().collect())
            .unwrap_or_default();
        for launch in second {
            gitext::perf::mark("launch_received");
            // A test run keeps its window behind the person's work.
            if !self.stays_behind {
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Focus);
            }
            let params = gitext::launch::arguments(&launch.args, &launch.cwd);
            let asked = gitext::launch::ask(
                &mut self.shell.kernel,
                "integration.secondInstance",
                Origin::Launch,
                params,
            );
            self.pending = asked.or(self.pending.take());
            ctx.request_repaint();
        }
        // 2. A folder or file dropped on the window: the first one opens.
        let dropped = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone()));
        if let Some(path) = dropped {
            let params = serde_json::json!({ "path": path.to_string_lossy() });
            gitext::launch::ask(
                &mut self.shell.kernel,
                "integration.openFile",
                Origin::Event,
                params,
            );
            ctx.request_repaint();
        }
        // 3. The verb, once its repository has been the current one for a frame. A dialog on screen forgets it: a refused open
        //    shows the alert (`$SRC` returns before the verb), and a verb does not open its window over another one.
        if gx_ui_kit::widgets::sheet::dialog_is_open(ctx) {
            self.pending = None;
        }
        let Some(pending) = self.pending.as_mut() else {
            return;
        };
        let view = self.shell.kernel.view();
        let current = gx_feature_workspace::current_path(&view);
        match pending.frame(current.as_deref()) {
            gitext::launch::Turn::Wait => gx_ui_kit::repaint::while_waiting(ctx),
            gitext::launch::Turn::Run(command) => {
                self.pending = None;
                if let Some(session) = view.active_session() {
                    gx_screens::hotkey_dispatch::run(command, &mut self.browse, &view, session, intents);
                    ctx.request_repaint();
                }
            }
            gitext::launch::Turn::Forget => self.pending = None,
        }
    }
}

impl eframe::App for GitExtApp {
    /// The window closes: a change that was still waiting for its 400 ms is written now.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(write) = self.bounds.closing() {
            gitext::session::write_window_state(&self.paths, &write);
        }
    }

    /// Input injected by the control channel joins the real input of the next frame.
    #[cfg(feature = "e2e")]
    fn raw_input_hook(&mut self, _ctx: &eframe::egui::Context, raw_input: &mut eframe::egui::RawInput) {
        if let Some((_, pump)) = self.control.as_mut() {
            raw_input.events.extend(pump.take_events());
            raw_input.dropped_files.extend(pump.take_drops());
            // Keys held for a click (Command or Shift) are part of this frame's modifiers.
            if let Some(held) = pump.take_held() {
                raw_input.modifiers = held;
            }
            // Why: `Response::has_focus` is false while the OS does not call the window focused, and a window started from a
            // test process often is not (then no field shows its focus ring and the pixel tests fail by chance). Keyboard focus
            // is what the tests look at, not which application is in front, so the controlled window counts as focused, unless a test
            // says it lost the focus (`ui.focus`: a window that is switched back to).
            raw_input.focused = pump.focused;
        }
    }

    fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        // Without git there is nothing this app can do: the person is told, then it ends (`main/index.ts`).
        if self.git.is_missing() {
            tell_no_git();
            std::process::exit(1);
        }
        // How long the last frame took, for `app.metrics`.
        #[cfg(feature = "e2e")]
        if let Some((_, pump)) = self.control.as_mut() {
            gitext::counters::Counters::frame(&mut pump.frame_times, _frame.info().cpu_usage);
        }
        // 0. The theme setting decides light or dark (`useAppliedTheme`); "system" follows the OS. The e2e build reads "system" as light, so
        //    a run's pictures do not depend on the hour of the day the Mac switches its own appearance.
        let theme = self
            .shell
            .kernel
            .view()
            .slice::<gx_feature_settings::SettingsState>()
            .map(|state| state.settings().appearance.theme);
        if let Some(theme) = theme {
            #[cfg(feature = "e2e")]
            let os_dark = false;
            #[cfg(not(feature = "e2e"))]
            let os_dark = ctx.system_theme() == Some(eframe::egui::Theme::Dark);
            let dark = theme.is_dark(os_dark);
            if dark != self.dark {
                gx_ui_kit::theme::design::apply(ctx, dark);
                self.dark = dark;
            }
        }
        gx_ui_kit::widgets::sheet::read_cancel_chord(ctx);
        // An intent of the last frame may have changed the repository.
        self.follow_tab(ctx);
        self.tabs.drop_leftover_wheel(ctx);
        let title = gitext::session::window_title(&self.shell.kernel.view());
        if title != self.title {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        // So do the Dock icon and the title bar; a Quick Look that failed is told.
        #[cfg(target_os = "macos")]
        if let Some(words) = self.mac.follow(_frame, &self.shell.kernel.view()) {
            let now = ctx.input(|i| i.time);
            self.browse
                .toolbar
                .toasts
                .notify(words, gx_screens::toast::Tone::Error, now);
        }
        // The menu bar follows the window; what was chosen in it runs before the screens are drawn.
        let mut from_menu = Vec::new();
        {
            let view = self.shell.kernel.view();
            let context = gitext::native_menu::context(&view, &self.browse);
            self.menu.show(gitext::native_menu::model(&view, &context));
        }
        #[cfg(feature = "e2e")]
        if let Some((_, pump)) = self.control.as_mut() {
            pump.menu = serde_json::to_value(self.menu.shown()).unwrap_or_default();
            pump.title.clone_from(&self.title);
            #[cfg(target_os = "macos")]
            {
                pump.native = self.mac.shown();
            }
            for node in std::mem::take(&mut pump.menu_choices) {
                self.menu.choose(&node);
            }
        }
        for chosen in self.menu.take() {
            self.run_menu(ctx, chosen, &mut from_menu);
        }
        // The Command log is a window of its own, over whatever the main one shows.
        if std::mem::take(&mut self.browse.toolbar.command_log_asked) {
            self.command_log.ask();
        }
        gx_screens::command_log_window::show(ctx, &self.log, &mut self.command_log);
        let log_window = gx_shell::viewports::ViewportKind::Utility("command-log".to_owned());
        if self.command_log.is_open() {
            self.shell.viewports.open(log_window);
        } else {
            self.shell.viewports.close(&log_window);
        }
        // 1. The shell polls the kernel and draws banners.
        self.shell.update(ctx);
        // So may a job that ended now.
        self.follow_tab(ctx);
        // 2. An alert takes Escape and Enter before any screen below it can; a new refusal of the workspace opens one, unless the folder
        //    holds repositories: then it is searched and the dialog offers them.
        let mut intents = from_menu;
        gx_screens::pick_dialog::watch(
            &self.shell.kernel.view(),
            &mut self.alert,
            &mut self.pick,
            &mut intents,
        );
        // A credential question comes first: git waits for it, and it sits above the process sheet that is open under it.
        let credential_keys =
            gx_screens::credential_dialog::take_keys(ctx, &self.shell.kernel.view(), &mut self.credential);
        let script_keys = gx_screens::script_question::take_keys(ctx, &self.shell.kernel.view());
        let alert_keys = gx_screens::alert_dialog::take_keys(ctx, &mut self.alert);
        let directory_keys = gx_screens::open_directory_dialog::take_keys(ctx, &self.open_directory);
        // 3. The central area shows the browse window of the current repository, or the dashboard.
        // The native layout draws edge to edge; the classic one keeps egui's panel margin.
        let frame = if self.native {
            // Why: nothing else paints the area behind the screens; without a fill the clear colour shows through.
            let window = gx_ui_kit::theme::design::Design::of(ctx.style().visuals.dark_mode).window;
            eframe::egui::Frame::NONE.fill(window)
        } else {
            eframe::egui::Frame::central_panel(&ctx.style())
        };
        // Without a system menu bar the native layout has its menus in the window; the classic one draws its own below.
        #[cfg(not(target_os = "macos"))]
        if self.native {
            let _height = self.menu.strip(ctx);
            // Tests measure from under the strip, so one set of numbers holds with and without it.
            #[cfg(feature = "e2e")]
            if let Some((_, pump)) = self.control.as_mut() {
                pump.top = _height;
            }
        }
        eframe::egui::CentralPanel::default()
            .frame(frame)
            .show(ctx, |ui| {
                let view = self.shell.kernel.view();
                // The classic menu strip sits above both screens.
                if !self.native {
                    gx_screens::menu::menu_bar(
                        ui,
                        &view,
                        gitext::compose::current_git_platform(),
                        &mut intents,
                    );
                }
                match view.active_session() {
                    Some(session) => {
                        // Native: the toolbar strip over the left panel | content split; classic: the flat text toolbar
                        // over the grid.
                        if self.native {
                            ui.push_id(("view", self.browse.view), |ui| {
                                gx_screens::native_window::native_window(
                                    ui,
                                    &view,
                                    session,
                                    &mut self.browse,
                                    &mut intents,
                                );
                            });
                        } else {
                            gx_screens::toolbar::toolbar(ui, &view, session, &mut intents);
                            gx_screens::browse::browse(ui, &view, session, &mut self.browse, &mut intents);
                        }
                    }
                    None => {
                        gx_screens::dashboard::dashboard(ui, &view, &mut self.dashboard, &mut intents);
                        let settings = &mut self.browse.toolbar.settings;
                        gx_screens::settings_dialog::show(ui.ctx(), &view, settings, &mut intents);
                    }
                }
                #[cfg(feature = "e2e")]
                if let Some((_, pump)) = self.control.as_mut() {
                    pump.draw_harness(ui);
                }
            });
        // 3b. The Clone and Create repository dialogs opened over a repository (the Dashboard draws its own).
        let view = self.shell.kernel.view();
        if view.active_session().is_some() {
            gx_screens::init_dialog::show(ctx, &view, &mut self.dashboard.init, &mut intents);
            gx_screens::clone_dialog::show(ctx, &view, &mut self.dashboard.clone, &mut intents);
        }
        gx_screens::about_dialogs::show(ctx, &view, &mut self.about, &mut intents);
        self.recent_settings
            .take_if(|dialog| !gx_screens::recent_settings_dialog::show(ctx, &view, dialog, &mut intents));
        // 4. The credential question and the alert are drawn above the screens; an answer is applied with the screens' intents.
        // "Open local repository": what it ends with runs below with the screens' intents.
        if let Some(ended) = gx_screens::open_directory_dialog::show(
            ctx,
            &self.shell.kernel.view(),
            &mut self.open_directory,
            directory_keys,
            &mut intents,
        ) {
            if ended.locate {
                intents.extend(gx_screens::dashboard::located(
                    &mut self.dashboard,
                    ended.path.as_deref(),
                ));
            } else if let Some(path) = ended.path {
                intents.push(gx_screens::Intent::run(
                    "workspace.open",
                    serde_json::json!({ "path": path }),
                ));
            }
        }
        // A screen that asked for that dialog gets it from the next frame.
        intents.retain(|intent| match intent {
            gx_screens::Intent::OpenDirectory { locate } => {
                self.open_directory.ask(*locate);
                ctx.request_repaint();
                false
            }
            _ => true,
        });
        gx_screens::pick_dialog::show(ctx, &mut self.pick);
        gx_screens::credential_dialog::show(ctx, &mut self.credential, credential_keys, &mut intents);
        gx_screens::alert_dialog::show(ctx, &mut self.alert, alert_keys);
        gx_screens::script_question::show(ctx, &self.shell.kernel.view(), script_keys, &mut intents);
        // The sheet of a clone is the window's too: the new repository opens behind it and it stays until the person closes it.
        gx_screens::clone_dialog::show_progress(
            ctx,
            &self.shell.kernel.view(),
            &mut self.dashboard.clone,
            &mut intents,
        );
        // 5a. A dialog's question for a file to write goes back to that dialog: the fake save picker answers it in e2e builds, else the
        //     system's save dialog.
        let (saves, mut intents): (Vec<_>, Vec<_>) = intents
            .into_iter()
            .partition(|i| matches!(i, gx_screens::Intent::SaveFile { .. }));
        for save in saves {
            let gx_screens::Intent::SaveFile { name } = save else {
                continue;
            };
            #[cfg(feature = "e2e")]
            let path = self
                .control
                .as_mut()
                .and_then(|(_, pump)| pump.next_save_answer(&name));
            #[cfg(not(feature = "e2e"))]
            let path = gitext::dialogs::save(&name);
            self.browse.deliver_save_file(path);
            ctx.request_repaint();
        }
        self.outside(ctx, &mut intents);
        // 5. Apply what the screens asked for; pickers answer from the fake queue in e2e builds, else the system's dialogs.
        #[cfg(feature = "e2e")]
        let mut pick = |_: Option<gx_screens::BrowseField>| {
            self.control
                .as_mut()
                .and_then(|(_, pump)| pump.next_folder_answer())
        };
        #[cfg(not(feature = "e2e"))]
        let mut pick = gitext::dialogs::pick;
        // A request from the screens means the current tab is in use: its idle release starts counting again.
        if !intents.is_empty() {
            let _ = self.shell.kernel.dispatch(gx_kernel::CommandRequest::new(
                "workspace.activity",
                gx_contracts::Origin::Ui,
            ));
        }
        let applied = gitext::intents::apply_intents(&mut self.shell.kernel, intents, &mut pick);
        if applied
            .iter()
            .any(|a| matches!(a, gitext::intents::Applied::Quit))
        {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
        }
        if applied
            .iter()
            .any(|a| matches!(a, gitext::intents::Applied::PickCancelled))
        {
            ctx.request_repaint();
        }
        // A folder a Browse button asked for goes into the dialog's box; a cancelled picker changes nothing.
        for answer in &applied {
            let gitext::intents::Applied::Browsed { field, path } = answer else {
                continue;
            };
            // "Browse…" of the "Open local repository" dialog: the folder goes into its box.
            if *field == gx_screens::BrowseField::OpenDirectory {
                self.open_directory.deliver(path.clone());
                ctx.request_repaint();
                continue;
            }
            // The Create new repository dialog's "Browse": the folder goes into its location (a cancelled picker changes nothing).
            if *field == gx_screens::BrowseField::InitDirectory {
                if let Some(path) = path {
                    self.dashboard.init.form.location = path.clone();
                }
                ctx.request_repaint();
                continue;
            }
            // The patch dialogs' "Browse" (a cancelled picker changes nothing).
            if matches!(
                field,
                gx_screens::BrowseField::PatchOutput
                    | gx_screens::BrowseField::PatchFile
                    | gx_screens::BrowseField::PatchDirectory
            ) {
                self.browse.toolbar.branch_dialogs.deliver_patch(path.clone());
                ctx.request_repaint();
                continue;
            }
            // The Create worktree sheet's "Browse": the folder goes into its box (a cancelled picker changes nothing).
            if *field == gx_screens::BrowseField::WorktreeDirectory {
                self.browse.deliver_folder(path.clone());
                ctx.request_repaint();
                continue;
            }
            // A Browse button of the Settings dialog: the file goes into the setting that asked (a cancelled picker changes nothing).
            if *field == gx_screens::BrowseField::SettingsFile {
                self.browse.deliver_file(path.clone());
                ctx.request_repaint();
                continue;
            }
            if let Some(path) = path {
                gx_screens::clone_dialog::set_browsed(&mut self.dashboard.clone, *field, path);
                ctx.request_repaint();
            }
        }
        #[cfg(feature = "e2e")]
        if let Some((_, pump)) = self.control.as_mut() {
            pump.pump(ctx, &mut self.shell);
        }
        self.marks.frame(&self.shell.kernel.view());
        // 6. The window's place is remembered for the next start.
        self.remember_window(ctx);
        // 7. A smoke run closes after the first frame.
        if self.exit_after_first_frame {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
        }
    }
}

/// The error box of a machine without git. A test cannot close a box of the system, so it names a file that gets the text instead.
fn tell_no_git() {
    #[cfg(feature = "e2e")]
    if let Some(file) = std::env::var_os("GITEXT_E2E_ERROR_BOX") {
        let _ = std::fs::write(file, gitext::compose::GIT_MISSING);
        return;
    }
    gitext::dialogs::error("GitExt", gitext::compose::GIT_MISSING);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 0. Before any thread starts: memory that is freed later can go back to the system.
    gx_platform::share_one_store();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let env = |name: &str| std::env::var(name).ok();
    match decide_mode(&args, &env) {
        // 1. git asked for a credential: relay to the running app and print the answer.
        Mode::Askpass { prompt, port, token } => {
            if let Some(answer) = gx_platform::run_askpass_client(&port, &token, &prompt) {
                println!("{answer}");
                return Ok(());
            }
            std::process::exit(1);
        }
        // 2. The app.
        Mode::App {
            smoke_exit,
            cli,
            args,
        } => {
            gitext::perf::mark("main_entered");
            // 0. One instance per data folder: a later launch hands its arguments over and ends here.
            let cwd = std::env::current_dir()
                .map(|dir| dir.to_string_lossy().into_owned())
                .unwrap_or_default();
            let instance = match ComposeOptions::from_env(&env).paths() {
                Some(paths) if !smoke_exit => match gitext::launch::single(paths.data_dir(), &cwd, &args) {
                    Ok(None) => return Ok(()),
                    Ok(instance) => instance,
                    // A lock that cannot be taken must not keep the app from starting.
                    Err(_) => None,
                },
                _ => None,
            };
            let composed =
                compose(&ComposeOptions::from_env(&env)).map_err(|e| format!("cannot start: {e:?}"))?;
            gitext::perf::mark("kernel_ready");
            // A smoke run is asked whether the app works here, and it does not without git.
            if smoke_exit && !composed.git.wait() {
                return Err(gitext::compose::GIT_MISSING.into());
            }
            // 1. The window opens where and as large as it was (`window-state.json`).
            let stored = gitext::session::stored(&composed.paths);
            let options = eframe::NativeOptions {
                viewport: gitext::session::viewport(gitext::session::on_a_display(
                    stored,
                    &gx_platform::displays(),
                )),
                ..Default::default()
            };
            // e2e on macOS: the window stays behind the other programs when the harness asks for it.
            #[cfg(all(feature = "e2e", target_os = "macos"))]
            let options = gitext::e2e::behind_if_asked(options, &env);
            let invoked_with_path = cli.path.is_some();
            eframe::run_native(
                "GitExt",
                options,
                Box::new(move |cc| {
                    gitext::perf::mark("window_created");
                    // 0. The design's fonts, icons and light theme (the Electron reference pictures are light).
                    gx_ui_kit::fonts::install(&cc.egui_ctx);
                    gx_ui_kit::icons::install(&cc.egui_ctx);
                    gx_screens::spoken_names::install(&cc.egui_ctx);
                    gx_ui_kit::theme::design::apply(&cc.egui_ctx, false);
                    // 1. The control channel (e2e builds only) needs the egui context to wake the UI.
                    #[cfg(feature = "e2e")]
                    let control = gitext::e2e::start_from_env(&cc.egui_ctx, &env);
                    #[cfg(feature = "e2e")]
                    let control = control.map(|(server, mut pump)| {
                        pump.command_log = Some(composed.command_log.clone());
                        pump.counters = composed.counters.clone();
                        (server, pump)
                    });
                    // A window of its own gets none of the control channel's input, so under test it is drawn inside the main one
                    // (`GITEXT_E2E_OS_WINDOWS=1` keeps the real window, for the case that counts windows).
                    #[cfg(feature = "e2e")]
                    cc.egui_ctx.set_embed_viewports(
                        control.is_some() && env("GITEXT_E2E_OS_WINDOWS").as_deref() != Some("1"),
                    );
                    // A file change or another thread's request wakes an idle window.
                    let waking = cc.egui_ctx.clone();
                    composed.kernel.wake_with(move || waking.request_repaint());
                    // So does the end of the search for git, which may have found none.
                    let waking = cc.egui_ctx.clone();
                    composed.git.when_ended(move || waking.request_repaint());
                    if let Some(instance) = &instance {
                        instance.wake_with(&cc.egui_ctx);
                    }
                    // 2. "Open last working directory on startup": the newest repository opens before the first frame, quietly.
                    let mut kernel = composed.kernel;
                    if let Some(open) = gitext::session::restore_intent(&kernel.view(), invoked_with_path) {
                        gitext::intents::apply_intents(&mut kernel, vec![open], &mut |_| None);
                    }
                    // 3. `gitext <verb> <path>`: the path opens in place of the last repository, the verb follows.
                    let pending = invoked_with_path
                        .then(|| {
                            gitext::launch::ask(
                                &mut kernel,
                                "integration.cli",
                                gx_contracts::Origin::Launch,
                                gitext::launch::arguments(&args, &cwd),
                            )
                        })
                        .flatten();
                    // The interface style in effect (the environment, else the setting); a change needs a restart.
                    let native = kernel
                        .view()
                        .slice::<gx_feature_appearance::AppearanceState>()
                        .is_none_or(|look| {
                            look.interface_style() == gx_feature_appearance::InterfaceStyle::Native
                        });
                    Ok(Box::new(GitExtApp {
                        shell: ShellApp::new(kernel),
                        bounds: gitext::session::BoundsSaver::new(stored),
                        normal: stored,
                        paths: composed.paths,
                        git: composed.git,
                        dashboard: Default::default(),
                        browse: Default::default(),
                        tabs: Default::default(),
                        alert: Default::default(),
                        pick: Default::default(),
                        credential: Default::default(),
                        open_directory: Default::default(),
                        log: composed.command_log,
                        #[cfg(target_os = "macos")]
                        mac: gitext::mac_window::MacWindow::default(),
                        menu: gitext::native_menu::MenuBar::new(&cc.egui_ctx),
                        command_log: Default::default(),
                        about: Default::default(),
                        recent_settings: None,
                        instance,
                        pending,
                        stays_behind: cfg!(feature = "e2e")
                            && env("GITEXT_E2E_BEHIND").as_deref() == Some("1"),
                        exit_after_first_frame: smoke_exit,
                        native,
                        // The window starts with the light tokens installed above; the first frame switches when the setting says dark.
                        dark: false,
                        title: String::new(),
                        marks: Default::default(),
                        #[cfg(feature = "e2e")]
                        control,
                    }))
                }),
            )?;
            Ok(())
        }
    }
}
