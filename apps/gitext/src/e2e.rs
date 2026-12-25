//! E2E build only: the control-channel backend and the UI-thread pump that answers it.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::{self, Context, Event, PointerButton, Pos2};
use gx_contracts::Origin;
use gx_control::Backend;
use gx_kernel::CommandRequest;
use gx_shell::app::ShellApp;
use gx_ui_kit::widgets::a11y::{enable_inspect, spoken, take_frame_nodes, watch_spoken, UiNode};
use serde_json::{json, Value};

/// How long a control call may wait for the UI thread.
const CALL_TIMEOUT: Duration = Duration::from_secs(60);

/// Calls that only read state: they neither change the UI nor restart the settling countdown.
const READ_ONLY_METHODS: [&str; 9] = [
    "ui.spoken",
    "app.menu",
    "app.native",
    "app.commandLog",
    "ui.inspect",
    "ui.window",
    "app.metrics",
    "state.inspect",
    "engine.commands",
];

type Reply = Sender<Result<Value, String>>;

struct Request {
    method: String,
    params: Value,
    reply: Reply,
}

/// The control-channel side: forwards every call to the UI thread and waits for the answer.
pub struct Bridge {
    tx: Mutex<Sender<Request>>,
    ctx: Context,
}

impl Backend for Bridge {
    fn call(&self, method: &str, params: &Value) -> Result<Value, String> {
        // 1. Hand the call to the UI thread and wake it (an idle app draws no frames).
        let (reply, answer) = channel();
        let request = Request {
            method: method.to_owned(),
            params: params.clone(),
            reply,
        };
        self.tx
            .lock()
            .map_err(|_| "bridge poisoned".to_owned())?
            .send(request)
            .map_err(|_| "app is gone".to_owned())?;
        self.ctx.request_repaint();
        // 2. Wait for the answer; a stuck UI thread is an error, not a hang.
        answer
            .recv_timeout(CALL_TIMEOUT)
            .map_err(|_| format!("timeout waiting for {method}"))?
    }
}

/// Starts the server when `GITEXT_CONTROL_PORT` and `GITEXT_CONTROL_TOKEN` are set; returns it with the UI-side pump.
pub fn start_from_env(
    ctx: &Context,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<(gx_control::ControlServer, Pump)> {
    let port: u16 = env(gx_control::ENV_PORT)?.parse().ok()?;
    let token = env(gx_control::ENV_TOKEN)?;
    let (tx, rx) = channel();
    let bridge = Arc::new(Bridge {
        tx: Mutex::new(tx),
        ctx: ctx.clone(),
    });
    let server = gx_control::ControlServer::start(port, &token, bridge).ok()?;
    // The client learns the port from this line on stdout.
    println!("GITEXT_CONTROL_LISTENING {}", server.port());
    enable_inspect(ctx);
    let mut pump = Pump::new(rx);
    // The harness widgets exist only for the harness suite; screens are photographed and tested without them.
    pump.show_harness = env("GITEXT_E2E_HARNESS").as_deref() == Some("1");
    Some((server, pump))
}

/// e2e on macOS: with `GITEXT_E2E_BEHIND=1` the window opens behind every other window of every program (window level just under the
/// normal one) and the program never becomes the active one (no Dock icon, no focus taken from the person at the keyboard), so a test run
/// does not pop up over their work and their typing never reaches the test window. The tests do not depend on the operating system's
/// idea of the front window: input comes through the control channel and the window counts as focused by itself (`raw_input_hook`).
/// Without the variable nothing changes.
#[cfg(target_os = "macos")]
pub fn behind_if_asked(
    mut options: eframe::NativeOptions,
    env: &dyn Fn(&str) -> Option<String>,
) -> eframe::NativeOptions {
    use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
    // 1. Not asked: the window opens as it always did.
    if env("GITEXT_E2E_BEHIND").as_deref() != Some("1") {
        return options;
    }
    // 2. The window: below the normal level and not made the key window when it opens.
    options.viewport = options
        .viewport
        .with_window_level(eframe::egui::WindowLevel::AlwaysOnBottom)
        .with_active(false);
    // 3. The program: an accessory (no Dock icon, never frontmost by itself) that does not pull itself in front of the other programs.
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_activation_policy(ActivationPolicy::Accessory);
        builder.with_activate_ignoring_other_apps(false);
    }));
    options
}

/// UI-thread state of the control channel.
pub struct Pump {
    rx: Receiver<Request>,
    nodes: Vec<UiNode>,
    queued: Vec<Event>,
    /// The keys held down during the frame that carries the queued clicks (a click with Command or Shift, which the grid reads from the
    /// frame's modifiers); cleared once that frame took them.
    held: Option<egui::Modifiers>,
    /// Input played one step per frame (a drag needs the pointer to move across frames before egui calls it a drag).
    script: VecDeque<Vec<Event>>,
    frame: u64,
    quiet_frames: u32,
    fake_folders: VecDeque<String>,
    /// What the fake save-file picker answers next (`None`: the pick is cancelled), and the name it was last asked to suggest.
    fake_saves: VecDeque<Option<String>>,
    last_save_name: Option<String>,
    screenshots: Vec<(Reply, PathBuf)>,
    /// State of the harness widgets drawn in e2e builds.
    pub harness: HarnessState,
    /// The menu bar as shown, for `app.menu`, and the items `app.menuChoose` asked for.
    pub menu: serde_json::Value,
    /// What the Dock icon and the title bar show, for `app.native`.
    pub native: serde_json::Value,
    pub menu_choices: Vec<String>,
    /// The app's git calls, for `app.commandLog`.
    pub command_log: Option<gx_feature_command_log::SharedCommandLog>,
    /// What `app.metrics` counts, and the newest frames' times in milliseconds.
    pub counters: crate::counters::Counters,
    pub frame_times: VecDeque<f32>,
    /// Paths `ui.drop` queued.
    drops: Vec<std::path::PathBuf>,
    /// Whether the harness widgets are drawn (`GITEXT_E2E_HARNESS=1`, the harness suite only).
    pub show_harness: bool,
    /// Whether the window reports itself focused (always, unless a test says the window lost the focus: `ui.focus`).
    pub focused: bool,
    /// Whether `ui.spoken` has started its list.
    watching_spoken: bool,
    /// The height of the menu strip across the top of the window (0 with a system menu bar). What a test sends and reads (`ui.inspect`,
    /// `ui.spoken`, `ui.clickAt`, `ui.resize`, `ui.screenshot`) is measured from under it: the area the original's numbers are about.
    pub top: f32,
    /// The title the window was given, for `ui.window` on X11.
    pub title: String,
}

/// Values behind the harness widgets.
#[derive(Default, Debug)]
pub struct HarnessState {
    pub clicks: u32,
    pub input: String,
    pub picked: String,
}

impl Pump {
    fn new(rx: Receiver<Request>) -> Self {
        Self {
            rx,
            nodes: Vec::new(),
            queued: Vec::new(),
            held: None,
            script: VecDeque::new(),
            frame: 0,
            quiet_frames: 0,
            fake_folders: VecDeque::new(),
            fake_saves: VecDeque::new(),
            last_save_name: None,
            screenshots: Vec::new(),
            harness: HarnessState::default(),
            command_log: None,
            counters: Default::default(),
            frame_times: VecDeque::new(),
            menu: serde_json::Value::Null,
            native: serde_json::Value::Null,
            menu_choices: Vec::new(),
            drops: Vec::new(),
            show_harness: false,
            focused: true,
            watching_spoken: false,
            top: 0.0,
            title: String::new(),
        }
    }

    /// Files to report as dropped on the next frame (called from `raw_input_hook`).
    pub fn take_drops(&mut self) -> Vec<egui::DroppedFile> {
        std::mem::take(&mut self.drops)
            .into_iter()
            .map(|path| egui::DroppedFile {
                path: Some(path),
                ..Default::default()
            })
            .collect()
    }

    /// Events to inject into the next frame's input (called from `raw_input_hook`).
    pub fn take_events(&mut self) -> Vec<Event> {
        let mut events = std::mem::take(&mut self.queued);
        // One step of a scripted gesture per frame.
        if let Some(step) = self.script.pop_front() {
            events.extend(step);
        }
        events
    }

    /// The keys held during the next frame (called from `raw_input_hook`, with [`Pump::take_events`]): a click with Command or Shift
    /// reads them from the frame's modifiers, the press events alone do not carry them to `Ui::input`.
    pub fn take_held(&mut self) -> Option<egui::Modifiers> {
        self.held.take()
    }

    /// Next answer the fake folder picker gives.
    pub fn next_folder_answer(&mut self) -> Option<String> {
        self.fake_folders.pop_front()
    }

    /// The answer of the fake save-file picker to a question suggesting `name`: the next queued one, and a cancel when none is queued.
    pub fn next_save_answer(&mut self, name: &str) -> Option<String> {
        self.last_save_name = Some(name.to_owned());
        self.fake_saves.pop_front().flatten()
    }

    /// One frame: answers queued calls, reads screenshots, keeps the node list of the last frame.
    pub fn pump(&mut self, ctx: &Context, shell: &mut ShellApp) {
        self.frame += 1;
        // 1. Nodes tagged during the previous frame are what a client can see and click now.
        let fresh = take_frame_nodes(ctx);
        if !fresh.is_empty() || self.nodes.is_empty() {
            self.nodes = fresh;
        }
        // 2. Screenshots requested earlier arrive as input events.
        let shots: Vec<_> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| {
                    if let Event::Screenshot { image, .. } = e {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
                .collect()
        });
        for image in shots {
            if let Some((reply, path)) = self.screenshots.pop() {
                let _ = reply.send(save_png(&image, &path, ctx.pixels_per_point(), self.top));
            }
        }
        // 3. Answer every call that arrived; read-only calls (polling) do not count as activity, otherwise a
        //    client polling faster than two frames could never see the app settle on a vsync-paced display.
        let mut busy = !self.queued.is_empty() || !self.script.is_empty() || !self.screenshots.is_empty();
        while let Ok(request) = self.rx.try_recv() {
            busy |= !READ_ONLY_METHODS.contains(&request.method.as_str());
            self.handle(ctx, shell, request);
        }
        // 4. Settled = quiet for two frames with no queued input, jobs or due work.
        if busy || jobs_running(shell) {
            self.quiet_frames = 0;
        } else {
            self.quiet_frames += 1;
        }
        // 5. Keep frames coming while a call may still change something. A running job wakes the window itself when it ends; frames forced
        //    until then would hide how often the app draws.
        if self.quiet_frames < 2 && !jobs_running(shell) {
            ctx.request_repaint();
        }
    }

    fn settled(&self, shell: &ShellApp) -> bool {
        self.quiet_frames >= 2 && self.queued.is_empty() && self.script.is_empty() && !jobs_running(shell)
    }

    /// Centre of the widget `id`; with `label`, the first one carrying exactly that label (lists repeat ids).
    fn center_of(&self, id: &str, label: Option<&str>) -> Result<Pos2, String> {
        let node = self
            .nodes
            .iter()
            .find(|n| n.id == id && label.is_none_or(|l| n.label.as_deref() == Some(l)))
            .ok_or_else(|| format!("no widget with id {id}"))?;
        if !node.enabled {
            return Err(format!("widget {id} is disabled"));
        }
        Ok(Pos2::new(
            (node.rect[0] + node.rect[2]) / 2.0,
            (node.rect[1] + node.rect[3]) / 2.0,
        ))
    }

    fn queue_clicks(&mut self, pos: Pos2, button: PointerButton, count: usize, modifiers: egui::Modifiers) {
        self.queued.push(Event::PointerMoved(pos));
        // The keys are down for the whole frame the clicks arrive in.
        if modifiers != egui::Modifiers::NONE {
            self.held = Some(modifiers);
        }
        for _ in 0..count {
            for pressed in [true, false] {
                self.queued.push(Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                });
            }
        }
    }

    /// Presses at `from`, moves to `to` in four steps and lets go there: one step per frame.
    fn queue_drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos: Pos2, pressed: bool| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.queued.push(Event::PointerMoved(from));
        self.script.push_back(vec![button(from, true)]);
        for step in 1..=4 {
            let at = from + (to - from) * (step as f32 / 4.0);
            self.script.push_back(vec![Event::PointerMoved(at)]);
        }
        self.script.push_back(vec![button(to, false)]);
    }

    fn handle(&mut self, ctx: &Context, shell: &mut ShellApp, request: Request) {
        let Request {
            method,
            params,
            reply,
        } = request;
        let str_param = |name: &str| params.get(name).and_then(Value::as_str).map(str::to_owned);
        let outcome: Result<Value, String> = match method.as_str() {
            "engine.commands" => Ok(json!(shell
                .kernel
                .commands()
                .into_iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>())),
            "engine.execute" => match str_param("id") {
                None => Err("missing id".into()),
                Some(id) => {
                    let mut command = CommandRequest::new(id, Origin::Control)
                        .with_params(params.get("params").cloned().unwrap_or(Value::Null));
                    if let Some(repo) = params.get("repo").and_then(Value::as_u64) {
                        command = command.on_repo(gx_kernel::SessionId(repo));
                    }
                    shell.kernel.dispatch(command).map_err(|e| format!("{e:?}"))
                }
            },
            // Every git call so far, as the Command log holds it (already redacted).
            "app.commandLog" => Ok(json!(self
                .command_log
                .as_ref()
                .map(|log| log.changes(0).entries)
                .unwrap_or_default())),
            "app.menu" => Ok(self.menu.clone()),
            "app.native" => Ok(self.native.clone()),
            "app.menuChoose" => str_param("id").ok_or_else(|| "missing id".to_owned()).map(|id| {
                self.menu_choices.push(id);
                json!(true)
            }),
            "state.inspect" => Ok(
                json!({ "pendingJobs": shell.kernel.pending_jobs(), "sessions": shell.kernel.sessions().len(), "current": shell.kernel.view().active_session().map(|id| id.0) }),
            ),
            // What a screen reader is told about each widget that takes a click; the first call only starts the list.
            "ui.spoken" => {
                if !self.watching_spoken {
                    self.watching_spoken = true;
                    watch_spoken(ctx);
                    ctx.request_repaint();
                }
                let nodes = spoken(ctx);
                Ok(nodes
                    .iter()
                    .map(|n| json!({ "id": n.test_id, "role": n.role, "name": n.name, "rect": below(n.rect.map(|v| v as f32), self.top), "focusable": n.focusable }))
                    .collect())
            }
            "ui.inspect" => Ok(json!({
                "frame": self.frame,
                "settled": self.settled(shell),
                "nodes": self.nodes.iter().map(|n| json!({ "id": n.id, "label": n.label, "rect": below(n.rect, self.top), "enabled": n.enabled, "focused": n.focused })).collect::<Vec<_>>(),
            })),
            "ui.clickId" | "ui.rightClickId" | "ui.dblClickId" => str_param("id")
                .ok_or_else(|| "missing id".to_owned())
                .and_then(|id| {
                    let pos = self.center_of(&id, str_param("label").as_deref())?;
                    let (button, count) = match method.as_str() {
                        "ui.rightClickId" => (PointerButton::Secondary, 1),
                        "ui.dblClickId" => (PointerButton::Primary, 2),
                        _ => (PointerButton::Primary, 1),
                    };
                    // `cmd` and `shift` hold the Command or Shift key down for the click (a toggle or a range in a list).
                    let flag = |n: &str| params.get(n).and_then(Value::as_bool).unwrap_or(false);
                    let modifiers = egui::Modifiers {
                        shift: flag("shift"),
                        mac_cmd: flag("cmd"),
                        command: flag("cmd"),
                        ..egui::Modifiers::NONE
                    };
                    self.queue_clicks(pos, button, count, modifiers);
                    Ok(json!(true))
                }),
            // The pointer comes to rest on a widget, without pressing (what shows a tooltip).
            "ui.hoverId" => str_param("id")
                .ok_or_else(|| "missing id".to_owned())
                .and_then(|id| {
                    let pos = self.center_of(&id, str_param("label").as_deref())?;
                    self.queued.push(Event::PointerMoved(pos));
                    Ok(json!(true))
                }),
            // A click at a point, for a widget that has no node of its own where the press must land (the colour picker's square).
            "ui.clickAt" => {
                let coordinate = |name: &str| params.get(name).and_then(Value::as_f64).map(|v| v as f32);
                match (coordinate("x"), coordinate("y")) {
                    (Some(x), Some(y)) => {
                        self.queue_clicks(
                            Pos2::new(x, y + self.top),
                            PointerButton::Primary,
                            1,
                            egui::Modifiers::NONE,
                        );
                        Ok(json!(true))
                    }
                    _ => Err("missing x or y".to_owned()),
                }
            }
            "ui.dragId" => str_param("id")
                .ok_or_else(|| "missing id".to_owned())
                .and_then(|id| {
                    let from = self.center_of(&id, None)?;
                    let delta = |name: &str| params.get(name).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                    self.queue_drag(from, from + egui::vec2(delta("dx"), delta("dy")));
                    Ok(json!(true))
                }),
            // A turn of the mouse wheel over the middle of a widget: `dy` points down (negative: up), the way a trackpad scrolls a list.
            "ui.scrollId" => str_param("id")
                .ok_or_else(|| "missing id".to_owned())
                .and_then(|id| {
                    let at = self.center_of(&id, None)?;
                    let turn = |name: &str| params.get(name).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                    let (dx, dy) = (turn("dx"), turn("dy"));
                    self.queued.push(Event::PointerMoved(at));
                    // The wheel's own sign is the opposite of the scroll: a positive delta moves the content down.
                    self.queued.push(Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(-dx, -dy),
                        modifiers: egui::Modifiers::NONE,
                    });
                    Ok(json!(true))
                }),
            "ui.text" => str_param("text")
                .ok_or_else(|| "missing text".to_owned())
                .map(|text| {
                    self.queued.push(Event::Text(text));
                    json!(true)
                }),
            "ui.key" => str_param("key")
                .ok_or_else(|| "missing key".to_owned())
                .and_then(|name| {
                    let key = egui::Key::from_name(&name).ok_or_else(|| format!("unknown key {name}"))?;
                    let flag = |n: &str| params.get(n).and_then(Value::as_bool).unwrap_or(false);
                    // `ctrl` is the command chord of the platform for editing keys; `cmd` is the keymap's `mod`: a real Command key on a
                    // Mac (the shortcuts read `modifiers.mac_cmd` there), Ctrl elsewhere.
                    let mac = cfg!(target_os = "macos");
                    let modifiers = egui::Modifiers {
                        alt: flag("alt"),
                        ctrl: flag("ctrl") || (flag("cmd") && !mac),
                        shift: flag("shift"),
                        mac_cmd: flag("cmd") && mac,
                        command: flag("ctrl") || flag("cmd"),
                    };
                    for pressed in [true, false] {
                        self.queued.push(Event::Key {
                            key,
                            physical_key: Some(key),
                            pressed,
                            repeat: false,
                            modifiers,
                        });
                    }
                    Ok(json!(true))
                }),
            "ui.screenshot" => {
                let path = str_param("path").ok_or_else(|| "missing path".to_owned());
                match path {
                    Ok(path) => {
                        // The answer comes with a later frame, once the renderer delivered the image.
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
                        self.screenshots.push((reply, PathBuf::from(path)));
                        return;
                    }
                    Err(e) => Err(e),
                }
            }
            "ui.windows" => Ok(json!(shell.viewports.entries().len() + 1)),
            // A window that loses the focus and gets it back (a test cannot make the OS do that): the frames report it.
            // A file or folder dropped on the window (a test cannot drag from the Finder): the next frame reports it.
            "ui.drop" => {
                let path = params.get("path").and_then(Value::as_str).unwrap_or_default();
                self.drops.push(path.into());
                ctx.request_repaint();
                Ok(json!(true))
            }
            "ui.focus" => {
                self.focused = params.get("focused").and_then(Value::as_bool).unwrap_or(true);
                Ok(json!(true))
            }
            // The window's rectangles as the window system reports them (points): the frame and the content.
            "ui.window" => {
                let info = ctx.input(|i| i.viewport().clone());
                let rect = |r: Option<egui::Rect>| r.map(|r| [r.min.x, r.min.y, r.width(), r.height()]);
                // Why: winit cannot read a title back on X11 (it answers ""); there the answer is what the window was given.
                let title = info
                    .title
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| self.title.clone());
                Ok(json!({
                    "outer": rect(info.outer_rect),
                    "inner": rect(info.inner_rect),
                    "title": title,
                    "maximized": info.maximized,
                    "fullscreen": info.fullscreen,
                }))
            }
            // Moves the window (its outer corner) and/or gives its content a size, like a person dragging it.
            "ui.setWindow" => {
                let number = |name: &str| params.get(name).and_then(Value::as_f64).map(|v| v as f32);
                if let (Some(x), Some(y)) = (number("x"), number("y")) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
                }
                if let (Some(w), Some(h)) = (number("width"), number("height")) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
                }
                Ok(json!(true))
            }
            "ui.resize" => {
                let w = params.get("width").and_then(Value::as_f64).unwrap_or(1280.0) as f32;
                let h = params.get("height").and_then(Value::as_f64).unwrap_or(800.0) as f32;
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h + self.top)));
                Ok(json!(true))
            }
            "platform.fake.pickFolder" => {
                str_param("path")
                    .ok_or_else(|| "missing path".to_owned())
                    .map(|p| {
                        self.fake_folders.push_back(p);
                        json!(true)
                    })
            }
            // A save-file picker's next answer: the path given, or a cancel when there is none.
            "platform.fake.pickSaveFile" => {
                self.fake_saves.push_back(str_param("path"));
                Ok(json!(true))
            }
            // The name the save-file picker was last asked to suggest (null before it was asked).
            "platform.fake.lastSaveName" => Ok(json!(self.last_save_name)),
            "app.metrics" => {
                let view = shell.kernel.view();
                // The rows of every open repository, not only of the one on screen: closed ones must give theirs back.
                let sessions = view.sessions();
                let rows: usize = sessions
                    .iter()
                    .filter_map(|id| view.session::<gx_feature_revisions::RevisionsState>(*id)?.page())
                    .map(|page| page.revisions.len())
                    .sum();
                let mut all = json!({
                    "frames": shell.frames(),
                    "pendingJobs": shell.kernel.pending_jobs(),
                    "sessions_open": sessions.len(),
                    "grid_rows_loaded": rows,
                    "textures_allocated": ctx.tex_manager().read().num_allocated(),
                    "frame_time_ms_p95": crate::counters::Counters::p95(&self.frame_times),
                });
                for (name, number) in self.counters.numbers() {
                    all[name] = json!(number);
                }
                Ok(all)
            }
            "app.quit" => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                Ok(json!(true))
            }
            other => Err(format!("unknown method {other}")),
        };
        let _ = reply.send(outcome);
    }

    /// Draws the harness widgets (test hooks that only exist in e2e builds).
    pub fn draw_harness(&mut self, ui: &mut egui::Ui) {
        // 1. Nothing is drawn unless the harness suite asked for it.
        if !self.show_harness {
            return;
        }
        // 2. A rule sets the harness widgets apart from the screen above them.
        ui.separator();
        use gx_ui_kit::widgets::{
            a11y::{name, tag},
            controls,
        };
        ui.heading("e2e harness");
        // Labels are tagged and named with their text so a test can read what the app shows.
        let text = format!("clicks: {}", self.harness.clicks);
        let clicks = ui.label(&text);
        tag(ui.ctx(), &clicks, Some("harness-clicks"));
        name(ui.ctx(), &clicks, &text);
        if controls::button(
            ui,
            &controls::ButtonSpec {
                label: Some("Count"),
                test_id: Some("harness-button"),
                ..Default::default()
            },
        ) {
            self.harness.clicks += 1;
        }
        if let (Some(next), _) = controls::text_box(ui, &self.harness.input, false, Some("harness-input")) {
            self.harness.input = next;
        }
        let text = format!("typed: {}", self.harness.input);
        let echo = ui.label(&text);
        tag(ui.ctx(), &echo, Some("harness-typed"));
        name(ui.ctx(), &echo, &text);
        if controls::button(
            ui,
            &controls::ButtonSpec {
                label: Some("Pick folder"),
                test_id: Some("harness-pick"),
                ..Default::default()
            },
        ) {
            self.harness.picked = self
                .next_folder_answer()
                .unwrap_or_else(|| "(cancelled)".to_owned());
        }
        let text = format!("picked: {}", self.harness.picked);
        let picked = ui.label(&text);
        tag(ui.ctx(), &picked, Some("harness-picked"));
        name(ui.ctx(), &picked, &text);
    }
}

/// `rect` (left, top, right, bottom) measured from `top` down.
fn below(rect: [f32; 4], top: f32) -> [f32; 4] {
    [rect[0], rect[1] - top, rect[2], rect[3] - top]
}

/// Whether jobs still run that the app can finish by itself. A job that waits for the person's answer (git asked for a password)
/// does not count: nothing moves until the window is used, so a test must be able to look at the window and answer.
fn jobs_running(shell: &ShellApp) -> bool {
    shell.kernel.pending_jobs() > 0
        && gx_screens::credential_dialog::pending(&shell.kernel.view()).is_none()
        && gx_screens::script_question::pending(&shell.kernel.view()).is_none()
}

/// Saves a screenshot; the reply carries the display scale (physical pixels per logical point) so a picture is never
/// compared at a guessed scale.
fn save_png(image: &egui::ColorImage, path: &std::path::Path, scale: f32, top: f32) -> Result<Value, String> {
    let (w, h) = (image.size[0] as u32, image.size[1] as u32);
    let mut bytes = Vec::with_capacity(image.pixels.len() * 4);
    for p in &image.pixels {
        bytes.extend_from_slice(&[p.r(), p.g(), p.b(), p.a()]);
    }
    let buffer = image::RgbaImage::from_raw(w, h, bytes).ok_or("bad screenshot size")?;
    // The menu strip is cut off: the picture starts where the test's coordinates do.
    let cut = ((top * scale).round() as u32).min(h);
    let h = h - cut;
    let buffer = image::imageops::crop_imm(&buffer, 0, cut, w, h).to_image();
    buffer.save(path).map_err(|e| e.to_string())?;
    Ok(json!({ "path": path, "width": w, "height": h, "scale": scale }))
}
