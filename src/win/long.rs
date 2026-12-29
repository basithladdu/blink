//! Long page: scrolls what is under the selection, a step at a time, and joins the pictures.
//! It never guesses: when two pictures cannot be matched it stops and gives what it has. The
//! dots are taken as they are on the screen and kept in a PNG, which loses nothing. A page too
//! long for the memory goes straight to a file, so its length does not matter.
//!
//! Waiting for late pictures, and giving a huge page as a file, were learned from OpenCapture
//! (AGPL-3.0) and mrcoles' Full Page Screen Capture (MIT); none of their code is here.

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
    /// The same, when it should have gone sideways.
    StillSide,
    /// The file could not be written.
    Disk,
}

/// The joined picture (none if it could not be taken), whether it reached the clipboard, and why it ended.
pub(super) static DONE: Mutex<Option<(Option<Joined>, bool, End)>> = Mutex::new(None);

pub(super) enum Joined {
    Picture(RgbaImage),
    /// Too long to hold: the file, its first screen, and its size.
    File(PathBuf, RgbaImage, (u32, u32)),
}
pub(super) static BUSY: AtomicBool = AtomicBool::new(false);

/// Which way to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Way {
    Down,
    /// From the first line of the page to the last.
    Whole,
    /// To the right, for a wide sheet. Every picture is laid on its side first, so all that
    /// joins a page from top to bottom works for this too.
    Side,
}

/// Swaps rows and columns of a picture `width` wide.
fn on_side(pixels: &[u8], width: usize) -> Vec<u8> {
    let from = pixels.as_chunks::<4>().0;
    let height = from.len() / width;
    let mut out = vec![[0u8; 4]; from.len()];
    // In small squares: a column at a time would miss the cache at every dot.
    for (top, left) in (0..height).step_by(32).flat_map(|top| (0..width).step_by(32).map(move |left| (top, left))) {
        for y in top..(top + 32).min(height) {
            for x in left..(left + 32).min(width) {
                out[x * height + y] = from[y * width + x];
            }
        }
    }
    out.into_flattened()
}

/// Whether the `moved` new rows show only empty cells. A spreadsheet goes on for ever, so this
/// is where it ends. The picture is on its side: a column of it is a line of the screen.
fn empty_cells(next: &[u8], width: usize, moved: usize, bottom: usize, scale: f32) -> bool {
    let height = next.len() / (width * 4);
    // The column letters at the top, and the sheet's tabs or a scroll bar at the bottom.
    let (from, to) = ((44. * scale) as usize, width.saturating_sub((44. * scale) as usize));
    let mut looks: Vec<u64> = Vec::new();
    for x in from..to {
        let look = (height - bottom - moved..height - bottom).fold(0xcbf2_9ce4_8422_2325, |hash: u64, y| {
            let at = (y * width + x) * 4;
            (hash ^ u64::from(u32::from_le_bytes([next[at], next[at + 1], next[at + 2], 0]))).wrapping_mul(0x0100_0000_01b3)
        });
        if !looks.contains(&look) {
            looks.push(look);
            // A cell, the line under it, and the same in the other shade.
            if looks.len() > 4 {
                return false;
            }
        }
    }
    from < to
}

/// The screen area `r` as top-down BGRA, laid on its side when going sideways.
fn grab(r: RECT, way: Way) -> Option<Vec<u8>> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let mut frame = pixels::CaptureFrame::new(w as u32, h as u32)?;
    let copied = unsafe {
        let screen = GetDC(null_mut());
        let copied = BitBlt(frame.dc, 0, 0, w, h, screen, r.left, r.top, SRCCOPY);
        ReleaseDC(null_mut(), screen);
        copied
    };
    (copied != 0).then(|| if way == Way::Side { on_side(frame.pixels_mut(), w as usize) } else { frame.pixels_mut().to_vec() })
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

/// How far the content moved between two pictures of the same place. `expect` is how far the
/// wheel should have moved it, used only to choose between answers that are about as good.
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
    //
    // Pages repeat themselves (a table, a feed), so a band alone can fit in several places. All
    // bands together decide between those, and then how far the wheel should have moved it.
    let most = end.saturating_sub(top);
    let mut total = vec![(0u32, 0u32); most];
    let mut found: Vec<Vec<(f32, usize)>> = Vec::new();
    for &b in &moving {
        let mut fits = Vec::new();
        for d in 1..most {
            let (mut seen, mut good) = (0u32, 0u32);
            for y in top + 1..end - d {
                // Only rows with something in them say anything: blank ones match everywhere.
                if after[y][b] != after[y - 1][b] {
                    seen += 1;
                    good += u32::from(after[y][b] == before[y + d][b]);
                }
            }
            total[d].0 += seen;
            total[d].1 += good;
            if seen >= 8 {
                fits.push((good as f32 / seen as f32, d));
            }
        }
        found.push(fits);
    }
    let likely = |d: usize| {
        let near = if expect > 0 && d.abs_diff(expect) <= 3 { 0.05 } else { 0. };
        total[d].1 as f32 / total[d].0.max(1) as f32 + near
    };
    // The wheel cannot have moved it further than this.
    let reach = if expect > 0 { (expect * 21 / 20 + 3).min(most.saturating_sub(1)) } else { 0 };
    let best = (1..=reach).filter(|&d| total[d].0 >= 12).max_by(|&a, &b| {
        likely(a).total_cmp(&likely(b)).then(b.abs_diff(expect).cmp(&a.abs_diff(expect)))
    });
    let fits = |d: usize| total[d].1 as f32 / total[d].0.max(1) as f32;
    // Unless the last picture was taken in the middle of a movement: then this one went further.
    let best = best.map(|d| {
        (reach + 1..(expect * 2 + 1).min(most))
            .filter(|&far| total[far].0 >= 12 && total[far].0 * 2 >= total[d].0 && (fits(far) >= 0.9 && fits(far) > fits(d) + 0.1 || fits(far) > 0.995 && fits(d) < 0.98))
            .max_by(|&a, &b| fits(a).total_cmp(&fits(b)))
            .unwrap_or(d)
    });
    if unmoved < 0.8
        && let Some(d) = best
        && {
            // Pictures that came in late do not match. Where the wheel says it should be, half is
            // enough if nowhere else comes near.
            let alone = || (1..=reach).filter(|other| other.abs_diff(d) > 3 && total[*other].0 >= 12).all(|other| fits(other) + 0.1 < fits(d));
            fits(d) >= 0.75 || d.abs_diff(expect) <= 3 && fits(d) >= 0.45 && alone()
        }
    {
        return Step::Moved(d, bottom);
    }
    let mut votes: Vec<(usize, f32)> = Vec::new();
    for fits in &found {
        let best = fits.iter().map(|f| f.0).fold(0., f32::max);
        if best >= 0.2
            && let Some(vote) = fits.iter().filter(|f| f.0 >= best - 0.02).max_by(|a, b| {
                likely(a.1).total_cmp(&likely(b.1)).then(b.1.abs_diff(expect).cmp(&a.1.abs_diff(expect)))
            })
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
    // Where the whole picture fits better somewhere else, a few strips prove nothing.
    let doubtful = best.is_some_and(|d| likely(d) > likely(winner) + 0.05);
    if backing(winner) >= 3 && backing(winner) > against && !doubtful { Step::Moved(winner, bottom) } else { Step::Lost }
}

/// Whether the page has not moved, though some of it may look different now.
fn in_place(before: &[[u64; BANDS]], after: &[[u64; BANDS]]) -> bool {
    let marks = |y: usize, b: usize| before[y][b] != before[y - 1][b];
    let (mut seen, mut good) = (0u32, 0u32);
    for (y, b) in (1..before.len()).flat_map(|y| (0..BANDS).map(move |b| (y, b))).filter(|&(y, b)| marks(y, b)) {
        seen += 1;
        good += u32::from(before[y][b] == after[y][b]);
    }
    good * 2 >= seen
}

/// Adds the new rows of `next`. A bar stuck to the bottom moves down with the end.
fn join(all: &mut Vec<u8>, next: &[u8], stride: usize, moved: usize, bottom: usize) {
    all.truncate(all.len() - bottom * stride);
    all.extend_from_slice(&next[next.len() - (bottom + moved) * stride..]);
}

/// How many columns at the left and the right stay put while the page moves: a menu beside it.
/// They were in the picture before, so leaving them out of the next rows loses nothing.
fn sides(before: &[u8], after: &[u8], width: usize, top: usize, bottom: usize, moved: usize) -> (usize, usize) {
    let height = after.len() / (width * 4);
    let (end, at) = (height - bottom, |pixels: &[u8], x: usize, y: usize| pixels[(y * width + x) * 4..][..3].try_into().unwrap_or([0u8; 3]));
    let count = end.saturating_sub(top + moved);
    if count < 40 {
        return (0, 0);
    }
    // Some(true) stays put, Some(false) is one colour all the way, None moves with the page.
    let kind = |x: usize| {
        let (mut put, mut with, mut plain) = (0, 0, true);
        for y in top..end - moved {
            let now = at(after, x, y);
            put += usize::from(now == at(before, x, y));
            with += usize::from(now == at(before, x, y + moved));
            plain &= now == at(after, x, top);
        }
        // A menu often marks the part being read, so a few rows may differ.
        if plain { Some(false) } else if put * 100 >= count * 95 && with < put { Some(true) } else { None }
    };
    let run = |columns: &mut dyn Iterator<Item = usize>| {
        let mut far = 0;
        for (i, x) in columns.enumerate().take(width * 2 / 5) {
            match kind(x) {
                Some(true) => far = i + 1,
                Some(false) => {}
                None => break,
            }
        }
        if far >= 24 { far } else { 0 }
    };
    (run(&mut (0..width)), run(&mut (0..width).rev()))
}

/// The width of the browser's scroll bar at the right, or none if there is none to be sure of.
fn scroll_bar(pixels: &[u8], width: usize, scale: f32) -> usize {
    let height = pixels.len() / (width * 4);
    let usual = |x: usize| {
        let mut seen: Vec<[u8; 3]> = (0..height).step_by(3).map(|y| pixels[(y * width + x) * 4..][..3].try_into().unwrap()).collect();
        seen.sort_unstable();
        let run = seen.chunk_by(|a, b| a == b).max_by_key(|run| run.len());
        run.map(|run| run[0])
    };
    let track = usual(width - 2);
    let most = (22. * scale) as usize;
    // The thumb is most of the bar on a short page, so its colour may be the usual one there.
    let wide = (2..most.min(width)).take_while(|&i| usual(width - i) == track).count() + 1;
    if wide as f32 >= 13. * scale && wide as f32 <= 19. * scale { wide } else { 0 }
}

/// Everything joined so far. Past `HELD` the finished rows go to a file and only the end is kept.
struct Roll {
    rows: Vec<u8>,
    width: usize,
    view: usize,
    first: RgbaImage,
    /// The columns at the left and right that hold a menu already shown.
    beside: (usize, usize),
    file: Option<(crate::sheet::Sheet, PathBuf)>,
}

/// Small enough for a laptop with little memory, and to paste as a picture.
const HELD: usize = 160 << 20;
const HELD_ROWS: usize = 30_000;
/// A page that never ends has to end somewhere: about 400 screens.
const MOST_ROWS: usize = 400_000;

impl Roll {
    fn new(first: Vec<u8>, width: usize) -> Self {
        Self { view: first.len() / (width * 4), first: picture(first.clone(), width), rows: first, width, beside: (0, 0), file: None }
    }

    fn height(&self) -> usize {
        self.rows.len() / (self.width * 4) + self.file.as_ref().map_or(0, |file| file.0.height as usize)
    }

    fn add(&mut self, next: &[u8], moved: usize, bottom: usize, (left, right): (usize, usize)) -> std::io::Result<()> {
        let stride = self.width * 4;
        self.beside = (left, right);
        let mut next = next.to_vec();
        // A menu beside the page is shown once, where it was first; below it only its colour goes on.
        // The window's rounded corners are left out of that.
        let corner = (self.view / 50).clamp(1, 16);
        let (last, fresh) = (self.view - bottom - 1 - corner, self.view - bottom - moved);
        for y in (fresh..self.view - bottom).filter(|&y| y != last) {
            for x in (0..left).chain(self.width - right..self.width) {
                next.copy_within((last * self.width + x) * 4..(last * self.width + x + 1) * 4, (y * self.width + x) * 4);
            }
        }
        join(&mut self.rows, &next, stride, moved, bottom);
        // Pictures on the page often appear a moment late: take the lower part again as it is now.
        let from = self.view * 12 / 100 * stride;
        if let Some(at) = self.rows.len().checked_sub(next.len() - from) {
            for (old, new) in self.rows[at..].chunks_exact_mut(stride).zip(next[from..].chunks_exact(stride)) {
                old[left * 4..stride - right * 4].copy_from_slice(&new[left * 4..stride - right * 4]);
            }
            // The corner of the screen before this one.
            let old = self.rows.len() / stride - bottom - moved;
            for y in old - corner..old {
                for x in (0..left.min(corner)).chain(self.width - right.min(corner)..self.width) {
                    let from = (last * self.width + x) * 4;
                    self.rows[(y * self.width + x) * 4..][..4].copy_from_slice(&next[from..from + 4]);
                }
            }
        }
        let most = if self.file.is_some() { 6 * self.view * stride } else { HELD.min(HELD_ROWS * stride) };
        if self.rows.len() > most { self.spill(2 * self.view * stride) } else { Ok(()) }
    }

    /// Takes the last screen again: its pictures have come in since.
    fn again(&mut self, now: &[u8]) {
        let from = self.view * 12 / 100 * self.width * 4;
        if let Some(at) = self.rows.len().checked_sub(now.len() - from) {
            let (stride, (left, right)) = (self.width * 4, self.beside);
            for (old, new) in self.rows[at..].chunks_exact_mut(stride).zip(now[from..].chunks_exact(stride)) {
                old[left * 4..stride - right * 4].copy_from_slice(&new[left * 4..stride - right * 4]);
            }
        }
    }

    /// Takes the last `rows` off again.
    fn cut(&mut self, rows: usize) {
        self.rows.truncate(self.rows.len().saturating_sub(rows * self.width * 4).max(self.width * 4));
    }

    /// Writes all but the last `leave` bytes to the file.
    fn spill(&mut self, leave: usize) -> std::io::Result<()> {
        if self.file.is_none() {
            let saved = settings::load();
            let folder = if saved.keep { settings::gallery_folder() } else { crate::store::temp() };
            std::fs::create_dir_all(&folder)?;
            // Not a picture yet, so the gallery does not show half of one.
            let path = crate::protocol::free_path_with_ext(&folder, &format!("{} whole page", stem(&saved)), "part");
            self.file = Some((crate::sheet::Sheet::new(&path, self.width as u32)?, path));
        }
        let ready = self.rows.len().saturating_sub(leave);
        self.file.as_mut().unwrap().0.add(&self.rows[..ready])?;
        self.rows.drain(..ready);
        self.rows.shrink_to(leave * 4);
        Ok(())
    }

    fn finish(mut self, way: Way) -> std::io::Result<Joined> {
        if way == Way::Side {
            let height = self.rows.len() / (self.width * 4);
            return Ok(Joined::Picture(picture(on_side(&self.rows, self.width), height)));
        }
        if self.file.is_none() {
            return Ok(Joined::Picture(picture(self.rows, self.width)));
        }
        self.spill(0)?;
        let (sheet, part) = self.file.unwrap();
        let size = (self.width as u32, sheet.height);
        sheet.finish()?;
        let path = crate::protocol::free_path_with_ext(part.parent().unwrap(), &part.file_stem().unwrap().to_string_lossy(), "png");
        std::fs::rename(&part, &path)?;
        Ok(Joined::File(path, self.first, size))
    }
}

/// BGRA rows as a picture.
fn picture(mut pixels: Vec<u8>, width: usize) -> RgbaImage {
    for p in pixels.as_chunks_mut::<4>().0 {
        *p = [p[2], p[1], p[0], 255];
    }
    let height = pixels.len() / 4 / width;
    RgbaImage::from_raw(width as u32, height as u32, pixels).unwrap_or_default()
}

fn class_is(hwnd: HWND, name: &str) -> bool {
    let mut class = [0u16; 64];
    let length = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), 64) }.max(0) as usize;
    String::from_utf16_lossy(&class[..length]) == name
}

/// Chrome, Edge, Brave and the like, or Firefox.
pub(super) fn is_browser(hwnd: HWND) -> bool {
    class_is(hwnd, "Chrome_WidgetWin_1") || class_is(hwnd, "MozillaWindowClass")
}

/// Where the web page is inside its browser, on the screen.
pub(super) fn page_area(browser: HWND) -> Option<RECT> {
    unsafe extern "system" fn look(hwnd: HWND, best: LPARAM) -> windows_sys::core::BOOL {
        let best = unsafe { &mut *(best as *mut RECT) };
        let mut r = RECT::default();
        let area = |r: &RECT| i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
        if unsafe { IsWindowVisible(hwnd) != 0 && GetWindowRect(hwnd, &mut r) != 0 }
            && class_is(hwnd, "Chrome_RenderWidgetHostHWND")
            && area(&r) > area(best)
        {
            *best = r;
        }
        1
    }
    let mut r = RECT::default();
    unsafe {
        EnumChildWindows(browser, Some(look), &raw mut r as LPARAM);
        if r.right <= r.left {
            // Firefox draws everything in one window: its bars stay put, so they show once on top.
            GetClientRect(browser, &mut r);
            let mut corner = POINT::default();
            ClientToScreen(browser, &mut corner);
            r = RECT { left: corner.x, top: corner.y, right: corner.x + r.right, bottom: corner.y + r.bottom };
        }
    }
    let info = monitor_info(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 })?;
    // The taskbar can lie over a window that reaches below it; a full screen page has no taskbar.
    let screen = if r.bottom >= info.rcMonitor.bottom && r.top <= info.rcMonitor.top { info.rcMonitor } else { info.rcWork };
    let r = RECT { left: r.left.max(screen.left), top: r.top.max(screen.top), right: r.right.min(screen.right), bottom: r.bottom.min(screen.bottom) };
    (r.right - r.left >= 120 && r.bottom - r.top >= 120).then_some(r)
}

/// Back to the first line, wherever the person was reading.
fn to_top(r: RECT, middle: POINT, stop: &impl Fn() -> bool) {
    let width = (r.right - r.left) as usize;
    let Some(mut last) = settled(r, Way::Whole).map(|now| rows(&now, width)) else { return };
    let mut still = 0;
    for _ in 0..600 {
        for _ in 0..8 {
            wheel(middle, -8, Way::Whole);
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        let Some(now) = settled(r, Way::Whole).map(|now| rows(&now, width)) else { return };
        still = if step(&last, &now, 0) == Step::Same { still + 1 } else { 0 };
        if still == 2 || stop() {
            return;
        }
        last = now;
    }
}

/// Turns the wheel: down or to the right, and back when `notches` is negative.
fn wheel(at: POINT, notches: i32, way: Way) {
    let (turn, kind) = if way == Way::Side { (120 * notches, MOUSEEVENTF_HWHEEL) } else { (-120 * notches, MOUSEEVENTF_WHEEL) };
    unsafe {
        SetCursorPos(at.x, at.y);
        let turn = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: turn as u32, dwFlags: kind, time: 0, dwExtraInfo: 0 },
            },
        };
        SendInput(1, &turn, size_of::<INPUT>() as i32);
    }
}

/// The picture once it has stopped moving, or as it is after a second.
fn settled(r: RECT, way: Way) -> Option<Vec<u8>> {
    let mut last = grab(r, way)?;
    let mut same = 0;
    for _ in 0..24 {
        std::thread::sleep(std::time::Duration::from_millis(45));
        let now = grab(r, way)?;
        // Twice: a smooth scroll can hold still for a moment before it goes on.
        same = if now == last { same + 1 } else { 0 };
        if same == 2 {
            break;
        }
        last = now;
    }
    Some(last)
}

fn scroll(mut r: RECT, rest: POINT, way: Way, stop: impl Fn() -> bool) -> (Option<Roll>, End) {
    let middle = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
    let scale = dip_at(middle, 1000) as f32 / 1000.;
    if way == Way::Whole {
        to_top(r, middle, &stop);
        unsafe { SetCursorPos(rest.x, rest.y) };
        std::thread::sleep(std::time::Duration::from_millis(300));
        if let Some(now) = grab(r, way) {
            let width = (r.right - r.left) as usize;
            r.right -= scroll_bar(&now, width, scale) as i32;
            // Edge draws a thin line around the page.
            let line = |x: usize| now.chunks_exact(width * 4).filter(|row| row[x * 4..][..3] == now[(now.len() / width / 8 * width + x) * 4..][..3]).count() * 100 > now.len() / width / 4 * 90;
            let half = now.len() / width / 8 * width * 4;
            if line(0) && line(1) && now[half..][..3] != now[half + 4..][..3] && now[half + 4..][..3] != now[half + 8..][..3] {
                r.left += 2;
            }
        }
    }
    let (width, height) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
    let side = way == Way::Side;
    // On its side from here on.
    let (width, height) = if side { (height, width) } else { (width, height) };
    // A sheet on its side cannot go to a file row by row, so it has to fit in the memory.
    let most = if side { (HELD / (width * 4)).min(HELD_ROWS).saturating_sub(2 * height).max(height) } else { MOST_ROWS };
    let mut empty = 0;
    let Some(first) = settled(r, way) else { return (None, End::Lost) };
    let mut last_rows = rows(&first, width);
    let mut last = first.clone();
    let mut all = Roll::new(first, width);
    let mut lost = 0;
    // One click first, to learn how far a click goes here. Browsers go 100 for the usual 3 lines.
    let mut lines = 3u32;
    unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, &raw mut lines as *mut _, 0) };
    let mut click = (100. * scale * lines.clamp(1, 30) as f32 / 3.) as usize;
    let mut started = false;
    let mut notches = 1;
    let mut usual = (0, 0);
    let mut still = 0;
    loop {
        if stop() {
            return (Some(all), End::Stopped);
        }
        // A spreadsheet goes by whole columns, each as wide as it likes: only the most is known.
        let expect = if side { height * 85 / 100 } else if usual.0 == notches { usual.1 } else { click * notches as usize };
        if all.height() >= most {
            return (Some(all), End::TooLong);
        }
        // One click of the wheel after another, as a hand does it: the page gets time to load.
        for turn in 0..notches {
            wheel(middle, 1, way);
            std::thread::sleep(std::time::Duration::from_millis(30 + (all.height() as u64 / 7 + turn as u64 * 13) % 30));
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
        // Off the page, so nothing on it lights up under the pointer.
        unsafe { SetCursorPos(rest.x, rest.y) };
        std::thread::sleep(std::time::Duration::from_millis(60));
        crate::trace("long-turned");
        let Some(mut next) = settled(r, way) else { return (Some(all), End::Lost) };
        crate::trace("long-settled");
        let mut next_rows = rows(&next, width);
        let mut change = step(&last_rows, &next_rows, expect);
        // A page still loading or fading something in: look again before giving up.
        for _ in 0..3 {
            if change != Step::Lost {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(350));
            let Some(again) = settled(r, way) else { break };
            next_rows = rows(&again, width);
            next = again;
            change = step(&last_rows, &next_rows, expect);
        }
        crate::trace(match change { Step::Same => "long-same", Step::Moved(..) => "long-moved", Step::Lost => "long-lost" });
        match change {
            Step::Same => {
                // Some pages load more at the end: give them one more moment.
                still += 1;
                if still == 5 {
                    return (Some(all), if started { End::Bottom } else if side { End::StillSide } else { End::Still });
                }
                std::thread::sleep(std::time::Duration::from_millis(400));
                continue;
            }
            Step::Moved(moved, bottom) => {
                let top = last_rows.iter().zip(&next_rows).take_while(|(a, b)| a == b).count();
                let beside = sides(&last, &next, width, top, bottom, moved);
                if let Err(error) = all.add(&next, moved, bottom, beside) {
                    eprintln!("{error}");
                    return (Some(all), End::Disk);
                }
                empty = if side && empty_cells(&next, width, moved, bottom, scale) { empty + moved } else { 0 };
                if empty * 10 > height * 6 {
                    all.cut(empty + bottom - (24. * scale) as usize);
                    return (Some(all), End::Bottom);
                }
                // Never less than Windows says: too long a step would jump past a part of the page.
                click = click.max(moved / notches as usize);
                usual = (notches, moved);
                started = true;
                (still, lost) = (0, 0);
                // About half a screen at a time: fast, with enough left over to match.
                notches = (height * if side { 40 } else { 55 } / 100 / click.max(1)).clamp(1, 12) as i32;
            }
            Step::Lost => {
                // Go back to what is known and try again in smaller steps.
                lost += 1;
                wheel(middle, -notches, way);
                std::thread::sleep(std::time::Duration::from_millis(120));
                unsafe { SetCursorPos(rest.x, rest.y) };
                let Some(back) = settled(r, way) else { return (Some(all), End::Lost) };
                let back_rows = rows(&back, width);
                notches = 1;
                if lost < 5 && in_place(&last_rows, &back_rows) {
                    // The same place, with pictures that have come in since.
                    all.again(&back);
                    last_rows = back_rows;
                    last = back;
                    continue;
                }
                return (Some(all), End::Lost);
            }
        }
        last_rows = next_rows;
        last = next;
    }
}

/// Starts on `r` (screen pixels) once the capture screen is gone; `LONG_DONE` reports back.
pub(super) fn start(r: RECT, way: Way) {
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
            let (joined, end) = scroll(r, rest, way, stop);
            SetCursorPos(start.x, start.y);
            UnregisterHotKey(null_mut(), 1);
            let (image, end) = match joined.map(|all| all.finish(way)) {
                Some(Ok(joined)) => (Some(joined), end),
                Some(Err(_)) => (None, End::Disk),
                None => (None, end),
            };
            let copied = !notice.is_null() && !matches!(end, End::Still | End::StillSide) && match &image {
                Some(Joined::Picture(image)) => pixels::copy(notice, image),
                Some(Joined::File(path, ..)) => pixels::copy_files(notice, std::slice::from_ref(path)),
                None => false,
            };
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
    if end == End::Disk {
        tell("Could not save the whole page. Check that the disk has space.");
    }
    let Some(image) = image else {
        return if end == End::Disk { thumb::back() } else { notify_error("Could not take the long page.") };
    };
    match end {
        End::Still => return notify_error("Nothing scrolled there. Pick Long page, then click the part that scrolls."),
        End::StillSide => return notify_error("Nothing scrolled sideways there. Click the sheet itself."),
        End::Lost => notify_error("The page changed while scrolling, so the picture stops there."),
        End::TooLong => notify_error("This page is very long, so the picture stops there."),
        End::Bottom | End::Stopped | End::Disk => {}
    }
    if !copied {
        notify_error("Could not copy the long page. It is in the gallery.");
    }
    crate::sound::play(crate::sound::Cue::Done);
    let front = unsafe { GetForegroundWindow() };
    match image {
        Joined::Picture(image) => after_shot(vec![image], Vec::new(), copied, front),
        Joined::File(path, first, (w, h)) => {
            if end == End::Bottom {
                tell(&format!("Whole page, {w} x {h}. Paste or drag it. For pages to read: More, One PDF."));
            }
            thumb::after_made(vec![path], first, false, copied, front);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 240;

    /// A wide sheet of 40 columns with their own widths, the last ones empty, as Excel shows it
    /// from `left` on, 300 dots wide.
    fn sheet_view(left: usize) -> Vec<u8> {
        let mut starts = vec![0usize];
        for c in 0..40 {
            starts.push(starts[c] + [64, 90, 48, 120, 71][c % 5]);
        }
        let mut all = Vec::new();
        for y in 0..400usize {
            for x in left..left + 300 {
                let c = starts.iter().rposition(|&start| start <= x).unwrap();
                let (dx, row) = (x - starts[c], y / 20);
                let line = dx == 0 || y % 20 == 0;
                let text = (4..14).contains(&(y % 20)) && (5..40).contains(&dx) && (row == 0 || c < 20);
                let ink = text && (dx * 7 + (y % 20) * 3 + c * 31 + row * 17 + dx * dx * (c + 1)) % 5 < 2;
                all.extend(if ink { [0, 0, 0, 255] } else if line { [212, 212, 212, 255] } else { [255; 4] });
            }
        }
        all
    }

    #[test]
    fn a_wide_sheet_joins_sideways_and_ends_where_the_cells_are_empty() {
        let views: Vec<Vec<u8>> = [0, 154, 274, 393].iter().map(|&left| on_side(&sheet_view(left), 300)).collect();
        let mut all = Roll::new(views[0].clone(), 400);
        for (pair, far) in views.windows(2).zip([154, 120, 119]) {
            // Blank ends that happen to look alike count as standing still, which changes nothing.
            let Step::Moved(moved, bottom) = step(&rows(&pair[0], 400), &rows(&pair[1], 400), 255) else { panic!() };
            assert_eq!(moved, far);
            assert!(!empty_cells(&pair[1], 400, far, bottom, 1.));
            all.add(&pair[1], far, bottom, (0, 0)).unwrap();
        }
        let Joined::Picture(one) = all.finish(Way::Side).unwrap() else { panic!() };
        assert_eq!(one.dimensions(), (693, 400));
        let whole: Vec<_> = [0, 300, 393].iter().map(|&left| (left, sheet_view(left))).collect();
        for (x, y, pixel) in one.enumerate_pixels() {
            let (left, view) = whole.iter().rfind(|view| view.0 <= x as usize).unwrap();
            assert_eq!(pixel.0[0], view[(y as usize * 300 + x as usize - left) * 4], "{x},{y}");
        }
        assert!(empty_cells(&on_side(&sheet_view(1800), 300), 400, 200, 0, 1.));
    }

    #[test]
    fn on_its_side_and_back_is_the_same() {
        let one: Vec<u8> = (0..70 * 45 * 4).map(|i| (i % 251) as u8).collect();
        assert_eq!(on_side(&on_side(&one, 70), 45), one);
    }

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
    fn a_page_that_repeats_itself_is_not_joined_in_the_wrong_place() {
        // The same card every 75 rows; only a small number in one corner tells them apart.
        let page: Vec<u8> = (0..2000usize)
            .flat_map(|y| (0..W).flat_map(move |x| {
                let (card, line) = (y / 75, y % 75);
                let v = if (10..22).contains(&line) && (40..60).contains(&x) { (card * 31 + line * 7 + x * card) % 251 }
                    else if (30..60).contains(&line) { line * 4 } else { 255 } as u8;
                [v, v, v, 255]
            }))
            .collect();
        // Few marks and a short overlap, as on a page of big cards.
        let cards: Vec<u8> = (0..4000usize)
            .flat_map(|y| (0..W).flat_map(move |x| {
                let (card, line) = (y / 100, y % 100);
                let v = if (12..20).contains(&line) && (24..36).contains(&x) { (card * 31 + line * 7 + x * card) % 251 }
                    else if (30..80).contains(&line) && x < 160 { 40 + card * 47 % 180 } else if line == 0 { 90 } else { 255 } as u8;
                [v, v, v, 255]
            }))
            .collect();
        for (moved, expect) in [(125, 125), (25, 125), (110, 125), (60, 125)] {
            let (a, b) = (rows(&view(&cards, 350, 290, 23, 0), W), rows(&view(&cards, 350 + moved, 290, 23, 0), W));
            let found = step(&a, &b, expect);
            assert!(matches!(found, Step::Moved(d, _) if d == moved), "cards moved {moved}, expected {expect}: {found:?}");
        }
        for (moved, expect) in [(165, 165), (165, 90), (120, 165), (40, 165)] {
            let (a, b) = (rows(&view(&page, 300, 300, 20, 0), W), rows(&view(&page, 300 + moved, 300, 20, 0), W));
            let found = step(&a, &b, expect);
            assert!(matches!(found, Step::Moved(d, _) if d == moved), "moved {moved}, expected {expect}: {found:?}");
        }
    }

    #[test]
    fn a_side_menu_shows_once() {
        let page = page(900);
        let side = |mut v: Vec<u8>| {
            for (y, row) in v.chunks_exact_mut(W * 4).enumerate() {
                row[..60 * 4].fill(if y < 200 { (y * 11 % 251) as u8 } else { 255 });
            }
            v
        };
        let mut last = side(view(&page, 0, 300, 0, 0));
        let mut all = Roll::new(last.clone(), W);
        for from in [90, 180, 300] {
            let next = side(view(&page, from, 300, 0, 0));
            let Step::Moved(moved, bottom) = step(&rows(&last, W), &rows(&next, W), 90) else { panic!("lost at {from}") };
            let beside = sides(&last, &next, W, 0, bottom, moved);
            assert_eq!(beside, (60, 0));
            all.add(&next, moved, bottom, beside).unwrap();
            last = next;
        }
        let mut whole = page[..600 * W * 4].to_vec();
        for (y, row) in whole.chunks_exact_mut(W * 4).enumerate() {
            row[..60 * 4].fill(if y < 200 { (y * 11 % 251) as u8 } else { 255 });
        }
        assert_eq!(all.rows.len(), whole.len());
        assert!(all.rows == whole);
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
