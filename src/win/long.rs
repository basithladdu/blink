//! Long page: scrolls what is under the selection, a step at a time, and joins the pictures.
//! It never guesses: when two pictures cannot be matched it stops and gives what it has.

use super::*;
use std::sync::{Mutex, atomic::{AtomicBool, Ordering}};

/// Why the scrolling ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum End {
    Bottom,
    Stopped,
    TooLong,
    /// The next picture did not match: the page changed, or moved too far.
    Lost,
    /// Nothing moved at all.
    Still,
}

/// The joined picture (none if it could not be taken), whether it reached the clipboard, and why it ended.
pub(super) static DONE: Mutex<Option<(Option<RgbaImage>, bool, End)>> = Mutex::new(None);
pub(super) static BUSY: AtomicBool = AtomicBool::new(false);

/// The screen area `r` as top-down BGRA.
fn grab(r: RECT) -> Option<Vec<u8>> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let mut frame = pixels::CaptureFrame::new(w as u32, h as u32)?;
    let copied = unsafe {
        let screen = GetDC(null_mut());
        let copied = BitBlt(frame.dc, 0, 0, w, h, screen, r.left, r.top, SRCCOPY);
        ReleaseDC(null_mut(), screen);
        copied
    };
    (copied != 0).then(|| frame.pixels_mut().to_vec())
}

const BANDS: usize = 12;

/// A number for each row of each upright band. Bands are matched on their own, so a menu that
/// stays put beside the scrolling part does not hide the movement.
fn rows(pixels: &[u8], width: usize) -> Vec<[u64; BANDS]> {
    // The scroll bar moves the other way.
    let used = (width - (width / 10).min(28)).max(BANDS);
    pixels
        .chunks_exact(width * 4)
        .map(|row| {
            std::array::from_fn(|band| {
                let part = &row[used * band / BANDS * 4..(used * (band + 1) / BANDS).min(width) * 4];
                part.as_chunks::<4>().0.iter().fold(0xcbf2_9ce4_8422_2325, |hash: u64, &[b, g, r, _]| {
                    (hash ^ u64::from(u32::from_le_bytes([b, g, r, 0]))).wrapping_mul(0x0100_0000_01b3)
                })
            })
        })
        .collect()
}

#[derive(Debug, PartialEq)]
enum Step {
    Same,
    /// The content moved up by this many rows; this many rows at the bottom stayed put.
    Moved(usize, usize),
    Lost,
}

/// How far the content moved between two pictures of the same place. `expect` is the last
/// movement, used only to choose between equally good answers (a table of identical rows).
fn step(before: &[[u64; BANDS]], after: &[[u64; BANDS]], expect: usize) -> Step {
    let h = before.len();
    let equal = |y: &usize| before[*y] == after[*y];
    if (0..h).all(|y| equal(&y)) {
        return Step::Same;
    }
    let top = (0..h).take_while(equal).count();
    let bottom = (0..h).rev().take_while(equal).count();
    let moving: Vec<usize> = (0..BANDS).filter(|&b| (top..h - bottom).any(|y| before[y][b] != after[y][b])).collect();
    let end = h - bottom;
    // Something small may change (a pulsing dot, a cursor) on a page that has not scrolled.
    let ink = |&(y, b): &(usize, usize)| after[y][b] != after[y - 1][b];
    let marks: Vec<_> = (1..h).flat_map(|y| moving.iter().map(move |&b| (y, b))).filter(ink).collect();
    let unmoved = marks.iter().filter(|&&(y, b)| after[y][b] == before[y][b]).count() as f32 / marks.len().max(1) as f32;
    // Each band says how far it moved, and most bands win. A side menu may slide a little before it
    // sticks, and browsers round some lines up a pixel and others down, so a band need not match
    // everywhere; bands of pages that have nothing in common match nowhere.
    let mut votes: Vec<(usize, f32)> = Vec::new();
    for &b in &moving {
        let found: Vec<(f32, usize)> = (1..end.saturating_sub(top))
            .filter_map(|d| {
                let (mut seen, mut good) = (0u32, 0u32);
                for y in top + 1..end - d {
                    // Only rows with something in them say anything: blank ones match everywhere.
                    if after[y][b] != after[y - 1][b] {
                        seen += 1;
                        good += u32::from(after[y][b] == before[y + d][b]);
                    }
                }
                (seen >= 8).then(|| (good as f32 / seen as f32, d))
            })
            .collect();
        let best = found.iter().map(|f| f.0).fold(0., f32::max);
        if best >= 0.2
            && let Some(vote) = found.iter().filter(|f| f.0 >= best - 0.01).min_by_key(|f| f.1.abs_diff(expect))
        {
            votes.push((vote.1, vote.0));
        }
    }
    let backing = |d: usize| votes.iter().filter(|vote| vote.0.abs_diff(d) <= 2).count();
    let Some(&(winner, sure)) = votes.iter().max_by(|a, b| (backing(a.0), a.1).partial_cmp(&(backing(b.0), b.1)).unwrap()) else {
        return if unmoved >= 0.8 { Step::Same } else { Step::Lost };
    };
    if unmoved >= 0.8 && unmoved >= sure {
        return Step::Same;
    }
    let against = votes.len() - backing(winner);
    if backing(winner) >= 3 && backing(winner) > against { Step::Moved(winner, bottom) } else { Step::Lost }
}

/// Adds the new rows of `next`. A bar stuck to the bottom moves down with the end.
fn join(all: &mut Vec<u8>, next: &[u8], stride: usize, moved: usize, bottom: usize) {
    all.truncate(all.len() - bottom * stride);
    all.extend_from_slice(&next[next.len() - (bottom + moved) * stride..]);
}

fn wheel(at: POINT, notches: i32) {
    unsafe {
        SetCursorPos(at.x, at.y);
        let turn = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: (-120 * notches) as u32, dwFlags: MOUSEEVENTF_WHEEL, time: 0, dwExtraInfo: 0 },
            },
        };
        SendInput(1, &turn, size_of::<INPUT>() as i32);
    }
}

/// The picture once it has stopped moving, or as it is after a second.
fn settled(r: RECT) -> Option<Vec<u8>> {
    let mut last = grab(r)?;
    for _ in 0..12 {
        std::thread::sleep(std::time::Duration::from_millis(80));
        let now = grab(r)?;
        if now == last {
            break;
        }
        last = now;
    }
    Some(last)
}

fn scroll(r: RECT, rest: POINT, stop: impl Fn() -> bool) -> (Option<Vec<u8>>, End) {
    let (width, height) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
    let stride = width * 4;
    // Enough for a very long page, small enough for a laptop with little memory.
    let limit = (160 << 20).min(30_000 * stride);
    let middle = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
    let Some(mut all) = settled(r) else { return (None, End::Lost) };
    let mut last_rows = rows(&all, width);
    let mut expect = 0;
    let mut notches = if height > 700 { 3 } else if height > 350 { 2 } else { 1 };
    let mut still = 0;
    loop {
        if stop() {
            return (Some(all), End::Stopped);
        }
        if all.len() >= limit {
            return (Some(all), End::TooLong);
        }
        wheel(middle, notches);
        std::thread::sleep(std::time::Duration::from_millis(60));
        // Off the page, so nothing on it lights up under the pointer.
        unsafe { SetCursorPos(rest.x, rest.y) };
        std::thread::sleep(std::time::Duration::from_millis(60));
        let Some(mut next) = settled(r) else { return (Some(all), End::Lost) };
        let mut next_rows = rows(&next, width);
        let mut change = step(&last_rows, &next_rows, expect);
        // A page still loading or fading something in: look again before giving up.
        for _ in 0..3 {
            if change != Step::Lost {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(350));
            let Some(again) = settled(r) else { break };
            next_rows = rows(&again, width);
            next = again;
            change = step(&last_rows, &next_rows, expect);
        }
        match change {
            Step::Same => {
                // Some pages load more at the end: give them one more moment.
                still += 1;
                if still == 3 {
                    return (Some(all), if expect == 0 { End::Still } else { End::Bottom });
                }
                std::thread::sleep(std::time::Duration::from_millis(400));
                continue;
            }
            Step::Moved(moved, bottom) => {
                join(&mut all, &next, stride, moved, bottom);
                expect = moved;
                still = 0;
                if moved * 2 > height && notches > 1 {
                    notches -= 1;
                }
            }
            Step::Lost => return (Some(all), End::Lost),
        }
        last_rows = next_rows;
    }
}

/// Starts on `r` (screen pixels) once the capture screen is gone; `LONG_DONE` reports back.
pub(super) fn start(r: RECT) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let tray = APP.with(|app| app.borrow().tray) as usize;
    std::thread::spawn(move || {
        unsafe {
            let notice = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                w!("STATIC"), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null(),
            );
            let corner = POINT { x: r.left, y: r.top };
            let screen = monitor_info(corner).map_or(r, |info| info.rcMonitor);
            // Shown only where Windows can leave it out of the pictures.
            const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
            if !notice.is_null() && SetWindowDisplayAffinity(notice, WDA_EXCLUDEFROMCAPTURE) != 0 {
                let art = chrome::long_busy(dip_at(corner, 1000) as f32 / 1000.);
                pixels::show_layered(notice, (screen.left + screen.right - art.width as i32) / 2, screen.top + 24, &art);
                ShowWindow(notice, SW_SHOWNOACTIVATE);
            }
            // Esc is ours while this runs, so it does not also close something in the page.
            RegisterHotKey(null_mut(), 1, 0, VK_ESCAPE as u32);
            let stop = || {
                let mut msg = MSG::default();
                let mut pressed = false;
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    pressed |= msg.message == WM_HOTKEY;
                    DispatchMessageW(&msg);
                }
                pressed
            };
            let mut start = POINT::default();
            GetCursorPos(&mut start);
            let rest = POINT {
                x: if r.right < screen.right { r.right } else { screen.right - 1 },
                y: if r.bottom < screen.bottom { r.bottom } else { screen.bottom - 1 },
            };
            std::thread::sleep(std::time::Duration::from_millis(120));
            let (joined, end) = scroll(r, rest, stop);
            SetCursorPos(start.x, start.y);
            UnregisterHotKey(null_mut(), 1);
            let image = joined.and_then(|mut pixels| {
                for p in pixels.as_chunks_mut::<4>().0 {
                    *p = [p[2], p[1], p[0], 255];
                }
                let width = (r.right - r.left) as u32;
                let height = pixels.len() as u32 / 4 / width;
                RgbaImage::from_raw(width, height, pixels)
            });
            let copied = !notice.is_null() && end != End::Still && image.as_ref().is_some_and(|image| pixels::copy(notice, image));
            if !notice.is_null() {
                DestroyWindow(notice);
            }
            *DONE.lock().unwrap() = Some((image, copied, end));
            BUSY.store(false, Ordering::Release);
            PostMessageW(tray as HWND, LONG_DONE, 0, 0);
        }
    });
}

/// On the tray: shows what came of it.
pub(super) fn finished() {
    let Some((image, copied, end)) = DONE.lock().unwrap().take() else { return };
    let Some(image) = image else { return notify_error("Could not take the long page.") };
    match end {
        End::Still => return notify_error("Nothing scrolled there. Pick Long page, then click the part that scrolls."),
        End::Lost => notify_error("The page changed while scrolling, so the picture stops there."),
        End::TooLong => notify_error("This page is very long, so the picture stops there."),
        End::Bottom | End::Stopped => {}
    }
    if !copied {
        notify_error("Could not copy the long page. It is in the gallery.");
    }
    crate::sound::play(crate::sound::Cue::Done);
    after_shot(vec![image], Vec::new(), copied, unsafe { GetForegroundWindow() });
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 240;

    /// A page of `n` rows: lines of text with blank rows between, all different.
    fn page(n: usize) -> Vec<u8> {
        (0..n)
            .flat_map(|y| {
                (0..W).flat_map(move |x| {
                    let ink = y % 14 < 9 && (x * 7 + (y / 14) * 13 + (y % 14) * 31) % 5 == 0;
                    let v = if ink { (y * 37 % 200) as u8 } else { 255 };
                    [v, v, v, 255]
                })
            })
            .collect()
    }

    fn view(page: &[u8], from: usize, h: usize, header: usize, footer: usize) -> Vec<u8> {
        let mut out = page[from * W * 4..(from + h) * W * 4].to_vec();
        out[..header * W * 4].fill(20);
        let end = out.len();
        out[end - footer * W * 4..].fill(60);
        out
    }

    #[test]
    fn joins_a_scrolled_page_with_bars_stuck_to_both_ends() {
        let page = page(900);
        let (h, header, footer) = (300, 24, 18);
        let mut all = view(&page, 0, h, header, footer);
        let mut last = rows(&all, W);
        let mut expect = 0;
        for from in [90, 180, 291, 420, 555, 600] {
            let next = view(&page, from, h, header, footer);
            let now = rows(&next, W);
            let Step::Moved(moved, bottom) = step(&last, &now, expect) else { panic!("lost at {from}") };
            join(&mut all, &next, W * 4, moved, bottom);
            (last, expect) = (now, moved);
        }
        let mut whole = page.clone();
        whole[..header * W * 4].fill(20);
        whole[(900 - footer) * W * 4..].fill(60);
        assert_eq!(all.len(), whole.len());
        assert!(all == whole);
    }

    #[test]
    fn a_menu_that_stays_put_does_not_hide_the_movement() {
        let page = page(700);
        let side = |mut v: Vec<u8>| {
            for (y, row) in v.chunks_exact_mut(W * 4).enumerate() {
                row[..60 * 4].fill((y * 11 % 251) as u8);
            }
            v
        };
        let a = rows(&side(view(&page, 0, 300, 0, 0)), W);
        let b = rows(&side(view(&page, 130, 300, 0, 0)), W);
        assert_eq!(step(&a, &b, 0), Step::Moved(130, 0));
        assert_eq!(step(&a, &a, 0), Step::Same);
    }

    #[test]
    fn lines_rounded_to_the_next_pixel_still_match() {
        let page = page(900);
        let a = view(&page, 0, 300, 0, 0);
        let mut b = view(&page, 130, 300, 0, 0);
        // Four lines in ten sit a pixel lower than the rest.
        for line in (0..20).filter(|line| line % 5 < 2) {
            let (from, to) = (line * 14 * W * 4, (line + 1) * 14 * W * 4);
            b[from..to].rotate_right(W * 4);
        }
        assert_eq!(step(&rows(&a, W), &rows(&b, W), 0), Step::Moved(130, 0));
    }

    /// `BLINK_FRAMES` holds pairs of pictures, `a.png|b.png;...`, taken before and after a scroll.
    #[test]
    fn says_how_far_real_pages_moved() {
        for pair in std::env::var("BLINK_FRAMES").unwrap_or_default().split(';').filter(|pair| !pair.is_empty()) {
            let (a, b) = pair.split_once('|').unwrap();
            let read = |path: &str| {
                let image = image::open(path).unwrap().crop_imm(134, 112, 1108, 755).into_rgba8();
                rows(&image, 1108)
            };
            println!("{b}: {:?}", step(&read(a), &read(b), 0));
        }
    }

    #[test]
    fn a_pulsing_dot_on_a_still_page_is_not_a_change() {
        let page = page(400);
        let a = view(&page, 0, 300, 0, 0);
        let mut b = a.clone();
        for y in 100..112 {
            b[(y * W + 100) * 4..(y * W + 112) * 4].fill((y * 9) as u8);
        }
        assert_eq!(step(&rows(&a, W), &rows(&b, W), 0), Step::Same);
    }

    #[test]
    fn pictures_that_do_not_match_are_never_joined() {
        let page = page(1000);
        let a = rows(&view(&page, 0, 300, 0, 0), W);
        assert_eq!(step(&a, &rows(&view(&page, 600, 300, 0, 0), W), 90), Step::Lost);
    }
}
