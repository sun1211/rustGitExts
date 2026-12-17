//! `gitext` binary: opens an empty window; `--smoke-exit` closes it after the first frame.

// Why: the smoke flag lets CI prove the window opens and exits cleanly.
struct EmptyApp {
    exit_after_first_frame: bool,
}

impl eframe::App for EmptyApp {
    fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        // 1. Draw nothing but an empty central panel.
        eframe::egui::CentralPanel::default().show(ctx, |_ui| {});
        // 2. After the first frame, ask the window to close when running as a smoke test.
        if self.exit_after_first_frame {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
        }
    }
}

fn main() -> eframe::Result<()> {
    // 1. Read the only flag of this skeleton.
    let smoke = std::env::args().any(|a| a == "--smoke-exit");
    // 2. Open the window with the minimum size of `$SRC` (900x560).
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("GitExt")
            .with_min_inner_size([900.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "GitExt",
        options,
        Box::new(move |_cc| {
            Ok(Box::new(EmptyApp {
                exit_after_first_frame: smoke,
            }))
        }),
    )
}
