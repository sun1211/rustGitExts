//! Test client for the control channel, with the helper names of `$SRC` `e2e/support/{harness,ui}.ts`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// How long `wait_for` polls before giving up.
const DEFAULT_WAIT: Duration = Duration::from_secs(30);

/// Idle proof: how long the app is left alone between two looks at its frame counter.
const IDLE_GAP: Duration = Duration::from_millis(150);

/// Frames the two looks themselves cause (a wake-up draws about one and a half frames per call); a fresh window on
/// macOS repaints at the display rate (about nine frames in [`IDLE_GAP`]), which is far above this.
const IDLE_FRAMES: u64 = 3;

/// Options of one launch.
#[derive(Clone, Debug)]
pub struct LaunchOptions {
    /// The e2e binary.
    pub binary: PathBuf,
    /// Extra environment for the app.
    pub env: Vec<(String, String)>,
    /// Command-line arguments.
    pub args: Vec<String>,
    /// Config + HOME folder; a fresh temp one when `None`.
    pub data_dir: Option<PathBuf>,
}

/// The window as reported by `ui.window`.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowInfo {
    /// The frame: `[left, top, width, height]`.
    pub outer: [f64; 4],
    /// The content: `[left, top, width, height]`.
    pub inner: [f64; 4],
    pub maximized: bool,
    pub fullscreen: bool,
}

/// One widget as reported by `ui.inspect`.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub label: Option<String>,
    pub rect: [f64; 4],
    pub enabled: bool,
    pub focused: bool,
}

/// A running app with an authenticated control connection.
pub struct App {
    child: Child,
    stream: TcpStream,
    reader: BufReader<TcpStream>,
    next_id: u64,
    /// The isolated config/HOME folder of this run.
    pub data_dir: PathBuf,
    owns_data_dir: bool,
}

/// A unique folder under the system temp dir.
pub fn temp_dir(label: &str) -> std::io::Result<PathBuf> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("gitext-e2e-{label}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Starts the app with the control channel on a free port and connects to it.
pub fn launch_app(options: &LaunchOptions) -> Result<App, String> {
    // 1. Isolated data: config folder and HOME so the user's real settings and git config are never touched.
    let (data_dir, owns_data_dir) = match &options.data_dir {
        Some(dir) => (dir.clone(), false),
        None => (temp_dir("app").map_err(|e| e.to_string())?, true),
    };
    let token = format!(
        "{:x}{:x}",
        std::process::id(),
        Instant::now().elapsed().as_nanos() ^ 0x9e37_79b9
    );
    let mut command = Command::new(&options.binary);
    command
        .args(&options.args)
        .env("GITEXT_CONFIG_DIR", data_dir.join("config"))
        .env("HOME", &data_dir)
        .env("GIT_CONFIG_GLOBAL", data_dir.join("gitconfig"))
        .env("GITEXT_SECURE_STORE", "memory")
        .env(gx_control_env_port(), "0")
        .env(gx_control_env_token(), &token)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    // The window opens behind every other program's windows and takes no focus, so a test run does not pop up over the person's work
    // (macOS; other systems ignore it). `GITEXT_E2E_BEHIND=0` in the environment of the run keeps the window in front, as it used to be.
    if std::env::var_os("GITEXT_E2E_BEHIND").is_none() {
        command.env("GITEXT_E2E_BEHIND", "1");
    }
    for (key, value) in &options.env {
        command.env(key, value);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", options.binary.display()))?;
    // 2. The app prints the port it listens on.
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let mut lines = BufReader::new(stdout);
    let started = Instant::now();
    let port = loop {
        let mut line = String::new();
        let read = lines.read_line(&mut line).map_err(|e| e.to_string())?;
        if read == 0 {
            return Err("app exited before the control channel was ready".into());
        }
        if let Some(rest) = line.trim().strip_prefix("GITEXT_CONTROL_LISTENING ") {
            break rest.parse::<u16>().map_err(|e| e.to_string())?;
        }
        if started.elapsed() > Duration::from_secs(60) {
            return Err("control channel did not start in 60 s".into());
        }
    };
    // 3. Keep draining stdout so the app never blocks on a full pipe.
    std::thread::spawn(move || {
        let mut sink = Vec::new();
        let _ = lines.read_to_end(&mut sink);
    });
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(90)))
        .map_err(|e| e.to_string())?;
    let reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut app = App {
        child,
        stream,
        reader,
        next_id: 1,
        data_dir,
        owns_data_dir,
    };
    app.call("auth", json!({ "token": token }))?;
    // 4. A fresh window repaints on its own at first (macOS); hand the app over only once it is idle.
    app.wait_idle()?;
    Ok(app)
}

fn gx_control_env_port() -> &'static str {
    "GITEXT_CONTROL_PORT"
}
fn gx_control_env_token() -> &'static str {
    "GITEXT_CONTROL_TOKEN"
}

impl App {
    /// One request/response round trip.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        writeln!(
            self.stream,
            "{}",
            json!({ "id": id, "method": method, "params": params })
        )
        .map_err(|e| e.to_string())?;
        let mut line = String::new();
        self.reader.read_line(&mut line).map_err(|e| e.to_string())?;
        let response: Value =
            serde_json::from_str(&line).map_err(|e| format!("bad response {line:?}: {e}"))?;
        if response["ok"] == json!(true) {
            Ok(response["result"].clone())
        } else {
            Err(response["error"].as_str().unwrap_or("unknown error").to_owned())
        }
    }

    /// `callBridge` of `$SRC`: runs one engine command with origin Control.
    pub fn engine_execute(&mut self, id: &str, params: Value) -> Result<Value, String> {
        self.call("engine.execute", json!({ "id": id, "params": params }))
    }

    /// The window's frame and content rectangles (`[left, top, width, height]`, points) and its maximized / full-screen flags.
    pub fn window(&mut self) -> Result<WindowInfo, String> {
        let r = self.call("ui.window", json!({}))?;
        let rect = |v: &Value| -> Option<[f64; 4]> {
            let a = v.as_array()?;
            Some([
                a.first()?.as_f64()?,
                a.get(1)?.as_f64()?,
                a.get(2)?.as_f64()?,
                a.get(3)?.as_f64()?,
            ])
        };
        Ok(WindowInfo {
            outer: rect(&r["outer"]).ok_or("no outer rect")?,
            inner: rect(&r["inner"]).ok_or("no inner rect")?,
            maximized: r["maximized"] == json!(true),
            fullscreen: r["fullscreen"] == json!(true),
        })
    }

    /// Moves the window's outer corner to `(x, y)` and gives its content `width` x `height`, like a person dragging it.
    pub fn set_window(&mut self, x: f64, y: f64, width: f64, height: f64) -> Result<(), String> {
        self.call(
            "ui.setWindow",
            json!({ "x": x, "y": y, "width": width, "height": height }),
        )?;
        Ok(())
    }

    /// The widgets of the last frame, with the frame number and the settled flag.
    pub fn inspect(&mut self) -> Result<(Vec<Node>, bool, u64), String> {
        let r = self.call("ui.inspect", json!({}))?;
        let nodes = r["nodes"]
            .as_array()
            .ok_or("no nodes")?
            .iter()
            .map(|n| Node {
                id: n["id"].as_str().unwrap_or_default().to_owned(),
                label: n["label"].as_str().map(str::to_owned),
                rect: [
                    n["rect"][0].as_f64().unwrap_or(0.0),
                    n["rect"][1].as_f64().unwrap_or(0.0),
                    n["rect"][2].as_f64().unwrap_or(0.0),
                    n["rect"][3].as_f64().unwrap_or(0.0),
                ],
                enabled: n["enabled"].as_bool().unwrap_or(true),
                focused: n["focused"].as_bool().unwrap_or(false),
            })
            .collect();
        Ok((
            nodes,
            r["settled"] == json!(true),
            r["frame"].as_u64().unwrap_or(0),
        ))
    }

    /// Polls `ui.inspect` until `predicate` holds on a settled frame (never sleeps for a fixed time).
    pub fn wait_for(&mut self, what: &str, predicate: impl Fn(&[Node]) -> bool) -> Result<Vec<Node>, String> {
        let started = Instant::now();
        loop {
            let (nodes, settled, _) = self.inspect()?;
            if settled && predicate(&nodes) {
                return Ok(nodes);
            }
            if started.elapsed() > DEFAULT_WAIT {
                return Err(format!("timed out waiting for {what}"));
            }
            // A short pause between polls is allowed; correctness never depends on its length.
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Waits until the app stops repainting by itself: two looks [`IDLE_GAP`] apart see at most [`IDLE_FRAMES`] new
    /// frames. A freshly shown macOS window repaints for a while after the first frame, so launch calls this.
    pub fn wait_idle(&mut self) -> Result<(), String> {
        let started = Instant::now();
        loop {
            // 1. First look, then leave the app alone for the gap.
            let (_, _, before) = self.inspect()?;
            std::thread::sleep(IDLE_GAP);
            // 2. Second look: idle when it is settled and the counter barely moved.
            let (_, settled, after) = self.inspect()?;
            if settled && after.saturating_sub(before) <= IDLE_FRAMES {
                return Ok(());
            }
            if started.elapsed() > DEFAULT_WAIT {
                return Err("timed out waiting for the app to stop repainting".to_owned());
            }
        }
    }

    /// Makes the window report that it has (`true`) or has not (`false`) the OS focus; a window that goes from not focused to focused
    /// is one that was switched back to.
    pub fn set_focused(&mut self, focused: bool) -> Result<(), String> {
        self.call("ui.focus", json!({ "focused": focused }))?;
        self.wait_settled()
    }

    /// Waits for the app to be settled with nothing queued.
    pub fn wait_settled(&mut self) -> Result<(), String> {
        self.wait_for("settled", |_| true).map(|_| ())
    }

    /// True when a widget with this test id is on screen right now (no waiting).
    pub fn has_id(&mut self, id: &str) -> Result<bool, String> {
        let (nodes, _, _) = self.inspect()?;
        Ok(nodes.iter().any(|n| n.id == id))
    }

    /// Waits until a widget with this test id exists.
    pub fn wait_for_id(&mut self, id: &str) -> Result<Node, String> {
        let nodes = self.wait_for(&format!("widget {id}"), |n| n.iter().any(|x| x.id == id))?;
        nodes
            .into_iter()
            .find(|n| n.id == id)
            .ok_or_else(|| format!("widget {id} vanished"))
    }

    /// Clicks the widget with this test id and waits until the app settled again.
    pub fn click_id(&mut self, id: &str) -> Result<(), String> {
        self.wait_for_id(id)?;
        self.call("ui.clickId", json!({ "id": id }))?;
        self.wait_settled()
    }

    /// Clicks the widget `id` whose label is exactly `label` (lists such as the dashboard repeat one id).
    pub fn click_id_with_label(&mut self, id: &str, label: &str) -> Result<(), String> {
        self.wait_for(&format!("widget {id} labelled {label}"), |n| {
            n.iter().any(|x| x.id == id && x.label.as_deref() == Some(label))
        })?;
        self.call("ui.clickId", json!({ "id": id, "label": label }))?;
        self.wait_settled()
    }

    /// Clicks the widget `id` whose label is exactly `label` with Command (`cmd`) and/or Shift held down: a toggle or a range in a list.
    pub fn click_id_with_label_holding(
        &mut self,
        id: &str,
        label: &str,
        cmd: bool,
        shift: bool,
    ) -> Result<(), String> {
        self.wait_for(&format!("widget {id} labelled {label}"), |n| {
            n.iter().any(|x| x.id == id && x.label.as_deref() == Some(label))
        })?;
        self.call(
            "ui.clickId",
            json!({ "id": id, "label": label, "cmd": cmd, "shift": shift }),
        )?;
        self.wait_settled()
    }

    /// Labels of every widget with this id, in screen order (top to bottom).
    pub fn labels_of_all(&mut self, id: &str) -> Result<Vec<String>, String> {
        let mut nodes: Vec<Node> = self.inspect()?.0.into_iter().filter(|n| n.id == id).collect();
        nodes.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
        Ok(nodes.into_iter().filter_map(|n| n.label).collect())
    }

    /// Double-clicks a widget.
    pub fn dbl_click_id(&mut self, id: &str) -> Result<(), String> {
        self.wait_for_id(id)?;
        self.call("ui.dblClickId", json!({ "id": id }))?;
        self.wait_settled()
    }

    /// Double-clicks the widget `id` whose label is exactly `label` (a list of rows that repeat one id).
    pub fn dbl_click_id_with_label(&mut self, id: &str, label: &str) -> Result<(), String> {
        self.wait_for(&format!("widget {id} labelled {label}"), |n| {
            n.iter().any(|x| x.id == id && x.label.as_deref() == Some(label))
        })?;
        self.call("ui.dblClickId", json!({ "id": id, "label": label }))?;
        self.wait_settled()
    }

    /// Right-clicks a widget.
    pub fn right_click_id(&mut self, id: &str) -> Result<(), String> {
        self.wait_for_id(id)?;
        self.call("ui.rightClickId", json!({ "id": id }))?;
        self.wait_settled()
    }

    /// Right-clicks the widget `id` whose label is exactly `label`.
    pub fn right_click_id_with_label(&mut self, id: &str, label: &str) -> Result<(), String> {
        self.wait_for(&format!("widget {id} labelled {label}"), |n| {
            n.iter().any(|x| x.id == id && x.label.as_deref() == Some(label))
        })?;
        self.call("ui.rightClickId", json!({ "id": id, "label": label }))?;
        self.wait_settled()
    }

    /// Focuses a widget by clicking it, then types.
    pub fn type_into(&mut self, id: &str, text: &str) -> Result<(), String> {
        self.click_id(id)?;
        self.call("ui.text", json!({ "text": text }))?;
        self.wait_settled()
    }

    /// Presses a key chord (`key` is an egui key name such as `Enter`).
    pub fn key(&mut self, key: &str, ctrl: bool, shift: bool, alt: bool) -> Result<(), String> {
        self.call(
            "ui.key",
            json!({ "key": key, "ctrl": ctrl, "shift": shift, "alt": alt }),
        )?;
        self.wait_settled()
    }

    /// Puts the pointer on the middle of the widget `id` without pressing.
    pub fn hover_id(&mut self, id: &str) -> Result<(), String> {
        self.call("ui.hoverId", json!({ "id": id }))?;
        self.wait_settled()
    }

    /// Clicks the point (`x`, `y`) of the window, for a press that no node's middle can aim at.
    pub fn click_at(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.call("ui.clickAt", json!({ "x": x, "y": y }))?;
        self.wait_settled()
    }

    /// Drags the widget `id` by (`dx`, `dy`) points: press on its middle, move in steps, let go.
    pub fn drag_id(&mut self, id: &str, dx: f64, dy: f64) -> Result<(), String> {
        self.wait_for_id(id)?;
        self.call("ui.dragId", json!({ "id": id, "dx": dx, "dy": dy }))?;
        self.wait_settled()
    }

    /// Scrolls sideways over the middle of the widget `id`: `dx` points right (negative: left).
    pub fn scroll_sideways(&mut self, id: &str, dx: f64) -> Result<(), String> {
        self.wait_for_id(id)?;
        self.call("ui.scrollId", json!({ "id": id, "dx": dx }))?;
        self.wait_settled()
    }

    /// Turns the mouse wheel over the middle of the widget `id`: `dy` points down (negative: up).
    pub fn scroll_id(&mut self, id: &str, dy: f64) -> Result<(), String> {
        self.wait_for_id(id)?;
        self.call("ui.scrollId", json!({ "id": id, "dy": dy }))?;
        self.wait_settled()
    }

    /// Presses a key chord with the keymap's `mod` key (Cmd on a Mac, Ctrl elsewhere; `shift` too when asked).
    pub fn key_cmd(&mut self, key: &str, shift: bool) -> Result<(), String> {
        self.call("ui.key", json!({ "key": key, "cmd": true, "shift": shift }))?;
        self.wait_settled()
    }

    /// Waits until `ui.spoken` lists the screen as it is now.
    pub fn wait_until_spoken(&mut self) -> Result<(), String> {
        for _ in 0..100 {
            let nodes = self.call("ui.spoken", json!({}))?;
            if nodes.as_array().is_some_and(|n| !n.is_empty()) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err("no list of spoken widgets".to_owned())
    }

    /// Text of a label widget as the app shows it (the node's label is not enough; this reads `state` via inspect).
    pub fn label_of(&mut self, id: &str) -> Result<Option<String>, String> {
        Ok(self
            .inspect()?
            .0
            .into_iter()
            .find(|n| n.id == id)
            .and_then(|n| n.label))
    }

    /// Saves a PNG of the window.
    pub fn screenshot(&mut self, path: &Path) -> Result<(), String> {
        self.call("ui.screenshot", json!({ "path": path.to_string_lossy() }))
            .map(|_| ())
    }

    /// Presses `opener` (the Dashboard's "Open Repository…", a "Locate…"), then in "Open local repository" presses "Browse…" (the
    /// fake picker answers) and "Open".
    pub fn open_picked(&mut self, opener: &str) -> Result<(), String> {
        self.click_id(opener)?;
        self.pick_in_open_dialog()
    }

    /// The rest of [`App::open_picked`], for a dialog that a menu item or a key opens.
    pub fn pick_in_open_dialog(&mut self) -> Result<(), String> {
        self.wait_for_id("open-directory-dialog")?;
        self.click_id("open-directory-browse")?;
        self.wait_for("Open to come on", |nodes| {
            nodes.iter().any(|n| n.id == "dialog-ok" && n.enabled)
        })?;
        self.click_id("dialog-ok")
    }

    /// Makes the next folder picker answer with `path`.
    pub fn fake_pick_folder(&mut self, path: &Path) -> Result<(), String> {
        self.call(
            "platform.fake.pickFolder",
            json!({ "path": path.to_string_lossy() }),
        )
        .map(|_| ())
    }

    /// Makes the next save-file picker answer with `path` (`None`: the person cancels the picker).
    pub fn fake_pick_save_file(&mut self, path: Option<&Path>) -> Result<(), String> {
        let params = match path {
            Some(path) => json!({ "path": path.to_string_lossy() }),
            None => json!({}),
        };
        self.call("platform.fake.pickSaveFile", params).map(|_| ())
    }

    /// The name the save-file picker was last asked to suggest (`None` before it was asked).
    pub fn last_save_name(&mut self) -> Result<Option<String>, String> {
        let answer = self.call("platform.fake.lastSaveName", json!({}))?;
        Ok(answer.as_str().map(str::to_owned))
    }

    /// Asks the app to quit and waits for the process to end; true when it exited with status 0.
    pub fn quit(&mut self) -> Result<bool, String> {
        let _ = self.call("app.quit", json!({}));
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().map_err(|e| e.to_string())? {
                return Ok(status.success());
            }
            if started.elapsed() > Duration::from_secs(30) {
                let _ = self.child.kill();
                return Err("app did not quit in 30 s".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The app's process id.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// True while the process runs.
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // Never leave a window behind when a test fails halfway.
        let _ = self.child.kill();
        let _ = self.child.wait();
        if self.owns_data_dir {
            let _ = std::fs::remove_dir_all(&self.data_dir);
        }
    }
}
