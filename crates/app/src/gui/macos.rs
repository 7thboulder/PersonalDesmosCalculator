//! The Mac side of the calculator window: Finder, the menu bar, WebKit's
//! printer for PDFs, the Documents folder and AppKit's dialogs. The same
//! names as the Windows side (`windows.rs`), so the window code is shared.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSAlertStyle, NSApplication,
    NSEventModifierFlags, NSMenu, NSMenuItem, NSOpenPanel, NSPrintInfo, NSPrintOperation,
    NSPrintSaveJob, NSPrintingPaginationMode, NSSavePanel,
};
use objc2_foundation::{NSArray, NSNumber, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_uniform_type_identifiers::UTType;
use std::cell::Cell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};

/// What dialogs and alerts are titled.
const APP_NAME: &str = "Graphing Calculator";

/// Opens a file in its usual app, as double-clicking it in Finder would.
pub fn open_file(path: &Path) {
    let _ = std::process::Command::new("/usr/bin/open")
        .arg(path)
        .spawn();
}

/// The person's Documents folder.
pub fn documents_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Documents"))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Moves a file to the Trash, where it can be put back from.
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("the file is no longer there".into());
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    objc2_foundation::NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| e.localizedDescription().to_string())
}

pub fn show_error(message: &str) {
    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("{message}");
        return;
    };
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Critical);
    alert.setMessageText(&NSString::from_str(APP_NAME));
    alert.setInformativeText(&NSString::from_str(message));
    alert.runModal();
}

/// The menu bar. Without an Edit menu a Mac app's text fields can't copy,
/// cut, paste or select all with ⌘C, ⌘X, ⌘V and ⌘A, so the panel would
/// lose them. Undo and redo go to the page's own ⌘Z and ⇧⌘Z first. Quit
/// closes the window the same way its close button does, so the graph is
/// saved first.
pub fn install_menu() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let item = |title: &str, action: Option<Sel>, key: &str| {
        // SAFETY: every selector here is a standard AppKit action.
        unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                action,
                &NSString::from_str(key),
            )
        }
    };
    let menu = |title: &str, items: &[Retained<NSMenuItem>]| {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        for i in items {
            menu.addItem(i);
        }
        menu
    };
    let with_mask = |i: Retained<NSMenuItem>, mask: NSEventModifierFlags| {
        i.setKeyEquivalentModifierMask(mask);
        i
    };

    let app_menu = menu(
        APP_NAME,
        &[
            item(
                &format!("About {APP_NAME}"),
                Some(sel!(orderFrontStandardAboutPanel:)),
                "",
            ),
            NSMenuItem::separatorItem(mtm),
            item(&format!("Hide {APP_NAME}"), Some(sel!(hide:)), "h"),
            with_mask(
                item("Hide Others", Some(sel!(hideOtherApplications:)), "h"),
                NSEventModifierFlags::Command | NSEventModifierFlags::Option,
            ),
            item("Show All", Some(sel!(unhideAllApplications:)), ""),
            NSMenuItem::separatorItem(mtm),
            item(&format!("Quit {APP_NAME}"), Some(sel!(performClose:)), "q"),
        ],
    );
    let edit_menu = menu(
        "Edit",
        &[
            item("Undo", Some(sel!(undo:)), "z"),
            with_mask(
                item("Redo", Some(sel!(redo:)), "z"),
                NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
            ),
            NSMenuItem::separatorItem(mtm),
            item("Cut", Some(sel!(cut:)), "x"),
            item("Copy", Some(sel!(copy:)), "c"),
            item("Paste", Some(sel!(paste:)), "v"),
            item("Select All", Some(sel!(selectAll:)), "a"),
        ],
    );
    let window_menu = menu(
        "Window",
        &[
            item("Minimize", Some(sel!(performMiniaturize:)), "m"),
            item("Zoom", Some(sel!(performZoom:)), ""),
            NSMenuItem::separatorItem(mtm),
            item("Close", Some(sel!(performClose:)), "w"),
        ],
    );

    let bar = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(""));
    for sub in [&app_menu, &edit_menu, &window_menu] {
        let holder = item("", None, "");
        holder.setSubmenu(Some(sub));
        bar.addItem(&holder);
    }
    let app = NSApplication::sharedApplication(mtm);
    app.setMainMenu(Some(&bar));
    app.setWindowsMenu(Some(&window_menu));
}

/// Saving the panel's page as a PDF with WebKit's own printer.
pub mod pdf {
    use super::*;
    use wry::WebViewExtMacOS;

    pub struct Settings {
        /// Page size in inches.
        pub width: f64,
        pub height: f64,
        /// The date and title at the top and page numbers at the bottom.
        pub header: bool,
        pub title: String,
    }

    type Done = Box<dyn FnOnce(Result<(), String>)>;

    pub struct Ivars {
        done: Cell<Option<Done>>,
        path: PathBuf,
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and this class
        // doesn't implement Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "GraphcalcPdfDelegate"]
        #[ivars = Ivars]
        pub struct Delegate;

        impl Delegate {
            #[unsafe(method(printOperationDidRun:success:contextInfo:))]
            fn did_run(&self, _op: &NSPrintOperation, success: Bool, _context: *mut c_void) {
                let ivars = self.ivars();
                if let Some(done) = ivars.done.take() {
                    let written = std::fs::metadata(&ivars.path).is_ok_and(|m| m.len() > 0);
                    done(if success.as_bool() && written {
                        Ok(())
                    } else {
                        Err("WebKit could not write the file".into())
                    });
                }
            }
        }
    );

    impl Delegate {
        fn new(mtm: MainThreadMarker, path: PathBuf, done: Done) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(Ivars {
                done: Cell::new(Some(done)),
                path,
            });
            // SAFETY: NSObject's init, on a freshly allocated object.
            unsafe { msg_send![super(this), init] }
        }
    }

    /// Starts writing the PDF; `done` runs on the UI thread when it is
    /// written or has failed.
    pub fn print(
        webview: &wry::WebView,
        path: &Path,
        settings: &Settings,
        done: impl FnOnce(Result<(), String>) + 'static,
    ) -> Result<(), String> {
        let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
        let wk = webview.webview();
        // SAFETY: plain AppKit and WebKit calls on live objects, on the
        // main thread that owns them; every value outlives its call.
        unsafe {
            if !wk.respondsToSelector(sel!(printOperationWithPrintInfo:)) {
                return Err("saving PDFs needs macOS 11 or later".into());
            }
            let window = wk.window().ok_or("the panel has no window")?;
            let _ = std::fs::remove_file(path);

            let info = NSPrintInfo::new();
            let inch = 72.0;
            info.setPaperSize(objc2_foundation::NSSize::new(
                settings.width * inch,
                settings.height * inch,
            ));
            info.setTopMargin(0.6 * inch);
            info.setBottomMargin(0.6 * inch);
            info.setLeftMargin(0.75 * inch);
            info.setRightMargin(0.75 * inch);
            info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
            info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
            info.setHorizontallyCentered(false);
            info.setVerticallyCentered(false);
            info.setJobDisposition(NSPrintSaveJob);
            let dict = info.dictionary();
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            dict.insert(
                objc2_app_kit::NSPrintJobSavingURL,
                &*(Retained::as_ptr(&url) as *const AnyObject),
            );
            let header = NSNumber::new_bool(settings.header);
            dict.insert(
                objc2_app_kit::NSPrintHeaderAndFooter,
                &*(Retained::as_ptr(&header) as *const AnyObject),
            );

            let op = wk.printOperationWithPrintInfo(&info);
            op.setShowsPrintPanel(false);
            op.setShowsProgressPanel(false);
            op.setJobTitle(Some(&NSString::from_str(&settings.title)));
            // WebKit lays the page out for print only once its print view has
            // the page's printable size.
            if let Some(view) = op.view() {
                let w = (settings.width - 1.5) * inch;
                let h = (settings.height - 1.2) * inch;
                view.setFrame(objc2_foundation::NSRect::new(
                    objc2_foundation::NSPoint::new(0.0, 0.0),
                    objc2_foundation::NSSize::new(w, h),
                ));
            }
            let delegate = Delegate::new(mtm, path.to_path_buf(), Box::new(done));
            op.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
                &window,
                Some(&delegate),
                Some(sel!(printOperationDidRun:success:contextInfo:)),
                std::ptr::null_mut(),
            );
            // The operation doesn't keep its delegate; it lives as long as
            // the app (one small object per PDF).
            std::mem::forget(delegate);
        }
        Ok(())
    }
}

/// AppKit's open and save panels and the save-changes question.
pub mod dialogs {
    use super::*;
    use crate::files::EXTENSION;
    use winit::window::Window;

    fn types(extensions: &[&str]) -> Retained<NSArray<UTType>> {
        let found: Vec<Retained<UTType>> = extensions
            .iter()
            .filter_map(|e| UTType::typeWithFilenameExtension(&NSString::from_str(e)))
            .collect();
        NSArray::from_retained_slice(&found)
    }

    fn url_path(url: Option<Retained<NSURL>>) -> Option<PathBuf> {
        let path = url?.path()?;
        Some(PathBuf::from(path.to_string()))
    }

    fn file_url(path: &Path) -> Retained<NSURL> {
        NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
    }

    fn open_panel(extensions: &[&str], folder: Option<&Path>) -> Option<PathBuf> {
        let mtm = MainThreadMarker::new()?;
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(false);
        if !extensions.is_empty() {
            panel.setAllowedContentTypes(&types(extensions));
        }
        if let Some(folder) = folder {
            panel.setDirectoryURL(Some(&file_url(folder)));
        }
        if panel.runModal() != 1 {
            return None;
        }
        url_path(panel.URL())
    }

    fn save_panel(extension: &str, start: Option<&Path>) -> Option<PathBuf> {
        let mtm = MainThreadMarker::new()?;
        let panel = NSSavePanel::savePanel(mtm);
        panel.setCanCreateDirectories(true);
        panel.setAllowedContentTypes(&types(&[extension]));
        if let Some(start) = start {
            if let Some(dir) = start.parent().filter(|d| d.is_dir()) {
                panel.setDirectoryURL(Some(&file_url(dir)));
            }
            if let Some(name) = start.file_name() {
                panel.setNameFieldStringValue(&NSString::from_str(&name.to_string_lossy()));
            }
        }
        if panel.runModal() != 1 {
            return None;
        }
        url_path(panel.URL())
    }

    /// Opens a graph; Desmos graph states saved as JSON or text open too.
    pub fn open(_window: &Window) -> Option<PathBuf> {
        open_panel(&[EXTENSION, "json", "txt"], None)
    }

    pub fn save(_window: &Window, current: Option<&Path>) -> Option<PathBuf> {
        save_panel(EXTENSION, current)
    }

    /// Opens a math document, starting in the library folder.
    pub fn open_doc(_window: &Window, library: &Path) -> Option<PathBuf> {
        let _ = std::fs::create_dir_all(library);
        open_panel(&["gcdoc"], Some(library))
    }

    /// Where to save a PDF, suggesting `start`.
    pub fn save_pdf(_window: &Window, start: &Path) -> Option<PathBuf> {
        if let Some(dir) = start.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        save_panel("pdf", Some(start))
    }

    /// Where to save a GIF or a video (`extension` gif or mp4), suggesting
    /// `start`.
    pub fn save_video(_window: &Window, start: &Path, extension: &str) -> Option<PathBuf> {
        if let Some(dir) = start.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        save_panel(extension, Some(start))
    }

    /// Saves a math document somewhere new, suggesting `start`.
    pub fn save_doc(_window: &Window, start: &Path) -> Option<PathBuf> {
        if let Some(dir) = start.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        save_panel("gcdoc", Some(start))
    }

    pub enum Answer {
        Save,
        Discard,
        Cancel,
    }

    /// "Save changes to this graph?" with Save, Don't Save and Cancel.
    pub fn ask_to_save(_window: &Window, title: &str) -> Answer {
        let Some(mtm) = MainThreadMarker::new() else {
            return Answer::Cancel;
        };
        let name = title
            .trim_start_matches('*')
            .split(" - ")
            .next()
            .unwrap_or("this graph");
        let alert = NSAlert::new(mtm);
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(&format!("Save changes to {name}?")));
        alert.addButtonWithTitle(&NSString::from_str("Save"));
        alert.addButtonWithTitle(&NSString::from_str("Cancel"));
        alert.addButtonWithTitle(&NSString::from_str("Don't Save"));
        match alert.runModal() {
            r if r == NSAlertFirstButtonReturn => Answer::Save,
            r if r == NSAlertSecondButtonReturn => Answer::Cancel,
            _ => Answer::Discard,
        }
    }
}

/// Puts a picture (PNG) on the clipboard.
pub fn copy_image(_width: u32, _height: u32, _rgba: &[u8], png: &[u8]) -> Result<(), String> {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG};
    use objc2_foundation::NSData;
    let data = NSData::with_bytes(png);
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    // SAFETY: a system constant, read on the main thread.
    let ok = unsafe { board.setData_forType(Some(&data), NSPasteboardTypePNG) };
    if ok {
        Ok(())
    } else {
        Err("the clipboard refused the picture".into())
    }
}
