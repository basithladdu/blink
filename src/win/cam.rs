//! The person's face in a circle, on top of what is recorded. It is a window like any other, so
//! it is in the recording wherever it is dragged. The camera is on only while the circle shows.

use super::*;
use std::sync::{Mutex, atomic::{AtomicU32, Ordering}};

/// Which circle is showing; 0 for none. A thread whose number is not here any more stops.
static NOW: AtomicU32 = AtomicU32::new(0);
static LAST: AtomicU32 = AtomicU32::new(0);
static FAILED: Mutex<Option<&'static str>> = Mutex::new(None);
thread_local! { static CIRCLE: RefCell<HWND> = const { RefCell::new(null_mut()) }; }

pub(super) fn on() -> bool {
    NOW.load(Ordering::Acquire) != 0
}

/// How wide the circle is and where it starts: in the lower left corner of what is recorded.
fn spot(area: RECT, scale: f32) -> (i32, i32, i32) {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let side = (w.min(h) as f32 * 0.3).clamp(72. * scale, 220. * scale).min(w.min(h) as f32) as i32;
    let gap = ((16. * scale) as i32).min((w.min(h) - side) / 2);
    (side, area.left + gap, area.bottom - gap - side)
}

/// Shows the circle over `area` and switches the camera on.
pub(super) fn show(area: RECT, scale: f32) {
    if on() {
        return;
    }
    let (side, x, y) = spot(area, scale);
    let hwnd = unsafe {
        window(CAM, w!("Blink camera"), WS_POPUP, WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, rect(x, y, side, side))
    };
    if hwnd.is_null() {
        return notify_error("The camera did not start. Close other apps that use it and try again.");
    }
    CIRCLE.with(|circle| *circle.borrow_mut() = hwnd);
    // Until the camera has its first picture.
    pixels::show_layered(hwnd, x, y, &chrome::camera_circle(side as u32, None));
    unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
    let mine = LAST.fetch_add(1, Ordering::AcqRel) + 1;
    NOW.store(mine, Ordering::Release);
    let (hwnd, tray) = (hwnd as usize, APP.with(|app| app.borrow().tray) as usize);
    std::thread::spawn(move || {
        let wanted = || NOW.load(Ordering::Acquire) == mine;
        let camera = reel::Pictures::camera();
        let why = match camera {
            Ok(camera) => {
                while wanted() {
                    let Some((planes, _)) = camera.next() else { break };
                    let face = rec::square(&planes, camera.size, side as u32);
                    if wanted() {
                        pixels::redraw_layered(hwnd as HWND, &chrome::camera_circle(side as u32, Some(&face)));
                    }
                }
                "The camera stopped. Press Camera to try again."
            }
            Err(why) => why,
        };
        if wanted() {
            *FAILED.lock().unwrap() = Some(why);
            unsafe { PostMessageW(tray as HWND, CAM_FAILED, 0, 0) };
        }
    });
}

/// Takes the circle away; its thread lets go of the camera.
pub(super) fn hide() {
    NOW.store(0, Ordering::Release);
    let hwnd = CIRCLE.with(|circle| circle.replace(null_mut()));
    if !hwnd.is_null() {
        unsafe { DestroyWindow(hwnd) };
    }
}

/// On the tray: there is no camera, or it cannot be used.
pub(super) fn failed() {
    let Some(why) = FAILED.lock().unwrap().take() else { return };
    hide();
    rec::redraw();
    tell(why);
}

pub(super) fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        // It is dragged from anywhere.
        WM_NCHITTEST => HTCAPTION as LRESULT,
        WM_SETCURSOR => unsafe {
            SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL));
            1
        },
        WM_ERASEBKGND => 1,
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

#[test]
fn the_circle_starts_inside_what_is_recorded() {
    for (w, h) in [(64, 64), (300, 200), (1920, 1080), (1080, 1920)] {
        for scale in [1., 1.5, 3.] {
            let area = rect(100, 50, w, h);
            let (side, x, y) = spot(area, scale);
            assert!(side >= 60 && x >= area.left && y >= area.top && x + side <= area.right && y + side <= area.bottom, "{w}x{h} {scale}: {side} {x} {y}");
        }
    }
}
