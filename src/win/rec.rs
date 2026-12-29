//! Records a part of the screen as a video (MP4, with the encoder that comes with Windows) or a
//! GIF. A small bar asks which one, then shows the time and a Stop button. A video can have sound: what the PC plays, the microphone, or both.

use super::*;
use chrome::{RecLook, RecPart};
use hear::Ears;
use std::{
    path::Path,
    sync::{Mutex, atomic::{AtomicBool, AtomicUsize, Ordering}, mpsc},
    time::{Duration, Instant},
};
use windows::{Win32::Media::MediaFoundation::*, core::{GUID, HRESULT, Interface}};

/// Video pictures a second.
const FPS: u32 = 30;
/// Time between GIF pictures: GIFs count in hundredths of a second.
const GIF_STEP: Duration = Duration::from_millis(80);
/// A GIF much longer than this is too big to send anywhere.
const GIF_LONGEST: Duration = Duration::from_secs(120);
/// The longest side of a GIF. Text stays readable, and the file stays small.
const GIF_SIDE: u32 = 1280;
/// The biggest and smallest video Windows' encoder takes.
const BIGGEST: (i32, i32) = (4096, 2304);
const SMALLEST: i32 = 64;

const FAILED: &str = "Could not record the screen. Try again.";
const NO_ENCODER: &str = "This Windows has no video encoder. Record a GIF instead.";

/// How the encoder is asked for: with the best profile, with its own choice, then the graphics card's.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Try {
    Best,
    Plain,
    Card,
}
const NOT_SAVED: &str = "Could not save the recording. Check that the disk has space.";

const ESCAPE: i32 = 1;
const CLOCK: usize = 1;
const COUNT: usize = 2;

/// What the bar makes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Video,
    Gif,
    Slides,
    Clicks,
}

struct Rec {
    bar: HWND,
    edges: Vec<HWND>,
    /// What is recorded, in screen pixels.
    area: RECT,
    scale: f32,
    hot: Option<RecPart>,
    pressed: Option<RecPart>,
    /// When the recording began; none while the bar still asks what to make.
    began: Option<Instant>,
    /// Seconds left before it begins, and what was asked for.
    counting: Option<(u8, What)>,
    /// It takes pictures, so the bar counts those.
    counts: bool,
    /// When Pause was pressed.
    paused: Option<Instant>,
    /// Seconds on the bar.
    shown: u64,
    /// Stop was pressed and the file is being finished.
    ending: bool,
    /// The window in front before, where a paste goes.
    target: HWND,
    worker: Option<std::thread::JoinHandle<()>>,
}

thread_local! { static REC: RefCell<Option<Rec>> = const { RefCell::new(None) }; }
static STOP: AtomicBool = AtomicBool::new(false);
static PAUSE: AtomicBool = AtomicBool::new(false);
/// What is heard. Both are off until switched on, and off again when Blink starts anew.
static SOUND: AtomicBool = AtomicBool::new(false);
static MIC: AtomicBool = AtomicBool::new(false);
/// Pictures taken so far.
static TAKEN: AtomicUsize = AtomicUsize::new(0);
/// The finished file with its first picture, or what went wrong.
static DONE: Mutex<Option<Result<(Vec<PathBuf>, RgbaImage), String>>> = Mutex::new(None);

impl Rec {
    fn look(&self) -> RecLook {
        RecLook {
            recording: self.began.is_some(),
            paused: self.paused.is_some(),
            sound: SOUND.load(Ordering::Acquire),
            mic: MIC.load(Ordering::Acquire),
            camera: cam::on(),
            counts: self.counts,
        }
    }
}

fn with<T>(act: impl FnOnce(&mut Rec) -> T) -> Option<T> {
    REC.with(|rec| rec.borrow_mut().as_mut().map(act))
}

/// The bar is on the screen, or a recording is running.
pub(super) fn active() -> bool {
    REC.with(|rec| rec.borrow().is_some())
}

/// Even sides, which video needs. None when it is too small or too big.
fn fitted(area: RECT) -> Result<RECT, &'static str> {
    let (w, h) = ((area.right - area.left) & !1, (area.bottom - area.top) & !1);
    if w < SMALLEST || h < SMALLEST {
        return Err("That is too small to record. Drag a bigger box.");
    }
    if w > BIGGEST.0 || h > BIGGEST.1 {
        return Err("That is too big to record. Pick one screen.");
    }
    Ok(rect(area.left, area.top, w, h))
}

/// Where the bar goes: under the area, else above it, else inside at the bottom.
fn bar_spot(area: RECT, screen: RECT, (w, h): (i32, i32), gap: i32) -> (i32, i32) {
    let x = ((area.left + area.right - w) / 2).min(screen.right - w - gap).max(screen.left + gap);
    let y = if area.bottom + gap + h <= screen.bottom {
        area.bottom + gap
    } else if area.top - gap - h >= screen.top {
        area.top - gap - h
    } else {
        area.bottom.min(screen.bottom) - gap - h
    };
    (x, y)
}

/// Asks what to make of `area`. `target` is the window that was in front.
pub(super) fn choose(area: RECT, target: HWND) {
    if active() {
        return;
    }
    let area = match fitted(area) {
        Ok(area) => area,
        Err(message) => return notify_error(message),
    };
    let corner = POINT { x: area.left, y: area.top };
    let scale = dip_at(corner, 1000) as f32 / 1000.;
    // Left out of the recording, on every Windows since 2020.
    const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
    let float = |extra: u32| unsafe {
        let hwnd = window(
            REC_BAR,
            w!("Blink recording"),
            WS_POPUP,
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | extra,
            rect(0, 0, 1, 1),
        );
        if !hwnd.is_null() {
            SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
        hwnd
    };
    let bar = float(0);
    if bar.is_null() {
        return notify_error(FAILED);
    }
    // A line around the area. Clicks go through it.
    let line = ((2. * scale).round() as i32).max(2);
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let sides = [
        rect(area.left - line, area.top - line, w + 2 * line, line),
        rect(area.left - line, area.bottom, w + 2 * line, line),
        rect(area.left - line, area.top, line, h),
        rect(area.right, area.top, line, h),
    ];
    let edges: Vec<HWND> = sides
        .into_iter()
        .filter_map(|side| {
            let hwnd = float(WS_EX_TRANSPARENT);
            if hwnd.is_null() {
                return None;
            }
            pixels::show_layered(hwnd, side.left, side.top, &chrome::rec_line((side.right - side.left) as u32, (side.bottom - side.top) as u32));
            unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
            Some(hwnd)
        })
        .collect();
    REC.with(|rec| {
        *rec.borrow_mut() = Some(Rec {
            bar, edges, area, scale, hot: None, pressed: None, began: None, counting: None, counts: false, paused: None, shown: 0, ending: false, target, worker: None,
        });
    });
    // Only until the recording starts: after that Esc belongs to the app being recorded.
    unsafe { RegisterHotKey(bar, ESCAPE, 0, VK_ESCAPE as u32) };
    draw(true);
    unsafe { ShowWindow(bar, SW_SHOWNOACTIVATE) };
}

/// Draws the bar. `place` puts it back in its own spot; otherwise it stays where it was dragged.
fn draw(place: bool) {
    let Some((bar, area, scale, art)) = with(|rec| {
        (rec.bar, rec.area, rec.scale, chrome::rec_bar(rec.scale, rec.shown, rec.look(), rec.hot))
    }) else {
        return;
    };
    let (x, y) = if place {
        let screen = monitor_info(POINT { x: (area.left + area.right) / 2, y: (area.top + area.bottom) / 2 }).map_or(area, |info| info.rcMonitor);
        let size = (art.width as i32 - 2 * art.inset, art.height as i32 - 2 * art.inset);
        bar_spot(area, screen, size, (12. * scale).round() as i32)
    } else {
        let mut now = RECT::default();
        unsafe { GetWindowRect(bar, &mut now) };
        (now.left + art.inset, now.top + art.inset)
    };
    pixels::show_layered(bar, x, y, &art);
}

/// Three seconds to get ready, with the number in the middle of what will be recorded.
fn count(what: What) {
    // A moving face would make every look a new slide.
    if matches!(what, What::Slides | What::Clicks) {
        cam::hide();
    }
    if let Some(bar) = with(|rec| {
        (rec.counting, rec.hot, rec.pressed) = (Some((3, what)), None, None);
        rec.bar
    }) {
        unsafe { SetTimer(bar, COUNT, 1000, None) };
        show_count(3);
    }
}

fn show_count(left: u8) {
    if let Some((bar, area, scale)) = with(|rec| (rec.bar, rec.area, rec.scale)) {
        let art = chrome::countdown(scale * 3., left);
        let middle = |a: i32, b: i32, size: u32| (a + b - size as i32) / 2 + art.inset;
        pixels::show_layered(bar, middle(area.left, area.right, art.width), middle(area.top, area.bottom, art.height), &art);
    }
}

/// One second less. At zero the recording begins.
fn count_tick(bar: HWND) {
    let Some((left, what)) = with(|rec| {
        let (left, what) = rec.counting?;
        rec.counting = (left > 1).then_some((left - 1, what));
        Some((left - 1, what))
    }).flatten() else {
        return;
    };
    if left > 0 {
        return show_count(left);
    }
    unsafe { KillTimer(bar, COUNT) };
    begin(what);
}

/// Pauses, or goes on. The time in between is not in the file.
fn pause() {
    with(|rec| {
        rec.hot = None;
        match rec.paused.take() {
            Some(since) => {
                rec.began = rec.began.map(|began| began + since.elapsed());
                PAUSE.store(false, Ordering::Release);
            }
            None => {
                rec.paused = Some(Instant::now());
                PAUSE.store(true, Ordering::Release);
            }
        }
    });
    draw(false);
}

/// Waits while the recording is paused. How long that was.
fn waited() -> Duration {
    let from = Instant::now();
    while PAUSE.load(Ordering::Acquire) && !STOP.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(20));
    }
    from.elapsed()
}

fn begin(what: What) {
    STOP.store(false, Ordering::Release);
    PAUSE.store(false, Ordering::Release);
    TAKEN.store(0, Ordering::Release);
    let tray = APP.with(|app| app.borrow().tray) as usize;
    let Some((bar, area, scale)) = with(|rec| {
        rec.began = Some(Instant::now());
        rec.counts = matches!(what, What::Slides | What::Clicks);
        (rec.hot, rec.pressed) = (None, None);
        (rec.bar, rec.area, rec.scale)
    }) else {
        return;
    };
    unsafe {
        UnregisterHotKey(bar, ESCAPE);
        SetTimer(bar, CLOCK, 200, None);
    }
    draw(true);
    let own = bar as usize;
    let worker = std::thread::spawn(move || {
        let made = match what {
            What::Video | What::Gif => record(area, what == What::Gif).map(|(file, first)| (vec![file], first)),
            _ => Eye::new(area).ok_or_else(|| FAILED.to_owned()).and_then(|mut eye| {
                let stop = || STOP.load(Ordering::Acquire);
                steps::take(&mut eye, what == What::Clicks, own, scale, stop, waited, |n| TAKEN.store(n, Ordering::Release))
            }),
        };
        *DONE.lock().unwrap() = Some(made);
        unsafe { PostMessageW(tray as HWND, REC_DONE, 0, 0) };
    });
    with(|rec| rec.worker = Some(worker));
}

/// Ends the recording and keeps it; before one has begun, puts the bar away.
pub(super) fn stop() {
    let Some((recording, bar)) = with(|rec| {
        rec.ending = rec.began.is_some();
        (rec.ending, rec.bar)
    }) else {
        return;
    };
    if recording {
        STOP.store(true, Ordering::Release);
        unsafe { ShowWindow(bar, SW_HIDE) };
    } else {
        clear();
        thumb::back();
    }
}

/// Takes the bar and the line off the screen.
fn clear() -> Option<Rec> {
    cam::hide();
    let mut rec = REC.with(|rec| rec.borrow_mut().take())?;
    unsafe {
        UnregisterHotKey(rec.bar, ESCAPE);
        DestroyWindow(rec.bar);
        rec.edges.drain(..).for_each(|edge| {
            DestroyWindow(edge);
        });
    }
    Some(rec)
}

/// Blink is closing: finishes the file first, or it could not be played.
pub(super) fn quit() {
    STOP.store(true, Ordering::Release);
    if let Some(worker) = clear().and_then(|rec| rec.worker) {
        let _ = worker.join();
    }
}

/// On the tray: the recording has ended, by itself or not.
pub(super) fn finished() {
    let Some(made) = DONE.lock().unwrap().take() else { return };
    let target = clear().map_or(null_mut(), |rec| rec.target);
    match made {
        Ok((files, first)) if files.len() == 1 && is_film(&files[0]) => {
            crate::sound::play(crate::sound::Cue::Done);
            thumb::after_film(files.into_iter().next().unwrap(), first, target);
        }
        Ok((files, first)) => {
            crate::sound::play(crate::sound::Cue::Done);
            let count = if files.len() == 1 { "1 picture".to_owned() } else { format!("{} pictures", files.len()) };
            let copied = pixels::copy_files(APP.with(|app| app.borrow().tray), &files);
            thumb::after_made(files, first, false, copied, target);
            tell(&format!("{count} taken. For a guide with numbered steps: More, For a report or a guide, Word file."));
        }
        Err(message) => {
            notify_error(&message);
            thumb::back();
        }
    }
}

/// Everything the bar's window is told.
pub(super) fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let part = |at: Point| with(|rec| {
        if rec.counting.is_some() {
            return None;
        }
        let inset = chrome::rec_inset(rec.scale);
        chrome::rec_part(rec.scale, rec.look(), (at.0 - inset, at.1 - inset))
    }).flatten();
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        // Anywhere but on a button the bar can be dragged out of the way.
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
            with(|rec| rec.pressed = on);
            unsafe { SetCapture(hwnd) };
        }
        WM_LBUTTONUP => {
            unsafe { ReleaseCapture() };
            let on = part(mouse(lp));
            let pressed = with(|rec| rec.pressed.take()).flatten();
            if on.is_some() && on == pressed {
                match on.unwrap() {
                    RecPart::Video => count(What::Video),
                    RecPart::Gif => count(What::Gif),
                    RecPart::Slides => count(What::Slides),
                    RecPart::Clicks => count(What::Clicks),
                    RecPart::Pause | RecPart::Resume => pause(),
                    what @ (RecPart::Sound | RecPart::Mic) => {
                        let switch = if what == RecPart::Mic { &MIC } else { &SOUND };
                        switch.fetch_xor(true, Ordering::AcqRel);
                        draw(true);
                    }
                    RecPart::Camera => {
                        if cam::on() {
                            cam::hide();
                        } else if let Some((area, scale)) = with(|rec| (rec.area, rec.scale)) {
                            cam::show(area, scale);
                        }
                        draw(true);
                    }
                    RecPart::Cancel | RecPart::Stop => stop(),
                }
            }
        }
        WM_MOUSEMOVE => {
            hover(part(mouse(lp)));
        }
        WM_NCMOUSEMOVE => hover(None),
        WM_HOTKEY => stop(),
        WM_TIMER if wp == COUNT => count_tick(hwnd),
        WM_TIMER if wp == CLOCK => {
            let changed = with(|rec| {
                let now = if rec.counts { TAKEN.load(Ordering::Acquire) as u64 } else if rec.paused.is_some() { rec.shown } else { rec.began.map_or(0, |began| began.elapsed().as_secs()) };
                !rec.ending && std::mem::replace(&mut rec.shown, now) != now
            });
            // The button goes dark again once the pointer has left the bar.
            let mut at = POINT::default();
            let mut bar = RECT::default();
            unsafe {
                GetCursorPos(&mut at);
                GetWindowRect(hwnd, &mut bar);
            }
            if !contains(bar, Point(at.x, at.y)) {
                hover(None);
            }
            if changed == Some(true) {
                draw(false);
            }
        }
        WM_ERASEBKGND => return 1,
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}

/// The camera went off by itself.
pub(super) fn redraw() {
    if with(|rec| rec.counting.is_none() && !rec.ending) == Some(true) {
        draw(false);
    }
}

fn hover(now: Option<RecPart>) {
    if with(|rec| std::mem::replace(&mut rec.hot, now) != now) == Some(true) {
        draw(false);
    }
}

/// Looks at one part of the screen again and again.
pub(super) struct Eye {
    screen: HDC,
    frame: pixels::CaptureFrame,
    pub(super) area: RECT,
}

impl Eye {
    fn new(area: RECT) -> Option<Self> {
        let frame = pixels::CaptureFrame::new((area.right - area.left) as u32, (area.bottom - area.top) as u32)?;
        Some(Self { screen: unsafe { GetDC(null_mut()) }, frame, area })
    }

    /// The area now, as top-down BGRA with the pointer in it. None while the screen cannot be
    /// read, as when Windows asks for permission.
    fn look(&mut self) -> Option<&[u8]> {
        self.see(true)
    }

    /// The same without the pointer.
    pub(super) fn plain(&mut self) -> Option<&[u8]> {
        self.see(false)
    }

    fn see(&mut self, pointer: bool) -> Option<&[u8]> {
        let RECT { left, top, right, bottom } = self.area;
        unsafe {
            if BitBlt(self.frame.dc, 0, 0, right - left, bottom - top, self.screen, left, top, SRCCOPY) == 0 {
                return None;
            }
            if pointer {
                pixels::draw_cursor(self.frame.dc, left, top);
            }
        }
        Some(self.frame.pixels_mut())
    }
}

impl Drop for Eye {
    fn drop(&mut self) {
        unsafe { ReleaseDC(null_mut(), self.screen) };
    }
}

pub(super) fn picture(bgra: &[u8], w: u32, h: u32) -> RgbaImage {
    let rgba = bgra.as_chunks::<4>().0.iter().flat_map(|&[b, g, r, _]| [r, g, b, 255]).collect();
    RgbaImage::from_raw(w, h, rgba).expect("a whole picture")
}

/// Records until `STOP`. The file is made in the temporary folder and moved when it is whole, so
/// the gallery never shows half of one.
fn record(area: RECT, gif: bool) -> Result<(PathBuf, RgbaImage), String> {
    let making = crate::store::temp().join("recording");
    std::fs::create_dir_all(&making).map_err(|_| NOT_SAVED)?;
    let ext = if gif { "gif" } else { "mp4" };
    let half = making.join(format!("Blink_{}.{ext}", std::process::id()));
    let mut eye = Eye::new(area).ok_or(FAILED)?;
    let made = if gif { film_gif(&mut eye, &half) } else { film_video(&mut eye, &half) };
    let made = made.and_then(|first| Ok((keep(&half, &settings::gallery_folder(), ext)?, first)));
    let _ = std::fs::remove_file(&half);
    made
}

/// Moves the finished file into `folder` under the time it ended.
fn keep(half: &Path, folder: &Path, ext: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|_| NOT_SAVED)?;
    let mut now = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut now) };
    let stem = format!(
        "Blink_{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    );
    let mut to = folder.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while to.exists() {
        to = folder.join(format!("{stem}_{n}.{ext}"));
        n += 1;
    }
    // Another drive cannot be moved to, only copied to.
    if std::fs::rename(half, &to).is_err() && std::fs::copy(half, &to).is_err() {
        let _ = std::fs::remove_file(&to);
        return Err(NOT_SAVED.into());
    }
    Ok(to)
}

fn film_video(eye: &mut Eye, path: &Path) -> Result<RgbaImage, String> {
    let (w, h) = ((eye.area.right - eye.area.left) as u32, (eye.area.bottom - eye.area.top) as u32);
    let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
    let mut ears = Ears::open(SOUND.load(Ordering::Acquire), MIC.load(Ordering::Acquire))?;
    let film = Film::open(path, w, h, ears.is_some())?;
    let mut last = eye.look().ok_or(FAILED)?.to_vec();
    let first = picture(&last, w, h);
    let mut planes = vec![0; (w * h * 3 / 2) as usize];
    to_nv12(&last, w as usize, &mut planes);
    let mut start = Instant::now();
    let mut n = 0u64;
    loop {
        film.add(&planes, n)?;
        if let Some(ears) = &mut ears {
            film.add_sound(ears.hear(start.elapsed().as_secs_f64(), false))?;
        }
        if PAUSE.load(Ordering::Acquire) {
            start += waited();
            ears.iter_mut().for_each(Ears::forget);
        }
        // On a slow PC pictures are left out, and the rest keep their right time.
        n = (n + 1).max((start.elapsed().as_secs_f64() * f64::from(FPS)) as u64);
        let due = start + Duration::from_secs(1) * n as u32 / FPS;
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        if STOP.load(Ordering::Acquire) {
            // The last picture again, so the video is as long as the recording was.
            film.add(&planes, n)?;
            if let Some(ears) = &mut ears {
                film.add_sound(ears.hear(start.elapsed().as_secs_f64(), true))?;
            }
            film.close()?;
            return Ok(first);
        }
        if let Some(now) = eye.look()
            && now != last
        {
            last.copy_from_slice(now);
            to_nv12(&last, w as usize, &mut planes);
        }
    }
}

/// BGRA to the form video encoders take: brightness for each pixel, then colour for every four
/// (BT.709, as players expect of screen-sized video).
fn to_nv12(bgra: &[u8], w: usize, out: &mut [u8]) {
    let h = bgra.len() / 4 / w;
    let (bright, colour) = out.split_at_mut(w * h);
    for (to, from) in bright.iter_mut().zip(bgra.as_chunks::<4>().0) {
        let [b, g, r, _] = from.map(u32::from);
        *to = (16 + ((47 * r + 157 * g + 16 * b + 128) >> 8)) as u8;
    }
    for (row, pair) in colour.chunks_exact_mut(w).zip(bgra.chunks_exact(w * 8)) {
        let (upper, lower) = pair.split_at(w * 4);
        for ((uv, a), b) in row.as_chunks_mut::<2>().0.iter_mut().zip(upper.as_chunks::<8>().0).zip(lower.as_chunks::<8>().0) {
            let sum = |c: usize| i32::from(a[c]) + i32::from(a[c + 4]) + i32::from(b[c]) + i32::from(b[c + 4]);
            let (blue, green, red) = (sum(0), sum(1), sum(2));
            *uv = [
                (128 + ((-26 * red - 87 * green + 113 * blue + 512) >> 10)) as u8,
                (128 + ((112 * red - 102 * green - 10 * blue + 512) >> 10)) as u8,
            ];
        }
    }
}

/// NV12 to a picture. `wide` for BT.709 as in videos, else BT.601 as cameras send it.
pub(super) fn from_nv12(planes: &[u8], w: u32, h: u32, wide: bool) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| image::Rgba(colour(planes, w as usize, h as usize, (x as usize, y as usize), wide)))
}

fn colour(planes: &[u8], w: usize, h: usize, (x, y): (usize, usize), wide: bool) -> [u8; 4] {
    let bright = 298 * (i32::from(planes[y * w + x]) - 16);
    let at = w * h + y / 2 * w + (x & !1);
    let (u, v) = (i32::from(planes[at]) - 128, i32::from(planes[at + 1]) - 128);
    let (rv, gu, gv, bu) = if wide { (459, 55, 136, 541) } else { (409, 100, 208, 516) };
    let byte = |v: i32| ((v + 128) >> 8).clamp(0, 255) as u8;
    [byte(bright + rv * v), byte(bright - gu * u - gv * v), byte(bright + bu * u), 255]
}

/// The middle of a camera picture as a square of `side`.
pub(super) fn square(planes: &[u8], size: (u32, u32), side: u32) -> RgbaImage {
    let (w, h) = (size.0 as usize & !1, size.1 as usize & !1);
    let least = w.min(h);
    let (left, top) = ((w - least) / 2, (h - least) / 2);
    let place = |at: u32| (at as usize * least + least / 2) / side as usize;
    RgbaImage::from_fn(side, side, |x, y| image::Rgba(colour(planes, w, h, (left + place(x), top + place(y)), false)))
}

/// A finished recording, to look at any moment of it.
pub(super) enum Reel {
    Video(reel::Pictures),
    /// The file and its length.
    Gif(PathBuf, Duration),
}

impl Reel {
    pub(super) fn open(path: &Path) -> Option<Self> {
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("gif")) {
            let long = Frames::open(path, Duration::ZERO)?.last()?.1;
            return Some(Self::Gif(path.to_owned(), long));
        }
        reel::Pictures::file(path).map(Self::Video)
    }

    /// In milliseconds.
    pub(super) fn long(&self) -> u32 {
        match self {
            Self::Video(film) => (film.long * 1000 / reel::SECOND) as u32,
            Self::Gif(_, long) => long.as_millis() as u32,
        }
    }

    /// The picture at `ms`.
    pub(super) fn look(&mut self, ms: u32) -> Option<RgbaImage> {
        // At the very end the last picture still shows.
        let ms = ms.min(self.long().saturating_sub(1));
        match self {
            Self::Video(film) => film.look(i64::from(ms) * reel::SECOND / 1000),
            Self::Gif(path, _) => {
                let frames = Frames::open(path, Duration::ZERO)?;
                let (w, h) = (u32::from(frames.read.width()), u32::from(frames.read.height()));
                let mut last = None;
                for (look, at) in frames {
                    if look.is_empty() || last.is_some() && at > Duration::from_millis(u64::from(ms)) {
                        break;
                    }
                    last = Some(look);
                }
                Some(picture(&last?, w, h))
            }
        }
    }
}

const NOT_CUT: &str = "Could not cut the recording. It is still whole in the gallery.";

/// A new recording with only the part between two moments, in milliseconds, beside the whole one.
pub(super) fn cut(path: &Path, from: u32, to: u32) -> Result<(PathBuf, RgbaImage), String> {
    let making = crate::store::temp().join("recording");
    std::fs::create_dir_all(&making).map_err(|_| NOT_SAVED)?;
    let gif = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("gif"));
    let ext = if gif { "gif" } else { "mp4" };
    let half = making.join(format!("Blink_cut_{}.{ext}", std::process::id()));
    let made = if gif { cut_gif(path, &half, from, to) } else { cut_video(path, &half, from, to) };
    let folder = path.parent().map_or_else(settings::gallery_folder, Path::to_owned);
    let made = made.and_then(|first| Ok((keep(&half, &folder, ext)?, first)));
    let _ = std::fs::remove_file(&half);
    made
}

fn cut_gif(path: &Path, half: &Path, from: u32, to: u32) -> Result<RgbaImage, String> {
    let (from, to) = (Duration::from_millis(from.into()), Duration::from_millis(to.into()));
    let frames = Frames::open(path, Duration::ZERO).ok_or(NOT_CUT)?;
    let (w, h) = (u32::from(frames.read.width()), u32::from(frames.read.height()));
    // What shows when the kept part begins, then everything up to its end.
    let mut before = None;
    let mut inside = Vec::new();
    for (look, at) in frames {
        if look.is_empty() || at >= to {
            break;
        }
        if at <= from {
            before = Some(look);
        } else {
            inside.push((look, at - from));
        }
        // Two minutes of whole pictures would not fit in memory.
        if inside.len() > 1 && inside.len() * (w * h * 4) as usize > 1 << 30 {
            return Err("That part is too long to cut here. Keep a shorter one.".into());
        }
    }
    let first = before.ok_or(NOT_CUT)?;
    let look = picture(&first, w, h);
    let all = std::iter::once((first, Duration::ZERO)).chain(inside).chain([(Vec::new(), to - from)]);
    let file = std::io::BufWriter::new(std::fs::File::create(half).map_err(|_| NOT_SAVED)?);
    write_gif(file, w, h, w.max(h), all).map_err(|_| NOT_SAVED)?;
    Ok(look)
}

fn cut_video(path: &Path, half: &Path, from: u32, to: u32) -> Result<RgbaImage, String> {
    let time = |ms: u32| i64::from(ms) * reel::SECOND / 1000;
    let (from, to) = (time(from), time(to));
    let source = reel::Pictures::file(path).ok_or(NOT_CUT)?;
    let sound = reel::Sounds::file(path);
    let (w, h) = (source.size.0 & !1, source.size.1 & !1);
    let film = Film::open(half, w, h, sound.is_some())?;
    source.go(from).ok_or(NOT_CUT)?;
    if let Some(sound) = &sound {
        sound.go(from).ok_or(NOT_CUT)?;
    }
    let tick = |at: i64| ((at - from).max(0) * i64::from(FPS) + reel::SECOND / 2) / reel::SECOND;
    let last = (tick(to) - 1).max(0);
    // Sound goes in up to the picture just written, so a player finds both close together.
    let mut written = 0u64;
    let total = ((to - from) as u64 * u64::from(hear::RATE)) / reel::SECOND as u64;
    let mut listen = |until: i64| -> Result<(), String> {
        let Some(sound) = &sound else { return Ok(()) };
        let until = ((until - from).max(0) as u64 * u64::from(hear::RATE) / reel::SECOND as u64).min(total);
        while written < until {
            let Some((moments, at)) = sound.next() else { return Ok(()) };
            // Rounded, as the file's own times are a hair off.
            let begins = ((at - from) * i64::from(hear::RATE) + reel::SECOND / 2).div_euclid(reel::SECOND);
            let skip = (written as i64 - begins).max(0) as usize;
            let Some(moments) = moments.get(skip..).filter(|rest| !rest.is_empty()) else { continue };
            let begins = (begins + skip as i64) as u64;
            if begins >= total {
                return Ok(());
            }
            let moments = &moments[..moments.len().min((total - begins) as usize)];
            film.add_sound((begins, moments.to_vec()))?;
            written = begins + moments.len() as u64;
        }
        Ok(())
    };
    // The picture that shows at the start may have come before it.
    let (mut held, mut done) = (None::<Vec<u8>>, -1i64);
    let mut first = None;
    while let Some((planes, at)) = source.next() {
        if tick(at) > last {
            break;
        }
        if at > from && tick(at) > 0 {
            if let Some(before) = held.take()
                && done < 0
            {
                first = Some(from_nv12(&before, w, h, true));
                film.add(&before, 0)?;
                done = 0;
            }
            if tick(at) > done {
                first.get_or_insert_with(|| from_nv12(&planes, w, h, true));
                done = if done < 0 { 0 } else { tick(at) };
                film.add(&planes, done as u64)?;
                listen(at)?;
            }
        }
        held = Some(planes);
    }
    // The last picture again, so it is as long as was asked for.
    if let Some(planes) = held
        && done < last
    {
        first.get_or_insert_with(|| from_nv12(&planes, w, h, true));
        if done < 0 && last > 0 {
            film.add(&planes, 0)?;
        }
        film.add(&planes, last as u64)?;
    }
    listen(to)?;
    let first = first.ok_or(NOT_CUT)?;
    film.close()?;
    Ok(first)
}

/// An MP4 being written with Media Foundation. Its functions are looked up when first needed:
/// "N" editions of Windows come without them, and Blink must still start there.
struct Film {
    writer: IMFSinkWriter,
    new_sample: NewObject,
    new_buffer: unsafe extern "system" fn(u32, *mut *mut core::ffi::c_void) -> HRESULT,
}

type NewObject = unsafe extern "system" fn(*mut *mut core::ffi::c_void) -> HRESULT;

pub(super) fn made<T: Interface>(make: impl FnOnce(*mut *mut core::ffi::c_void) -> HRESULT) -> windows::core::Result<T> {
    let mut object = null_mut();
    make(&mut object).ok()?;
    if object.is_null() {
        return Err(windows::Win32::Foundation::E_POINTER.into());
    }
    Ok(unsafe { T::from_raw(object) })
}

impl Film {
    fn open(path: &Path, w: u32, h: u32, sound: bool) -> Result<Self, String> {
        let mut last = String::new();
        for how in [Try::Best, Try::Plain, Try::Card] {
            match Self::open_as(path, w, h, sound, how) {
                Err(message) if message.starts_with("Windows could not start") => last = message,
                done => return done,
            }
        }
        Err(last)
    }

    fn open_as(path: &Path, w: u32, h: u32, sound: bool, how: Try) -> Result<Self, String> {
        use std::os::windows::ffi::OsStrExt;
        type Start = unsafe extern "system" fn(u32, u32) -> HRESULT;
        type Writer = unsafe extern "system" fn(*const u16, *mut core::ffi::c_void, *mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> HRESULT;
        unsafe {
            let library = |name: PCWSTR| {
                let found = LoadLibraryExW(name, null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                (!found.is_null()).then_some(found).ok_or(NO_ENCODER)
            };
            let (platform, writers) = (library(w!("mfplat.dll"))?, library(w!("mfreadwrite.dll"))?);
            let find = |from: HMODULE, name: windows_sys::core::PCSTR| GetProcAddress(from, name).ok_or(NO_ENCODER);
            let start: Start = std::mem::transmute(find(platform, windows_sys::s!("MFStartup"))?);
            let new_type: NewObject = std::mem::transmute(find(platform, windows_sys::s!("MFCreateMediaType"))?);
            let new_sample: NewObject = std::mem::transmute(find(platform, windows_sys::s!("MFCreateSample"))?);
            let new_buffer = std::mem::transmute::<_, unsafe extern "system" fn(u32, *mut *mut core::ffi::c_void) -> HRESULT>(
                find(platform, windows_sys::s!("MFCreateMemoryBuffer"))?,
            );
            let new_options: unsafe extern "system" fn(*mut *mut core::ffi::c_void, u32) -> HRESULT =
                std::mem::transmute(find(platform, windows_sys::s!("MFCreateAttributes"))?);
            let new_writer: Writer = std::mem::transmute(find(writers, windows_sys::s!("MFCreateSinkWriterFromURL"))?);

            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            const VERSION: u32 = 0x0002_0070;
            const LITE: u32 = 1;
            start(VERSION, LITE).ok().map_err(|_| NO_ENCODER)?;

            let kind = |format: GUID| -> windows::core::Result<IMFMediaType> {
                let kind: IMFMediaType = made(|out| new_type(out))?;
                let pair = |a: u32, b: u32| u64::from(a) << 32 | u64::from(b);
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                kind.SetGUID(&MF_MT_SUBTYPE, &format)?;
                kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(w, h))?;
                kind.SetUINT64(&MF_MT_FRAME_RATE, pair(FPS, 1))?;
                kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
                kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
                kind.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
                kind.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
                Ok(kind)
            };
            // 16-bit stereo going in, AAC at 160 kilobits a second coming out.
            let heard = |format: GUID, bytes: u32| -> windows::core::Result<IMFMediaType> {
                let kind: IMFMediaType = made(|out| new_type(out))?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                kind.SetGUID(&MF_MT_SUBTYPE, &format)?;
                kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, hear::RATE)?;
                kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)?;
                Ok(kind)
            };
            let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let options: Option<IMFAttributes> = (how == Try::Card).then(|| made(|out| new_options(out, 1)).ok()).flatten();
            if let Some(options) = &options {
                let _ = options.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
            }
            let options = options.as_ref().map_or(null_mut(), |options| options.as_raw());
            let writer: IMFSinkWriter =
                made(|out| new_writer(name.as_ptr(), null_mut(), options, out)).map_err(|_| NOT_SAVED)?;
            let ready = || -> windows::core::Result<()> {
                let output = kind(MFVideoFormat_H264)?;
                output.SetUINT32(&MF_MT_AVG_BITRATE, bits(w, h))?;
                if how == Try::Best {
                    output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
                }
                let stream = writer.AddStream(&output)?;
                let input = kind(MFVideoFormat_NV12)?;
                input.SetUINT32(&MF_MT_DEFAULT_STRIDE, w)?;
                writer.SetInputMediaType(stream, &input, None)?;
                if sound {
                    let stream = writer.AddStream(&heard(MFAudioFormat_AAC, 20_000)?)?;
                    let input = heard(MFAudioFormat_PCM, hear::RATE * 4)?;
                    input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                    writer.SetInputMediaType(stream, &input, None)?;
                }
                writer.BeginWriting()
            };
            ready().map_err(|error| {
                format!("Windows could not start its video encoder ({:#010x}). Record a GIF instead.", error.code().0)
            })?;
            Ok(Self { writer, new_sample, new_buffer })
        }
    }

    /// Adds a picture that shows at tick `n`.
    fn add(&self, planes: &[u8], n: u64) -> Result<(), String> {
        let at = |n: u64| (n * 10_000_000 / u64::from(FPS)) as i64;
        self.put(0, planes, at(n), at(n + 1))
    }

    /// Adds sound that begins at moment `from`.
    fn add_sound(&self, (from, moments): (u64, Vec<[i16; 2]>)) -> Result<(), String> {
        if moments.is_empty() {
            return Ok(());
        }
        let at = |n: u64| (n * 10_000_000 / u64::from(hear::RATE)) as i64;
        let bytes: Vec<u8> = moments.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        self.put(1, &bytes, at(from), at(from + moments.len() as u64))
    }

    fn put(&self, stream: u32, bytes: &[u8], from: i64, to_time: i64) -> Result<(), String> {
        let add = || -> windows::core::Result<()> {
            unsafe {
                let buffer: IMFMediaBuffer = made(|out| (self.new_buffer)(bytes.len() as u32, out))?;
                let mut to = null_mut();
                buffer.Lock(&mut to, None, None)?;
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
                buffer.Unlock()?;
                buffer.SetCurrentLength(bytes.len() as u32)?;
                let sample: IMFSample = made(|out| (self.new_sample)(out))?;
                sample.AddBuffer(&buffer)?;
                sample.SetSampleTime(from)?;
                sample.SetSampleDuration(to_time - from)?;
                self.writer.WriteSample(stream, &sample)
            }
        };
        add().map_err(|_| NOT_SAVED.into())
    }

    fn close(self) -> Result<(), String> {
        unsafe { self.writer.Finalize() }.map_err(|_| NOT_SAVED.into())
    }
}

/// Bits a second: enough for sharp text, about 45 MB a minute for a whole 1920 × 1080 screen.
fn bits(w: u32, h: u32) -> u32 {
    (w * h / 10 * FPS).clamp(1_000_000, 16_000_000)
}

fn film_gif(eye: &mut Eye, path: &Path) -> Result<RgbaImage, String> {
    let (w, h) = ((eye.area.right - eye.area.left) as u32, (eye.area.bottom - eye.area.top) as u32);
    let mut last = eye.look().ok_or(FAILED)?.to_vec();
    let first = picture(&last, w, h);
    // Choosing colours is slow, so it has a thread of its own; an empty picture ends it.
    let (send, pictures) = mpsc::sync_channel::<(Vec<u8>, Duration)>(2);
    let path = path.to_owned();
    let writer = std::thread::spawn(move || write_gif(std::io::BufWriter::new(std::fs::File::create(path)?), w, h, GIF_SIDE, pictures.into_iter()));
    let mut start = Instant::now();
    let _ = send.send((last.clone(), Duration::ZERO));
    let mut n = 0;
    while !STOP.load(Ordering::Acquire) && start.elapsed() < GIF_LONGEST && !writer.is_finished() {
        if PAUSE.load(Ordering::Acquire) {
            start += waited();
        }
        n = (n + 1).max((start.elapsed().as_millis() / GIF_STEP.as_millis()) as u32);
        std::thread::sleep((start + GIF_STEP * n).saturating_duration_since(Instant::now()));
        if let Some(now) = eye.look()
            && now != last
            // Behind: this change goes out with the next picture instead.
            && send.try_send((now.to_vec(), start.elapsed())).is_ok()
        {
            last.copy_from_slice(now);
        }
    }
    let _ = send.send((Vec::new(), start.elapsed()));
    drop(send);
    writer.join().map_err(|_| NOT_SAVED)?.map_err(|_| NOT_SAVED)?;
    Ok(first)
}

/// Writes `pictures` (BGRA and when each was seen) as a GIF that plays for ever, at most `side` long.
fn write_gif(file: impl std::io::Write, w: u32, h: u32, side: u32, pictures: impl Iterator<Item = (Vec<u8>, Duration)>) -> Result<(), gif::EncodingError> {
    let fit = (side as f32 / w.max(h) as f32).min(1.);
    let (gw, gh) = (((w as f32 * fit) as u32).max(1), ((h as f32 * fit) as u32).max(1));
    let mut out = gif::Encoder::new(file, gw as u16, gh as u16, &[])?;
    out.set_repeat(gif::Repeat::Infinite)?;
    let mut shown: Option<RgbaImage> = None;
    // A picture is written once it is known how long it stayed.
    let mut waiting: Option<(gif::Frame<'static>, Duration)> = None;
    for (bgra, at) in pictures {
        let end = bgra.is_empty();
        let next = if end {
            None
        } else {
            let whole = picture(&bgra, w, h);
            let small = if fit < 1. { image::imageops::thumbnail(&whole, gw, gh) } else { whole };
            let Some(frame) = changed(shown.as_ref(), &small) else { continue };
            shown = Some(small);
            Some((frame, at))
        };
        if let Some((mut frame, from)) = waiting.take() {
            let hundredths = |time: Duration| time.as_millis() / 10;
            frame.delay = (hundredths(at) - hundredths(from)).clamp(2, 60_000) as u16;
            out.write_frame(&frame)?;
        }
        waiting = next;
        if end {
            break;
        }
    }
    Ok(())
}

/// The whole pictures of a GIF Blink made, as BGRA with when each is shown, at least `step`
/// apart. Ends with an empty one that says how long it all takes.
struct Frames {
    read: gif::Decoder<std::io::BufReader<std::fs::File>>,
    screen: Vec<u8>,
    at: Duration,
    /// When the next picture may be given; what changes before that goes out with it.
    next: Duration,
    step: Duration,
    /// A look not given yet, and when it began.
    held: Option<Duration>,
    ended: bool,
}

impl Frames {
    fn open(path: &Path, step: Duration) -> Option<Self> {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let read = options.read_info(std::io::BufReader::new(std::fs::File::open(path).ok()?)).ok()?;
        let screen = vec![0u8; usize::from(read.width()) * usize::from(read.height()) * 4];
        Some(Self { read, screen, at: Duration::ZERO, next: Duration::ZERO, step, held: None, ended: false })
    }
}

impl Iterator for Frames {
    type Item = (Vec<u8>, Duration);

    fn next(&mut self) -> Option<Self::Item> {
        if self.ended {
            return None;
        }
        let wide = usize::from(self.read.width());
        while let Ok(Some(frame)) = self.read.read_next_frame() {
            let (left, top, across) = (usize::from(frame.left), usize::from(frame.top), usize::from(frame.width).max(1));
            for (i, &[r, g, b, a]) in frame.buffer.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (left + i % across, top + i / across);
                if a != 0 && x < wide && let Some(spot) = self.screen.get_mut((y * wide + x) * 4..(y * wide + x) * 4 + 4) {
                    spot.copy_from_slice(&[b, g, r, 255]);
                }
            }
            let at = self.at;
            self.at += Duration::from_millis(u64::from(frame.delay) * 10);
            if at >= self.next {
                self.next = at + self.step;
                self.held = None;
                return Some((self.screen.clone(), at));
            }
            self.held = Some(at);
        }
        // The last look counts, even when it came too soon after the one before.
        if let Some(at) = self.held.take() {
            return Some((self.screen.clone(), at));
        }
        self.ended = true;
        Some((Vec::new(), self.at))
    }
}

/// A copy of a GIF under `limit` bytes: fewer pictures a second first, then smaller ones. Gives
/// the file, its first picture and its size.
pub(super) fn smaller(path: &Path, limit: usize) -> Result<(Vec<u8>, RgbaImage, u32, u32), String> {
    const OPEN: &str = "Could not open the GIF.";
    let now = std::fs::metadata(path).map_err(|_| OPEN)?.len() as usize;
    if now < limit {
        return Err(format!("This GIF is already smaller: {:.1} MB.", now as f64 / 1e6));
    }
    let first = Frames::open(path, Duration::ZERO).ok_or(OPEN)?;
    let (w, h) = (u32::from(first.read.width()), u32::from(first.read.height()));
    let small = first.into_iter().next().filter(|look| !look.0.is_empty()).map(|look| picture(&look.0, w, h)).ok_or(OPEN)?;
    let mut side = w.max(h) as f64;
    for step in [200, 200, 250, 250, 300, 300, 300] {
        let mut made = Vec::new();
        write_gif(&mut made, w, h, side as u32, Frames::open(path, Duration::from_millis(step)).ok_or(OPEN)?).map_err(|_| OPEN)?;
        if made.len() < limit {
            let fit = (side / w.max(h) as f64).min(1.);
            return Ok((made, small, ((w as f64 * fit) as u32).max(1), ((h as f64 * fit) as u32).max(1)));
        }
        // The size goes with the area.
        side *= (limit as f64 / made.len() as f64).sqrt().min(0.95) * 0.95;
        if side < 200. {
            break;
        }
    }
    Err("This recording is too long for that size. Pick a bigger one, or record a shorter part.".into())
}

/// Only the part of `now` that differs from `before`, with what stayed the same left clear.
fn changed(before: Option<&RgbaImage>, now: &RgbaImage) -> Option<gif::Frame<'static>> {
    let (w, h) = now.dimensions();
    let Some(before) = before else {
        return Some(gif::Frame::from_rgba_speed(w as u16, h as u16, &mut now.as_raw().clone(), 30));
    };
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for ((x, y, a), b) in now.enumerate_pixels().zip(before.pixels()) {
        if a != b {
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1));
        }
    }
    if left >= right {
        return None;
    }
    let spots = || (top..bottom).flat_map(move |y| (left..right).map(move |x| (x, y)));
    let same = |&(x, y): &(u32, u32)| now.get_pixel(x, y) == before.get_pixel(x, y);
    // Past 256 colours they are rounded to the nearest, and "clear" could swallow a dark one.
    let mut colours = std::collections::HashSet::new();
    let exact = spots().filter(|spot| !same(spot)).all(|(x, y)| {
        colours.insert(now.get_pixel(x, y).0);
        colours.len() < 256
    });
    let mut part: Vec<u8> = spots()
        .flat_map(|spot| if exact && same(&spot) { [0; 4] } else { now.get_pixel(spot.0, spot.1).0 })
        .collect();
    let mut frame = gif::Frame::from_rgba_speed((right - left) as u16, (bottom - top) as u16, &mut part, 30);
    (frame.left, frame.top) = (left as u16, top as u16);
    frame.dispose = gif::DisposalMethod::Keep;
    Some(frame)
}

/// Whether `path` is a recording, not a picture.
pub(crate) fn is_film(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ["mp4", "gif"].iter().any(|known| ext.eq_ignore_ascii_case(known)))
}

/// Opens a recording in the app the person watches videos with.
pub(crate) fn play(path: &Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

/// A recording's picture as Explorer shows it, for the gallery.
pub(crate) fn film_picture(path: &Path, side: u32) -> Option<RgbaImage> {
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY};
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&windows::core::HSTRING::from(path), None).ok()?;
        let size = windows::Win32::Foundation::SIZE { cx: side as i32, cy: side as i32 };
        let bitmap = item.GetImage(size, SIIGBF_THUMBNAILONLY).ok()?.0 as HBITMAP;
        let mut about = BITMAP::default();
        let known = GetObjectW(bitmap, size_of::<BITMAP>() as i32, (&raw mut about).cast()) != 0;
        let (w, h) = (about.bmWidth, about.bmHeight.abs());
        let mut taken = None;
        if known && w > 0 && h > 0 {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            };
            let mut bgra = vec![0u8; (w * h * 4) as usize];
            let dc = GetDC(null_mut());
            if GetDIBits(dc, bitmap, 0, h as u32, bgra.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS) == h {
                taken = Some(picture(&bgra, w as u32, h as u32));
            }
            ReleaseDC(null_mut(), dc);
        }
        DeleteObject(bitmap);
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_colours_are_the_ones_players_expect() {
        let planes = |bgr: [u8; 3]| {
            let bgra: Vec<u8> = (0..4).flat_map(|_| [bgr[0], bgr[1], bgr[2], 255]).collect();
            let mut out = [0; 6];
            to_nv12(&bgra, 2, &mut out);
            (out[0], out[4], out[5])
        };
        assert_eq!(planes([0, 0, 0]), (16, 128, 128));
        assert_eq!(planes([255, 255, 255]), (235, 128, 128));
        // Red in BT.709: 63, 102, 240.
        let (y, u, v) = planes([0, 0, 255]);
        assert!(y.abs_diff(63) <= 1 && u.abs_diff(102) <= 1 && v.abs_diff(240) <= 1, "{y} {u} {v}");
    }

    #[test]
    fn the_bar_never_covers_the_area_when_there_is_room() {
        let screen = rect(0, 0, 1920, 1080);
        assert_eq!(bar_spot(rect(100, 100, 600, 400), screen, (300, 40), 12), (250, 512));
        assert_eq!(bar_spot(rect(100, 600, 600, 480), screen, (300, 40), 12), (250, 548));
        assert_eq!(bar_spot(screen, screen, (300, 40), 12), (810, 1028));
        assert_eq!(bar_spot(rect(0, 100, 100, 100), screen, (300, 40), 12).0, 12);
    }

    #[test]
    fn areas_get_even_sides_or_a_reason() {
        let area = fitted(rect(3, 5, 301, 201)).unwrap();
        assert_eq!((area.left, area.top, area.right, area.bottom), (3, 5, 303, 205));
        assert!(fitted(rect(0, 0, 20, 500)).is_err() && fitted(rect(0, 0, 5000, 1000)).is_err());
    }

    /// `n` pictures of a white square moving right over a blue ground.
    fn moving(n: u32, w: u32, h: u32) -> Vec<Vec<u8>> {
        (0..n)
            .map(|i| {
                (0..w * h)
                    .flat_map(|at| {
                        let (x, y) = (at % w, at / w);
                        let on = x >= i * 4 && x < i * 4 + 20 && (20..40).contains(&y);
                        if on { [255, 255, 255, 255] } else { [160, 60, 20, 255] }
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_gif_plays_back_what_was_seen_and_for_as_long() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.gif");
        let (w, h) = (200, 80);
        let seen = moving(5, w, h);
        let mut times: Vec<_> = seen.iter().cloned().zip((0..).map(|i| Duration::from_millis(80 * i))).collect();
        // Nothing moved here: no picture of its own.
        times.push((seen[4].clone(), Duration::from_millis(400)));
        times.push((Vec::new(), Duration::from_millis(1000)));
        write_gif(std::fs::File::create(&path).unwrap(), w, h, GIF_SIDE, times.into_iter()).unwrap();
        // Read again, it gives the same pictures at the same times.
        let again: Vec<_> = Frames::open(&path, Duration::ZERO).unwrap().collect();
        assert_eq!(again.len(), 6);
        assert!((0..5).all(|i| picture(&again[i].0, w, h) == picture(&seen[i], w, h)));
        assert_eq!((again[1].1, again[5].0.len(), again[5].1), (Duration::from_millis(80), 0, Duration::from_millis(1000)));
        // Further apart there are fewer, but the last look and the length stay.
        let fewer: Vec<_> = Frames::open(&path, Duration::from_millis(200)).unwrap().collect();
        assert!(fewer.len() < 6 && fewer.last().unwrap().1 == Duration::from_millis(1000));
        assert!(picture(&fewer[fewer.len() - 2].0, w, h) == picture(&seen[4], w, h));

        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut read = options.read_info(std::fs::File::open(&path).unwrap()).unwrap();
        let mut screen = vec![0u8; (w * h * 4) as usize];
        let (mut count, mut long) = (0, 0);
        while let Some(frame) = read.read_next_frame().unwrap() {
            for (i, pixel) in frame.buffer.as_chunks::<4>().0.iter().enumerate() {
                if pixel[3] != 0 {
                    let (x, y) = (i as u32 % u32::from(frame.width) + u32::from(frame.left), i as u32 / u32::from(frame.width) + u32::from(frame.top));
                    screen[((y * w + x) * 4) as usize..][..4].copy_from_slice(pixel);
                }
            }
            assert!(screen == picture(&seen[count], w, h).into_raw(), "picture {count}");
            count += 1;
            long += frame.delay;
        }
        assert_eq!((count, long), (5, 100));
    }

    #[test]
    fn a_gif_is_made_to_fit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.gif");
        let (w, h) = (480, 300);
        // Noise, which hardly packs.
        let mut seed = 7u32;
        let mut noise = || (0..w * h).flat_map(|_| { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); let v = (seed >> 16) as u8; [v, v / 2, 255 - v, 255] }).collect::<Vec<u8>>();
        let mut pictures: Vec<_> = (0..12).map(|i| (noise(), Duration::from_millis(100 * i))).collect();
        pictures.push((Vec::new(), Duration::from_millis(1200)));
        write_gif(std::fs::File::create(&path).unwrap(), w, h, GIF_SIDE, pictures.into_iter()).unwrap();
        let before = std::fs::metadata(&path).unwrap().len() as usize;
        let (made, look, gw, gh) = smaller(&path, before / 6).unwrap();
        assert!(made.len() < before / 6 && gw < w && gh < h, "{before} {} {gw}x{gh}", made.len());
        assert_eq!(look.dimensions(), (w, h));
        let small = dir.path().join("small.gif");
        std::fs::write(&small, &made).unwrap();
        assert_eq!(Frames::open(&small, Duration::ZERO).unwrap().last().unwrap().1, Duration::from_millis(1200));
        assert!(smaller(&path, before + 1).is_err() && smaller(&path, 900).is_err());
    }

    /// Writes a real MP4 with Windows' encoder. Left out where there is none, as on N editions.
    #[test]
    fn a_video_is_written_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = std::env::var_os("BLINK_VIDEO_OUT").map_or(dir.path().join("a.mp4"), PathBuf::from);
        let (w, h) = (322, 182);
        let film = match Film::open(&path, w, h, true) {
            Err(message) if message == NO_ENCODER => return println!("no encoder here"),
            film => film.unwrap(),
        };
        let mut planes = vec![0; (w * h * 3 / 2) as usize];
        for (n, seen) in moving(60, w, h).iter().enumerate() {
            to_nv12(seen, w as usize, &mut planes);
            film.add(&planes, n as u64).unwrap();
            // A quiet 440 hertz tone.
            let from = n as u64 * 1600;
            let tone = |i: u64| ((i as f32 / hear::RATE as f32 * 440. * std::f32::consts::TAU).sin() * 3000.) as i16;
            film.add_sound((from, (from..from + 1600).map(|i| [tone(i); 2]).collect())).unwrap();
        }
        film.close().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(&bytes[4..8] == b"ftyp" && bytes.windows(4).any(|part| part == b"moov") && bytes.windows(4).any(|part| part == b"avc1"));
        assert!(bytes.windows(4).any(|part| part == b"mp4a"));
    }

    /// Cuts a real MP4 and looks at what is left.
    #[test]
    fn a_video_is_cut_where_it_was_asked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("whole.mp4");
        let (w, h) = (322, 182);
        let film = match Film::open(&path, w, h, true) {
            Err(message) if message == NO_ENCODER => return println!("no encoder here"),
            film => film.unwrap(),
        };
        // Four seconds, each a brightness of its own; a tone only in the third.
        let grey = |second: u64| 40 + 50 * second as u8;
        for n in 0..120u64 {
            let mut planes = vec![128; (w * h * 3 / 2) as usize];
            planes[..(w * h) as usize].fill(grey(n / 30));
            film.add(&planes, n).unwrap();
            let tone = |i: u64| if n / 30 == 2 { ((i as f32 / hear::RATE as f32 * 440. * std::f32::consts::TAU).sin() * 9000.) as i16 } else { 0 };
            film.add_sound((n * 1600, (n * 1600..(n + 1) * 1600).map(|i| [tone(i); 2]).collect())).unwrap();
        }
        film.close().unwrap();
        let light = |look: &RgbaImage| i32::from(look.get_pixel(100, 90).0[0]);
        let near = |look: &RgbaImage, second: u64| (light(look) - (i32::from(grey(second)) - 16) * 298 / 256).abs() < 8;
        let mut whole = Reel::open(&path).unwrap();
        assert!(whole.long().abs_diff(4000) < 60, "{}", whole.long());
        for (ms, second) in [(0, 0), (900, 0), (1500, 1), (3500, 3), (4000, 3), (2500, 2)] {
            let look = whole.look(ms).unwrap();
            assert!(look.dimensions() == (w, h) && near(&look, second), "at {ms}: {}", light(&look));
        }
        let (made, first) = cut(&path, 1500, 3500).unwrap();
        assert!(made != path && path.exists() && near(&first, 1), "first {}", light(&first));
        let mut short = Reel::open(&made).unwrap();
        assert!(short.long().abs_diff(2000) < 60, "{}", short.long());
        for (ms, second) in [(0, 1), (300, 1), (700, 2), (1300, 2), (1700, 3), (1990, 3)] {
            let look = short.look(ms).unwrap();
            assert!(near(&look, second), "cut at {ms}: {}", light(&look));
        }
        // The tone was from 2.0 to 3.0, so now it is from 0.5 to 1.5.
        let sound = reel::Sounds::file(&made).unwrap();
        let mut heard = vec![0u16; 2100];
        while let Some((moments, at)) = sound.next() {
            for (i, moment) in moments.iter().enumerate() {
                let ms = (at / 10_000) as usize + i / 48;
                if let Some(spot) = heard.get_mut(ms) {
                    *spot = (*spot).max(moment[0].unsigned_abs());
                }
            }
        }
        let loud = |from: usize, to: usize| *heard[from..to].iter().max().unwrap();
        assert!(loud(0, 440) < 500 && loud(700, 1300) > 5000 && loud(1560, 1950) < 500, "{} {} {}", loud(0, 440), loud(700, 1300), loud(1560, 1950));
    }

    #[test]
    fn a_gif_is_cut_where_it_was_asked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("whole.gif");
        let (w, h) = (200, 80);
        let seen = moving(5, w, h);
        let times = seen.iter().cloned().zip((0..).map(|i| Duration::from_millis(500 * i))).chain([(Vec::new(), Duration::from_millis(2500))]);
        write_gif(std::fs::File::create(&path).unwrap(), w, h, GIF_SIDE, times).unwrap();
        let mut whole = Reel::open(&path).unwrap();
        assert!(whole.long() == 2500 && whole.look(700).unwrap() == picture(&seen[1], w, h) && whole.look(2500).unwrap() == picture(&seen[4], w, h));
        let (made, first) = cut(&path, 700, 1800).unwrap();
        assert!(first == picture(&seen[1], w, h));
        let left: Vec<_> = Frames::open(&made, Duration::ZERO).unwrap().map(|(look, at)| (look, at.as_millis())).collect();
        assert_eq!(left.iter().map(|part| part.1).collect::<Vec<_>>(), [0, 300, 800, 1100]);
        assert!((0..3).all(|i| picture(&left[i].0, w, h) == picture(&seen[i + 1], w, h)));
    }

    #[test]
    fn a_picture_comes_back_from_the_video_colours() {
        for bgr in [[0, 0, 0], [255, 255, 255], [0, 0, 255], [40, 180, 90], [200, 60, 20]] {
            let bgra: Vec<u8> = (0..4).flat_map(|_| [bgr[0], bgr[1], bgr[2], 255]).collect();
            let mut planes = [0; 6];
            to_nv12(&bgra, 2, &mut planes);
            let [r, g, b, _] = from_nv12(&planes, 2, 2, true).get_pixel(1, 1).0;
            assert!(b.abs_diff(bgr[0]) < 6 && g.abs_diff(bgr[1]) < 6 && r.abs_diff(bgr[2]) < 6, "{bgr:?} {r} {g} {b}");
        }
    }

    /// Records a corner of the real screen with what the PC plays, with a pause in the middle.
    /// Run by hand: it needs a screen and a speaker. BLINK_FILM_OUT is where the file goes.
    #[test]
    fn a_real_recording_has_sound_and_leaves_the_pause_out() {
        let Some(path) = std::env::var_os("BLINK_FILM_OUT").map(PathBuf::from) else { return };
        SOUND.store(true, Ordering::Release);
        let mut eye = Eye::new(rect(0, 0, 640, 360)).unwrap();
        let hand = std::thread::spawn(|| {
            for (wait, paused) in [(1500, true), (2000, false), (1500, false)] {
                std::thread::sleep(Duration::from_millis(wait));
                PAUSE.store(paused, Ordering::Release);
            }
            STOP.store(true, Ordering::Release);
        });
        film_video(&mut eye, &path).unwrap();
        hand.join().unwrap();
        SOUND.store(false, Ordering::Release);
    }

    /// Every size people record, in every way Blink asks for the encoder.
    #[test]
    fn a_video_can_be_any_size() {
        let dir = tempfile::tempdir().unwrap();
        if Film::open(&dir.path().join("a.mp4"), 322, 182, false).is_err_and(|message| message == NO_ENCODER) {
            return println!("no encoder here");
        }
        for (w, h) in [(64, 64), (1280, 720), (1920, 1080), (1080, 1920), (2560, 1440), (3440, 1440), (4096, 2304)] {
            let planes = vec![128; (w * h * 3 / 2) as usize];
            let write = |film: Film| (0..4).try_for_each(|n| film.add(&planes, n)).and_then(|()| film.close());
            for how in [Try::Best, Try::Plain, Try::Card] {
                let path = dir.path().join(format!("{w}x{h}-{how:?}.mp4"));
                println!("{w}x{h} {how:?}: {:?}", Film::open_as(&path, w, h, false, how).and_then(write));
            }
            let path = dir.path().join(format!("{w}x{h}.mp4"));
            Film::open(&path, w, h, false).and_then(write).unwrap();
        }
    }
}
