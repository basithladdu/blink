//! A screenshot kept on top of every other window, to look at while working in another app.
//! Drag moves it, the wheel changes its size, the cross takes it away.

use super::*;

const WM_MOUSELEAVE: u32 = 0x02a3;
/// Never smaller than the cross needs, in physical pixels.
const SMALLEST: f32 = 64.;

pub(super) struct Pin {
    hwnd: HWND,
    picture: RgbaImage,
    zoom: f32,
    /// The screen's scale, for the cross.
    scale: f32,
    at: Point,
    size: (i32, i32),
    /// The pointer is over it, and over the cross.
    hot: (bool, bool),
    /// The cross was pressed, or where in the picture it is being dragged from.
    pressed: Option<Option<Point>>,
}

fn with<T>(hwnd: HWND, act: impl FnOnce(&mut Pin) -> T) -> Option<T> {
    APP.with(|app| app.borrow_mut().pins.iter_mut().find(|pin| pin.hwnd == hwnd).map(act))
}

fn pointer() -> Point {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) };
    Point(at.x, at.y)
}

/// Puts `picture` on top of everything, near the pointer and at its real size when it fits.
pub(super) fn open(picture: RgbaImage) {
    let Point(x, y) = pointer();
    let near = POINT { x, y };
    let Some(work) = monitor_work_area(near) else { return };
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    let (room_w, room_h) = ((work.right - work.left) as f32, (work.bottom - work.top) as f32);
    let zoom = (room_w * 0.6 / w).min(room_h * 0.6 / h).min(1.);
    // Each further one a little up and to the left, so none hides another.
    let step = 28 * APP.with(|app| app.borrow().pins.len() % 8) as i32;
    let edge = 24;
    let at = Point(work.right - (w * zoom) as i32 - edge - step, work.bottom - (h * zoom) as i32 - edge - step);
    let hwnd = unsafe {
        window(PIN, w!("Blink pinned picture"), WS_POPUP, WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, rect(0, 0, 1, 1))
    };
    if hwnd.is_null() {
        return notify_error("Could not pin the picture. Try again.");
    }
    let pin = Pin { hwnd, picture, zoom, scale: dip_at(near, 1000) as f32 / 1000., at, size: (0, 0), hot: (false, false), pressed: None };
    APP.with(|app| app.borrow_mut().pins.push(pin));
    draw(hwnd);
    unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
}

fn draw(hwnd: HWND) {
    let art = with(hwnd, |pin| {
        let side = |v: u32| ((v as f32 * pin.zoom).round().max(SMALLEST)) as u32;
        let (w, h) = (side(pin.picture.width()), side(pin.picture.height()));
        pin.size = (w as i32, h as i32);
        (pin.at, chrome::pin(pin.scale, &pin.picture, (w, h), pin.hot.0, pin.hot.1))
    });
    if let Some((Point(x, y), art)) = art {
        pixels::show_layered(hwnd, x, y, &art);
    }
}

fn close_pin(hwnd: HWND) {
    APP.with(|app| app.borrow_mut().pins.retain(|pin| pin.hwnd != hwnd));
    unsafe { DestroyWindow(hwnd) };
}

/// The new zoom and corner after the wheel turned, with the spot under the pointer held still.
fn zoomed(zoom: f32, at: Point, pointer: Point, turns: f32, limits: (f32, f32)) -> (f32, Point) {
    let new = (zoom * 1.1f32.powf(turns)).clamp(limits.0, limits.1);
    let k = new / zoom;
    let hold = |corner: i32, p: i32| p - ((p - corner) as f32 * k).round() as i32;
    (new, Point(hold(at.0, pointer.0), hold(at.1, pointer.1)))
}

pub(super) fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let on_cross = |pin: &Pin| {
        let Point(x, y) = mouse(lp);
        chrome::on_pin_close(pin.scale, pin.size, (x, y))
    };
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_SETCURSOR => unsafe {
            let cross = with(hwnd, |pin| pin.hot.1).unwrap_or(false);
            SetCursor(LoadCursorW(null_mut(), if cross { IDC_HAND } else { IDC_SIZEALL }));
            return 1;
        },
        WM_LBUTTONDOWN => {
            with(hwnd, |pin| pin.pressed = Some((!on_cross(pin)).then(|| mouse(lp))));
            // The one you touch comes in front of the other pinned pictures.
            unsafe { SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
            unsafe { SetCapture(hwnd) };
        }
        WM_MOUSEMOVE => {
            let Point(x, y) = pointer();
            let moved = with(hwnd, |pin| {
                let from = pin.pressed.flatten()?;
                pin.at = Point(x - from.0, y - from.1);
                Some(pin.at)
            });
            if let Some(Some(at)) = moved {
                unsafe { SetWindowPos(hwnd, null_mut(), at.0, at.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
                return 0;
            }
            let changed = with(hwnd, |pin| {
                let now = (true, on_cross(pin));
                std::mem::replace(&mut pin.hot, now) != now
            });
            unsafe {
                let mut leave = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut leave);
            }
            if changed == Some(true) {
                draw(hwnd);
            }
        }
        WM_MOUSELEAVE => {
            with(hwnd, |pin| pin.hot = (false, false));
            draw(hwnd);
        }
        WM_LBUTTONUP => {
            let cross = with(hwnd, |pin| pin.pressed.take() == Some(None) && on_cross(pin));
            unsafe { ReleaseCapture() };
            if cross == Some(true) {
                close_pin(hwnd);
            }
        }
        WM_CAPTURECHANGED => {
            with(hwnd, |pin| pin.pressed = None);
        }
        WM_MOUSEWHEEL => {
            let turns = f32::from((wp >> 16) as i16) / 120.;
            let at = pointer();
            with(hwnd, |pin| {
                let (w, h) = (pin.picture.width() as f32, pin.picture.height() as f32);
                let least = (SMALLEST / w.min(h)).min(1.);
                // Up to four times, but never a picture too big to hold in memory.
                let most = (6000. / w.max(h)).clamp(least, 4.);
                (pin.zoom, pin.at) = zoomed(pin.zoom, pin.at, at, turns, (least.min(pin.zoom), most.max(pin.zoom)));
            });
            draw(hwnd);
        }
        WM_ERASEBKGND => return 1,
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}

#[test]
fn the_spot_under_the_pointer_stays_while_zooming() {
    let (zoom, at) = zoomed(1., Point(100, 100), Point(300, 200), 1., (0.1, 4.));
    assert!((zoom - 1.1).abs() < 0.001);
    assert!((at.0, at.1) == (80, 90));
    assert!(zoomed(1., Point(0, 0), Point(0, 0), 99., (0.1, 4.)).0 == 4.);
}
