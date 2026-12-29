//! Find a word on the screen: reads one screen and puts a frame around every place with the word,
//! for programs that have no search of their own. Nothing is kept.

use super::*;
use std::{sync::Mutex, time::{Duration, Instant}};

pub(super) const TIMER: usize = 72;
const SHOWN: Duration = Duration::from_secs(12);
/// More frames than this only hide the screen.
const MOST: usize = 80;

type Answer = Result<(Vec<RECT>, String), String>;
static DONE: Mutex<Option<Answer>> = Mutex::new(None);
thread_local! { static MARKS: RefCell<(Vec<HWND>, Option<Instant>)> = const { RefCell::new((Vec::new(), None)) }; }

/// Where the frame goes for a word at `area` in a picture of `screen`: a little outside it.
fn around([l, t, r, b]: [f32; 4], screen: RECT, gap: i32) -> RECT {
    RECT {
        left: (screen.left + l as i32 - gap).max(screen.left),
        top: (screen.top + t as i32 - gap).max(screen.top),
        right: (screen.left + r.ceil() as i32 + gap).min(screen.right),
        bottom: (screen.top + b.ceil() as i32 + gap).min(screen.bottom),
    }
}

pub(super) fn start(image: RgbaImage, screen: RECT, word: String) {
    let tray = APP.with(|app| app.borrow().tray) as usize;
    let scale = dip_at(POINT { x: screen.left, y: screen.top }, 1000) as f32 / 1000.;
    // Reading a big screen takes a moment.
    tell("Looking...");
    run_worker(move || {
        let found = crate::ocr::words(&image).map(|lines| {
            let places = crate::office::finds(&lines, &word);
            (places.into_iter().map(|place| around(place, screen, (6. * scale) as i32)).collect(), word)
        });
        *DONE.lock().unwrap() = Some(found);
        unsafe { PostMessageW(tray as HWND, FOUND, 0, 0) };
    });
}

pub(super) fn finished() {
    let Some(answer) = DONE.lock().unwrap().take() else { return };
    let (places, word) = match answer {
        Ok(found) => found,
        Err(message) => return notify_error(&message),
    };
    clear();
    let short: String = word.chars().take(40).collect();
    if places.is_empty() {
        return tell(&format!("Could not see \"{short}\" on this screen. Scroll, then look again."));
    }
    let marks: Vec<HWND> = places
        .iter()
        .take(MOST)
        .filter_map(|place| unsafe {
            let mark = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                w!("STATIC"), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null(),
            );
            if mark.is_null() {
                return None;
            }
            let line = (dip_at(POINT { x: place.left, y: place.top }, 4) as u32).max(4);
            let art = chrome::found_frame((place.right - place.left).max(1) as u32, (place.bottom - place.top).max(1) as u32, line);
            pixels::show_layered(mark, place.left, place.top, &art);
            ShowWindow(mark, SW_SHOWNOACTIVATE);
            Some(mark)
        })
        .collect();
    MARKS.set((marks, Some(Instant::now())));
    // The click on "Find it" does not count.
    pressed();
    unsafe { SetTimer(APP.with(|app| app.borrow().tray), TIMER, 50, None) };
    let places = if places.len() == 1 { "1 place".to_owned() } else { format!("{} places", places.len()) };
    tell(&format!("Found \"{short}\" in {places}. Click anywhere to clear the frames."));
}

/// Whether one of these was pressed since the last look, however short.
fn pressed() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_ESCAPE].map(|key| unsafe { GetAsyncKeyState(i32::from(key)) } != 0).contains(&true)
}

/// The frames go at a click, at Esc, or after a while: the screen may move on under them.
pub(super) fn tick() {
    let pressed = pressed();
    let old = MARKS.with(|marks| marks.borrow().1.is_none_or(|since| since.elapsed() > SHOWN));
    if pressed || old {
        clear();
    }
}

/// Takes the frames away. True when there were some.
pub(super) fn clear() -> bool {
    let (marks, _) = MARKS.take();
    if marks.is_empty() {
        return false;
    }
    unsafe {
        KillTimer(APP.with(|app| app.borrow().tray), TIMER);
        for mark in marks {
            DestroyWindow(mark);
        }
    }
    unsay();
    true
}

#[test]
fn frames_sit_on_the_second_screen_and_stay_on_it() {
    let screen = rect(1920, 0, 1000, 500);
    let r = around([100., 50., 180.4, 70.], screen, 6);
    assert_eq!((r.left, r.top, r.right, r.bottom), (2014, 44, 2107, 76));
    let r = around([0., 0., 1000., 500.], screen, 6);
    assert_eq!((r.left, r.top, r.right, r.bottom), (1920, 0, 2920, 500));
}
