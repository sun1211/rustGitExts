//! What the app sets on its Dock icon and its window on a Mac, and Quick Look (`$SRC` `os-integration.ts` `setDockBadge`, `index.ts`
//! `setWindowInfo` and `quickLook`). Everything here belongs to the main thread; elsewhere [`MacApp::attach`] finds nothing to work on.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::path::Path;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSResponder, NSView, NSWindow};
use objc2_foundation::{NSBundle, NSInteger, NSString, NSURL};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The system framework that holds the preview panel. It is loaded by the first preview, so a start does not pay for it.
const QUARTZ: &str = "/System/Library/Frameworks/Quartz.framework";

define_class!(
    // SAFETY: `NSResponder` asks nothing special of a subclass, and the class has no `Drop` of its own.
    #[unsafe(super(NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "GitExtPreviewSource"]
    #[ivars = RefCell<Option<Retained<NSURL>>>]
    /// The one file the preview panel shows. It stands behind the window in the chain of responders, where the panel looks for its owner.
    struct PreviewSource;

    impl PreviewSource {
        /// The panel asks who controls it.
        #[unsafe(method(acceptsPreviewPanelControl:))]
        fn accepts(&self, _panel: &AnyObject) -> bool {
            true
        }

        /// The panel is ours: it takes its file from here.
        #[unsafe(method(beginPreviewPanelControl:))]
        fn begin(&self, panel: &AnyObject) {
            // SAFETY: `setDataSource:` of `QLPreviewPanel` takes any object; it is not kept alive by the panel, `end` takes it back.
            unsafe { msg_send![panel, setDataSource: self] }
        }

        /// The panel closed or went to another owner.
        #[unsafe(method(endPreviewPanelControl:))]
        fn end(&self, panel: &AnyObject) {
            // SAFETY: as in `begin`; no source is allowed.
            unsafe { msg_send![panel, setDataSource: None::<&AnyObject>] }
        }

        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn count(&self, _panel: Option<&AnyObject>) -> NSInteger {
            NSInteger::from(self.ivars().borrow().is_some())
        }

        // A file URL is a preview item by itself.
        #[unsafe(method_id(previewPanel:previewItemAtIndex:))]
        fn item(&self, _panel: Option<&AnyObject>, _index: NSInteger) -> Option<Retained<NSURL>> {
            self.ivars().borrow().clone()
        }
    }
);

impl PreviewSource {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RefCell::new(None));
        // SAFETY: `init` is `NSResponder`'s plain initialiser.
        unsafe { msg_send![super(this), init] }
    }
}

/// What the Dock icon and the window show now, read back from the system.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub badge: String,
    /// The file or folder the title bar stands for.
    pub represented: String,
    /// The dot in the close button.
    pub edited: bool,
    /// The preview panel is on screen.
    pub previewing: bool,
}

/// The app's Dock icon and its main window.
#[derive(Default)]
pub struct MacApp {
    window: Option<(MainThreadMarker, Retained<NSWindow>)>,
    source: Option<Retained<PreviewSource>>,
}

impl MacApp {
    /// Finds the window behind `handle`, once; true when there is one to work on.
    pub fn attach(&mut self, handle: &impl HasWindowHandle) -> bool {
        if self.window.is_none() {
            self.window = MainThreadMarker::new().and_then(|mtm| Some((mtm, window_of(handle)?)));
        }
        self.window.is_some()
    }

    /// The Dock icon's badge; empty takes it away.
    pub fn set_dock_badge(&self, text: &str) {
        if let Some((mtm, _)) = &self.window {
            let label = (!text.is_empty()).then(|| NSString::from_str(text));
            NSApplication::sharedApplication(*mtm)
                .dockTile()
                .setBadgeLabel(label.as_deref());
        }
    }

    /// The folder the title bar stands for (empty: none) and the "edited" dot in the close button.
    pub fn set_document(&self, folder: &str, edited: bool) {
        if let Some((_, window)) = &self.window {
            window.setRepresentedFilename(&NSString::from_str(folder));
            window.setDocumentEdited(edited);
        }
    }

    /// Shows `file` in the system's preview panel; false when the system has none.
    pub fn quick_look(&mut self, file: &Path) -> bool {
        let Some((mtm, window)) = &self.window else {
            return false;
        };
        // 1. The panel's class exists once its framework is loaded.
        let Some(panel) = preview_panel(true) else {
            return false;
        };
        // 2. The source of the file joins the chain of responders behind the window, the first time.
        let source = self.source.get_or_insert_with(|| {
            let source = PreviewSource::new(*mtm);
            // SAFETY: the chain does not keep its members alive: `self` holds the source until `drop`, which takes it out of the chain.
            unsafe {
                source.setNextResponder(window.nextResponder().as_deref());
                window.setNextResponder(Some(&source));
            }
            source
        });
        let path = NSString::from_str(&file.to_string_lossy());
        *source.ivars().borrow_mut() = Some(NSURL::fileURLWithPath(&path));
        // 3. A panel that is open already is told of the new file; one that opens asks for it by itself.
        // SAFETY: the methods of `QLPreviewPanel` as its header declares them, on the main thread (`mtm`).
        unsafe {
            let open: bool = msg_send![&*panel, isVisible];
            if open {
                let _: () = msg_send![&*panel, reloadData];
            }
            let _: () = msg_send![&*panel, makeKeyAndOrderFront: None::<&AnyObject>];
        }
        true
    }

    /// Reads back what is shown.
    pub fn shown(&self) -> Shown {
        let Some((mtm, window)) = &self.window else {
            return Shown::default();
        };
        let badge = NSApplication::sharedApplication(*mtm).dockTile().badgeLabel();
        // SAFETY: `isVisible` is a method of every `NSWindow`, which the panel is.
        let previewing = preview_panel(false).is_some_and(|panel| unsafe { msg_send![&*panel, isVisible] });
        Shown {
            badge: badge.map(|text| text.to_string()).unwrap_or_default(),
            represented: window.representedFilename().to_string(),
            edited: window.isDocumentEdited(),
            previewing,
        }
    }
}

impl Drop for MacApp {
    fn drop(&mut self) {
        // The window outlives this value: the source leaves the chain before it is freed.
        if let (Some((_, window)), Some(source)) = (&self.window, &self.source) {
            // SAFETY: both are alive here, and what stood behind the source is what stood behind the window before.
            unsafe { window.setNextResponder(source.nextResponder().as_deref()) };
        }
    }
}

/// The `NSWindow` a window handle belongs to.
fn window_of(handle: &impl HasWindowHandle) -> Option<Retained<NSWindow>> {
    let RawWindowHandle::AppKit(raw) = handle.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: a `WindowHandle` promises a valid `NSView` for as long as it is borrowed, and `attach` runs on the main thread.
    let view: &NSView = unsafe { raw.ns_view.cast().as_ref() };
    view.window()
}

/// The system's one preview panel. `make` loads its framework and makes the panel; without it only a panel that exists is given.
fn preview_panel(make: bool) -> Option<Retained<AnyObject>> {
    if make && AnyClass::get(c"QLPreviewPanel").is_none() {
        // SAFETY: loading a framework of the system runs only the system's own code.
        let loaded =
            NSBundle::bundleWithPath(&NSString::from_str(QUARTZ)).is_some_and(|b| unsafe { b.load() });
        if !loaded {
            return None;
        }
    }
    let class = AnyClass::get(c"QLPreviewPanel")?;
    // SAFETY: both are class methods of `QLPreviewPanel` without arguments; they are called on the main thread only (see `MacApp`).
    unsafe {
        let exists: bool = msg_send![class, sharedPreviewPanelExists];
        if !make && !exists {
            return None;
        }
        msg_send![class, sharedPreviewPanel]
    }
}
