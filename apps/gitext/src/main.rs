//! `gitext` binary: askpass helper, or the app window. `--smoke-exit` closes it after the first frame.

use gitext::cli::{decide_mode, Mode};
use gitext::compose::{compose, ComposeOptions};
use gx_shell::app::ShellApp;

/// The eframe adapter around the shell.
struct GitExtApp {
    shell: ShellApp,
    exit_after_first_frame: bool,
    /// The control channel exists only in e2e builds.
    #[cfg(feature = "e2e")]
    control: Option<(gx_control::ControlServer, gitext::e2e::Pump)>,
}

impl eframe::App for GitExtApp {
    /// Input injected by the control channel joins the real input of the next frame.
    #[cfg(feature = "e2e")]
    fn raw_input_hook(&mut self, _ctx: &eframe::egui::Context, raw_input: &mut eframe::egui::RawInput) {
        if let Some((_, pump)) = self.control.as_mut() {
            raw_input.events.extend(pump.take_events());
        }
    }

    fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        // 1. The shell polls the kernel and draws banners.
        self.shell.update(ctx);
        // 2. The central area is empty until the screens land (P4-06 onwards); e2e builds draw the harness.
        eframe::egui::CentralPanel::default().show(ctx, |_ui| {
            #[cfg(feature = "e2e")]
            if let Some((_, pump)) = self.control.as_mut() {
                pump.draw_harness(_ui);
            }
        });
        #[cfg(feature = "e2e")]
        if let Some((_, pump)) = self.control.as_mut() {
            pump.pump(ctx, &mut self.shell);
        }
        // 3. A smoke run closes after the first frame.
        if self.exit_after_first_frame {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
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
        Mode::App { smoke_exit, .. } => {
            let composed =
                compose(&ComposeOptions::from_env(&env)).map_err(|e| format!("cannot start: {e:?}"))?;
            let options = eframe::NativeOptions {
                viewport: eframe::egui::ViewportBuilder::default()
                    .with_title("GitExt")
                    .with_inner_size([1280.0, 800.0])
                    .with_min_inner_size([900.0, 560.0]),
                ..Default::default()
            };
            eframe::run_native(
                "GitExt",
                options,
                Box::new(move |cc| {
                    // 1. The control channel (e2e builds only) needs the egui context to wake the UI.
                    #[cfg(feature = "e2e")]
                    let control = gitext::e2e::start_from_env(&cc.egui_ctx, &env);
                    #[cfg(not(feature = "e2e"))]
                    let _ = cc;
                    Ok(Box::new(GitExtApp {
                        shell: ShellApp::new(composed.kernel),
                        exit_after_first_frame: smoke_exit,
                        #[cfg(feature = "e2e")]
                        control,
                    }))
                }),
            )?;
            Ok(())
        }
    }
}
