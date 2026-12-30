//! The Windows side of the calculator window: Explorer, WebView2's PDF
//! printer, the Documents folder and the system dialogs.

use std::path::PathBuf;

/// Opens a file in its usual app, as double-clicking it would.
pub fn open_file(path: &std::path::Path) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &std::ffi::OsStr| {
        use std::os::windows::ffi::OsStrExt;
        s.encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (verb, file) = (wide("open".as_ref()), wide(path.as_os_str()));
    // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call.
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Moves a file to the Recycle Bin, where it can be restored from.
pub fn move_to_trash(path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
        SHFILEOPSTRUCTW,
    };
    if !path.is_file() {
        return Err("the file is no longer there".into());
    }
    // The shell wants a full path, ended by two NULs (it takes a list).
    let full = std::path::absolute(path).map_err(|e| e.to_string())?;
    let from: Vec<u16> = full.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
        ..Default::default()
    };
    // SAFETY: `op` points at a double-NUL-terminated path that outlives
    // the call; every other field is zero or a flag.
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 || op.fAnyOperationsAborted != 0 {
        return Err(format!(
            "Windows could not move it to the Recycle Bin (error {code:#x})"
        ));
    }
    if path.exists() {
        return Err("Windows left the file where it was".into());
    }
    Ok(())
}

/// Printing the panel's page to a PDF with WebView2's own printer.
pub mod pdf {
    use std::path::Path;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Environment6, ICoreWebView2_7, COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT,
    };
    use webview2_com::PrintToPdfCompletedHandler;
    use windows_core::{Interface, HSTRING};
    use wry::WebViewExtWindows;

    pub struct Settings {
        /// Page size in inches.
        pub width: f64,
        pub height: f64,
        /// Chromium's header (date, title) and footer (page numbers).
        pub header: bool,
        pub title: String,
    }

    /// Starts writing the PDF; `done` runs on the UI thread when it is
    /// written or has failed.
    pub fn print(
        webview: &wry::WebView,
        path: &Path,
        settings: &Settings,
        done: impl FnOnce(Result<(), String>) + 'static,
    ) -> Result<(), String> {
        let too_old = |_| {
            "this version of Microsoft Edge WebView2 cannot save PDFs; updating Windows updates it"
                .to_string()
        };
        let core: ICoreWebView2_7 = webview.webview().cast().map_err(too_old)?;
        let environment: ICoreWebView2Environment6 =
            webview.environment().cast().map_err(too_old)?;
        let failed = |e: windows_core::Error| e.message().to_string();
        // SAFETY: plain COM calls on live WebView2 objects, on the UI
        // thread that owns them; the strings outlive each call.
        unsafe {
            let print = environment.CreatePrintSettings().map_err(failed)?;
            print
                .SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT)
                .map_err(failed)?;
            print.SetPageWidth(settings.width).map_err(failed)?;
            print.SetPageHeight(settings.height).map_err(failed)?;
            print.SetMarginTop(0.6).map_err(failed)?;
            print.SetMarginBottom(0.6).map_err(failed)?;
            print.SetMarginLeft(0.75).map_err(failed)?;
            print.SetMarginRight(0.75).map_err(failed)?;
            print.SetShouldPrintBackgrounds(true).map_err(failed)?;
            print
                .SetShouldPrintHeaderAndFooter(settings.header)
                .map_err(failed)?;
            if settings.header {
                print
                    .SetHeaderTitle(&HSTRING::from(settings.title.as_str()))
                    .map_err(failed)?;
                // No address in the footer, just the page numbers.
                print.SetFooterUri(&HSTRING::new()).map_err(failed)?;
            }
            let handler = PrintToPdfCompletedHandler::create(Box::new(
                move |status: windows_core::Result<()>, ok: bool| {
                    done(match status {
                        Ok(()) if ok => Ok(()),
                        Ok(()) => Err("WebView2 could not write the file".into()),
                        Err(e) => Err(e.message().to_string()),
                    });
                    Ok(())
                },
            ));
            core.PrintToPdf(&HSTRING::from(path.as_os_str()), &print, &handler)
                .map_err(failed)
        }
    }
}

/// The person's Documents folder, wherever Windows keeps it (OneDrive moves
/// it, for one).
pub fn documents_dir() -> PathBuf {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath};
    let mut raw: *mut u16 = std::ptr::null_mut();
    // SAFETY: the out pointer is valid; the string Windows returns is
    // NUL-terminated and freed with CoTaskMemFree once copied.
    let found = unsafe {
        let ok = SHGetKnownFolderPath(&FOLDERID_Documents, 0, std::ptr::null_mut(), &mut raw) == 0;
        let path = (ok && !raw.is_null()).then(|| {
            let len = (0..).take_while(|&i| *raw.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(raw, len))
        });
        if !raw.is_null() {
            CoTaskMemFree(raw as *const core::ffi::c_void);
        }
        path
    };
    found.map(PathBuf::from).unwrap_or_else(|| {
        std::env::var_os("USERPROFILE")
            .map(|h| PathBuf::from(h).join("Documents"))
            .unwrap_or_else(|| PathBuf::from("."))
    })
}

pub fn show_error(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (text, title) = (wide(message), wide("Graphing Calculator"));
    // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// Windows' own file and question dialogs, owned by the calculator window.
pub mod dialogs {
    use crate::files::EXTENSION;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDCANCEL, IDNO, MB_ICONWARNING, MB_YESNOCANCEL,
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::Window;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn hwnd(window: &Window) -> *mut core::ffi::c_void {
        match window.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as *mut core::ffi::c_void,
            _ => std::ptr::null_mut(),
        }
    }

    /// Runs the open or save dialog, starting from `initial` when given.
    fn file_dialog(window: &Window, save: bool, initial: Option<&Path>) -> Option<PathBuf> {
        // Filters are pairs of NUL-terminated strings, ended by an extra NUL.
        // Opening also takes Desmos graph states saved as JSON or text.
        let desmos = if save {
            ""
        } else {
            "Desmos graph states (*.json, *.txt)\0*.json;*.txt\0"
        };
        let filter =
            format!("Graphs (*.{EXTENSION})\0*.{EXTENSION}\0{desmos}All files (*.*)\0*.*\0\0");
        run_dialog(window, save, initial, None, &filter, EXTENSION)
    }

    fn run_dialog(
        window: &Window,
        save: bool,
        initial: Option<&Path>,
        folder: Option<&Path>,
        filter: &str,
        extension: &str,
    ) -> Option<PathBuf> {
        let filter: Vec<u16> = filter.encode_utf16().collect();
        let ext = wide(extension);
        let folder = folder.and_then(|f| f.to_str()).map(wide);
        let mut buffer = vec![0u16; 4096];
        if let Some(name) = initial.and_then(|p| p.to_str()) {
            let name: Vec<u16> = name.encode_utf16().take(buffer.len() - 1).collect();
            buffer[..name.len()].copy_from_slice(&name);
        }
        let mut ofn = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: hwnd(window),
            lpstrFilter: filter.as_ptr(),
            lpstrFile: buffer.as_mut_ptr(),
            nMaxFile: buffer.len() as u32,
            lpstrDefExt: ext.as_ptr(),
            lpstrInitialDir: folder.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()),
            Flags: OFN_EXPLORER
                | OFN_NOCHANGEDIR
                | OFN_PATHMUSTEXIST
                | if save {
                    OFN_OVERWRITEPROMPT
                } else {
                    OFN_FILEMUSTEXIST
                },
            ..Default::default()
        };
        // SAFETY: every pointer in `ofn` refers to a buffer that outlives
        // the call, and the file buffer's length is passed with it.
        let ok = unsafe {
            if save {
                GetSaveFileNameW(&mut ofn)
            } else {
                GetOpenFileNameW(&mut ofn)
            }
        };
        if ok == 0 {
            return None;
        }
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        Some(PathBuf::from(String::from_utf16_lossy(&buffer[..len])))
    }

    pub fn open(window: &Window) -> Option<PathBuf> {
        file_dialog(window, false, None)
    }

    pub fn save(window: &Window, current: Option<&Path>) -> Option<PathBuf> {
        file_dialog(window, true, current)
    }

    const DOC_FILTER: &str = "Math documents (*.gcdoc)\0*.gcdoc\0All files (*.*)\0*.*\0\0";

    /// Opens a math document, starting in the library folder.
    pub fn open_doc(window: &Window, library: &Path) -> Option<PathBuf> {
        let _ = std::fs::create_dir_all(library);
        run_dialog(window, false, None, Some(library), DOC_FILTER, "gcdoc")
    }

    /// Where to save a PDF, suggesting `start`.
    pub fn save_pdf(window: &Window, start: &Path) -> Option<PathBuf> {
        if let Some(dir) = start.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let filter = "PDF documents (*.pdf)\0*.pdf\0All files (*.*)\0*.*\0\0";
        run_dialog(window, true, Some(start), None, filter, "pdf")
    }

    /// Where to save a GIF or a video (`extension` gif or mp4), suggesting
    /// `start`.
    pub fn save_video(window: &Window, start: &Path, extension: &str) -> Option<PathBuf> {
        if let Some(dir) = start.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let filter = if extension == "mp4" {
            "MP4 videos (*.mp4)\0*.mp4\0All files (*.*)\0*.*\0\0"
        } else {
            "GIF animations (*.gif)\0*.gif\0All files (*.*)\0*.*\0\0"
        };
        run_dialog(window, true, Some(start), None, filter, extension)
    }

    /// Saves a math document somewhere new, suggesting `start`.
    pub fn save_doc(window: &Window, start: &Path) -> Option<PathBuf> {
        if let Some(dir) = start.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        run_dialog(window, true, Some(start), None, DOC_FILTER, "gcdoc")
    }

    pub enum Answer {
        Save,
        Discard,
        Cancel,
    }

    /// "Save changes to this graph?" with Yes, No and Cancel.
    pub fn ask_to_save(window: &Window, title: &str) -> Answer {
        let name = title
            .trim_start_matches('*')
            .split(" - ")
            .next()
            .unwrap_or("this graph");
        let text = wide(&format!("Save changes to {name}?"));
        let caption = wide("Graphing Calculator");
        // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call.
        let answer = unsafe {
            MessageBoxW(
                hwnd(window),
                text.as_ptr(),
                caption.as_ptr(),
                MB_YESNOCANCEL | MB_ICONWARNING,
            )
        };
        match answer {
            IDCANCEL => Answer::Cancel,
            IDNO => Answer::Discard,
            _ => Answer::Save,
        }
    }
}

/// The window's client area as the screen shows it (graph, panel and all),
/// as RGBA rows, through PrintWindow's full-content mode, which also
/// captures GPU-drawn content and works while other windows cover it.
pub fn capture_window(window: &winit::window::Window) -> Option<(u32, u32, Vec<u8>)> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
        ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    // PW_CLIENTONLY | PW_RENDERFULLCONTENT
    const FLAGS: u32 = 1 | 2;
    let hwnd = match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as *mut core::ffi::c_void,
        _ => return None,
    };
    // SAFETY: plain GDI calls on this process's own window; every object
    // made here is released before returning.
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        if GetClientRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w <= 0 || h <= 0 {
            return None;
        }
        let screen = GetDC(hwnd);
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp);
        let printed = PrintWindow(hwnd, dc, FLAGS) != 0;
        SelectObject(dc, old);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        let rows = GetDIBits(
            dc,
            bmp,
            0,
            h as u32,
            pixels.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(hwnd, screen);
        if !printed || rows == 0 {
            return None;
        }
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2);
            p[3] = 255;
        }
        Some((w as u32, h as u32, pixels))
    }
}

/// Puts a picture on the clipboard: as PNG (kept by browsers, chat apps
/// and OneNote) and as a DIB (for Word, Paint and older programs).
pub fn copy_image(width: u32, height: u32, rgba: &[u8], png: &[u8]) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };
    const CF_DIB: u32 = 8;
    // A bottom-up 32-bit DIB: header, then BGRA rows from the bottom.
    let mut dib = Vec::with_capacity(40 + rgba.len());
    for v in [40u32, width, height] {
        dib.extend_from_slice(&v.to_le_bytes());
    }
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&(rgba.len() as u32).to_le_bytes());
    dib.extend_from_slice(&[0u8; 16]);
    for row in rgba.chunks_exact(width as usize * 4).rev() {
        for p in row.chunks_exact(4) {
            dib.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
    }
    let name: Vec<u16> = "PNG".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: each block is allocated, filled within its size and handed to
    // the clipboard, which owns it from then on; a block the clipboard
    // refused is freed here.
    unsafe {
        let put = |format: u32, bytes: &[u8]| -> bool {
            let block = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if block.is_null() {
                return false;
            }
            let at = GlobalLock(block) as *mut u8;
            if at.is_null() {
                GlobalFree(block);
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
            GlobalUnlock(block);
            if SetClipboardData(format, block).is_null() {
                GlobalFree(block);
                return false;
            }
            true
        };
        let mut opened = false;
        for _ in 0..10 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                opened = true;
                break;
            }
            // Another program has the clipboard open for a moment.
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !opened {
            return Err("another program is using the clipboard".into());
        }
        EmptyClipboard();
        let png_format = RegisterClipboardFormatW(name.as_ptr());
        let a = png_format != 0 && put(png_format, png);
        let b = put(CF_DIB, &dib);
        CloseClipboard();
        if a || b {
            Ok(())
        } else {
            Err("the clipboard refused the picture".into())
        }
    }
}
