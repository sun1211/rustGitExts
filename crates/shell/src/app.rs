//! The frame loop: polls the kernel, draws banners and the menu strip, repaints only when something is pending.

use std::collections::HashMap;
use std::time::Duration;

use egui::{Context, ViewportId};
use gx_kernel::Kernel;
use gx_ui_kit::widgets::dialog::ModalStack;

use crate::viewports::ViewportRegistry;

/// A message strip at the top of a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    pub id: String,
    pub message: String,
    pub actions: Vec<String>,
}

/// A context menu requested by a view.
#[derive(Clone, Debug)]
pub struct ContextMenu {
    pub at: egui::Pos2,
    pub entries: Vec<gx_ui_kit::widgets::menu::MenuEntry>,
}

/// Shell state shared by every window.
pub struct ShellApp {
    pub kernel: Kernel,
    pub viewports: ViewportRegistry,
    /// One modal stack per window.
    pub modals: HashMap<ViewportId, ModalStack>,
    pub banners: Vec<Banner>,
    pub context_menu: Option<ContextMenu>,
    frames: u64,
}

impl ShellApp {
    /// A shell around a kernel.
    pub fn new(kernel: Kernel) -> Self {
        Self {
            kernel,
            viewports: ViewportRegistry::default(),
            modals: HashMap::new(),
            banners: Vec::new(),
            context_menu: None,
            frames: 0,
        }
    }

    /// Frames drawn so far (the idle-repaint test reads it).
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Modal stack of one window (created on first use).
    pub fn modal_stack(&mut self, viewport: ViewportId) -> &mut ModalStack {
        self.modals.entry(viewport).or_default()
    }

    /// Shows a banner; the same id replaces the old one.
    pub fn show_banner(&mut self, banner: Banner) {
        self.banners.retain(|b| b.id != banner.id);
        self.banners.push(banner);
    }

    /// Removes a banner; true when it was shown.
    pub fn dismiss_banner(&mut self, id: &str) -> bool {
        let before = self.banners.len();
        self.banners.retain(|b| b.id != id);
        self.banners.len() != before
    }

    /// One frame. Returns nothing: intents go to the kernel.
    pub fn update(&mut self, ctx: &Context) {
        self.frames += 1;
        // 1. Platform threads (watcher, askpass, single instance) post into the kernel inbox.
        let handled = self.kernel.process_inbox();
        let due = self.kernel.run_due_timers();
        // 2. Draw: banners at the top, the central area is the caller's.
        egui::TopBottomPanel::top("banners").show_animated(ctx, !self.banners.is_empty(), |ui| {
            for banner in &self.banners {
                let actions: Vec<(&str, bool)> = banner.actions.iter().map(|a| (a.as_str(), false)).collect();
                gx_ui_kit::widgets::controls::banner(
                    ui,
                    &banner.message,
                    &actions,
                    Some(&format!("banner-{}", banner.id)),
                );
            }
        });
        // 3. An idle app draws no frames. What came in just now may change something that was drawn before it: one more frame. A running job
        //    wakes the window when it ends; until then only its progress moves.
        if handled > 0 || due > 0 {
            ctx.request_repaint();
        } else if self.kernel.pending_jobs() > 0 {
            gx_ui_kit::repaint::while_waiting(ctx);
        } else if let Some(next_ms) = self.kernel.next_timer_due_ms() {
            let wait = (next_ms - self.kernel.now_ms()).max(0) as u64;
            ctx.request_repaint_after(Duration::from_millis(wait));
        }
    }
}
