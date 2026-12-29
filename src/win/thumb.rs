//! After a screenshot: the little picture in the corner (click to paste, drag, edit, save), and
//! the clipboard helper that gives terminals the file's path, as they cannot take a picture.

use super::*;
use chrome::{ThumbKind, ThumbPart};
use std::sync::{Mutex, atomic::{AtomicU64, Ordering}};

const GONE_TIMER: usize = 1;
const WM_MOUSELEAVE: u32 = 0x02a3;
/// How long it stays after the screenshot, and after the pointer leaves it. A pile waits longer:
/// someone is collecting, and still has to find where it goes.
const STAY: u32 = 9000;
const STAY_PILE: u32 = 60_000;

/// What one capture added.
struct Part {
    id: u64,
    /// Where it is kept. Empty until the files are written, a moment after the screenshot.
    files: Vec<PathBuf>,
    count: usize,
    /// The window that was in front.
    title: String,
}

/// The last screenshot, on top of the ones taken while the little picture was still showing.
#[derive(Default)]
pub(super) struct Shot {
    parts: Vec<Part>,
    /// The clipboard holds the whole pile, not only the last capture.
    all: bool,
    /// Off the screen only while the next screenshot is taken.
    paused: bool,
    /// The clipboard's change count after our copy: a different one means someone copied since.
    clipboard: u32,
    /// The clipboard also holds the path now, for the terminal in front.
    with_path: bool,
    watch: isize,
    hwnd: HWND,
    /// The newest few, the last one on top.
    smalls: Vec<RgbaImage>,
    scale: f32,
    at: (i32, i32),
    hot: Option<ThumbPart>,
    pressed: Option<(ThumbPart, Point)>,
    /// Only screenshots are ever part of a pile.
    kind: ThumbKind,
    /// The window in front when the screenshot was taken: where a paste goes.
    target: HWND,
}

impl Shot {
    /// Every file, oldest first; none while one is still being written.
    fn files(&self) -> Vec<PathBuf> {
        if self.parts.iter().any(|part| part.files.is_empty()) {
            return Vec::new();
        }
        self.parts.iter().flat_map(|part| part.files.clone()).collect()
    }

    /// The files of what the clipboard holds.
    fn copied(&self) -> Vec<PathBuf> {
        if self.all { self.files() } else { self.parts.last().map(|part| part.files.clone()).unwrap_or_default() }
    }

    fn count(&self) -> usize {
        self.parts.iter().map(|part| part.count).sum()
    }

    fn stay(&self) -> u32 {
        if self.count() > 1 { STAY_PILE } else { STAY }
    }
}

static SAVED: Mutex<Vec<(u64, Result<Vec<PathBuf>, String>)>> = Mutex::new(Vec::new());
static LAST_ID: AtomicU64 = AtomicU64::new(0);

use windows_sys::core::GUID as Guid;
const DATA_OBJECT: Guid = Guid::from_u128(0x0000010e_0000_0000_c000_000000000046);
type Ptr = *mut core::ffi::c_void;
#[link(name = "shell32")]
unsafe extern "system" {
    fn SHParseDisplayName(name: PCWSTR, bind: Ptr, id: *mut Ptr, ask: u32, got: *mut u32) -> i32;
    fn SHCreateDataObject(folder: Ptr, count: u32, items: *const Ptr, inner: Ptr, kind: *const Guid, out: *mut Ptr) -> i32;
    fn SHDoDragDrop(hwnd: HWND, data: Ptr, source: Ptr, allowed: u32, done: *mut u32) -> i32;
    fn ILFindLastID(id: Ptr) -> Ptr;
    fn ILFree(id: Ptr);
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn OleInitialize(reserved: Ptr) -> i32;
}
type WinEvent = unsafe extern "system" fn(isize, u32, HWND, i32, i32, u32, u32);
#[link(name = "user32")]
unsafe extern "system" {
    fn SetWinEventHook(from: u32, to: u32, module: Ptr, call: WinEvent, process: u32, thread: u32, flags: u32) -> isize;
    fn UnhookWinEvent(hook: isize) -> i32;
}

/// A screenshot is on the clipboard and in `images`. Shows it, keeps it and runs what follows.
/// `saved` holds the files when they are written already; `target` is the window a paste goes to.
pub(super) fn after_shot(images: Vec<RgbaImage>, saved: Vec<PathBuf>, copied: bool, target: HWND) {
    if images.is_empty() {
        return;
    }
    // Still showing when this capture began: the new one goes on top of the pile.
    let (mut parts, smalls) = APP.with(|app| {
        let mut app = app.borrow_mut();
        let shot = app.shot.as_mut().filter(|shot| shot.paused && shot.kind == ThumbKind::Shot);
        shot.map(|shot| (std::mem::take(&mut shot.parts), std::mem::take(&mut shot.smalls))).unwrap_or_default()
    });
    let fresh = parts.is_empty();
    forget();
    let (show, keep) = APP.with(|app| {
        let app = app.borrow();
        (app.capture_settings.thumb, app.capture_settings.keep)
    });
    tidy();
    let id = LAST_ID.fetch_add(1, Ordering::Relaxed) + 1;
    parts.push(Part { id, files: saved.clone(), count: images.len(), title: TITLE.lock().unwrap().clone() });
    let mut shot = Shot {
        parts,
        smalls,
        clipboard: if copied { unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() } } else { 0 },
        target,
        ..Default::default()
    };
    shot.watch = unsafe {
        const FOREGROUND: u32 = 3;
        SetWinEventHook(FOREGROUND, FOREGROUND, null_mut(), front_changed, 0, 0, 0)
    };
    if show {
        open(&mut shot);
        let newest = images.len().saturating_sub(chrome::THUMB_PILE);
        shot.smalls.extend(images[newest..].iter().map(|image| chrome::thumb_picture(shot.scale, image)));
        let older = shot.smalls.len().saturating_sub(chrome::THUMB_PILE);
        shot.smalls.drain(..older);
    }
    APP.with(|app| app.borrow_mut().shot = Some(shot));
    draw();
    give_path();
    let tray = APP.with(|app| app.borrow().tray) as usize;
    let command = crate::after::command().is_some();
    if saved.is_empty() {
        // Off this thread, so the paste is ready before the file is.
        run_worker(move || {
            let folder = if keep { settings::gallery_folder() } else { spare_folder(fresh) };
            let files: Result<Vec<_>, _> = images.iter().map(|image| write_in(&folder, image, Format::Png)).collect();
            if let Err(error) = &files {
                eprintln!("{error}");
            }
            let first = files.as_ref().ok().and_then(|files| files.first().cloned());
            SAVED.lock().unwrap().push((id, files));
            unsafe { PostMessageW(tray as HWND, SHOT_SAVED, 0, 0) };
            if command && let Some(image) = images.into_iter().next() {
                run_after(image, first, tray);
            }
        });
    } else if command && let Some(image) = images.into_iter().next() {
        let first = saved.into_iter().next();
        run_worker(move || run_after(image, first, tray));
    }
}

/// A recording is saved at `path`; `first` is its first picture. It goes on the clipboard as a file.
pub(super) fn after_film(path: PathBuf, first: RgbaImage, target: HWND) {
    let tray = APP.with(|app| app.borrow().tray);
    let copied = pixels::copy_files(tray, std::slice::from_ref(&path));
    let gif = path.extension().is_some_and(|ext| ext == "gif");
    show_files(vec![path], first, if gif { ThumbKind::Gif } else { ThumbKind::Film }, copied, target);
}

/// The More menu made `files`, which are on the clipboard when `copied`.
pub(super) fn after_made(files: Vec<PathBuf>, small: RgbaImage, paper: bool, copied: bool, target: HWND) {
    show_files(files, small, if paper { ThumbKind::Paper } else { ThumbKind::Made }, copied, target);
}

fn show_files(files: Vec<PathBuf>, first: RgbaImage, kind: ThumbKind, copied: bool, target: HWND) {
    // What was made from a screenshot still belongs to the same window.
    let title = APP.with(|app| app.borrow().shot.as_ref().and_then(|shot| shot.parts.last()).map(|part| part.title.clone())).unwrap_or_default();
    forget();
    let show = APP.with(|app| app.borrow().capture_settings.thumb);
    let count = files.len();
    let mut shot = Shot {
        parts: vec![Part { id: LAST_ID.fetch_add(1, Ordering::Relaxed) + 1, files, count, title }],
        clipboard: if copied { unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() } } else { 0 },
        kind,
        target,
        ..Default::default()
    };
    shot.watch = unsafe {
        const FOREGROUND: u32 = 3;
        SetWinEventHook(FOREGROUND, FOREGROUND, null_mut(), front_changed, 0, 0, 0)
    };
    if show {
        open(&mut shot);
        shot.smalls.push(chrome::thumb_picture(shot.scale, &first));
    }
    APP.with(|app| app.borrow_mut().shot = Some(shot));
    draw();
    give_path();
}

/// Where a picture waits when the person has turned the gallery off: only so it can be dragged
/// or given as a path. Unless a pile is being added to, the ones before are deleted.
pub(super) fn spare_folder(fresh: bool) -> PathBuf {
    let folder = crate::store::temp();
    if fresh {
        clear_spare(&folder);
    }
    folder
}

fn clear_spare(folder: &std::path::Path) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = file.path();
        if path.is_file() && file.file_name().to_string_lossy().starts_with("Blink_") {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The files are written.
pub(super) fn saved() {
    let done: Vec<_> = SAVED.lock().unwrap().drain(..).collect();
    for (id, files) in done {
        let failed = APP.with(|app| {
            let mut app = app.borrow_mut();
            let shot = app.shot.as_mut()?;
            let at = shot.parts.iter().position(|part| part.id == id)?;
            match files {
                Ok(files) => {
                    shot.parts[at].files = files;
                    None
                }
                Err(error) => {
                    // The rest of the pile can still be used.
                    if shot.parts.len() > 1 {
                        shot.parts.remove(at);
                    }
                    Some(error)
                }
            }
        });
        if let Some(error) = failed {
            notify_error(&error);
        }
    }
    give_path();
}

fn open(shot: &mut Shot) {
    let mut pointer = POINT::default();
    unsafe { GetCursorPos(&mut pointer) };
    let Some(work) = monitor_work_area(pointer) else { return };
    shot.scale = dip_at(pointer, 1000) as f32 / 1000.;
    let (w, h) = chrome::thumb_size();
    let edge = 16.;
    shot.at = (
        work.right - ((w + edge) * shot.scale).round() as i32,
        work.bottom - ((h + edge) * shot.scale).round() as i32,
    );
    // It never takes the keyboard, so the box being typed in stays ready for the paste.
    shot.hwnd = unsafe {
        window(
            THUMB,
            w!("Blink picture"),
            WS_POPUP,
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            rect(0, 0, 1, 1),
        )
    };
}

fn draw() {
    let shown = APP.with(|app| {
        let app = app.borrow();
        let shot = app.shot.as_ref().filter(|shot| !shot.hwnd.is_null())?;
        Some((shot.hwnd, shot.at, shot.stay(), chrome::thumb(shot.scale, &shot.smalls, shot.count(), shot.kind, shot.hot)))
    });
    if let Some((hwnd, at, stay, art)) = shown {
        pixels::show_layered(hwnd, at.0, at.1, &art);
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                SetTimer(hwnd, GONE_TIMER, stay, None);
            }
        }
    }
}

/// Takes the little picture off the screen; the screenshot stays on the clipboard.
pub(super) fn hide() -> bool {
    let hwnd = APP.with(|app| {
        app.borrow_mut().shot.as_mut().map_or(null_mut(), |shot| std::mem::replace(&mut shot.hwnd, null_mut()))
    });
    !hwnd.is_null() && unsafe { DestroyWindow(hwnd) } != 0
}

/// Hides it while the next screenshot is taken, so it is not in it. True if it was showing.
pub(super) fn pause() -> bool {
    let hidden = hide();
    if hidden {
        APP.with(|app| {
            if let Some(shot) = app.borrow_mut().shot.as_mut() {
                shot.paused = true;
            }
        });
    }
    hidden
}

pub(super) fn paused() -> bool {
    APP.with(|app| app.borrow().shot.as_ref().is_some_and(|shot| shot.paused))
}

/// Shows it again when the next screenshot was not taken after all.
pub(super) fn back() {
    if !paused() || !idle() {
        return;
    }
    if let Some(mut shot) = APP.with(|app| app.borrow_mut().shot.take()) {
        shot.paused = false;
        (shot.hot, shot.pressed) = (None, None);
        open(&mut shot);
        APP.with(|app| app.borrow_mut().shot = Some(shot));
        draw();
    }
}

/// Lets go of the last screenshot altogether.
pub(super) fn forget() {
    hide();
    if let Some(shot) = APP.with(|app| app.borrow_mut().shot.take()) {
        unsafe { UnhookWinEvent(shot.watch) };
    }
}

/// Everything the little picture's window is told.
pub(super) fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let part = || {
        let Point(x, y) = mouse(lp);
        APP.with(|app| {
            let app = app.borrow();
            let shot = app.shot.as_ref()?;
            let inset = chrome_inset(shot.scale);
            chrome::thumb_part(shot.scale, shot.kind, (x - inset, y - inset))
        })
    };
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_SETCURSOR => unsafe {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            return 1;
        },
        WM_LBUTTONDOWN => {
            let pressed = part().map(|part| (part, mouse(lp)));
            APP.with(|app| {
                if let Some(shot) = app.borrow_mut().shot.as_mut() {
                    shot.pressed = pressed;
                }
            });
            unsafe { SetCapture(hwnd) };
        }
        WM_MOUSEMOVE => {
            let now = part();
            let at = mouse(lp);
            let (changed, drag) = APP.with(|app| {
                let mut app = app.borrow_mut();
                let Some(shot) = app.shot.as_mut() else { return (false, false) };
                let changed = std::mem::replace(&mut shot.hot, now) != now;
                let far = shot.pressed.is_some_and(|(part, from)| {
                    part == ThumbPart::Paste && (from.0 - at.0).abs().max((from.1 - at.1).abs()) > 5
                });
                if far {
                    shot.pressed = None;
                }
                (changed, far && !shot.files().is_empty())
            });
            unsafe {
                KillTimer(hwnd, GONE_TIMER);
                let mut leave = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut leave);
            }
            if changed {
                draw();
            }
            if drag {
                unsafe { ReleaseCapture() };
                drag_out(hwnd);
            }
        }
        WM_MOUSELEAVE => {
            wait(hwnd);
            APP.with(|app| {
                if let Some(shot) = app.borrow_mut().shot.as_mut() {
                    shot.hot = None;
                }
            });
            draw();
        }
        WM_LBUTTONUP => {
            unsafe { ReleaseCapture() };
            let on = part();
            let pressed = APP.with(|app| app.borrow_mut().shot.as_mut().and_then(|shot| shot.pressed.take()));
            if let Some((pressed, _)) = pressed
                && on == Some(pressed)
            {
                act(pressed);
            }
        }
        WM_TIMER if wp == GONE_TIMER => {
            hide();
        }
        WM_ERASEBKGND => return 1,
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}

/// Starts the wait before it goes away by itself.
fn wait(hwnd: HWND) {
    let stay = APP.with(|app| app.borrow().shot.as_ref().map_or(STAY, Shot::stay));
    unsafe { SetTimer(hwnd, GONE_TIMER, stay, None) };
}

/// The shadow's margin around the drawing, in physical pixels (as `chrome::sprite` rounds it).
fn chrome_inset(scale: f32) -> i32 {
    (12. * scale).ceil() as i32
}

fn act(part: ThumbPart) {
    let found = APP.with(|app| {
        app.borrow().shot.as_ref().map(|shot| (shot.files(), shot.target, shot.parts.len() > 1, shot.all, shot.kind))
    });
    let Some((files, target, pile, all, kind)) = found else { return };
    match part {
        ThumbPart::Close => {
            hide();
        }
        ThumbPart::Gallery => open_gallery(),
        ThumbPart::Paste if !pile || !files.is_empty() => {
            if (!still_ours() || pile && !all) && !files.is_empty() {
                let tray = APP.with(|app| app.borrow().tray);
                // What was made keeps its size and name only as a file.
                if if kind == ThumbKind::Shot { copy_pictures(tray, &files) } else { pixels::copy_files(tray, &files) } {
                    own_clipboard(false);
                    APP.with(|app| {
                        if let Some(shot) = app.borrow_mut().shot.as_mut() {
                            shot.all = true;
                        }
                    });
                }
            }
            paste_into(target);
        }
        ThumbPart::PastePath if !files.is_empty() => {
            let tray = APP.with(|app| app.borrow().tray);
            if pixels::copy_text(tray, &quoted(&files)) {
                paste_into(target);
            } else {
                notify_error("Could not copy the path. Try again.");
            }
        }
        ThumbPart::Play | ThumbPart::Folder if !files.is_empty() => {
            hide();
            if part == ThumbPart::Play { rec::play(&files[0]) } else { reveal(&files[0]) }
        }
        ThumbPart::Cut if !files.is_empty() => {
            hide();
            trim::open(files[0].clone(), target);
        }
        ThumbPart::More if !files.is_empty() => {
            let titles = APP.with(|app| {
                let app = app.borrow();
                let parts = app.shot.as_ref().map(|shot| shot.parts.iter());
                parts.into_iter().flatten().flat_map(|part| part.files.iter().map(|_| part.title.clone())).collect()
            });
            let hwnd = APP.with(|app| app.borrow().shot.as_ref().map_or(null_mut(), |shot| shot.hwnd));
            unsafe { KillTimer(hwnd, GONE_TIMER) };
            more::start(files, titles, target);
            if APP.with(|app| app.borrow().shot.as_ref().is_some_and(|shot| shot.hwnd == hwnd)) && !hwnd.is_null() {
                wait(hwnd);
            }
        }
        ThumbPart::Delete if !files.is_empty() => delete(&files, kind),
        ThumbPart::Edit if !files.is_empty() => {
            hide();
            let images: Vec<_> = files.iter().filter_map(|file| image::open(file).ok()).map(|image| image.into_rgba8()).collect();
            let image = match images.len() {
                0 => return notify_error("Could not open the picture."),
                1 => images.into_iter().next().unwrap(),
                _ => stack(&images),
            };
            let mut anchor = POINT::default();
            unsafe { GetCursorPos(&mut anchor) };
            if !send_to_editor(image, crate::protocol::CAPTURE, anchor, target) {
                notify_error("Could not open the editor.");
            }
        }
        ThumbPart::Pin if !files.is_empty() => {
            hide();
            // The newest one on top of a pile.
            match files.last().map(image::open) {
                Some(Ok(image)) => pin::open(image.into_rgba8()),
                _ => notify_error("Could not open the picture."),
            }
        }
        ThumbPart::Save if !files.is_empty() => {
            hide();
            let tray = APP.with(|app| app.borrow().tray);
            for file in &files {
                let Ok(image) = image::open(file) else { return notify_error("Could not open the picture.") };
                if save(tray, &image.into_rgba8(), Format::Png).is_none() {
                    return;
                }
            }
        }
        _ => notify_error("Still writing the picture. Try again in a second."),
    }
}

/// Moves the picture on top of the pile to the Recycle Bin; the rest of the pile stays. Files made
/// together go together. A deleted picture cannot be pasted by accident either.
fn delete(files: &[PathBuf], kind: ThumbKind) {
    let ours = still_ours();
    let keep = if kind == ThumbKind::Shot { files.len() - 1 } else { 0 };
    let (rest, gone) = files.split_at(keep);
    let tray = APP.with(|app| app.borrow().tray);
    // Out of the pile first: Windows can take another click while it moves the file.
    if rest.is_empty() {
        forget();
    } else {
        // Only the newest few are drawn, so the next one comes back into sight.
        let next = rest.len().checked_sub(chrome::THUMB_PILE).and_then(|at| image::open(&rest[at]).ok());
        APP.with(|app| {
            if let Some(shot) = app.borrow_mut().shot.as_mut() {
                if let Some(part) = shot.parts.last_mut() {
                    part.files.pop();
                    part.count = part.files.len();
                }
                shot.parts.retain(|part| part.count > 0);
                shot.smalls.pop();
                if let Some(next) = next {
                    shot.smalls.insert(0, chrome::thumb_picture(shot.scale, &next.into_rgba8()));
                }
            }
        });
        draw();
    }
    if ours {
        if rest.is_empty() {
            pixels::clear_clipboard(tray);
        } else if copy_pictures(tray, rest) {
            own_clipboard(false);
            APP.with(|app| {
                if let Some(shot) = app.borrow_mut().shot.as_mut() {
                    shot.all = true;
                }
            });
            give_path();
        }
    }
    notify_error(if recycle(tray, gone) { "Moved to the Recycle Bin." } else { "Could not delete it." });
}

/// The paths as one piece of text, quoted when a terminal would otherwise split them.
fn quoted(files: &[PathBuf]) -> String {
    let one = |file: &PathBuf| {
        let path = file.display().to_string();
        if path.contains([' ', '(', ')', '&', '\'']) { format!("\"{path}\"") } else { path }
    };
    files.iter().map(one).collect::<Vec<_>>().join(" ")
}

fn class_of(hwnd: HWND) -> String {
    let mut class = [0u16; 64];
    let length = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..length.max(0) as usize])
}

/// Terminals that only take text.
fn is_terminal(class: &str) -> bool {
    matches!(
        class,
        "ConsoleWindowClass" | "CASCADIA_HOSTING_WINDOW_CLASS" | "mintty" | "PuTTY" | "KiTTY"
            | "Window Class" // Alacritty
            | "org.wezfurlong.wezterm" | "VirtualConsoleClass"
    )
}

/// Presses paste in the window in front, or in `target` when only the desktop is in front. It
/// never presses Enter, so nothing is sent.
fn paste_into(target: HWND) -> bool {
    hide();
    unsafe {
        let front = GetForegroundWindow();
        let nowhere = |hwnd: HWND| {
            hwnd.is_null() || matches!(&*class_of(hwnd), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Blink.Window")
        };
        let mut into = front;
        if nowhere(front) {
            if IsWindow(target) == 0 || nowhere(target) {
                notify_error("Click where it should go, then press Ctrl + V. It is copied.");
                return false;
            }
            SetForegroundWindow(target);
            into = target;
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        let class = class_of(into);
        if is_terminal(&class) {
            give_path();
        }
        let press = |key: u16, flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
        };
        // These two keep Ctrl+V for something else.
        let (hold, key, extended) = if matches!(&*class, "mintty" | "PuTTY" | "KiTTY") {
            (VK_SHIFT, VK_INSERT, KEYEVENTF_EXTENDEDKEY)
        } else {
            (VK_CONTROL, VK_V, 0)
        };
        let keys = [press(hold, 0), press(key, extended), press(key, extended | KEYEVENTF_KEYUP), press(hold, KEYEVENTF_KEYUP)];
        SendInput(4, keys.as_ptr(), size_of::<INPUT>() as i32) == 4
    }
}

/// Pastes the picture and moves its file to the Recycle Bin: the paste uses the clipboard.
pub(super) fn paste_once() {
    let found = APP.with(|app| app.borrow().shot.as_ref().map(|shot| (shot.files(), shot.target)));
    let Some((files, target)) = found else { return };
    let front = unsafe { GetForegroundWindow() };
    if files.is_empty() || is_terminal(&class_of(front)) || is_terminal(&class_of(target)) {
        return tell("This app needs the file, so it stays in the gallery. Press Paste instead.");
    }
    let tray = APP.with(|app| app.borrow().tray);
    if !still_ours() && !copy_pictures(tray, &files) {
        return;
    }
    if paste_into(target) {
        forget();
        tell(if recycle(tray, &files) { "Pasted. The file is in the Recycle Bin." } else { "Pasted, but the file could not be deleted." });
    }
}

fn drag_out(hwnd: HWND) {
    let files = APP.with(|app| app.borrow().shot.as_ref().map(Shot::files).unwrap_or_default());
    if drag_files(hwnd, &files) {
        hide();
    } else {
        wait(hwnd);
    }
}

/// Where the editor puts a picture it is dragging out. Chats may read the file long after the
/// drop, so each stays a day.
pub(super) fn drag_folder() -> PathBuf {
    let folder = crate::store::temp().join("drag");
    for file in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let age = file.metadata().and_then(|m| m.modified()).ok().and_then(|time| time.elapsed().ok());
        if age.is_some_and(|age| age.as_secs() > 24 * 60 * 60) && file.file_name().to_string_lossy().starts_with("Blink_") {
            let _ = std::fs::remove_file(file.path());
        }
    }
    folder
}

/// The editor's own picture, let go over an editor: nothing to add.
pub(crate) fn dragged(path: &std::path::Path) -> bool {
    path.starts_with(crate::store::temp().join("drag"))
}

/// Drags files out of `hwnd` until the button is let go; true once another window took them.
/// It runs its own message loop, so nothing of the app may be borrowed.
pub(crate) fn drag_files(hwnd: HWND, files: &[PathBuf]) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let held = |key: u16| unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
    // Let go already: it would drop on whatever is under the pointer by now.
    if !held(VK_LBUTTON) && !held(VK_RBUTTON) {
        return false;
    }
    let Some(folder) = files.first().and_then(|file| file.parent()) else { return false };
    crate::trace("drag-asked");
    let mut dropped = 0u32;
    unsafe {
        static OLE: std::sync::Once = std::sync::Once::new();
        OLE.call_once(|| {
            OleInitialize(null_mut());
        });
        let id = |path: &std::path::Path| {
            let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let mut id = null_mut();
            (SHParseDisplayName(name.as_ptr(), null_mut(), &mut id, 0, null_mut()) == 0).then_some(id)
        };
        // Saved and copied pictures can lie in different folders: then every name is a full one.
        let together = files.iter().all(|file| file.parent() == Some(folder));
        let folder = if together { id(folder) } else { None };
        let folder = folder.unwrap_or(null_mut());
        let ids: Vec<Ptr> = files.iter().filter_map(|file| id(file)).collect();
        let names: Vec<Ptr> = ids.iter().map(|&id| if folder.is_null() { id } else { ILFindLastID(id) }).collect();
        let mut data = null_mut();
        if SHCreateDataObject(folder, names.len() as u32, names.as_ptr(), null_mut(), &DATA_OBJECT, &mut data) == 0 && !data.is_null() {
            const COPY: u32 = 1;
            crate::trace("drag-begins");
            SHDoDragDrop(hwnd, data, null_mut(), COPY, &mut dropped);
            // IUnknown::Release is the third entry of every COM object's table.
            let table = *data.cast::<*const unsafe extern "system" fn(Ptr) -> u32>();
            (*table.add(2))(data);
        }
        ids.into_iter().for_each(|id| ILFree(id));
        ILFree(folder);
    }
    let mut at = POINT::default();
    dropped != 0 && unsafe {
        GetCursorPos(&mut at);
        GetAncestor(WindowFromPoint(at), GA_ROOT) != hwnd
    }
}

/// True while the clipboard still holds the last screenshot.
fn still_ours() -> bool {
    let now = unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() };
    APP.with(|app| app.borrow().shot.as_ref().is_some_and(|shot| shot.clipboard == now))
}

fn own_clipboard(with_path: bool) {
    let now = unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() };
    APP.with(|app| {
        if let Some(shot) = app.borrow_mut().shot.as_mut() {
            (shot.clipboard, shot.with_path) = (now, with_path);
        }
    });
}

/// While a terminal is in front the clipboard also holds the path, so Ctrl+V gives something
/// there; everywhere else it holds the picture alone, so no chat gets a path by surprise.
fn give_path() {
    let Some((files, with_path)) =
        APP.with(|app| app.borrow().shot.as_ref().map(|shot| (shot.copied(), shot.with_path)))
    else {
        return;
    };
    let terminal = is_terminal(&class_of(unsafe { GetForegroundWindow() }));
    if files.is_empty() || terminal == with_path || !still_ours() {
        return;
    }
    let tray = APP.with(|app| app.borrow().tray);
    if pixels::set_text_beside(tray, terminal.then(|| quoted(&files)).as_deref()) {
        own_clipboard(terminal);
    }
}

unsafe extern "system" fn front_changed(_: isize, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    if still_ours() {
        give_path();
    } else {
        // Something else was copied: stop watching.
        let watch = APP.with(|app| app.borrow_mut().shot.as_mut().map_or(0, |shot| std::mem::take(&mut shot.watch)));
        if watch != 0 {
            unsafe { UnhookWinEvent(watch) };
        }
    }
}

#[test]
fn paths_are_quoted_only_when_they_need_it() {
    let files = [PathBuf::from("C:\\a\\Blink_1.png"), PathBuf::from("C:\\my pictures\\b.png")];
    assert_eq!(quoted(&files), "C:\\a\\Blink_1.png \"C:\\my pictures\\b.png\"");
    assert!(is_terminal("CASCADIA_HOSTING_WINDOW_CLASS") && !is_terminal("Chrome_WidgetWin_1"));
}
