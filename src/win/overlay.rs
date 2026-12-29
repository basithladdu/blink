//! The capture screen: a borderless window over every monitor showing the frozen desktop. Selection
//! logic lives in `crate::selector`; this draws it with GDI and routes Win32 input to it.

use super::*;
use chrome::Tool;
use std::sync::Arc;

/// Selection outline and snap highlight: Blink's yellow (#fbb518).
pub(super) const ACCENT: [u8; 3] = [0xfb, 0xb5, 0x18];

/// One selection: its rectangle, and for Freehand the line drawn, else empty.
#[derive(Clone)]
struct Area {
    rect: RECT,
    line: Vec<Point>,
}

pub(super) struct Overlay {
    pub(super) desktop: RECT,
    pub(super) original: pixels::Screenshot,
    pub(super) frame: pixels::CaptureFrame,
    /// The selection, highlight, keys and buttons (shared with the other platforms).
    pub(super) sel: Selector,
    /// Where the action bar is, and the scale of the monitor it is on (set by `place_actions`).
    pub(super) actions: RECT,
    pub(super) bar_scale: f32,
    pub(super) buttons: chrome::Buttons,
    /// What finishing the selection does at once (with `sel.instant`).
    pub(super) quick: settings::QuickActions,
    pub(super) paint_stats: crate::debug::FrameStats,
    focus_prompt: Option<(Point, chrome::Sprite)>,
    /// Selections already added to this multi-screenshot, and what to do next.
    shots: Vec<Area>,
    /// The kinds of screenshot along the top: which, where, and the one in use.
    tools: Vec<Tool>,
    tools_at: Point,
    tools_scale: f32,
    tools_art: Arc<chrome::Sprite>,
    tool_hot: Option<usize>,
    tool_pressed: Option<usize>,
    mode: Tool,
    /// Each selection is added and the screen stays open, until Enter.
    several: bool,
    /// The window in front is a web browser.
    browser: bool,
    /// The line drawn with Freehand, and whether it is being drawn now.
    line: Vec<Point>,
    drawing: bool,
    /// Snapping and the magnifier as saved: Freehand turns both off for itself.
    saved: Toggles,
    hint: Option<(Point, chrome::Sprite)>,
    pub(super) painted_guides: Option<[Rect; 2]>,
}

/// Size-optimized builds do not vectorize this full-screen loop. SSE2 is baseline on x64.
#[cfg(target_arch = "x86_64")]
fn dim_row(original: &[u8], dimmed: &mut [u8]) {
    use std::arch::x86_64::*;

    let (source, tail) = original.as_chunks::<16>();
    let (destination, rest) = dimmed.as_chunks_mut::<16>();
    unsafe {
        let zero = _mm_setzero_si128();
        let factor = _mm_set1_epi16(230);
        let one = _mm_set1_epi16(1);
        let scale = |channels| {
            let products = _mm_mullo_epi16(channels, factor);
            // This computes floor(x / 255) exactly over the range of the products.
            _mm_srli_epi16::<8>(_mm_add_epi16(_mm_add_epi16(products, one), _mm_srli_epi16::<8>(products)))
        };
        for (input, output) in source.iter().zip(destination) {
            let bytes = _mm_loadu_si128(input.as_ptr().cast());
            let low = scale(_mm_unpacklo_epi8(bytes, zero));
            let high = scale(_mm_unpackhi_epi8(bytes, zero));
            _mm_storeu_si128(output.as_mut_ptr().cast(), _mm_packus_epi16(low, high));
        }
    }
    for (&channel, dst) in tail.iter().zip(rest) {
        *dst = (u16::from(channel) * 230 / 255) as u8;
    }
}

/// Dim two BGRA pixels at a time. BI_RGB ignores alpha, so every channel uses the same scale.
#[cfg(not(target_arch = "x86_64"))]
fn dim_row(original: &[u8], dimmed: &mut [u8]) {
    // Four 16-bit lanes hold the products without carrying into neighboring channels.
    const LOW_BYTES: u64 = 0x00ff_00ff_00ff_00ff;
    fn scale(lanes: u64) -> u64 {
        let products = lanes * 230;
        // For these products, (x + 1 + (x >> 8)) >> 8 is exactly x / 255.
        ((products + 0x0001_0001_0001_0001 + ((products >> 8) & LOW_BYTES)) >> 8) & LOW_BYTES
    }

    let (pairs, last_pixel) = original.as_chunks::<8>();
    let (blocks, tail) = dimmed.as_chunks_mut::<8>();
    for (pair, block) in pairs.iter().zip(blocks) {
        let word = u64::from_ne_bytes(*pair);
        *block = (scale(word & LOW_BYTES) | (scale((word >> 8) & LOW_BYTES) << 8)).to_ne_bytes();
    }
    for (&channel, dst) in last_pixel.iter().zip(tail) {
        *dst = (u16::from(channel) * 230 / 255) as u8;
    }
}

fn paint_background(original: &[u8], pixels: &mut [u8], stride: usize, area: RECT, clear: RECT) {
    let left = area.left as usize * 4;
    let right = area.right as usize * 4;
    let contiguous_clear = clear.left == 0 && clear.right as usize * 4 == stride;
    if contiguous_clear {
        // Full-width rows form one span. A single copy lets the runtime stream large images
        // instead of selecting its small-copy path separately for every row.
        let span = clear.top as usize * stride..clear.bottom as usize * stride;
        pixels[span.clone()].copy_from_slice(&original[span]);
    }
    for y in area.top..area.bottom {
        let is_clear = y >= clear.top && y < clear.bottom;
        if contiguous_clear && is_clear {
            continue;
        }
        let start = y as usize * stride;
        let row = start + left..start + right;
        let original_row = &original[row.clone()];
        let output_row = &mut pixels[row];
        if is_clear {
            let clear_left = clear.left as usize * 4 - left;
            let clear_right = clear.right as usize * 4 - left;
            dim_row(&original_row[..clear_left], &mut output_row[..clear_left]);
            output_row[clear_left..clear_right].copy_from_slice(&original_row[clear_left..clear_right]);
            dim_row(&original_row[clear_right..], &mut output_row[clear_right..]);
        } else {
            dim_row(original_row, output_row);
        }
    }
}

impl Overlay {
    pub(super) fn new(desktop: RECT, original: pixels::Screenshot, targets: Vec<RECT>, last: Option<RECT>, slop: i32, saved: &settings::Settings) -> Option<Self> {
        let size = (desktop.right - desktop.left, desktop.bottom - desktop.top);
        let frame = pixels::CaptureFrame::new(size.0 as u32, size.1 as u32)?;
        let buttons = if saved.icon_only { chrome::Buttons::IconOnly } else { chrome::Buttons::Labeled };
        Some(Self {
            desktop,
            original,
            frame,
            sel: Selector::with(size, targets.into_iter().map(to_rect).collect(), last.map(to_rect), slop, saved.into()),
            actions: RECT::default(),
            bar_scale: 1.,
            buttons,
            quick: settings::QuickActions::default(),
            paint_stats: crate::debug::FrameStats::new("win.paint"),
            focus_prompt: None,
            shots: Vec::new(),
            hint: None,
            tools: Vec::new(),
            tools_at: Point(0, 0),
            tools_scale: 1.,
            tools_art: chrome::tools(1., &[Tool::Area], &[], None),
            tool_hot: None,
            tool_pressed: None,
            mode: Tool::Area,
            several: false,
            browser: false,
            line: Vec::new(),
            drawing: false,
            saved: saved.into(),
            painted_guides: None,
        })
    }

    /// Puts the strip of tools at the top of the monitor the pointer is on.
    fn place_tools(&mut self, at: Point) {
        // Only offered over a browser, so the strip stays short everywhere else.
        let screens = unsafe { GetSystemMetrics(SM_CMONITORS) };
        self.tools = [Tool::Area, Tool::Free, Tool::Screen, Tool::All, Tool::Again, Tool::Page, Tool::Long, Tool::Words, Tool::Record, Tool::Several, Tool::Delay, Tool::Close]
            .into_iter()
            .filter(|tool| match tool {
                Tool::All => screens > 1,
                Tool::Again => self.sel.has_last(),
                Tool::Page => self.browser,
                _ => true,
            })
            .collect();
        let work = monitor_work_area(self.screen_at(at)).unwrap_or(self.desktop);
        self.tools_scale = self.scale_at(at);
        self.draw_tools();
        let x = work.left - self.desktop.left + ((work.right - work.left - self.tools_art.width as i32) / 2).max(0);
        self.tools_at = Point(x, work.top - self.desktop.top + (20. * self.tools_scale).round() as i32);
    }

    /// Switches the kind of screenshot, with what it needs on or off and its hint.
    fn set_mode(&mut self, mode: Tool) {
        self.mode = mode;
        self.line.clear();
        let free = mode == Tool::Free;
        self.sel.toggles.snap = !free && (self.saved.snap || matches!(mode, Tool::Long | Tool::Wide | Tool::Record));
        self.sel.toggles.loupe = !free && self.saved.loupe;
        self.sel.toggles.guides = !free && self.saved.guides;
        self.sel.instant = self.quick.any() || self.several || matches!(mode, Tool::Long | Tool::Wide | Tool::Words | Tool::Record);
        self.hint = None;
        if mode == Tool::Long {
            self.several = false;
            self.set_hint(chrome::long_hint);
        } else if mode == Tool::Wide {
            self.several = false;
            self.set_hint(chrome::wide_hint);
        } else if mode == Tool::Words {
            self.several = false;
            self.set_hint(chrome::words_hint);
        } else if mode == Tool::Record {
            self.several = false;
            self.set_hint(chrome::record_hint);
        } else if self.several {
            self.set_hint(chrome::several_hint);
        }
        self.draw_tools();
    }

    fn draw_tools(&mut self) {
        let mode = if self.mode == Tool::Wide { Tool::Long } else { self.mode };
        let on: &[Tool] = if self.several { &[mode, Tool::Several] } else { &[mode] };
        self.tools_art = chrome::tools(self.tools_scale, &self.tools, on, self.tool_hot);
    }

    fn tools_shown(&self) -> bool {
        !self.sel.selected && !self.sel.dragging && !self.drawing
    }

    fn tools_rect(&self) -> RECT {
        rect(self.tools_at.0, self.tools_at.1, self.tools_art.width as i32, self.tools_art.height as i32)
    }

    /// The tool under `p`, while the strip shows.
    pub(super) fn tool_at(&self, p: Point) -> Option<usize> {
        if !self.tools_shown() {
            return None;
        }
        chrome::tool_at(self.tools_scale, &self.tools, (p.0 - self.tools_at.0, p.1 - self.tools_at.1))
    }

    /// Shows `art` centred under the strip.
    fn set_hint(&mut self, art: impl Fn(f32) -> chrome::Sprite) {
        let hint = art(self.tools_scale);
        let strip = self.tools_rect();
        let x = ((strip.left + strip.right - hint.width as i32) / 2).max(0);
        self.hint = Some((Point(x, strip.bottom + (10. * self.tools_scale).round() as i32), hint));
    }

    /// The current selection, with the drawn line moved along if the selection was.
    fn area(&self) -> Area {
        let rect = self.selection();
        let line = match bounds(&self.line) {
            Some(b) if self.mode == Tool::Free && b.right - b.left == rect.right - rect.left && b.bottom - b.top == rect.bottom - rect.top => {
                let (dx, dy) = (rect.left - b.left, rect.top - b.top);
                self.line.iter().map(|p| Point(p.0 + dx, p.1 + dy)).collect()
            }
            _ => Vec::new(),
        };
        Area { rect, line }
    }

    pub(super) fn draw_scene(&mut self, area: RECT) {
        let live = self.sel.live().map(from_rect);
        self.draw_background(area, live);
        for (i, area) in self.shots.iter().enumerate() {
            let shot = area.rect;
            if area.line.is_empty() {
                outline_shot(self.frame.dc, self, shot);
            } else {
                draw_line(self.frame.dc, self, &area.line, true);
            }
            let number = chrome::badge(self.scale_at(Point(shot.left, shot.top)), &(i + 1).to_string());
            pixels::blend(self.frame.dc, shot.left + 6, shot.top + 6, &number);
        }
        self.painted_guides = self.sel.guides();
        if let Some(lines) = self.painted_guides {
            for line in lines {
                fill(self.frame.dc, from_rect(line), ACCENT);
            }
        }
        if let Some(live) = live {
            paint_selection(self.frame.dc, self, live);
        }
        if !self.sel.selected && self.sel.toggles.loupe {
            paint_loupe(self.frame.dc, self);
        }
        if self.drawing {
            draw_line(self.frame.dc, self, &self.line, false);
        }
        if self.tools_shown() {
            pixels::blend(self.frame.dc, self.tools_at.0, self.tools_at.1, &self.tools_art);
            if let Some((at, hint)) = &self.hint {
                pixels::blend(self.frame.dc, at.0, at.1, hint);
            }
        }
        if let Some((at, prompt)) = &self.focus_prompt {
            pixels::blend(self.frame.dc, at.0, at.1, prompt);
        }
    }

    fn draw_background(&mut self, area: RECT, live: Option<RECT>) {
        let _span = crate::debug::span("win.draw_background");
        let stride = self.width() as usize * 4;
        let mut clear = RECT::default();
        if let Some(live) = live {
            unsafe { IntersectRect(&mut clear, &area, &live) };
        }
        paint_background(&self.original, self.frame.pixels_mut(), stride, area, clear);
        for shot in &self.shots {
            let mut lit = RECT::default();
            if unsafe { IntersectRect(&mut lit, &area, &shot.rect) } != 0 {
                for y in lit.top as usize..lit.bottom as usize {
                    let row = y * stride + lit.left as usize * 4..y * stride + lit.right as usize * 4;
                    self.frame.pixels_mut()[row.clone()].copy_from_slice(&self.original[row]);
                }
            }
        }
    }

    /// The display scale of the monitor under `p` (overlay coordinates). The capture screen
    /// spans every monitor, and with mixed scaling (a 150% laptop beside a 100% monitor) each
    /// piece of chrome must be sized for the monitor it is drawn on, not for the window.
    pub(super) fn scale_at(&self, p: Point) -> f32 {
        let mut dpi = (96u32, 96u32);
        unsafe {
            let monitor = MonitorFromPoint(
                self.screen_at(p),
                MONITOR_DEFAULTTONEAREST,
            );
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi.0, &mut dpi.1);
        }
        dpi.0.max(96) as f32 / 96.
    }

    /// The action button under `p`, while the bar shows.
    pub(super) fn button_at(&self, Point(x, y): Point) -> Option<usize> {
        if !self.sel.selected {
            return None;
        }
        chrome::BarLayout::at(
            (self.actions.left, self.actions.top),
            (self.actions.right - self.actions.left, self.actions.bottom - self.actions.top),
            self.buttons,
            self.bar_scale,
        )
        .button_at((x, y))
    }

    pub(super) fn selection(&self) -> RECT {
        from_rect(self.sel.rect())
    }

    fn screen_at(&self, Point(x, y): Point) -> POINT {
        POINT { x: self.desktop.left + x, y: self.desktop.top + y }
    }

    // The exclusive corner can be on the next monitor.
    fn selection_end(&self) -> Point {
        let r = self.selection();
        Point(r.right - 1, r.bottom - 1)
    }

    pub(super) fn crop(&self) -> RgbaImage {
        self.crop_of(&self.area())
    }

    fn crop_of(&self, area: &Area) -> RgbaImage {
        let r = area.rect;
        let span = crate::debug::span("win.crop");
        let stride = self.width() as usize * 4;
        let width = (r.right - r.left) as u32;
        let height = (r.bottom - r.top) as u32;
        let mut pixels = Vec::with_capacity(width as usize * height as usize);
        for y in r.top as usize..r.bottom as usize {
            let start = y * stride + r.left as usize * 4;
            let row = &self.original[start..start + width as usize * 4];
            pixels.extend(row.as_chunks::<4>().0.iter().map(|&[b, g, r, _]| [r, g, b, 255]));
        }
        let mut image = RgbaImage::from_raw(width, height, pixels.into_flattened()).unwrap();
        cut_out(&mut image, &area.line, (r.left, r.top));
        span.finish_with(|| format!("{width}x{height}"));
        image
    }

    fn editor_handoff(&self, previous: HWND) -> Handoff {
        let anchor = self.screen_at(self.selection_end());
        Handoff {
            image: self.crop(),
            name: crate::protocol::CAPTURE.to_owned(),
            anchor: (anchor.x, anchor.y),
            previous: previous as isize,
        }
    }

    pub(super) fn width(&self) -> u32 {
        (self.desktop.right - self.desktop.left) as u32
    }

    pub(super) fn height(&self) -> u32 {
        (self.desktop.bottom - self.desktop.top) as u32
    }

    /// Puts the action bar under the selection (see `chrome::place_bar`), inside the work area of
    /// the monitor the selection ends on and sized for that monitor's scale.
    pub(super) fn place_actions(&mut self) {
        let r = self.selection();
        let end = self.selection_end();
        let work = monitor_work_area(self.screen_at(end)).unwrap_or(self.desktop);
        let scale = self.scale_at(end);
        self.bar_scale = scale;
        let area = [
            work.left - self.desktop.left,
            work.top - self.desktop.top,
            work.right - self.desktop.left,
            work.bottom - self.desktop.top,
        ];
        let layout = chrome::BarLayout::place(to_rect(r), area, self.buttons, scale);
        self.actions = rect(layout.origin.0, layout.origin.1, layout.size.0, layout.size.1);
    }
}

/// The rectangle around `line`.
fn bounds(line: &[Point]) -> Option<RECT> {
    let first = line.first()?;
    Some(line.iter().fold(RECT { left: first.0, top: first.1, right: first.0, bottom: first.1 }, |r, p| RECT {
        left: r.left.min(p.0),
        top: r.top.min(p.1),
        right: r.right.max(p.0),
        bottom: r.bottom.max(p.1),
    }))
}

/// Clears everything outside the closed `line`. White under the transparency, for the apps that
/// ignore it.
fn cut_out(image: &mut RgbaImage, line: &[Point], origin: (i32, i32)) {
    if line.len() < 3 {
        return;
    }
    let width = image.width() as usize;
    for (y, row) in image.chunks_exact_mut(width * 4).enumerate() {
        let level = (y as i32 + origin.1) as f32 + 0.5;
        // Where the line crosses this row, and in which direction.
        let mut crossings: Vec<(f32, i32)> = (0..line.len())
            .filter_map(|i| {
                let (a, b) = (line[i], line[(i + 1) % line.len()]);
                let (ay, by) = (a.1 as f32, b.1 as f32);
                if (ay <= level) == (by <= level) {
                    return None;
                }
                let x = a.0 as f32 + (level - ay) / (by - ay) * (b.0 - a.0) as f32;
                Some((x - origin.0 as f32, if by > ay { 1 } else { -1 }))
            })
            .collect();
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut next, mut inside) = (0, 0);
        for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
            while next < crossings.len() && crossings[next].0 <= x as f32 + 0.5 {
                inside += crossings[next].1;
                next += 1;
            }
            if inside == 0 {
                pixel.copy_from_slice(&[255, 255, 255, 0]);
            }
        }
    }
}

#[test]
fn freehand_keeps_only_what_is_inside_the_line() {
    let mut image = RgbaImage::from_pixel(10, 10, image::Rgba([1, 2, 3, 255]));
    // A triangle with its corner at the bottom left, drawn at (100, 200) on the screen.
    cut_out(&mut image, &[Point(100, 200), Point(110, 210), Point(100, 210)], (100, 200));
    assert_eq!(image.get_pixel(1, 8).0, [1, 2, 3, 255]);
    assert_eq!(image.get_pixel(8, 1).0, [255, 255, 255, 0]);
    // A loop drawn over itself has no hole.
    let square = [Point(0, 0), Point(10, 0), Point(10, 10), Point(0, 10)];
    let mut image = RgbaImage::from_pixel(10, 10, image::Rgba([1, 2, 3, 255]));
    cut_out(&mut image, &[square, square].concat(), (0, 0));
    assert!(image.pixels().all(|p| p.0[3] == 255));
}

/// The line drawn with Freehand; `closed` joins its ends.
fn draw_line(dc: HDC, overlay: &Overlay, line: &[Point], closed: bool) {
    let Some(&first) = line.first() else { return };
    let points: Vec<POINT> = line.iter().copied().chain(closed.then_some(first)).map(|p| POINT { x: p.0, y: p.1 }).collect();
    let width = (2. * overlay.scale_at(first)).round() as i32;
    unsafe {
        let pen = CreatePen(PS_SOLID, width, color(ACCENT));
        let old = SelectObject(dc, pen);
        Polyline(dc, points.as_ptr(), points.len() as i32);
        SelectObject(dc, old);
        DeleteObject(pen);
    }
}

pub(super) fn to_rect(r: RECT) -> Rect {
    [r.left, r.top, r.right, r.bottom]
}

pub(super) fn from_rect(r: Rect) -> RECT {
    RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] }
}

/// Timer on the tray window that fires the capture once the countdown window is gone.
pub(super) const CAPTURE_TIMER: usize = 8;

/// Keep a hidden HWND ready without retaining an old full-screen layered bitmap.
pub(super) fn prepare_overlay_window() {
    if APP.with(|app| !app.borrow().hidden_overlay.is_null()) {
        return;
    }
    let hwnd = unsafe {
        window(
            OVERLAY,
            w!("Blink selection"),
            WS_POPUP,
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            rect(0, 0, 1, 1),
        )
    };
    if !hwnd.is_null() {
        // Selection uses shortcuts, not text composition. Keep IME activation out of
        // this window's focus path without changing editor or settings input contexts.
        unsafe { windows_sys::Win32::UI::Input::Ime::ImmAssociateContext(hwnd, null_mut()) };
    }
    APP.with(|app| app.borrow_mut().hidden_overlay = hwnd);
}

/// A shortcut was pressed, or Capture chosen in the tray (which counts as the main shortcut):
/// wait out the saved delay, then capture.
pub(super) fn start_capture(trigger: settings::Trigger) {
    // The same keys end a recording.
    if rec::active() {
        return rec::stop();
    }
    let (quick, delay) = APP.with(|app| {
        let app = app.borrow();
        (app.capture_settings.quick_actions(trigger), app.capture_settings.delay)
    });
    begin_countdown(quick, delay);
}

/// Opens the capture screen with `tool` already picked, as if its button had been clicked.
pub(super) fn start_with(tool: Tool) {
    if rec::active() {
        return rec::stop();
    }
    // Copied like a click on the strip: a quick-copy setting must not skip the tool.
    capture(settings::QuickActions::default());
    let hwnd = APP.with(|app| app.borrow().overlay.as_ref().map(|_| app.borrow().window));
    if let Some(hwnd) = hwnd {
        use_tool(hwnd, tool);
    }
}

pub(super) fn start_delayed_capture(seconds: u8) {
    let quick = APP.with(|app| app.borrow().capture_settings.quick_actions(settings::Trigger::Main));
    begin_countdown(quick, seconds);
}

/// Captures after `seconds`, counting down by the pointer; at 0, captures at once.
fn begin_countdown(quick: settings::QuickActions, seconds: u8) {
    if !idle() || APP.with(|app| app.borrow().countdown.is_some()) {
        return;
    }
    if seconds == 0 {
        return capture(quick);
    }
    let window = unsafe {
        window(
            COUNTDOWN,
            w!("Blink countdown"),
            WS_POPUP,
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            rect(0, 0, 1, 1),
        )
    };
    let tray = APP.with(|app| app.borrow().tray);
    if window.is_null() || unsafe { SetTimer(tray, DELAY_TIMER, 1000, None) } == 0 {
        if !window.is_null() {
            unsafe { DestroyWindow(window) };
        }
        alert(tray, "Could not start the capture countdown.");
        return;
    }
    APP.with(|app| app.borrow_mut().countdown = Some((quick, seconds, window)));
    show_countdown(window, seconds);
    unsafe {
        ShowWindow(window, SW_SHOWNOACTIVATE);
    }
}

/// Draws the seconds left just below-right of the pointer, sized for its monitor.
fn show_countdown(window: HWND, seconds: u8) {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) };
    let scale = dip_at(p, 1000) as f32 / 1000.;
    let gap = (20. * scale) as i32;
    pixels::show_layered(window, p.x + gap, p.y + gap, &chrome::countdown(scale, seconds));
}

/// One second of the countdown passed. At zero the countdown window closes first and the
/// capture follows a moment later, so the screenshot can't include it.
pub(super) fn countdown_tick(tray: HWND) {
    let Some((quick, left, window)) = APP.with(|app| app.borrow().countdown) else {
        unsafe { KillTimer(tray, DELAY_TIMER) };
        return;
    };
    if left == 0 {
        return; // A queued countdown tick can outlive KillTimer.
    }
    let left = left - 1;
    APP.with(|app| app.borrow_mut().countdown = Some((quick, left, window)));
    if left > 0 {
        return show_countdown(window, left);
    }
    unsafe {
        KillTimer(tray, DELAY_TIMER);
        DestroyWindow(window);
        // About five frames for the compositor to drop the window from the screen.
        if SetTimer(tray, CAPTURE_TIMER, 80, None) == 0 {
            APP.with(|app| app.borrow_mut().countdown = None);
            alert(tray, "Could not finish the capture countdown.");
        }
    }
}

/// Freezes the desktop and opens the capture screen. `quick`: what finishing the selection
/// does at once instead of showing the action bar.
pub(super) fn capture(quick: settings::QuickActions) {
    if !idle() {
        return;
    }
    // The last little picture must not be in the next screenshot.
    if thumb::pause() | unsay() | find::clear() {
        unsafe { DwmFlush() };
    }
    let previous = unsafe { GetForegroundWindow() };
    let mut title = [0u16; 256];
    let length = unsafe { GetWindowTextW(previous, title.as_mut_ptr(), title.len() as i32) }.max(0) as usize;
    *TITLE.lock().unwrap() = String::from_utf16_lossy(&title[..length]);
    let cursor = APP.with(|app| app.borrow().capture_settings.cursor);
    let capture_span = crate::debug::span("win.capture_desktop");
    let Some((desktop, original)) = pixels::capture(cursor) else {
        capture_span.finish_with(|| "failed".into());
        alert(null_mut(), "Could not capture the desktop.");
        return;
    };
    capture_span.finish_with(|| {
        format!(
            "{}x{} cursor={cursor}",
            desktop.right - desktop.left,
            desktop.bottom - desktop.top
        )
    });
    crate::trace("capture-done");
    prepare_overlay_window();
    let hwnd = APP.with(|app| std::mem::take(&mut app.borrow_mut().hidden_overlay));
    if hwnd.is_null() {
        alert(null_mut(), "Could not open the selection overlay.");
        return;
    }
    let targets_span = crate::debug::span("win.snap_targets");
    let targets = snap_targets(desktop);
    targets_span.finish_with(|| format!("targets={}", targets.len()));
    crate::trace("snap-targets-done");
    let overlay = APP.with(|app| {
        let app = app.borrow();
        // R repeats the last region only on the same desktop layout: coordinates mean nothing
        // across a change.
        let same = |d: &RECT| (d.left, d.top, d.right, d.bottom) == (desktop.left, desktop.top, desktop.right, desktop.bottom);
        let last = app.last_region.filter(|(d, _)| same(d)).map(|(_, r)| r);
        let slop = unsafe { dip_on_monitor(MonitorFromRect(&desktop, MONITOR_DEFAULTTONEAREST), 3) };
        let mut overlay = Overlay::new(desktop, original, targets, last, slop, &app.capture_settings)?;
        // The pointer may already be over a snap target when the window opens.
        // Paint its highlight and magnifier on the first frame, even if the mouse stays still.
        let mut pointer = POINT::default();
        unsafe { GetCursorPos(&mut pointer) };
        let at = Point(pointer.x - desktop.left, pointer.y - desktop.top);
        overlay.sel.pointer_move((at.0, at.1), None);
        overlay.browser = long::is_browser(previous);
        overlay.place_tools(at);
        overlay.sel.instant = quick.any();
        overlay.quick = quick;
        Some(overlay)
    });
    let Some(mut overlay) = overlay else {
        unsafe { DestroyWindow(hwnd) };
        alert(null_mut(), "Could not open the selection overlay.");
        return;
    };
    {
        let _span = crate::debug::span("win.prepare_overlay_frame");
        let area = rect(0, 0, overlay.width() as i32, overlay.height() as i32);
        overlay.draw_scene(area);
        let submit_span = crate::debug::span("win.submit_overlay_frame");
        let submitted = pixels::present_capture_frame(hwnd, overlay.frame.dc, desktop, None);
        drop(submit_span);
        if !submitted {
            unsafe { DestroyWindow(hwnd) };
            alert(null_mut(), "Could not open the selection overlay.");
            return;
        }
    }
    APP.with(|app| {
        let mut app = app.borrow_mut();
        app.window = hwnd;
        app.previous = previous;
        app.overlay = Some(overlay);
    });
    unsafe { ValidateRect(hwnd, null()); }
    let (shown, focused) = {
        let show_span = crate::debug::span("win.show_overlay");
        unsafe {
            let shown = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW) != 0;
            if shown {
                SetForegroundWindow(hwnd);
            }
            let focused = GetForegroundWindow() == hwnd;
            show_span.finish_with(|| format!(
                "hwnd={} shown={shown} focused={focused} foreground={}",
                hwnd as usize, GetForegroundWindow() as usize,
            ));
            (shown, focused)
        }
    };
    if !shown {
        close(hwnd, true);
        alert(null_mut(), "Could not open the selection overlay.");
        return;
    }
    if !focused {
        capture_activation(hwnd, false);
        crate::debug::mark("win.capture_focus_denied");
    }
    crate::trace("window-shown");
}

pub(super) fn capture_activation(hwnd: HWND, active: bool) {
    let dirty = APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.window != hwnd { return None; }
        let overlay = app.overlay.as_mut()?;
        if active {
            return overlay.focus_prompt.take().map(|(at, prompt)| {
                rect(at.0, at.1, prompt.width as i32, prompt.height as i32)
            });
        }
        if overlay.focus_prompt.is_some() { return None; }
        let at = Point(overlay.sel.cursor.0, overlay.sel.cursor.1);
        let work = monitor_work_area(overlay.screen_at(at)).unwrap_or(overlay.desktop);
        let scale = overlay.scale_at(at);
        let prompt = chrome::activation_prompt(scale);
        let x = work.left - overlay.desktop.left + ((work.right - work.left - prompt.width as i32) / 2).max(0);
        let y = overlay.tools_rect().bottom + (10. * scale).round() as i32;
        let dirty = rect(x, y, prompt.width as i32, prompt.height as i32);
        overlay.focus_prompt = Some((Point(x, y), prompt));
        Some(dirty)
    });
    if let Some(dirty) = dirty {
        unsafe { InvalidateRect(hwnd, &dirty, 0); }
    }
}

/// Visible top-level windows front to back, then the monitors, as overlay-relative rects. Taken
/// before the overlay opens, so the list is the desktop the screenshot shows.
pub(super) fn snap_targets(desktop: RECT) -> Vec<RECT> {
    unsafe extern "system" fn add_window(hwnd: HWND, list: LPARAM) -> windows_sys::core::BOOL {
        unsafe {
            let list = &mut *(list as *mut Vec<RECT>);
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                return 1;
            }
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                size_of::<u32>() as u32,
            );
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let mut class = [0u16; 16];
            let length = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
            let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
            // Hidden, minimized, cloaked (other virtual desktops, suspended apps) and
            // click-through windows are not what the pointer is over; the desktop itself is
            // covered by the monitor targets.
            if cloaked != 0
                || ex & WS_EX_TRANSPARENT != 0
                || class == "Progman"
                || class == "WorkerW"
            {
                return 1;
            }
            // The extended frame bounds leave out the invisible resize borders.
            let mut r = RECT::default();
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&mut r as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            ) != 0
            {
                GetWindowRect(hwnd, &mut r);
            }
            if r.right > r.left && r.bottom > r.top {
                add_children(hwnd, r, list);
                list.push(r);
            }
            1
        }
    }
    /// Visible child windows (a browser's page area, an editor's panes), deepest first and in
    /// z-order, clipped to their top-level window. Listing them ahead of their parents makes the
    /// hover test pick the innermost one under the pointer, as ShareX does. Tiny controls are
    /// skipped: they are rarely what anyone wants to capture and would make snapping jumpy.
    unsafe fn add_children(parent: HWND, clip: RECT, list: &mut Vec<RECT>) {
        unsafe {
            let mut child = GetWindow(parent, GW_CHILD);
            while !child.is_null() {
                let mut r = RECT::default();
                if IsWindowVisible(child) != 0 && GetWindowRect(child, &mut r) != 0 {
                    let r = RECT {
                        left: r.left.max(clip.left),
                        top: r.top.max(clip.top),
                        right: r.right.min(clip.right),
                        bottom: r.bottom.min(clip.bottom),
                    };
                    // A child that only repeats its parent's area (Chromium's full-window
                    // "Intermediate D3D Window") would shadow the smaller panes beside it.
                    let same = (r.left, r.top, r.right, r.bottom)
                        == (clip.left, clip.top, clip.right, clip.bottom);
                    if r.right - r.left >= 48 && r.bottom - r.top >= 48 && !same {
                        add_children(child, r, list);
                        list.push(r);
                    }
                }
                child = GetWindow(child, GW_HWNDNEXT);
            }
        }
    }
    unsafe extern "system" fn add_monitor(_: HMONITOR, _: HDC, r: *mut RECT, list: LPARAM) -> windows_sys::core::BOOL {
        unsafe { (*(list as *mut Vec<RECT>)).push(*r) };
        1
    }
    let mut list: Vec<RECT> = Vec::new();
    unsafe {
        EnumWindows(Some(add_window), &mut list as *mut _ as LPARAM);
        // add_window pushes each window's children before the window itself.
        EnumDisplayMonitors(null_mut(), null(), Some(add_monitor), &mut list as *mut _ as LPARAM);
    }
    list.into_iter()
        .filter_map(|r| {
            let clipped = RECT {
                left: r.left.max(desktop.left) - desktop.left,
                top: r.top.max(desktop.top) - desktop.top,
                right: r.right.min(desktop.right) - desktop.left,
                bottom: r.bottom.min(desktop.bottom) - desktop.top,
            };
            (clipped.right > clipped.left && clipped.bottom > clipped.top).then_some(clipped)
        })
        .collect()
}

/// Runs a capture-screen button on the selection.
/// The selection was made under quick copy or save: copy it and/or save it to the save folder
/// without a dialog, close, and say what happened.
fn quick_action(hwnd: HWND) {
    let (mode, several) = APP.with(|app| {
        app.borrow().overlay.as_ref().map_or((Tool::Area, false), |o| (o.mode, o.several || !o.shots.is_empty()))
    });
    match mode {
        Tool::Long => return long_page(hwnd, held(VK_SHIFT)),
        Tool::Wide => return long_page(hwnd, true),
        Tool::Words => return copy_words(hwnd),
        Tool::Record => return record_area(hwnd),
        _ => {}
    }
    if several {
        return add_shot(hwnd);
    }
    let Some((image, quick)) = APP.with(|app| {
        let mut app = app.borrow_mut();
        let overlay = app.overlay.as_ref().filter(|overlay| overlay.sel.selected)?;
        let taken = (overlay.crop(), overlay.quick);
        app.last_region = app.overlay.as_ref().map(|o| (o.desktop, o.selection()));
        Some(taken)
    }) else {
        return;
    };
    crate::sound::play(crate::sound::Cue::Shutter);
    let copied = quick.copy && copy(hwnd, &image);
    let saved = if quick.save { quick_save(hwnd, &image) } else { None };
    if !copied && saved.is_none() {
        return;
    }
    let target = close(hwnd, true);
    crate::sound::play(crate::sound::Cue::Done);
    let name = |path: &PathBuf| path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    match &saved {
        Some(path) if copied => notify_saved(&format!("Copied and saved {}", name(path)), path),
        Some(path) => notify_saved(&format!("Saved {}", name(path)), path),
        None => notify(&format!("Copied {} × {}", image.width(), image.height())),
    }
    after_shot(vec![image], saved.into_iter().collect(), copied, target);
}

/// Closes the capture screen and copies the words in the selection as text.
fn copy_words(hwnd: HWND) {
    let taken = APP.with(|app| {
        app.borrow().overlay.as_ref().filter(|overlay| overlay.sel.selected).map(|overlay| overlay.crop())
    });
    let Some(image) = taken else {
        return;
    };
    crate::sound::play(crate::sound::Cue::Shutter);
    close(hwnd, true);
    read_words(image);
}

/// Copies the words and QR codes in `image` as text, and says so.
fn read_words(image: RgbaImage) {
    let tray = APP.with(|app| app.borrow().tray) as usize;
    // Reading takes a moment, so it stays off this thread.
    run_worker(move || {
        let codes = crate::ocr::codes(&image);
        let covered: f32 = codes.iter().map(|(_, c)| (c[2] - c[0]) * (c[3] - c[1])).sum::<f32>() / (image.width() * image.height()) as f32;
        let link = codes.into_iter().map(|(text, _)| text).collect::<Vec<_>>().join("\n");
        // A box drawn round a QR code wants only what the code says.
        let read = if covered > 0.2 { Ok(String::new()) } else { crate::ocr::recognize(&image) };
        let read = if link.is_empty() {
            read
        } else {
            Ok(format!("{}\n{link}", read.unwrap_or_default()).trim().to_owned())
        };
        let message = match read {
            Ok(text) if !link.is_empty() && pixels::copy_text_from_worker(&text) => {
                // Copied, never opened: a code can hide a bad link.
                "QR code copied. Press Ctrl + V to paste what it says.".to_owned()
            }
            Ok(text) if text.is_empty() => "No words or QR code found there. Try a bigger box.".to_owned(),
            Ok(text) if pixels::copy_text_from_worker(&text) => "Copied. Press Ctrl + V to paste the words.".to_owned(),
            Ok(_) => "Could not copy the words. Try again.".to_owned(),
            Err(error) => error,
        };
        let message = Box::into_raw(Box::new(message));
        unsafe {
            // Always shown: nothing else on screen says that it worked.
            if PostMessageW(tray as HWND, NOTIFY, 1, message as isize) == 0 {
                drop(Box::from_raw(message));
            }
        }
    });
}

/// The selection in screen pixels.
fn selected_area() -> Option<RECT> {
    APP.with(|app| {
        let app = app.borrow();
        let overlay = app.overlay.as_ref()?;
        let r = overlay.selection();
        let (x, y) = (overlay.desktop.left, overlay.desktop.top);
        Some(RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y })
    })
}

/// Closes the capture screen and gets ready to record what is under the selection.
fn record_area(hwnd: HWND) {
    let area = selected_area();
    let target = close(hwnd, true);
    if let Some(area) = area {
        rec::choose(area, target);
    }
}

/// Closes the capture screen and scrolls what is under the selection, down or `sideways`.
fn long_page(hwnd: HWND, sideways: bool) {
    let area = selected_area();
    close(hwnd, true);
    if let Some(area) = area {
        if area.right - area.left < 60 || area.bottom - area.top < 60 {
            return notify_error("That is too small to scroll. Click the page itself.");
        }
        long::start(area, if sideways { long::Way::Side } else { long::Way::Down });
    }
}

/// Closes the capture screen, asks for a word and marks every place on this screen that has it.
fn find_word(hwnd: HWND) {
    let taken = APP.with(|app| {
        let app = app.borrow();
        let o = app.overlay.as_ref()?;
        let screen = monitor_info(o.screen_at(o.tools_at)).map_or(o.desktop, |info| info.rcMonitor);
        let (x, y) = (o.desktop.left, o.desktop.top);
        let rect = RECT { left: screen.left - x, top: screen.top - y, right: screen.right - x, bottom: screen.bottom - y };
        Some((o.crop_of(&Area { rect, line: Vec::new() }), screen))
    });
    let previous = close(hwnd, true);
    let Some((image, screen)) = taken else { return };
    let asked = more::question("Find a word on the screen", "The word, name or number to look for", "Find it");
    unsafe { SetForegroundWindow(previous) };
    if let Some(word) = asked {
        find::start(image, screen, word);
    }
}

/// A tool in the strip was clicked.
fn use_tool(hwnd: HWND, tool: Tool) {
    match tool {
        Tool::Delay => {
            let quick = APP.with(|app| app.borrow().overlay.as_ref().map(|o| o.quick)).unwrap_or_default();
            close(hwnd, true);
            return begin_countdown(quick, 3);
        }
        Tool::Screen | Tool::All | Tool::Again => {
            let response = APP.with(|app| {
                let mut app = app.borrow_mut();
                let overlay = app.overlay.as_mut()?;
                // "Record", then "Full screen", records the full screen.
                if overlay.mode != Tool::Record {
                    overlay.set_mode(Tool::Area);
                }
                Some(match tool {
                    Tool::Again => overlay.sel.key(Key::Repeat, Mods::default()),
                    Tool::All => {
                        let all = [0, 0, overlay.width() as i32, overlay.height() as i32];
                        overlay.sel.choose(all)
                    }
                    _ => {
                        let screen = monitor_info(overlay.screen_at(overlay.tools_at)).map_or(overlay.desktop, |info| info.rcMonitor);
                        let (x, y) = (overlay.desktop.left, overlay.desktop.top);
                        overlay.sel.choose([screen.left - x, screen.top - y, screen.right - x, screen.bottom - y])
                    }
                })
            });
            if let Some(response) = response {
                respond(hwnd, response, Point(0, 0));
            }
        }
        Tool::Several => toggle_several(hwnd),
        Tool::Find => find_word(hwnd),
        Tool::Close => {
            close(hwnd, true);
        }
        Tool::Page => {
            let browser = close(hwnd, true);
            match long::page_area(browser) {
                Some(area) => long::start(area, long::Way::Whole),
                None => notify_error("That is too small to scroll. Click the page itself."),
            }
        }
        _ => {
            APP.with(|app| {
                if let Some(overlay) = app.borrow_mut().overlay.as_mut() {
                    overlay.set_mode(tool);
                }
            });
            repaint(hwnd);
        }
    }
}

fn toggle_several(hwnd: HWND) {
    APP.with(|app| {
        if let Some(overlay) = app.borrow_mut().overlay.as_mut() {
            overlay.several = !overlay.several;
            if matches!(overlay.mode, Tool::Long | Tool::Wide | Tool::Words | Tool::Record) {
                overlay.mode = Tool::Area;
            }
            overlay.set_mode(overlay.mode);
        }
    });
    repaint(hwnd);
}

/// Freehand. True when the event was used.
fn freehand(hwnd: HWND, phase: u32, p: Point) -> bool {
    let (used, done, drawing) = APP.with(|app| {
        let mut app = app.borrow_mut();
        let Some(o) = app.overlay.as_mut().filter(|o| o.mode == Tool::Free) else { return (false, None, false) };
        let p = Point(p.0.clamp(0, o.width() as i32), p.1.clamp(0, o.height() as i32));
        match phase {
            WM_LBUTTONDOWN if o.button_at(p).is_none() && !o.sel.right_pressed => {
                o.sel.clear();
                o.line = vec![p];
                o.drawing = true;
                (true, None, true)
            }
            WM_MOUSEMOVE if o.drawing => {
                o.sel.cursor = (p.0, p.1);
                if o.line.last() != Some(&p) {
                    o.line.push(p);
                }
                (true, None, true)
            }
            WM_LBUTTONUP if o.drawing => {
                o.drawing = false;
                let drawn = bounds(&o.line).filter(|b| o.line.len() > 2 && b.right - b.left > 4 && b.bottom - b.top > 4);
                (true, Some(drawn.map(|b| o.sel.choose(to_rect(b)))), false)
            }
            WM_RBUTTONDOWN if o.drawing => {
                o.drawing = false;
                (false, None, false)
            }
            _ => (false, None, false),
        }
    });
    unsafe {
        if drawing && phase == WM_LBUTTONDOWN {
            SetCapture(hwnd);
        }
        if done.is_some() && GetCapture() == hwnd {
            ReleaseCapture();
        }
    }
    match done {
        Some(Some(response)) => respond(hwnd, response, p),
        _ if used => repaint(hwnd),
        _ => {}
    }
    used
}

/// Keeps the selection and lets the next one be drawn on the same frozen screen.
fn add_shot(hwnd: HWND) {
    crate::sound::play(crate::sound::Cue::Shutter);
    APP.with(|app| {
        let mut app = app.borrow_mut();
        app.editor = None;
        let Some(overlay) = app.overlay.as_mut().filter(|overlay| overlay.sel.selected) else { return };
        let shot = overlay.area();
        overlay.several = true;
        overlay.set_mode(overlay.mode);
        overlay.set_hint(chrome::shots_hint);
        overlay.shots.push(shot);
        overlay.sel.clear();
    });
    repaint(hwnd);
}

/// Backspace between selections: takes the last added one away.
fn drop_shot(hwnd: HWND) {
    APP.with(|app| {
        if let Some(overlay) = app.borrow_mut().overlay.as_mut() {
            overlay.shots.pop();
            if overlay.shots.is_empty() {
                overlay.set_hint(chrome::several_hint);
            }
        }
    });
    repaint(hwnd);
}

/// True between two selections of a multi-screenshot.
fn between_shots() -> bool {
    APP.with(|app| {
        app.borrow().overlay.as_ref().is_some_and(|o| !o.shots.is_empty() && !o.sel.selected && !o.sel.dragging)
    })
}

/// Copy, Save or Edit on every added selection, and the current one. Copy puts the pictures on
/// the clipboard as files, so one paste brings them all; Edit puts them in one tall picture.
fn shots_action(hwnd: HWND, action: Action) {
    let Some((images, anchor, previous)) = APP.with(|app| {
        let app = app.borrow();
        let overlay = app.overlay.as_ref()?;
        let current = overlay.sel.selected.then(|| overlay.area());
        let images: Vec<_> = overlay.shots.iter().chain(&current).map(|area| overlay.crop_of(area)).collect();
        Some((images, overlay.screen_at(overlay.selection_end()), app.previous))
    }) else {
        return;
    };
    crate::sound::play(crate::sound::Cue::Shutter);
    if matches!(action, Action::Pin | Action::Words) {
        close(hwnd, true);
        return pin_or_read(images, action);
    }
    if action == Action::Edit {
        let handoff = Handoff {
            image: stack(&images),
            name: crate::protocol::CAPTURE.to_owned(),
            anchor: (anchor.x, anchor.y),
            previous: previous as isize,
        };
        if show_capture_editor(Some(handoff)) {
            close(hwnd, false);
        } else {
            alert(hwnd, "Could not open the editor.");
        }
        return;
    }
    if let [image] = &images[..]
        && action == Action::Copy
    {
        // One picture is copied as a picture, as always.
        if copy(hwnd, image) {
            let target = close(hwnd, true);
            crate::sound::play(crate::sound::Cue::Done);
            after_shot(images, Vec::new(), true, target);
        }
        return;
    }
    let saved = settings::load();
    let folder = match action {
        Action::Copy if saved.keep => settings::gallery_folder(),
        Action::Copy => spare_folder(!thumb::paused()),
        _ => saved.save_folder(),
    };
    let mut paths = Vec::new();
    for image in &images {
        match save_in(folder.clone(), image, Format::Png) {
            Ok(path) => paths.push(path),
            Err(message) => return alert(hwnd, &message),
        }
    }
    if action == Action::Copy && !pixels::copy_files(hwnd, &paths) {
        return alert(hwnd, "Could not copy the pictures. Close any app using the clipboard and try again.");
    }
    let target = close(hwnd, true);
    crate::sound::play(crate::sound::Cue::Done);
    let done = if action == Action::Copy { "Copied" } else { "Saved" };
    notify_saved(&format!("{done} {} screenshots", paths.len()), &paths[0]);
    after_shot(images, paths, action == Action::Copy, target);
}

/// The pictures one under another, left-aligned on white with a small gap.
pub(super) fn stack(images: &[RgbaImage]) -> RgbaImage {
    const GAP: u32 = 12;
    let width = images.iter().map(|i| i.width()).max().unwrap_or(1);
    let height = images.iter().map(|i| i.height() + GAP).sum::<u32>().saturating_sub(GAP).max(1);
    let mut all = RgbaImage::from_pixel(width, height, image::Rgba([255; 4]));
    let mut y = 0;
    for image in images {
        image::imageops::replace(&mut all, image, 0, i64::from(y));
        y += image.height() + GAP;
    }
    all
}

#[test]
fn stacks_pictures_top_to_bottom() {
    let all = stack(&[
        RgbaImage::from_pixel(3, 2, image::Rgba([1, 2, 3, 255])),
        RgbaImage::from_pixel(5, 4, image::Rgba([4, 5, 6, 255])),
    ]);
    assert_eq!(all.dimensions(), (5, 18));
    assert_eq!(all.get_pixel(0, 0).0, [1, 2, 3, 255]);
    assert_eq!(all.get_pixel(4, 0).0, [255; 4]);
    assert_eq!(all.get_pixel(4, 14).0, [4, 5, 6, 255]);
}

fn pin_or_read(images: Vec<RgbaImage>, action: Action) {
    thumb::back();
    if action == Action::Words {
        return read_words(stack(&images));
    }
    images.into_iter().for_each(pin::open);
}

pub(super) fn selection_action(hwnd: HWND, action: Action) {
    if action == Action::Close {
        close(hwnd, true);
        return;
    }
    if action == Action::Add {
        return add_shot(hwnd);
    }
    if APP.with(|app| app.borrow().overlay.as_ref().is_some_and(|o| !o.shots.is_empty())) {
        return shots_action(hwnd, action);
    }
    let selected = APP.with(|app| {
        let mut app = app.borrow_mut();
        let Some(overlay) = app.overlay.as_ref().filter(|overlay| overlay.sel.selected) else {
            return false;
        };
        app.last_region = Some((overlay.desktop, overlay.selection()));
        true
    });
    if !selected {
        return;
    }
    crate::sound::play(crate::sound::Cue::Shutter);
    if action == Action::Edit {
        let handoff = APP.with(|app| {
            let app = app.borrow();
            let overlay = app.overlay.as_ref().unwrap();
            let prepared = app.editor.as_ref().and_then(|editor| editor.region);
            (prepared != Some(overlay.sel.rect())).then(|| overlay.editor_handoff(app.previous))
        });
        if show_capture_editor(handoff) {
            // The editor takes the foreground and gives it back to `previous` when it closes.
            close(hwnd, false);
        } else {
            alert(hwnd, "Could not open the editor.");
        }
    } else if matches!(action, Action::Pin | Action::Words) {
        let image = APP.with(|app| app.borrow().overlay.as_ref().unwrap().crop());
        close(hwnd, true);
        pin_or_read(vec![image], action);
    } else {
        let image = APP.with(|app| app.borrow().overlay.as_ref().unwrap().crop());
        // The capture screen closes on its own; a quiet tray notification confirms it when enabled.
        let done = if action == Action::Copy {
            copy(hwnd, &image)
                .then(|| (format!("Copied {} × {}", image.width(), image.height()), None))
        } else {
            let saved = if settings::load().ask_save {
                save(hwnd, &image, Format::Png)
            } else {
                save_to_folder(hwnd, &image, Format::Png)
            };
            saved.map(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                (format!("Saved {name}"), Some(path))
            })
        };
        if let Some((message, saved)) = done {
            let target = close(hwnd, true);
            crate::sound::play(crate::sound::Cue::Done);
            match &saved {
                Some(path) => notify_saved(&message, path),
                None => notify(&message),
            }
            after_shot(vec![image], saved.into_iter().collect(), action == Action::Copy, target);
        }
    }
}

/// A one-pixel (scaled) accent line just outside `live`, so it never covers captured pixels.
fn outline_shot(dc: HDC, overlay: &Overlay, live: RECT) {
    let line = (overlay.scale_at(Point(live.left, live.top)).round() as i32).max(1);
    for (l, t, r, b) in [
        (live.left - line, live.top - line, live.right + line, live.top),
        (live.left - line, live.bottom, live.right + line, live.bottom + line),
        (live.left - line, live.top, live.left, live.bottom),
        (live.right, live.top, live.right + line, live.bottom),
    ] {
        fill(dc, RECT { left: l, top: t, right: r, bottom: b }, ACCENT);
    }
}

fn paint_selection(dc: HDC, overlay: &Overlay, live: RECT) {
    let width = overlay.width();
    // Sized for the monitor holding the area's top-left corner, where the badge goes.
    let scale = overlay.scale_at(Point(live.left, live.top));
    let line = (scale.round() as i32).max(1);
    let line_drawn = if overlay.sel.selected { overlay.area().line } else { Vec::new() };
    if line_drawn.is_empty() {
        outline_shot(dc, overlay, live);
    } else {
        draw_line(dc, overlay, &line_drawn, true);
    }
    let size = chrome::badge(
        scale,
        &format!("{} × {}", live.right - live.left, live.bottom - live.top),
    );
    // The badge sits above the top-left corner, or inside it at the top of the screen.
    let gap = (6. * scale).round() as i32;
    let above = live.top - line - gap - size.height as i32;
    let y = if above >= 0 { above } else { live.top + gap };
    let x = live.left.min(width as i32 - size.width as i32).max(0);
    pixels::blend(dc, x, y, &size);
    if overlay.sel.selected {
        pixels::blend(
            dc,
            overlay.actions.left,
            overlay.actions.top,
            &chrome::bar(overlay.bar_scale, overlay.buttons, overlay.sel.hot, overlay.sel.focus, overlay.sel.pressed),
        );
    }
}

/// Magnifier geometry: SPAN x SPAN screen pixels around the pointer, shown ZOOM times larger.
pub(super) const SPAN: i32 = 15;

/// Where the magnifier sits for a pointer at `at`: below-right of it, flipped near the edges.
/// Includes the coordinates label under the zoomed square.
pub(super) fn loupe_rect(overlay: &Overlay, at: Point) -> RECT {
    let scale = overlay.scale_at(at);
    let px = |v: f32| (v * scale).round() as i32;
    // Whole cells keep the zoomed pixels square; badge width can exceed `size` slightly on
    // fractional scales, so include it in the invalidation rect.
    let size = (px(120.) / SPAN) * SPAN;
    let width = size.max(px(120.));
    let (label, gap) = (px(48.), px(20.));
    let (w, h) = (overlay.width() as i32, overlay.height() as i32);
    let x = if at.0 + gap + width <= w { at.0 + gap } else { at.0 - gap - width };
    let y = if at.1 + gap + size + label <= h {
        at.1 + gap
    } else {
        at.1 - gap - size - label
    };
    rect(x, y, width, size + label)
}

/// Draws the magnifier for the pointer: the pixels around it enlarged with nearest-neighbor
/// scaling, the center pixel outlined, its hex color, and its coordinates.
pub(super) fn paint_loupe(dc: HDC, overlay: &Overlay) {
    let at = Point(overlay.sel.cursor.0, overlay.sel.cursor.1);
    let (w, h) = (overlay.width() as i32, overlay.height() as i32);
    if at.0 < 0 || at.1 < 0 || at.0 >= w || at.1 >= h {
        return;
    }
    let scale = overlay.scale_at(at);
    let r = loupe_rect(overlay, at);
    let size = (((120. * scale).round() as i32) / SPAN) * SPAN;
    let mut cells = vec![0u8; (SPAN * SPAN * 4) as usize];
    for row in 0..SPAN {
        for col in 0..SPAN {
            let (x, y) = (at.0 + col - SPAN / 2, at.1 + row - SPAN / 2);
            if x >= 0 && y >= 0 && x < w && y < h {
                let from = ((y * w + x) * 4) as usize;
                let to = ((row * SPAN + col) * 4) as usize;
                cells[to..to + 4].copy_from_slice(&overlay.original[from..from + 4]);
            }
        }
    }
    let zoom = rect(r.left, r.top, size, size);
    unsafe { SetStretchBltMode(dc, COLORONCOLOR as i32) };
    pixels::draw(dc, zoom, SPAN as u32, SPAN as u32, &cells);
    let cell = size / SPAN;
    let center = rect(
        r.left + cell * (SPAN / 2),
        r.top + cell * (SPAN / 2),
        cell,
        cell,
    );
    let at_pixel = ((at.1 * w + at.0) * 4) as usize;
    // The capture is BGRA.
    let rgb = [
        overlay.original[at_pixel + 2],
        overlay.original[at_pixel + 1],
        overlay.original[at_pixel],
    ];
    let marker = chrome::marker_on(rgb);
    let line = (scale.round() as i32).max(1);
    // A dark line inside the accent keeps the edge visible over pink or red pixels.
    let inner = RECT { left: zoom.left + line, top: zoom.top + line, right: zoom.right - line, bottom: zoom.bottom - line };
    for (rect, color) in [(zoom, ACCENT), (inner, [0x20, 0x20, 0x23]), (center, marker)] {
        for (l, t, rr, b) in [
            (rect.left, rect.top, rect.right, rect.top + line),
            (rect.left, rect.bottom - line, rect.right, rect.bottom),
            (rect.left, rect.top, rect.left + line, rect.bottom),
            (rect.right - line, rect.top, rect.right, rect.bottom),
        ] {
            fill(dc, RECT { left: l, top: t, right: rr, bottom: b }, color);
        }
    }
    let label = chrome::loupe_badge(scale, at.0, at.1, rgb);
    pixels::blend(dc, r.left, r.top + size + (4. * scale).round() as i32, &label);
}

/// The pointer on the tool strip. True when the event was used.
fn over_tools(hwnd: HWND, phase: u32, p: Point) -> bool {
    let mut chosen = None;
    let used = APP.with(|app| {
        let mut app = app.borrow_mut();
        let Some(o) = app.overlay.as_mut() else { return false };
        let on = o.tool_at(p);
        let inside = o.tools_shown() && contains(o.tools_rect(), p);
        let pressed = o.tool_pressed;
        match phase {
            WM_LBUTTONDOWN if inside => o.tool_pressed = on,
            WM_LBUTTONUP if pressed.is_some() => {
                o.tool_pressed = None;
                if on == pressed {
                    chosen = on.map(|i| o.tools[i]);
                }
            }
            WM_MOUSEMOVE if o.tool_hot != on || (inside && o.sel.cursor.0 >= 0) => {
                o.tool_hot = on;
                if inside {
                    o.sel.leave();
                }
                o.draw_tools();
                repaint(hwnd);
            }
            _ => {}
        }
        inside || pressed.is_some()
    });
    if let Some(tool) = chosen {
        use_tool(hwnd, tool);
    }
    used && !matches!(phase, WM_RBUTTONDOWN | WM_RBUTTONUP)
}

pub(super) fn pointer(hwnd: HWND, phase: u32, p: Point) {
    let button_down = matches!(phase, WM_LBUTTONDOWN | WM_RBUTTONDOWN);
    // Windows can activate this thread before granting foreground ownership, with no
    // second activation message when the user clicks. Confirm ownership on that input.
    if button_down && unsafe { GetForegroundWindow() == hwnd } {
        capture_activation(hwnd, true);
    }
    if phase == WM_LBUTTONDOWN && between_shots() {
        let on_hint = APP.with(|app| {
            app.borrow().overlay.as_ref().and_then(|o| o.hint.as_ref()).is_some_and(|(at, hint)| {
                contains(rect(at.0, at.1, hint.width as i32, hint.height as i32), p)
            })
        });
        if on_hint {
            return shots_action(hwnd, Action::Copy);
        }
    }
    if over_tools(hwnd, phase, p) || freehand(hwnd, phase, p) {
        return;
    }
    let event = APP.with(|app| {
        let mut app = app.borrow_mut();
        let overlay = app.overlay.as_mut()?;
        let button = overlay.button_at(p);
        let before = overlay.sel.cursor;
        let response = match phase {
            WM_LBUTTONDOWN => overlay.sel.pointer_down((p.0, p.1), button),
            WM_LBUTTONUP => overlay.sel.pointer_up((p.0, p.1), button),
            WM_RBUTTONDOWN => overlay.sel.right_down(),
            WM_RBUTTONUP => overlay.sel.right_up(),
            _ => overlay.sel.pointer_move((p.0, p.1), button),
        };
        let captured = overlay.sel.dragging || overlay.sel.pressed.is_some() || overlay.sel.right_pressed;
        Some((response, Point(before.0, before.1), captured))
    });
    if let Some((response, before, captured)) = event {
        unsafe {
            if button_down && captured {
                SetCapture(hwnd);
            }
            if matches!(phase, WM_LBUTTONUP | WM_RBUTTONUP) && !captured && GetCapture() == hwnd {
                ReleaseCapture();
            }
        }
        respond(hwnd, response, before);
    }
}

/// Invalidate both magnifier positions. The paint handler tracks guide strips separately
/// because Windows combines invalidated rectangles into a single bounding box.
pub(super) fn respond(hwnd: HWND, response: Response, before: Point) {
    match response {
        Response::Ignored => {}
        Response::Cursor => APP.with(|app| {
            let app = app.borrow();
            let Some(overlay) = app.overlay.as_ref() else { return };
            let (x, y) = overlay.sel.cursor;
            if overlay.sel.toggles.loupe {
                for at in [before, Point(x, y)] {
                    unsafe { InvalidateRect(hwnd, &loupe_rect(overlay, at), 0) };
                }
            } else if overlay.sel.toggles.guides {
                unsafe { InvalidateRect(hwnd, &rect(x, y, 1, 1), 0) };
            }
        }),
        Response::Redraw => {
            APP.with(|app| {
                let mut app = app.borrow_mut();
                let App { overlay, editor, parked_editor, previous, .. } = &mut *app;
                let Some(overlay) = overlay.as_mut() else { return };
                // The editor is a whole second process, so on a slow PC it starts only once the
                // pointer or keyboard is on Edit, not with every screenshot.
                let edit = Action::ALL.iter().position(|a| *a == Action::Edit);
                if overlay.sel.selected && overlay.shots.is_empty() && (overlay.sel.hot == edit || overlay.sel.focus == edit) {
                    editor.get_or_insert_with(|| PreparedEditor::for_capture(parked_editor));
                }
                if overlay.sel.selected {
                    overlay.place_actions();
                    // Prepare the selected crop once while the action bar is open. If
                    // the selection changes later, Edit sends its current crop.
                    if !overlay.sel.dragging
                        && let Some(editor) = editor.as_mut().filter(|editor| editor.region.is_none())
                    {
                        editor.prepare(overlay.editor_handoff(*previous), overlay.sel.rect());
                    }
                }
            });
            repaint(hwnd);
        }
        Response::Done(action) => selection_action(hwnd, action),
        Response::Quick => quick_action(hwnd),
        Response::PickColor((x, y)) => {
            let picked = APP.with(|app| {
                let app = app.borrow();
                let overlay = app.overlay.as_ref()?;
                let (w, h) = (overlay.width() as i32, overlay.height() as i32);
                if x < 0 || y < 0 || x >= w || y >= h {
                    return None;
                }
                let i = ((y * w + x) * 4) as usize;
                let hex = chrome::format_hex([
                    overlay.original[i + 2],
                    overlay.original[i + 1],
                    overlay.original[i],
                ]);
                Some((app.tray, hex))
            });
            if let Some((tray, hex)) = picked {
                if pixels::copy_text(tray, &hex) {
                    close(hwnd, true);
                    crate::sound::play(crate::sound::Cue::Done);
                    notify(&format!("Copied {hex}"));
                } else {
                    alert(hwnd, "Could not copy the color. Try again.");
                }
            }
        }
        Response::Cancel => {
            close(hwnd, true);
        }
    }
}

/// A key pressed on the capture screen, mapped to the selector's keys.
pub(super) fn overlay_key(hwnd: HWND, key: u32) {
    let ctrl_only = || held(VK_CONTROL) && !held(VK_SHIFT) && !held(VK_MENU) && !held(VK_LWIN) && !held(VK_RWIN);
    if between_shots() {
        match key as u16 {
            VK_RETURN => return shots_action(hwnd, Action::Copy),
            VK_C if ctrl_only() => return shots_action(hwnd, Action::Copy),
            VK_S if ctrl_only() => return shots_action(hwnd, Action::Save),
            VK_E if ctrl_only() => return shots_action(hwnd, Action::Edit),
            VK_BACK => return drop_shot(hwnd),
            _ => {}
        }
    }
    let plain = || !held(VK_CONTROL) && !held(VK_MENU) && !held(VK_LWIN) && !held(VK_RWIN);
    // F: the whole screen under the pointer.
    if key as u16 == VK_F && plain() {
        let chosen = APP.with(|app| {
            let mut app = app.borrow_mut();
            let overlay = app.overlay.as_mut()?;
            let at = Point(overlay.sel.cursor.0, overlay.sel.cursor.1);
            let screen = monitor_info(overlay.screen_at(at))?.rcMonitor;
            let (x, y) = (overlay.desktop.left, overlay.desktop.top);
            Some((overlay.sel.choose([screen.left - x, screen.top - y, screen.right - x, screen.bottom - y]), at))
        });
        if let Some((response, at)) = chosen {
            respond(hwnd, response, at);
        }
        return;
    }
    // Ctrl + F: find a word, as in every other app.
    if key as u16 == VK_F && ctrl_only() {
        if !between_shots() {
            find_word(hwnd);
        }
        return;
    }
    // G: the gallery instead of a screenshot. Not over pictures already taken with Several.
    if key as u16 == VK_G && plain() {
        if !between_shots() && APP.with(|app| app.borrow().overlay.as_ref().is_some_and(|o| !o.sel.dragging && !o.drawing)) {
            close(hwnd, true);
            open_gallery();
        }
        return;
    }
    let key = match key as u16 {
        VK_A if plain() => {
            if APP.with(|app| app.borrow().overlay.as_ref().is_some_and(|o| !o.sel.selected && !o.sel.dragging && !o.drawing)) {
                return toggle_several(hwnd);
            }
            Key::Action(Action::Add)
        }
        VK_ESCAPE => Key::Escape,
        VK_RETURN => Key::Enter,
        VK_C if ctrl_only() => Key::Action(Action::Copy),
        VK_S if ctrl_only() => Key::Action(Action::Save),
        VK_E if ctrl_only() => Key::Action(Action::Edit),
        VK_C if plain() => Key::PickColor,
        VK_L if plain() => Key::Guides,
        VK_SPACE => Key::Space,
        VK_TAB => Key::Tab,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        0x4d => Key::Magnifier, // M
        0x57 => Key::Snap,      // W
        0x52 => Key::Repeat,    // R
        _ => return,
    };
    let mods = Mods { shift: held(VK_SHIFT), ctrl: held(VK_CONTROL) };
    let event = APP.with(|app| {
        let mut app = app.borrow_mut();
        let overlay = app.overlay.as_mut()?;
        let before = Point(overlay.sel.cursor.0, overlay.sel.cursor.1);
        Some((overlay.sel.key(key, mods), before))
    });
    if let Some((response, before)) = event {
        if response == Response::Redraw && matches!(key, Key::Magnifier | Key::Snap | Key::Guides) {
            refresh_capture_settings();
            APP.with(|app| {
                if let Some(overlay) = app.borrow_mut().overlay.as_mut().filter(|o| o.mode != Tool::Free) {
                    overlay.saved = overlay.sel.toggles;
                }
            });
        }
        respond(hwnd, response, before);
    }
}

#[test]
fn background_copy_preserves_pixels_and_dirty_bounds() {
    let (width, height) = (19, 11);
    let original: Vec<_> = (0..width * height * 4).map(|i| (i * 13 % 251) as u8).collect();
    let full = rect(0, 0, width, height);
    let cases = [
        (full, full),
        (full, rect(0, 3, width, 5)),
        (full, rect(2, 1, 13, 7)),
        (full, RECT::default()),
        (rect(0, 2, width, 7), rect(0, 4, width, 3)),
        (rect(3, 2, 9, 6), rect(3, 2, 9, 6)),
        (rect(3, 2, 9, 6), rect(5, 3, 4, 3)),
        (rect(3, 2, 9, 6), RECT::default()),
    ];
    for (area, clear) in cases {
        let mut pixels = vec![253; original.len()];
        paint_background(&original, &mut pixels, width as usize * 4, area, clear);
        for y in 0..height {
            for x in 0..width {
                for channel in 0..4 {
                    let at = ((y * width + x) * 4 + channel) as usize;
                    let expected = if x < area.left || x >= area.right || y < area.top || y >= area.bottom {
                        253
                    } else if x >= clear.left && x < clear.right && y >= clear.top && y < clear.bottom {
                        original[at]
                    } else {
                        (u16::from(original[at]) * 230 / 255) as u8
                    };
                    assert_eq!(pixels[at], expected, "pixel {x},{y} channel {channel}");
                }
            }
        }
    }
}

#[test]
fn desktop_dimming_matches_each_channel_including_the_last_pixel() {
    let mut pixels: Vec<_> = (0..=u8::MAX)
        .flat_map(|c| [c, 255 - c, 0, c, 255, c, 255 - c, 255])
        .collect();
    pixels.extend_from_slice(&[17, 51, 128, 255]);
    let expected: Vec<_> = pixels.iter().map(|&c| (u16::from(c) * 230 / 255) as u8).collect();
    let mut dimmed = vec![0; pixels.len()];
    dim_row(&pixels, &mut dimmed);
    assert_eq!(dimmed, expected);
}
