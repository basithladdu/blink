//! Cuts a recording shorter: a window with the picture and two yellow ends to drag. The part in
//! between becomes a new file, and the whole recording stays in the gallery.

use super::*;
use chrome::TrimPart;
use rec::Reel;
use std::sync::{Mutex, atomic::{AtomicBool, Ordering}, mpsc};

/// A picture for the window is ready.
const LOOKED: u32 = WM_USER + 1;
const VK_TAB: usize = 0x09;
/// The shortest part that can be kept, in milliseconds.
const LEAST: u32 = 200;

struct Trim {
    hwnd: HWND,
    path: PathBuf,
    /// All in milliseconds: how long it is, and the part to keep.
    long: u32,
    ends: (u32, u32),
    /// The end moved last, which the arrow keys move too, and whose picture shows.
    late: bool,
    picture: Option<RgbaImage>,
    scale: f32,
    hot: Option<TrimPart>,
    pressed: Option<TrimPart>,
    /// Asks for the picture at a moment.
    ask: mpsc::Sender<u32>,
    target: HWND,
}

thread_local! { static TRIM: RefCell<Option<Trim>> = const { RefCell::new(None) }; }
static LOOK: Mutex<Option<RgbaImage>> = Mutex::new(None);
type Done = (Result<(PathBuf, RgbaImage), String>, u32, usize);
static DONE: Mutex<Option<Done>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

fn with<T>(act: impl FnOnce(&mut Trim) -> T) -> Option<T> {
    TRIM.with(|trim| trim.borrow_mut().as_mut().map(act))
}

/// Opens the window for the recording at `path`.
pub(super) fn open(path: PathBuf, target: HWND) {
    if BUSY.load(Ordering::Acquire) {
        return tell("Still cutting the last one. Try again in a moment.");
    }
    close();
    // Not on this thread: reading a video puts a thread in a mode in which nothing can be dragged out of Blink.
    let file = path.clone();
    let long = std::thread::spawn(move || Reel::open(&file).map_or(0, |reel| reel.long())).join().unwrap_or(0);
    if long < 2 * LEAST {
        return tell(if long == 0 { "Could not open the recording." } else { "This recording is too short to cut." });
    }
    let mut pointer = POINT::default();
    unsafe { GetCursorPos(&mut pointer) };
    let Some(work) = monitor_work_area(pointer) else { return };
    let (w, h) = chrome::trim_size();
    let room = ((work.right - work.left) as f32 / (w + 40.)).min((work.bottom - work.top) as f32 / (h + 40.));
    let scale = (dip_at(pointer, 1000) as f32 / 1000.).min(room);
    let hwnd = unsafe { window(TRIM_BOX, w!("Blink cut"), WS_POPUP, WS_EX_LAYERED | WS_EX_TOPMOST, rect(0, 0, 1, 1)) };
    if hwnd.is_null() {
        return tell("Could not open the recording.");
    }
    let (ask, asked) = mpsc::channel::<u32>();
    let (own, file, box_size) = (hwnd as usize, path.clone(), chrome::trim_picture(scale));
    std::thread::spawn(move || {
        let Some(mut reel) = Reel::open(&file) else { return };
        while let Ok(mut at) = asked.recv() {
            // Only the newest one counts while an end is being dragged.
            while let Ok(newer) = asked.try_recv() {
                at = newer;
            }
            if let Some(look) = reel.look(at) {
                *LOOK.lock().unwrap() = Some(chrome::fit_in(&look, box_size));
                unsafe { PostMessageW(own as HWND, LOOKED, 0, 0) };
            }
        }
    });
    let _ = ask.send(0);
    let trim = Trim { hwnd, path, long, ends: (0, long), late: false, picture: None, scale, hot: None, pressed: None, ask, target };
    TRIM.with(|now| *now.borrow_mut() = Some(trim));
    let (x, y) = ((work.left + work.right - (w * scale) as i32) / 2, (work.top + work.bottom - (h * scale) as i32) / 2);
    draw(Some((x, y)));
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        front_for_menu(hwnd);
        SetFocus(hwnd);
    }
}

fn draw(at: Option<(i32, i32)>) {
    let Some((hwnd, art)) = with(|trim| (trim.hwnd, chrome::trim(trim.scale, trim.picture.as_ref(), trim.long, trim.ends, trim.late, trim.hot))) else { return };
    match at {
        Some((x, y)) => pixels::show_layered(hwnd, x, y, &art),
        None => pixels::redraw_layered(hwnd, &art),
    }
}

fn close() {
    if let Some(trim) = TRIM.with(|trim| trim.borrow_mut().take()) {
        unsafe { DestroyWindow(trim.hwnd) };
    }
}

/// The two ends after one of them went to `at`: in the recording, and never too close together.
fn moved(ends: (u32, u32), late: bool, at: i64, long: u32) -> (u32, u32) {
    if late {
        (ends.0, at.clamp(i64::from(ends.0 + LEAST), i64::from(long)) as u32)
    } else {
        (at.clamp(0, i64::from(ends.1 - LEAST)) as u32, ends.1)
    }
}

/// Moves one end and asks for its picture.
fn put(late: bool, at: impl FnOnce(u32) -> i64) {
    with(|trim| {
        let now = if late { trim.ends.1 } else { trim.ends.0 };
        trim.ends = moved(trim.ends, late, at(now), trim.long);
        trim.late = late;
        let _ = trim.ask.send(if late { trim.ends.1 } else { trim.ends.0 });
    });
    draw(None);
}

/// Makes the new file on a thread of its own.
fn keep() {
    let Some((path, ends, long, target)) = with(|trim| (trim.path.clone(), trim.ends, trim.long, trim.target as usize)) else { return };
    if ends == (0, long) {
        return tell("Drag a yellow end first. The part in between is kept.");
    }
    close();
    tell("Working on it...");
    BUSY.store(true, Ordering::Release);
    let tray = APP.with(|app| app.borrow().tray) as usize;
    run_worker(move || {
        let made = rec::cut(&path, ends.0, ends.1);
        *DONE.lock().unwrap() = Some((made, ends.1 - ends.0, target));
        BUSY.store(false, Ordering::Release);
        unsafe { PostMessageW(tray as HWND, TRIM_DONE, 0, 0) };
    });
}

/// On the tray: the shorter recording is saved, or could not be.
pub(super) fn finished() {
    let Some((made, long, target)) = DONE.lock().unwrap().take() else { return };
    match made {
        Ok((path, first)) => {
            thumb::after_film(path, first, target as HWND);
            tell(&format!("Kept {}. The whole recording is still in the gallery.", chrome::clock(long)));
        }
        Err(error) => tell(&error),
    }
}

pub(super) fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let part = |at: Point| with(|trim| {
        let inset = chrome::rec_inset(trim.scale);
        chrome::trim_part(trim.scale, trim.long, trim.ends, (at.0 - inset, at.1 - inset))
    }).flatten();
    let time = |at: Point| with(|trim| chrome::trim_time(trim.scale, trim.long, at.0 - chrome::rec_inset(trim.scale))).unwrap_or(0);
    match msg {
        // Beside the buttons and the ends it can be dragged out of the way.
        WM_NCHITTEST => {
            let mut at = POINT { x: mouse(lp).0, y: mouse(lp).1 };
            unsafe { ScreenToClient(hwnd, &mut at) };
            return if part(Point(at.x, at.y)).is_some() { HTCLIENT as LRESULT } else { HTCAPTION as LRESULT };
        }
        WM_SETCURSOR => unsafe {
            SetCursor(LoadCursorW(null_mut(), if (lp as u16) as u32 == HTCLIENT { IDC_HAND } else { IDC_SIZEALL }));
            return 1;
        },
        WM_LBUTTONDOWN => {
            let on = part(mouse(lp));
            with(|trim| trim.pressed = on);
            unsafe { SetCapture(hwnd) };
            if let Some(TrimPart::From | TrimPart::To) = on {
                let at = time(mouse(lp));
                put(on == Some(TrimPart::To), |_| at);
            }
        }
        WM_MOUSEMOVE => {
            match with(|trim| trim.pressed).flatten() {
                Some(end @ (TrimPart::From | TrimPart::To)) => {
                    let at = time(mouse(lp));
                    put(end == TrimPart::To, |_| at);
                }
                _ => hover(part(mouse(lp))),
            }
        }
        WM_NCMOUSEMOVE => hover(None),
        WM_LBUTTONUP => {
            unsafe { ReleaseCapture() };
            let on = part(mouse(lp));
            match with(|trim| trim.pressed.take()).flatten() {
                Some(TrimPart::Keep) if on == Some(TrimPart::Keep) => keep(),
                Some(TrimPart::Cancel) if on == Some(TrimPart::Cancel) => close(),
                _ => {}
            }
        }
        WM_CAPTURECHANGED => {
            with(|trim| trim.pressed = None);
        }
        WM_KEYDOWN => {
            let late = with(|trim| trim.late).unwrap_or(false);
            // A tenth of a second, or a whole one with Shift.
            let step = if unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0 { 1000 } else { 100 };
            match wp {
                VK_TAB => put(!late, i64::from),
                _ if wp == usize::from(VK_LEFT) => put(late, |now| i64::from(now) - step),
                _ if wp == usize::from(VK_RIGHT) => put(late, |now| i64::from(now) + step),
                _ if wp == usize::from(VK_RETURN) => keep(),
                _ if wp == usize::from(VK_ESCAPE) => close(),
                _ => {}
            }
        }
        LOOKED => {
            if let Some(look) = LOOK.lock().unwrap().take() {
                with(|trim| trim.picture = Some(look));
                draw(None);
            }
        }
        WM_CLOSE => close(),
        WM_ERASEBKGND => return 1,
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}

fn hover(now: Option<TrimPart>) {
    if with(|trim| std::mem::replace(&mut trim.hot, now) != now) == Some(true) {
        draw(None);
    }
}

#[test]
fn the_ends_never_cross_or_leave_the_recording() {
    assert_eq!(moved((0, 5000), false, 9000, 5000), (5000 - LEAST, 5000));
    assert_eq!(moved((1000, 5000), true, -50, 5000), (1000, 1000 + LEAST));
    assert_eq!(moved((1000, 3000), true, 99_999, 5000), (1000, 5000));
    assert_eq!(moved((1000, 3000), false, -5, 5000), (0, 3000));
}
