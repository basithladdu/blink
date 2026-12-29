//! Capture-overlay chrome: the action bar under a selection and the size badge, drawn in the
//! editor's style (dark raised panel, Inter, Hugeicons, burgundy primary button).
//!
//! The overlay is plain Win32/GDI, which cannot draw antialiased rounded shapes or SVG icons,
//! so each piece is written as a small SVG and rasterized with resvg. Keeping it as SVG keeps
//! the look in one readable place and crisp at any DPI scale. This module has no Win32 code, so
//! the Linux preview build can render it to PNG for checking.

use resvg::{tiny_skia, usvg};
use std::sync::{Arc, Mutex, OnceLock};

/// What the capture screen's buttons do. Every capture screen (Windows, X11/macOS, Wayland)
/// shows these, in this order; the first is the default (Enter).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Copy,
    Save,
    Edit,
    /// Keep the picture on top of the other windows.
    #[cfg(windows)]
    Pin,
    /// Copy the words in it as text.
    #[cfg(windows)]
    Words,
    /// Keep this selection and pick another one on the same frozen screen.
    #[cfg(windows)]
    Add,
    /// Leaves without a screenshot.
    #[cfg(windows)]
    Close,
}

impl Action {
    #[cfg(windows)]
    pub const ALL: [Action; 7] = [Action::Copy, Action::Save, Action::Edit, Action::Pin, Action::Words, Action::Add, Action::Close];
    #[cfg(not(windows))]
    pub const ALL: [Action; 3] = [Action::Copy, Action::Save, Action::Edit];

    /// The pre-shaped Inter label and its advance in logical pixels.
    fn label_art(self) -> (&'static str, f32) {
        match self {
            Self::Copy => COPY,
            Self::Save => SAVE,
            Self::Edit => EDIT,
            #[cfg(windows)]
            Self::Pin => PIN,
            #[cfg(windows)]
            Self::Words => T_WORDS,
            #[cfg(windows)]
            Self::Add => ADD,
            #[cfg(windows)]
            Self::Close => ("", 0.),
        }
    }

    /// The icon's file in `assets/icons`.
    pub fn icon(self) -> &'static str {
        match self {
            Action::Copy => "copy.svg",
            Action::Save => "download.svg",
            Action::Edit => "pen.svg",
            #[cfg(windows)]
            Action::Pin => "pin.svg",
            #[cfg(windows)]
            Action::Words => "scan-text.svg",
            #[cfg(windows)]
            Action::Add => "plus.svg",
            #[cfg(windows)]
            Action::Close => "close.svg",
        }
    }
}

/// Where the action bar goes, in any one coordinate space: right-aligned under `selection`
/// with `gap` between them, or inside the selection's bottom edge when there is no room below,
/// and always inside `area`.
pub fn place_bar(selection: [i32; 4], (w, h): (i32, i32), gap: i32, area: [i32; 4]) -> (i32, i32) {
    let x = (selection[2] - w).min(area[2] - w).max(area[0]);
    let y = if selection[3] + gap + h <= area[3] {
        (selection[3] + gap).max(area[1])
    } else {
        (selection[3] - gap - h).min(area[3] - h).max(area[1])
    };
    (x, y)
}

/// Keyboard focus after Tab (or Shift+Tab when `back`) among `count` buttons.
pub fn cycle_focus(focus: Option<usize>, count: usize, back: bool) -> usize {
    match (focus, back) {
        (None, false) => 0,
        (None, true) => count - 1,
        (Some(i), false) => (i + 1) % count,
        (Some(i), true) => (i + count - 1) % count,
    }
}

const ICONS: [(&str, &str); 7] = [
    ("close.svg", include_str!("../assets/icons/close.svg")),
    ("pin.svg", include_str!("../assets/icons/pin.svg")),
    ("scan-text.svg", include_str!("../assets/icons/scan-text.svg")),
    ("plus.svg", include_str!("../assets/icons/plus.svg")),
    ("copy.svg", include_str!("../assets/icons/copy.svg")),
    ("download.svg", include_str!("../assets/icons/download.svg")),
    ("pen.svg", include_str!("../assets/icons/pen.svg")),
];

// The editor's tokens (editor_ui.rs): text, secondary text and the accent.
const TEXT: &str = "#fafafa";
const SUBTLE: &str = "#bdb8cf";
/// Letters on yellow.
const INK: &str = "#1c1830";
/// Button fills on the dark panels: hover and pressed, yellow and plain.
#[cfg(windows)]
const PRIMARY_HOVER: &str = "#ffc94d";
#[cfg(windows)]
const PRIMARY_PRESSED: &str = "#e88f00";
#[cfg(windows)]
const GHOST_HOVER: &str = "#80808a26";
/// The bars on the capture screen are yellow like the website, so there the button in use is ink.
const YELLOW: &str = "#fbb518";
const BRIGHT_HOVER: &str = "#1c183024";
const BRIGHT_PRESSED: &str = "#1c183042";
const INK_HOVER: &str = "#342d55";
const INK_PRESSED: &str = "#0e0b1a";
/// The bar's shadow margin, logical pixels: it floats over any screenshot, light or dark.
const SHADOW: f32 = 12.;

/// Bar metrics in logical pixels.
pub const BAR_PAD: f32 = 4.;
pub const BUTTON_H: f32 = 32.;
const GAP: f32 = 2.;
// The same bundled fonts shape the fixed overlay labels at build time.
include!(concat!(env!("OUT_DIR"), "/capture-type.rs"));

/// A rasterized piece: premultiplied RGBA, `width` x `height` physical pixels. `inset` is the
/// margin (physical pixels) around the content for its shadow: drawing the sprite at (x, y)
/// puts the content's top-left there, so blitters start `inset` up and left of it.
pub struct Sprite {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub inset: i32,
}

/// Action button layout in logical pixels. The paddings differ so the visible ink, not the
/// boxes, is centered: icons carry about 1.5 px of transparent inset inside their 16 px box,
/// and the label's measured advance includes side bearings. `button_content_looks_centered`
/// checks the result.
pub const BUTTON_PAD_ICON: f32 = 14.;
pub const BUTTON_PAD_LABEL: f32 = 15.;
pub const BUTTON_ICON: f32 = 16.;
pub const BUTTON_GAP: f32 = 8.;

/// How the capture bar's buttons look: icon and label, or only the icon (the `icon-only`
/// setting). Read once when a capture screen opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Buttons {
    Labeled,
    IconOnly,
}

impl Buttons {
    #[cfg(not(windows))]
    pub fn saved() -> Self {
        if crate::settings::load().icon_only { Buttons::IconOnly } else { Buttons::Labeled }
    }
}

/// An icon-only button: the 16 px icon with 10 px on each side, a touch wider than tall.
const ICON_ONLY_W: f32 = 36.;

/// An action button's width: padding, icon, gap, label, padding; or the icon-only width.
pub fn button_width(action: Action, buttons: Buttons) -> f32 {
    match buttons {
        // The cross needs no word.
        Buttons::Labeled if action.label_art().0.is_empty() => ICON_ONLY_W,
        Buttons::Labeled => {
            BUTTON_PAD_ICON + BUTTON_ICON + BUTTON_GAP + action.label_art().1.ceil() + BUTTON_PAD_LABEL
        }
        Buttons::IconOnly => ICON_ONLY_W,
    }
}

fn button_widths(buttons: Buttons) -> [f32; Action::ALL.len()] {
    Action::ALL.map(|action| button_width(action, buttons))
}

/// Bar size in logical pixels.
pub fn bar_size(buttons: Buttons) -> (f32, f32) {
    let widths = button_widths(buttons);
    let inner: f32 = widths.iter().sum::<f32>() + GAP * (widths.len() - 1) as f32;
    (inner + 2. * BAR_PAD, BUTTON_H + 2. * BAR_PAD)
}

/// Button rects inside the bar, logical pixels: (x, width).
pub fn button_spans(buttons: Buttons) -> [(f32, f32); Action::ALL.len()] {
    let widths = button_widths(buttons);
    let mut x = BAR_PAD;
    widths.map(|w| {
        let span = (x, w);
        x += w + GAP;
        span
    })
}

/// Placed action bar and its button hit-rects, in one coordinate space (physical pixels on
/// Windows, X11, and Wayland; points at `scale = 1.0` on macOS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarLayout {
    pub origin: (i32, i32),
    pub size: (i32, i32),
    pub buttons: [[i32; 4]; Action::ALL.len()],
}

impl BarLayout {
    /// Places the action bar relative to `selection` inside `area` at `scale`.
    pub fn place(selection: [i32; 4], area: [i32; 4], buttons: Buttons, scale: f32) -> Self {
        let (w, h) = bar_size(buttons);
        let size = (((w * scale).ceil() as i32).min(area[2] - area[0]), (h * scale).ceil() as i32);
        let origin = place_bar(selection, size, (8. * scale).round() as i32, area);
        Self::at(origin, size, buttons, scale)
    }

    /// Computes button hit-rects for a bar already placed at `origin` with `size`.
    pub fn at(origin: (i32, i32), size: (i32, i32), buttons: Buttons, scale: f32) -> Self {
        let top = origin.1 + (BAR_PAD * scale).round() as i32;
        let bh = (BUTTON_H * scale).round() as i32;
        let buttons = button_spans(buttons).map(|(bx, bw)| {
            let left = origin.0 + (bx * scale).round() as i32;
            [left, top, left + (bw * scale).round() as i32, top + bh]
        });
        Self { origin, size, buttons }
    }

    /// Index of the action button containing `p`, if any.
    pub fn button_at(&self, p: (i32, i32)) -> Option<usize> {
        self.buttons
            .iter()
            .position(|&[x0, y0, x1, y1]| p.0 >= x0 && p.0 < x1 && p.1 >= y0 && p.1 < y1)
    }
}

/// The action bar. `hover` lightens a button; `focus` draws the keyboard ring.
pub fn bar(scale: f32, buttons: Buttons, hover: Option<usize>, focus: Option<usize>, pressed: Option<usize>) -> Sprite {
    let (w, h) = bar_size(buttons);
    let body = bar_buttons(buttons, hover, focus, pressed);
    // The buttons go over a cached panel: the panel's shadow blur is most of a bar's cost, and
    // only the buttons change while the pointer moves over them.
    let base = bar_base(scale, buttons);
    let mut out = sprite(&format!("{DEFS}{body}"), w, h, scale, SHADOW);
    for (top, under) in out.rgba.chunks_exact_mut(4).zip(base.rgba.chunks_exact(4)) {
        // Premultiplied "over": the buttons on top of the panel.
        let keep = 255 - u16::from(top[3]);
        for (t, u) in top.iter_mut().zip(under) {
            *t += ((u16::from(*u) * keep + 127) / 255) as u8;
        }
    }
    out
}

/// The bar's buttons as SVG, in the bar's logical coordinates.
fn bar_buttons(buttons: Buttons, hover: Option<usize>, focus: Option<usize>, pressed: Option<usize>) -> String {
    let mut body = String::new();
    for (i, (action, (x, bw))) in Action::ALL.into_iter().zip(button_spans(buttons)).enumerate() {
        let (label, icon) = (action.label_art().0, action.icon());
        let primary = i == 0;
        let fill = match (primary, pressed == Some(i), hover == Some(i)) {
            (true, true, _) => INK_PRESSED,
            (true, false, true) => INK_HOVER,
            (true, false, false) => INK,
            (false, true, _) => BRIGHT_PRESSED,
            (false, false, true) => BRIGHT_HOVER,
            (false, false, false) => "none",
        };
        body += &format!(
            r#"<rect x="{x}" y="{BAR_PAD}" width="{bw}" height="{BUTTON_H}" rx="8" fill="{fill}"/>"#
        );
        if primary {
            body += &format!(
                r##"<rect x="{}" y="{}" width="{}" height="{}" rx="7.5" fill="none" stroke="#80808a33"/>"##,
                x + 0.5,
                BAR_PAD + 0.5,
                bw - 1.,
                BUTTON_H - 1.
            );
        }
        if focus == Some(i) {
            body += &focus_ring(x, BAR_PAD, bw, BUTTON_H, if primary { YELLOW } else { INK });
        }
        let icon_y = BAR_PAD + (BUTTON_H - BUTTON_ICON) / 2.;
        let ink = if primary { YELLOW } else { INK };
        if buttons == Buttons::IconOnly || label.is_empty() {
            body += &icon_svg(icon, x + (bw - BUTTON_ICON) / 2., icon_y, BUTTON_ICON, ink);
            continue;
        }
        body += &icon_svg(icon, x + BUTTON_PAD_ICON, icon_y, BUTTON_ICON, ink);
        body += &format!(
            r#"<path transform="translate({} {})" fill="{ink}" d="{label}"/>"#,
            x + BUTTON_PAD_ICON + BUTTON_ICON + BUTTON_GAP,
            BAR_PAD + BUTTON_H / 2. + 5.
        );
    }
    body
}

/// The bar's panel and shadow without buttons, per scale and button style.
pub(crate) fn bar_base(scale: f32, buttons: Buttons) -> Arc<Sprite> {
    // Reserve the entry before rendering. If warm-up overlaps the first click,
    // only callers for the same scale and button style wait for the blur.
    type Panel = Arc<OnceLock<Arc<Sprite>>>;
    static BASES: Mutex<Vec<(u32, Buttons, Panel)>> = Mutex::new(Vec::new());
    let key = scale.to_bits();
    let entry = {
        let mut bases = BASES.lock().unwrap();
        if let Some((_, _, entry)) = bases.iter().find(|(s, b, _)| *s == key && *b == buttons) {
            entry.clone()
        } else {
            let entry = Panel::default();
            bases.push((key, buttons, entry.clone()));
            entry
        }
    };
    entry.get_or_init(|| {
        let (w, h) = bar_size(buttons);
        Arc::new(sprite(&bright_panel(w, h, 12., true, ""), w, h, scale, SHADOW))
    }).clone()
}

/// The keyboard focus ring for a button at (x, y, w, h): 1.5 px, inset 1 px, concentric with
/// the button's 8 px corners.
fn focus_ring(x: f32, y: f32, w: f32, h: f32, color: &str) -> String {
    format!(
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="7" fill="none" stroke="{color}" stroke-width="1.5"/>"#,
        x + 1.,
        y + 1.,
        w - 2.,
        h - 2.
    )
}

/// Formats an RGB triple as uppercase `#RRGGBB`.
pub fn format_hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// A visible activation prompt while Windows keeps keyboard focus in another app.
#[cfg(windows)]
pub fn activation_prompt(scale: f32) -> Sprite {
    notice(scale, ACTIVATE_CAPTURE)
}

/// Shown between two selections of one multi-screenshot.
#[cfg(windows)]
pub fn shots_hint(scale: f32) -> Sprite {
    notice(scale, SHOTS_HINT)
}

/// Shown when Several is picked, before the first selection.
#[cfg(windows)]
pub fn several_hint(scale: f32) -> Sprite {
    notice(scale, SEVERAL_HINT)
}

#[cfg(windows)]
pub fn long_hint(scale: f32) -> Sprite {
    notice(scale, LONG_HINT)
}

#[cfg(windows)]
pub fn wide_hint(scale: f32) -> Sprite {
    notice(scale, WIDE_HINT)
}

#[cfg(windows)]
pub fn words_hint(scale: f32) -> Sprite {
    notice(scale, WORDS_HINT)
}

#[cfg(windows)]
pub fn record_hint(scale: f32) -> Sprite {
    notice(scale, RECORD_HINT)
}

/// One of Blink's own messages, or None when `message` is not one of them.
#[cfg(windows)]
pub fn say(scale: f32, message: &str) -> Option<Sprite> {
    let (_, path, width) = SAYS.iter().find(|say| say.0 == message)?;
    Some(notice(scale, (path, *width)))
}

/// Any other message, from its already written letters.
#[cfg(windows)]
pub fn tell(scale: f32, letters: &image::GrayImage) -> Sprite {
    let (width, height) = (letters.width() as f32 / scale + 24., (letters.height() as f32 / scale + 16.).max(34.));
    let mut out = sprite(&panel(width, height, 7., false, ""), width, height, scale, 0.);
    let (left, top) = ((12. * scale) as usize, (out.height as usize).saturating_sub(letters.height() as usize) / 2);
    for (x, y, ink) in letters.enumerate_pixels() {
        let (x, y) = (x as usize + left, y as usize + top);
        if x < out.width as usize && y < out.height as usize {
            let at = (y * out.width as usize + x) * 4;
            let a = u16::from(ink.0[0]);
            for c in &mut out.rgba[at..at + 3] {
                *c = ((u16::from(*c) * (255 - a) + 245 * a) / 255) as u8;
            }
        }
    }
    out
}

#[cfg(windows)]
pub fn long_busy(scale: f32) -> Sprite {
    notice(scale, LONG_BUSY)
}

/// The kinds of screenshot offered along the top of the capture screen.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Area,
    Free,
    Screen,
    All,
    Again,
    Long,
    /// Long page, but sideways. Not a button: Shift, or the menu by the clock.
    Wide,
    /// Marks a word on the screen. Not a button either.
    Find,
    /// The web page in front, from its first line to its last.
    Page,
    Words,
    Record,
    Several,
    Delay,
    /// Leaves without a screenshot, as Esc does.
    Close,
}

/// A cross, drawn where a word would be.
#[cfg(windows)]
const T_CLOSE: (&str, f32) = ("M1.1-9 5-5.100 8.900-9 9.900-8 6-4.100 9.900-.200 8.900.800 5-3.100 1.100.800.100-.200 4-4.100.100-8z", 10.);

#[cfg(windows)]
impl Tool {
    fn label(self) -> (&'static str, f32) {
        match self {
            Tool::Area => T_AREA,
            Tool::Free => T_FREE,
            Tool::Screen => T_SCREEN,
            Tool::All => T_ALL,
            Tool::Again => T_AGAIN,
            Tool::Long | Tool::Wide => T_LONG,
            Tool::Page => T_PAGE,
            Tool::Words | Tool::Find => T_WORDS,
            Tool::Record => T_RECORD,
            Tool::Several => T_SEVERAL,
            Tool::Delay => T_DELAY,
            Tool::Close => T_CLOSE,
        }
    }
}

/// The colour of the letters on a button filled with `fill`, in a panel whose letters are `plain`.
#[cfg(windows)]
fn letters_on(fill: Option<&str>, plain: &'static str) -> &'static str {
    match fill {
        Some("url(#primary)" | PRIMARY_HOVER | PRIMARY_PRESSED) => INK,
        Some(INK | INK_HOVER) => YELLOW,
        _ => plain,
    }
}

/// A row of text buttons in a panel: where each starts and how wide it is, logical pixels.
#[cfg(windows)]
fn row_spans(labels: &[(&'static str, f32)], pad: f32) -> Vec<(f32, f32)> {
    let mut x = BAR_PAD;
    labels
        .iter()
        .map(|label| {
            let span = (x, label.1.ceil() + 2. * pad);
            x += span.1 + GAP;
            span
        })
        .collect()
}

#[cfg(windows)]
fn row_svg(labels: &[(&'static str, f32)], pad: f32, y: f32, plain: &'static str, lit: impl Fn(usize) -> Option<&'static str>) -> String {
    let mut body = String::new();
    for (i, ((path, _), (x, w))) in labels.iter().zip(row_spans(labels, pad)).enumerate() {
        let fill = lit(i);
        if let Some(fill) = fill {
            body += &format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{BUTTON_H}" rx="8" fill="{fill}"/>"#);
        }
        let ink = letters_on(fill, plain);
        body += &format!(r#"<path transform="translate({} {})" fill="{ink}" d="{path}"/>"#, x + pad, y + BUTTON_H / 2. + 5.);
    }
    body
}

/// The strip of screenshot kinds. `on` marks the ones in use.
#[cfg(windows)]
pub fn tools(scale: f32, tools: &[Tool], on: &[Tool], hot: Option<usize>) -> Arc<Sprite> {
    // Drawing it takes longer than showing it, and nearly every capture starts with the same one.
    type Drawn = (u32, Vec<Tool>, Vec<Tool>, Option<usize>, Arc<Sprite>);
    static DRAWN: Mutex<Vec<Drawn>> = Mutex::new(Vec::new());
    let mut drawn = DRAWN.lock().unwrap();
    if let Some(d) = drawn.iter().find(|d| d.0 == scale.to_bits() && d.1 == tools && d.2 == on && d.3 == hot) {
        return d.4.clone();
    }
    let labels: Vec<_> = tools.iter().map(|t| t.label()).collect();
    let (w, h) = tools_size(tools);
    let body = row_svg(&labels, TOOL_PAD, BAR_PAD, INK, |i| {
        if on.contains(&tools[i]) { Some(INK) } else { (hot == Some(i)).then_some(BRIGHT_HOVER) }
    });
    let art = Arc::new(sprite(&bright_panel(w, h, 12., false, &body), w, h, scale, 0.));
    if drawn.len() > 24 {
        drawn.remove(0);
    }
    drawn.push((scale.to_bits(), tools.to_vec(), on.to_vec(), hot, art.clone()));
    art
}

#[cfg(windows)]
const TOOL_PAD: f32 = 11.;

#[cfg(windows)]
fn tools_size(tools: &[Tool]) -> (f32, f32) {
    let labels: Vec<_> = tools.iter().map(|t| t.label()).collect();
    let (x, w) = row_spans(&labels, TOOL_PAD).last().copied().unwrap_or_default();
    (x + w + BAR_PAD, BUTTON_H + 2. * BAR_PAD)
}

/// The tool under `p`, in physical pixels from the strip's corner.
#[cfg(windows)]
pub fn tool_at(scale: f32, tools: &[Tool], p: (i32, i32)) -> Option<usize> {
    let labels: Vec<_> = tools.iter().map(|t| t.label()).collect();
    row_at(&row_spans(&labels, TOOL_PAD), BAR_PAD, scale, p)
}

#[cfg(windows)]
fn row_at(spans: &[(f32, f32)], y: f32, scale: f32, p: (i32, i32)) -> Option<usize> {
    let (px, py) = (p.0 as f32 / scale, p.1 as f32 / scale);
    if py < y || py >= y + BUTTON_H {
        return None;
    }
    spans.iter().position(|&(x, w)| px >= x && px < x + w)
}

/// What a click on the little picture shown after a screenshot does.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ThumbPart {
    Paste,
    PastePath,
    Edit,
    Save,
    Pin,
    Play,
    Cut,
    Folder,
    Gallery,
    Delete,
    More,
    Close,
}

/// What the little picture stands for, which decides its buttons.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum ThumbKind {
    #[default]
    Shot,
    Film,
    /// A recording that can be made smaller.
    Gif,
    /// A picture made from a screenshot, and a document made from some.
    Made,
    Paper,
}

#[cfg(windows)]
const THUMB_PARTS: [(ThumbPart, (&str, f32)); 8] = [
    (ThumbPart::Paste, PASTE), (ThumbPart::PastePath, PASTE_PATH), (ThumbPart::Edit, EDIT), (ThumbPart::Save, SAVE),
    (ThumbPart::Pin, PIN), (ThumbPart::Gallery, GALLERY), (ThumbPart::Delete, DELETE), (ThumbPart::More, MORE),
];
/// The buttons after a recording.
#[cfg(windows)]
const FILM_PARTS: [(ThumbPart, (&str, f32)); 7] = [
    (ThumbPart::Paste, PASTE), (ThumbPart::PastePath, PASTE_PATH), (ThumbPart::Play, PLAY), (ThumbPart::Cut, CUT),
    (ThumbPart::Folder, FOLDER), (ThumbPart::Gallery, GALLERY), (ThumbPart::Delete, DELETE),
];
/// A GIF has cutting under More, beside making it smaller.
#[cfg(windows)]
const GIF_PARTS: [(ThumbPart, (&str, f32)); 7] = [
    (ThumbPart::Paste, PASTE), (ThumbPart::PastePath, PASTE_PATH), (ThumbPart::Play, PLAY),
    (ThumbPart::Folder, FOLDER), (ThumbPart::Gallery, GALLERY), (ThumbPart::Delete, DELETE), (ThumbPart::More, MORE),
];
#[cfg(windows)]
const MADE_PARTS: [(ThumbPart, (&str, f32)); 7] = [
    (ThumbPart::Paste, PASTE), (ThumbPart::PastePath, PASTE_PATH), (ThumbPart::Play, OPEN),
    (ThumbPart::Folder, FOLDER), (ThumbPart::Gallery, GALLERY), (ThumbPart::Delete, DELETE), (ThumbPart::More, MORE),
];
#[cfg(windows)]
fn thumb_parts(kind: ThumbKind) -> &'static [(ThumbPart, (&'static str, f32))] {
    match kind {
        ThumbKind::Shot => &THUMB_PARTS,
        ThumbKind::Film => &FILM_PARTS,
        ThumbKind::Gif => &GIF_PARTS,
        ThumbKind::Made => &MADE_PARTS,
        // Nothing more to do to a document.
        ThumbKind::Paper => &MADE_PARTS[..6],
    }
}
/// Pictures drawn in a pile; the badge counts the rest.
#[cfg(windows)]
pub const THUMB_PILE: usize = 3;
#[cfg(windows)]
const THUMB_PAD: f32 = 11.;
/// The picture's box inside the thumbnail, logical pixels: left, top, height.
#[cfg(windows)]
const THUMB_BOX: (f32, f32, f32) = (8., 8., 132.);
#[cfg(windows)]
const THUMB_ROW: f32 = 172.;

#[cfg(windows)]
pub fn thumb_size() -> (f32, f32) {
    // Wide enough for every row of buttons.
    let wide = [ThumbKind::Shot, ThumbKind::Gif, ThumbKind::Made].map(|kind| {
        let (x, w) = *row_spans(&thumb_parts(kind).iter().map(|p| p.1).collect::<Vec<_>>(), THUMB_PAD).last().unwrap();
        x + w + BAR_PAD
    });
    (wide.into_iter().fold(0., f32::max), THUMB_ROW + BUTTON_H + BAR_PAD)
}

#[cfg(windows)]
pub fn thumb_part(scale: f32, kind: ThumbKind, p: (i32, i32)) -> Option<ThumbPart> {
    let (w, h) = thumb_size();
    let (x, y) = (p.0 as f32 / scale, p.1 as f32 / scale);
    if x < 0. || y < 0. || x >= w || y >= h {
        return None;
    }
    if x >= w - 32. && y < 32. {
        return Some(ThumbPart::Close);
    }
    let parts = thumb_parts(kind);
    match row_at(&row_spans(&parts.iter().map(|p| p.1).collect::<Vec<_>>(), THUMB_PAD), THUMB_ROW, scale, p) {
        Some(i) => Some(parts[i].0),
        None => (y < THUMB_ROW).then_some(ThumbPart::Paste),
    }
}

/// `picture` made small enough for the thumbnail's box. Done once, as the full one can be huge.
#[cfg(windows)]
pub fn thumb_picture(scale: f32, picture: &image::RgbaImage) -> image::RgbaImage {
    thumb_fit(picture, (thumb_size().0 - 2. * THUMB_BOX.0) * scale, THUMB_BOX.2 * scale)
}

#[cfg(windows)]
fn thumb_fit(picture: &image::RgbaImage, bw: f32, bh: f32) -> image::RgbaImage {
    let fit = (bw / picture.width() as f32).min(bh / picture.height() as f32).min(1.);
    let size = |v: u32| ((v as f32 * fit) as u32).max(1);
    image::imageops::thumbnail(picture, size(picture.width()), size(picture.height()))
}

/// The little picture shown after a screenshot, with its buttons. Several lie in a pile,
/// the last of `smalls` on top, and `count` shows on them. A recording has a play mark.
#[cfg(windows)]
pub fn thumb(scale: f32, smalls: &[image::RgbaImage], count: usize, kind: ThumbKind, hot: Option<ThumbPart>) -> Sprite {
    let (w, h) = thumb_size();
    let parts = thumb_parts(kind);
    let labels: Vec<_> = parts.iter().map(|p| p.1).collect();
    let mut body = format!(
        r##"<rect x="{}" y="{}" width="{}" height="{}" rx="6" fill="#120f22"/>"##,
        THUMB_BOX.0, THUMB_BOX.1, w - 2. * THUMB_BOX.0, THUMB_BOX.2
    );
    let (tip, advance) = if count > 1 { THUMB_TIP_ALL } else { THUMB_TIP };
    body += &format!(r#"<path transform="translate({} 160) scale(0.9)" fill="{SUBTLE}" d="{tip}"/>"#, (w - advance * 0.9) / 2.);
    body += &row_svg(&labels, THUMB_PAD, THUMB_ROW, TEXT, |i| {
        let lit = hot == Some(parts[i].0);
        match (i, lit) {
            (0, true) => Some(PRIMARY_HOVER),
            (0, false) => Some("url(#primary)"),
            (_, true) => Some(GHOST_HOVER),
            _ => None,
        }
    });
    let mut out = sprite(&panel(w, h, 12., true, &body), w, h, scale, SHADOW);
    let pile = smalls.len() > 1;
    for (i, small) in smalls.iter().enumerate() {
        // Each older one peeks out further up and to the left.
        let shift = |step: f32| ((i as f32 - (smalls.len() - 1) as f32 / 2.) * step * scale) as i32;
        let fitted;
        let small = if pile {
            fitted = thumb_fit(small, (w - 2. * THUMB_BOX.0 - 48.) * scale, (THUMB_BOX.2 - 28.) * scale);
            &fitted
        } else {
            small
        };
        let (bx, by) = (
            out.inset + ((w * scale) as i32 - small.width() as i32) / 2 + shift(16.),
            out.inset + ((THUMB_BOX.1 + THUMB_BOX.2 / 2.) * scale) as i32 - small.height() as i32 / 2 + shift(9.),
        );
        for (x, y, pixel) in small.enumerate_pixels() {
            let at = ((y as i32 + by) as usize * out.width as usize + (x as i32 + bx) as usize) * 4;
            let edge = pile && (x == 0 || y == 0 || x + 1 == small.width() || y + 1 == small.height());
            let alpha = u16::from(pixel.0[3]);
            for c in 0..3 {
                let (new, old) = (u16::from(pixel.0[c]), u16::from(out.rgba[at + c]));
                out.rgba[at + c] = if edge { 150 } else { ((new * alpha + old * (255 - alpha) + 127) / 255) as u8 };
            }
        }
    }
    let cross = cross(scale, hot == Some(ThumbPart::Close));
    let inset = out.inset;
    let px = |v: f32| (v * scale) as i32 + inset;
    over(&mut out, &cross, px(w - 32.), px(12.));
    if matches!(kind, ThumbKind::Film | ThumbKind::Gif) {
        let mark = play_mark(scale);
        over(&mut out, &mark, px(w / 2.) - mark.width as i32 / 2, px(THUMB_BOX.1 + THUMB_BOX.2 / 2.) - mark.height as i32 / 2);
    }
    if count > 1 {
        over(&mut out, &badge(scale, &count.to_string()), px(12.), px(12.));
    }
    out
}

#[cfg(windows)]
fn cross(scale: f32, hot: bool) -> Sprite {
    let fill = if hot { PRIMARY_PRESSED } else { INK };
    sprite(
        &format!(r##"<circle cx="10" cy="10" r="10" fill="{fill}"/><path d="M6.800 6.800l6.400 6.400M13.200 6.800l-6.400 6.400" stroke="{TEXT}" stroke-width="1.500" stroke-linecap="round"/>"##),
        20., 20., scale, 0.,
    )
}

#[cfg(windows)]
fn play_mark(scale: f32) -> Sprite {
    sprite(
        &format!(r##"<circle cx="20" cy="20" r="20" fill="#1c1830" fill-opacity="0.8"/><path d="M15.500 12.500v15l12-7.500z" fill="{TEXT}"/>"##),
        40., 40., scale, 0.,
    )
}

/// The buttons on the recording bar.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RecPart {
    Video,
    Gif,
    /// A picture each time the slide changes.
    Slides,
    /// A picture at every click.
    Clicks,
    Cancel,
    Stop,
    Pause,
    Resume,
    /// Switches what the PC plays on or off.
    Sound,
    Mic,
    Camera,
}

/// The Camera button. Off until it was tried with a real camera; then this is all to change.
#[cfg(windows)]
const CAMERA_READY: bool = false;

/// What the recording bar shows besides the time.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RecLook {
    pub recording: bool,
    pub paused: bool,
    pub sound: bool,
    pub mic: bool,
    pub camera: bool,
    /// It takes pictures, so it counts those and not the seconds.
    pub counts: bool,
}

/// Where Stop begins, after the red dot and the time.
#[cfg(windows)]
const REC_CLOCK: f32 = 74.;
#[cfg(windows)]
const REC_PAD: f32 = 12.;

#[cfg(windows)]
fn rec_row(RecLook { recording, paused, sound, mic, camera, .. }: RecLook) -> (&'static [RecPart], Vec<(&'static str, f32)>, Vec<(f32, f32)>) {
    let (parts, labels, from): (&'static [RecPart], _, _) = if recording {
        if paused {
            (&[RecPart::Stop, RecPart::Resume], vec![REC_STOP, REC_RESUME], REC_CLOCK)
        } else {
            (&[RecPart::Stop, RecPart::Pause], vec![REC_STOP, REC_PAUSE], REC_CLOCK)
        }
    } else if !CAMERA_READY {
        (
            &[RecPart::Video, RecPart::Gif, RecPart::Slides, RecPart::Clicks, RecPart::Sound, RecPart::Mic, RecPart::Cancel],
            vec![REC_VIDEO, REC_GIF, REC_SLIDES, REC_CLICKS, if sound { SOUND_ON } else { SOUND_OFF }, if mic { MIC_ON } else { MIC_OFF }, REC_CANCEL],
            0.,
        )
    } else {
        (
            &[RecPart::Video, RecPart::Gif, RecPart::Slides, RecPart::Clicks, RecPart::Sound, RecPart::Mic, RecPart::Camera, RecPart::Cancel],
            vec![REC_VIDEO, REC_GIF, REC_SLIDES, REC_CLICKS, if sound { SOUND_ON } else { SOUND_OFF }, if mic { MIC_ON } else { MIC_OFF }, if camera { CAM_ON } else { CAM_OFF }, REC_CANCEL],
            0.,
        )
    };
    let spans = row_spans(&labels, REC_PAD).into_iter().map(|(x, w)| (x + from, w)).collect();
    (parts, labels, spans)
}

/// The button under `p`, in physical pixels from the bar's corner.
#[cfg(windows)]
pub fn rec_part(scale: f32, look: RecLook, p: (i32, i32)) -> Option<RecPart> {
    let (parts, _, spans) = rec_row(look);
    row_at(&spans, BAR_PAD, scale, p).map(|i| parts[i])
}

/// The shadow's margin around the bar, in physical pixels.
#[cfg(windows)]
pub fn rec_inset(scale: f32) -> i32 {
    (SHADOW * scale).ceil() as i32
}

/// The recording bar: what to make, or once `seconds` count, the time and Stop.
#[cfg(windows)]
pub fn rec_bar(scale: f32, seconds: u64, look: RecLook, hot: Option<RecPart>) -> Sprite {
    let (parts, labels, spans) = rec_row(look);
    let (x, w) = *spans.last().unwrap();
    let (width, height) = (x + w + BAR_PAD, BUTTON_H + 2. * BAR_PAD);
    let mut body = String::new();
    if look.recording {
        let time = if look.counts { seconds.to_string() } else { format!("{}:{:02}", seconds / 60, seconds % 60) };
        body += if look.paused {
            r##"<path d="M14 15h3v10h-3zM19 15h3v10h-3z" fill="#1c1830"/>"##
        } else {
            r##"<circle cx="18" cy="20" r="5" fill="#d3170c"/>"##
        };
        body += &number_paths(&time, 32., 24.5, 12., INK, &BADGE_GLYPHS);
    }
    for (i, (label, (x, w))) in labels.iter().zip(&spans).enumerate() {
        let fill = match (i, hot == Some(parts[i])) {
            (0, true) => Some(INK_HOVER),
            (0, false) => Some(INK),
            (_, true) => Some(BRIGHT_HOVER),
            _ => None,
        };
        if let Some(fill) = fill {
            body += &format!(r#"<rect x="{x}" y="{BAR_PAD}" width="{w}" height="{BUTTON_H}" rx="8" fill="{fill}"/>"#);
        }
        body += &format!(r#"<path transform="translate({} {})" fill="{}" d="{}"/>"#, x + REC_PAD, BAR_PAD + BUTTON_H / 2. + 5., letters_on(fill, INK), label.0);
    }
    sprite(&bright_panel(width, height, 12., true, &body), width, height, scale, SHADOW)
}

/// The camera's picture in a circle with a yellow edge, mirrored as people know themselves. A
/// plain dark circle until there is one.
#[cfg(windows)]
pub fn camera_circle(side: u32, picture: Option<&image::RgbaImage>) -> Sprite {
    let half = side as f32 / 2.;
    let edge = (side as f32 / 45.).max(2.);
    let mut rgba = vec![0; (side * side * 4) as usize];
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i as u32 % side, i as u32 / side);
        let far = (x as f32 + 0.5 - half).hypot(y as f32 + 0.5 - half);
        // How much of the dot is inside a circle of this size, so the edges are smooth.
        let inside = |size: f32| (size - far + 0.5).clamp(0., 1.);
        let (all, seen) = (inside(half - 0.5), inside(half - 0.5 - edge));
        let [r, g, b] = picture.map_or([0x1c, 0x18, 0x30], |picture| {
            let [r, g, b, _] = picture.get_pixel(side - 1 - x, y).0;
            [r, g, b]
        });
        let mix = |own: u8, yellow: u8| ((f32::from(own) * seen + f32::from(yellow) * (1. - seen)) * all).round() as u8;
        *pixel = [mix(r, 0xfb), mix(g, 0xb5), mix(b, 0x18), (all * 255.).round() as u8];
    }
    Sprite { width: side, height: side, rgba, inset: 0 }
}

/// What can be pressed in the window that cuts a recording.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TrimPart {
    From,
    To,
    Keep,
    Cancel,
}

/// Its measures, logical pixels: the picture's box, and the line with the two ends.
#[cfg(windows)]
const TRIM: (f32, f32) = (640., 500.);
#[cfg(windows)]
const TRIM_BOX: (f32, f32, f32, f32) = (12., 12., 616., 346.);
#[cfg(windows)]
const TRIM_LINE: (f32, f32, f32) = (28., 392., 584.);
#[cfg(windows)]
const TRIM_ROW: f32 = 456.;

#[cfg(windows)]
pub fn trim_size() -> (f32, f32) {
    TRIM
}

/// The picture's box in physical pixels.
#[cfg(windows)]
pub fn trim_picture(scale: f32) -> (f32, f32) {
    (TRIM_BOX.2 * scale, TRIM_BOX.3 * scale)
}

#[cfg(windows)]
pub fn fit_in(picture: &image::RgbaImage, (w, h): (f32, f32)) -> image::RgbaImage {
    thumb_fit(picture, w, h)
}

/// Milliseconds as minutes, seconds and a tenth.
#[cfg(windows)]
pub fn clock(ms: u32) -> String {
    let tenths = (ms + 50) / 100;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

#[cfg(windows)]
fn trim_x(long: u32, at: u32) -> f32 {
    TRIM_LINE.0 + TRIM_LINE.2 * at as f32 / long.max(1) as f32
}

/// The moment under `x`, in physical pixels from the window's corner.
#[cfg(windows)]
pub fn trim_time(scale: f32, long: u32, x: i32) -> i64 {
    ((x as f32 / scale - TRIM_LINE.0) / TRIM_LINE.2 * long as f32).round() as i64
}

#[cfg(windows)]
fn trim_buttons() -> Vec<(f32, f32)> {
    let row = row_spans(&[CUT_KEEP, REC_CANCEL], REC_PAD);
    let (x, w) = row[1];
    let from = TRIM.0 - 12. - x - w;
    row.into_iter().map(|(x, w)| (x + from, w)).collect()
}

#[cfg(windows)]
pub fn trim_part(scale: f32, long: u32, ends: (u32, u32), p: (i32, i32)) -> Option<TrimPart> {
    if let Some(i) = row_at(&trim_buttons(), TRIM_ROW, scale, p) {
        return Some([TrimPart::Keep, TrimPart::Cancel][i]);
    }
    let (x, y) = (p.0 as f32 / scale, p.1 as f32 / scale);
    if (y - TRIM_LINE.1).abs() > 22. || x < TRIM_LINE.0 - 16. || x > TRIM_LINE.0 + TRIM_LINE.2 + 16. {
        return None;
    }
    // The nearer end; where both are close, the side it is pressed on decides.
    let (from, to) = (trim_x(long, ends.0), trim_x(long, ends.1));
    Some(if x < (from + to) / 2. { TrimPart::From } else { TrimPart::To })
}

/// The window that cuts a recording: the picture at the end moved last, the line and the buttons.
#[cfg(windows)]
pub fn trim(scale: f32, picture: Option<&image::RgbaImage>, long: u32, ends: (u32, u32), late: bool, hot: Option<TrimPart>) -> Sprite {
    let (w, h) = TRIM;
    let (left, top, across, tall) = TRIM_BOX;
    let mut body = format!(r##"<rect x="{left}" y="{top}" width="{across}" height="{tall}" rx="6" fill="#120f22"/>"##);
    let (x, y, line) = TRIM_LINE;
    let (from, to) = (trim_x(long, ends.0), trim_x(long, ends.1));
    body += &format!(r##"<rect x="{x}" y="{}" width="{line}" height="8" rx="4" fill="#4a4367"/><rect x="{from}" y="{}" width="{}" height="8" fill="{YELLOW}"/>"##, y - 4., y - 4., to - from);
    for (at, on, part) in [(from, !late, TrimPart::From), (to, late, TrimPart::To)] {
        let fill = if hot == Some(part) { PRIMARY_HOVER } else { YELLOW };
        let ring = if on { TEXT } else { "#1c1830" };
        body += &format!(r##"<rect x="{}" y="{}" width="12" height="32" rx="5" fill="{fill}" stroke="{ring}" stroke-width="2"/><path d="M{at} {}v12" stroke="#1c1830" stroke-width="2" stroke-linecap="round"/>"##, at - 6., y - 16., y - 6.);
    }
    // Its two times on the left and right, and how long the kept part is in the middle.
    let place = |text: &str, middle: f32| middle - mono_width(text, 12.) / 2.;
    let (first, last, kept) = (clock(ends.0), clock(ends.1), clock(ends.1 - ends.0));
    body += &number_paths(&first, x - 6., y + 36., 12., SUBTLE, &BADGE_GLYPHS);
    body += &number_paths(&last, x + line + 6. - mono_width(&last, 12.), y + 36., 12., SUBTLE, &BADGE_GLYPHS);
    body += &number_paths(&kept, place(&kept, w / 2.), y + 36., 12., YELLOW, &BADGE_GLYPHS);
    body += &format!(r#"<path transform="translate(16 {}) scale(0.95)" fill="{SUBTLE}" d="{}"/>"#, TRIM_ROW + 21., CUT_HINT.0);
    for (i, (label, (x, w))) in [CUT_KEEP, REC_CANCEL].iter().zip(trim_buttons()).enumerate() {
        let lit = hot == Some([TrimPart::Keep, TrimPart::Cancel][i]);
        let fill = match (i, lit) {
            (0, true) => Some(PRIMARY_HOVER),
            (0, false) => Some("url(#primary)"),
            (_, true) => Some(GHOST_HOVER),
            _ => None,
        };
        if let Some(fill) = fill {
            body += &format!(r#"<rect x="{x}" y="{TRIM_ROW}" width="{w}" height="{BUTTON_H}" rx="8" fill="{fill}"/>"#);
        }
        body += &format!(r#"<path transform="translate({} {})" fill="{}" d="{}"/>"#, x + REC_PAD, TRIM_ROW + BUTTON_H / 2. + 5., letters_on(fill, TEXT), label.0);
    }
    // No shadow: blurring one this big takes longer than a hand takes to drag an end.
    let mut out = sprite(&panel(w, h, 12., false, &body), w, h, scale, SHADOW);
    if let Some(picture) = picture {
        let look = Sprite { width: picture.width(), height: picture.height(), rgba: picture.as_raw().clone(), inset: 0 };
        let middle = |from: f32, size: f32, own: u32| out.inset + ((from + size / 2.) * scale) as i32 - own as i32 / 2;
        let at = (middle(left, across, look.width), middle(top, tall, look.height));
        over(&mut out, &look, at.0, at.1);
    }
    out
}

/// A yellow frame around a word that was found, dark at its edges so it shows on any colour.
#[cfg(windows)]
pub fn found_frame(width: u32, height: u32, line: u32) -> Sprite {
    let mut rgba = vec![0; (width * height * 4) as usize];
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i as u32 % width, i as u32 / width);
        let edge = x.min(y).min(width - 1 - x).min(height - 1 - y);
        if edge < line {
            *pixel = if edge == 0 || edge + 1 == line { [0x1c, 0x18, 0x30, 255] } else { [0xff, 0xb8, 0x1c, 255] };
        }
    }
    Sprite { width, height, rgba, inset: 0 }
}

/// One side of the line around what is being recorded.
#[cfg(windows)]
pub fn rec_line(width: u32, height: u32) -> Sprite {
    Sprite { width, height, rgba: [0xff, 0x3b, 0x30, 0xff].repeat((width * height) as usize), inset: 0 }
}

/// Whether `p` is on the cross of a pinned picture of `size`, in physical pixels.
#[cfg(windows)]
pub fn on_pin_close(scale: f32, size: (i32, i32), p: (i32, i32)) -> bool {
    let reach = (28. * scale) as i32;
    p.0 >= size.0 - reach && p.0 < size.0 && p.1 >= 0 && p.1 < reach
}

/// A pinned picture at `size` physical pixels, with a thin edge, and a cross while `hot`.
#[cfg(windows)]
pub fn pin(scale: f32, picture: &image::RgbaImage, (w, h): (u32, u32), hot: bool, on_cross: bool, solid: f32) -> Sprite {
    let mut rgba = if picture.dimensions() == (w, h) {
        picture.clone()
    } else {
        image::imageops::resize(picture, w, h, image::imageops::FilterType::Triangle)
    };
    let edge = (scale.round() as u32).max(1);
    for (x, y, pixel) in rgba.enumerate_pixels_mut() {
        if x < edge || y < edge || x + edge >= w || y + edge >= h {
            *pixel = image::Rgba([0x8a, 0x8a, 0x92, 255]);
        } else if pixel.0[3] < 255 {
            // Not fully clear, or clicks there would fall through to the window behind.
            let a = u16::from(pixel.0[3]);
            pixel.0 = [0, 1, 2].map(|c| (u16::from(pixel.0[c]) * a / 255) as u8).into_iter().chain([a.max(1) as u8]).collect::<Vec<_>>().try_into().unwrap();
        }
    }
    let mut out = Sprite { width: w, height: h, rgba: rgba.into_raw(), inset: 0 };
    let cross = cross(scale, on_cross);
    let gap = (4. * scale) as u32;
    if hot && w >= cross.width + gap && h >= cross.height + gap {
        over(&mut out, &cross, (w - cross.width - gap) as i32, gap as i32);
    }
    if solid < 1. {
        // Every part, as the colours are already multiplied by how solid they are.
        out.rgba.iter_mut().for_each(|v| *v = (f32::from(*v) * solid).round() as u8);
    }
    out
}

/// Puts premultiplied `top` on `under` at (x, y); it must fit.
#[cfg(windows)]
fn over(under: &mut Sprite, top: &Sprite, x: i32, y: i32) {
    for row in 0..top.height as usize {
        for col in 0..top.width as usize {
            let from = (row * top.width as usize + col) * 4;
            let to = ((row + y as usize) * under.width as usize + col + x as usize) * 4;
            let keep = 255 - u16::from(top.rgba[from + 3]);
            for c in 0..4 {
                under.rgba[to + c] = top.rgba[from + c] + ((u16::from(under.rgba[to + c]) * keep + 127) / 255) as u8;
            }
        }
    }
}

#[cfg(windows)]
fn notice(scale: f32, (path, advance): (&str, f32)) -> Sprite {
    let width = advance + 24.;
    let body = format!(r#"<path transform="translate(12 22)" fill="{TEXT}" d="{path}"/>"#);
    sprite(&panel(width, 34., 7., false, &body), width, 34., scale, 0.)
}

/// The "W × H" badge shown above a selection or snapped window.
pub fn badge(scale: f32, text: &str) -> Sprite {
    let size = 12.;
    let w = mono_width(text, size) + 16.;
    let h = 24.;
    let body = number_paths(text, 8., 16.5, size, SUBTLE, &BADGE_GLYPHS);
    // No shadow: the sprite has no margin for one, so it would be blurred and then clipped.
    sprite(&panel(w, h, 7., false, &body), w, h, scale, 0.)
}

/// The magnifier badge under the capture loupe: swatch + `#RRGGBB` on the first line, pointer
/// coordinates on the second. Fixed 120 px width (matching the 15x15 loupe) unless coordinates
/// exceed it so Windows `loupe_rect` invalidation covers the whole sprite.
pub fn loupe_badge(scale: f32, x: i32, y: i32, color: [u8; 3]) -> Sprite {
    let size = 12.;
    let hex = format_hex(color);
    let coords = format!("{x}, {y}");
    let w = (mono_width(&coords, size) + 16.).max(120.);
    let h = 42.;
    let mut body = format!(
        r##"<rect x="8" y="7" width="10" height="10" rx="2.5" fill="{hex}" stroke="#fafafa33" stroke-width="1"/>"##
    );
    body += &number_paths(&hex, 24., 16.5, size, TEXT, &BADGE_GLYPHS);
    body += &number_paths(&coords, 8., 34., size, SUBTLE, &BADGE_GLYPHS);
    sprite(&panel(w, h, 7., false, &body), w, h, scale, 0.)
}

/// The capture-delay countdown shown by the pointer: the seconds left in a small panel, with a
/// margin for the panel's shadow since it floats over whatever is on screen.
pub fn countdown(scale: f32, seconds: u8) -> Sprite {
    let (w, h) = (40., 40.);
    let text = seconds.to_string();
    let x = 20. - text.len() as f32 * 0.6 * 18. / 2.;
    let body = number_paths(&text, x, 27., 18., TEXT, &COUNTDOWN_GLYPHS);
    sprite(&panel(w, h, 12., true, &body), w, h, scale, SHADOW)
}

/// Text here is a physical coordinate, a selection size, a hex color, or the countdown in seconds.
fn number_paths(text: &str, origin: f32, baseline: f32, size: f32, color: &str, glyphs: &[&str]) -> String {
    use std::fmt::Write;
    let mut body = String::new();
    for (position, ch) in text.chars().enumerate() {
        let index = match ch {
            '0'..='9' => ch as usize - '0' as usize,
            '-' => 10,
            ',' => 11,
            '×' => 12,
            '#' => 13,
            'A'..='F' => 14 + (ch as usize - 'A' as usize),
            ':' => 20,
            '.' => 21,
            ' ' => continue,
            _ => unreachable!("capture label character: {ch:?}"),
        };
        let x = origin + position as f32 * (0.6 * size);
        write!(body, r#"<path transform="translate({x} {baseline})" fill="{color}" d="{}"/>"#, glyphs[index]).unwrap();
    }
    body
}

/// The capture label glyphs advance by 0.6 em in Ioskeley Mono.
fn mono_width(text: &str, size: f32) -> f32 {
    (text.chars().count() as f32 * 0.6 * size).ceil()
}

/// The Crop mark at `px` square in `color` (a CSS color).
#[cfg(not(windows))]
pub fn logo_colored(px: u32, color: &str) -> Sprite {
    let svg = include_str!("../assets/icons/logo.svg").replace("#000", color);
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).expect("logo SVG is valid");
    let mut pixmap = tiny_skia::Pixmap::new(px, px).expect("non-empty icon");
    let scale = px as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Sprite {
        width: px,
        height: px,
        rgba: pixmap.take(),
        inset: 0,
    }
}

/// Gradients and the shadow filter the panel and its buttons refer to.
const DEFS: &str = r##"<defs>
<linearGradient id="panel" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2a2443"/><stop offset="1" stop-color="#1c1830"/></linearGradient>
<linearGradient id="primary" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fbb518"/><stop offset="1" stop-color="#fbb518"/></linearGradient>
<filter id="shadow" x="-50%" y="-50%" width="200%" height="200%"><feDropShadow dx="0" dy="2" stdDeviation="3" flood-opacity="0.2"/><feDropShadow dx="0" dy="6" stdDeviation="6" flood-opacity="0.28"/></filter>
</defs>"##;

/// edit.here's floating panel: top-lit gradient, 1px edge, and with `shadow` the editor panels'
/// two-layer shadow (the sprite needs a margin for it).
fn panel(w: f32, h: f32, radius: f32, shadow: bool, body: &str) -> String {
    let filter = if shadow { r#" filter="url(#shadow)""# } else { "" };
    format!(
        r##"{DEFS}<rect width="{w}" height="{h}" rx="{radius}" fill="url(#panel)"{filter}/>
<rect x="0.5" y="0.5" width="{}" height="{}" rx="{}" fill="none" stroke="#80808a33"/>
{body}"##,
        w - 1.,
        h - 1.,
        radius - 0.5
    )
}

/// The same panel in the website's yellow, for the bars on the capture screen.
fn bright_panel(w: f32, h: f32, radius: f32, shadow: bool, body: &str) -> String {
    panel(w, h, radius, shadow, body)
        .replacen(r#"fill="url(#panel)""#, &format!(r#"fill="{YELLOW}""#), 1)
        .replacen("#80808a33", "#1c183040", 1)
}

/// An icon from `assets/icons` as a nested SVG at (x, y), stroked in `color`.
fn icon_svg(name: &str, x: f32, y: f32, size: f32, color: &str) -> String {
    let source = ICONS.iter().find(|(n, _)| *n == name).expect("known icon").1;
    let inner = &source[source.find('>').expect("svg tag") + 1..source.rfind("</svg>").expect("svg end")];
    format!(
        r#"<svg x="{x}" y="{y}" width="{size}" height="{size}" viewBox="0 0 24 24" fill="none">{}</svg>"#,
        inner.replace("#000", color)
    )
}

/// Renders `body` (a `w` x `h` logical drawing) at `scale`, with `margin` logical pixels of
/// room around it for a shadow.
fn sprite(body: &str, w: f32, h: f32, scale: f32, margin: f32) -> Sprite {
    // Whole physical pixels, so the content lands on the same pixel grid as without a margin.
    let inset = (margin * scale).ceil();
    let m = inset / scale;
    let (w, h) = (w + 2. * m, h + 2. * m);
    let body = format!(r#"<g transform="translate({m} {m})">{body}</g>"#);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{body}</svg>"#
    );
    let options = usvg::Options::default();
    let tree = usvg::Tree::from_str(&svg, &options).expect("chrome SVG is valid");
    let (pw, ph) = ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
    let mut pixmap = tiny_skia::Pixmap::new(pw, ph).expect("non-empty sprite");
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Sprite {
        width: pw,
        height: ph,
        rgba: pixmap.take(),
        inset: inset as i32,
    }
}

/// Blink's face over its yellow. `sad` is the one with the puppy eyes.
pub fn face(scale: f32, sad: bool) -> Sprite {
    let art = if sad { include_str!("../assets/face/puppy.svg") } else { include_str!("../assets/face/glad.svg") };
    let art = art.replacen("<svg ", r#"<svg width="110" height="80" "#, 1);
    sprite(&format!(r##"<rect width="110" height="80" fill="#fbb518"/>{art}"##), 110., 80., scale, 0.)
}

/// Black or white, whichever stands out on a pixel of this color: the magnifier's center
/// marker inverts against the pixel it marks, so it shows on white pages and dark themes alike.
pub fn marker_on(rgb: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = rgb.map(u32::from);
    if (r * 299 + g * 587 + b * 114) / 1000 > 140 { [0, 0, 0] } else { [255, 255, 255] }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At 150% a laptop's screen is 910 of these wide.
    #[cfg(windows)]
    #[test]
    fn the_recording_bar_fits_a_small_laptop() {
        let (parts, _, spans) = rec_row(RecLook::default());
        for (part, (x, w)) in parts.iter().zip(&spans) {
            println!("bar {part:?} {x} {w}");
        }
        let (x, w) = spans.last().unwrap();
        assert!(x + w + 2. * (BAR_PAD + SHADOW) < 880.);
    }


    #[cfg(windows)]
    #[test]
    fn the_cut_window_has_everything_in_its_place() {
        let picture = image::RgbaImage::from_fn(800, 450, |x, y| image::Rgba([(x / 4) as u8, (y / 2) as u8, 120, 255]));
        for scale in [1., 1.5, 2.] {
            let fitted = fit_in(&picture, trim_picture(scale));
            for _ in 0..3 {
                let begun = std::time::Instant::now();
                trim(scale, Some(&fitted), 9000, (2000, 6500), true, None);
                println!("cut drawn at {scale} in {:?}", begun.elapsed());
            }
            for ends in [(0, 9000), (2000, 6500), (8800, 9000)] {
                let art = trim(scale, Some(&fitted), 9000, ends, true, Some(TrimPart::Keep));
                if let Ok(dir) = std::env::var("BLINK_ART_OUT") {
                    image::RgbaImage::from_raw(art.width, art.height, art.rgba.clone()).unwrap().save(format!("{dir}/cut-{scale}-{}.png", ends.0)).unwrap();
                    let round = camera_circle(150, Some(&image::imageops::thumbnail(&picture, 150, 150)));
                    image::RgbaImage::from_raw(150, 150, round.rgba).unwrap().save(format!("{dir}/circle.png")).unwrap();
                }
            }
            let at = |x: f32, y: f32| ((x * scale) as i32, (y * scale) as i32);
            let press = |x: f32| trim_part(scale, 9000, (2000, 6500), at(x, TRIM_LINE.1));
            assert_eq!(press(trim_x(9000, 2000)), Some(TrimPart::From));
            assert_eq!(press(trim_x(9000, 6500)), Some(TrimPart::To));
            assert_eq!(trim_part(scale, 9000, (0, 9000), at(300., 100.)), None);
            let (x, w) = trim_buttons()[0];
            assert_eq!(trim_part(scale, 9000, (0, 9000), at(x + w / 2., TRIM_ROW + 10.)), Some(TrimPart::Keep));
            assert!(trim_time(scale, 9000, at(trim_x(9000, 4000), 0.).0).abs_diff(4000) < 30);
        }
        let (x, w) = trim_buttons()[0];
        println!("cut: keep {x} {w}, thumb {:?}, film {:?}", thumb_size(), row_spans(&FILM_PARTS.map(|p| p.1), THUMB_PAD));
        assert!(CUT_HINT.1 * 0.95 + 16. < x);
        assert_eq!((clock(0), clock(61_250), clock(5949)), ("0:00.0".into(), "1:01.3".into(), "0:05.9".into()));
    }

    /// A changed message that is not in the list would go to the tray, where many never see it.
    #[cfg(windows)]
    #[test]
    fn copy_words_answers_are_drawn_on_the_screen() {
        for source in [include_str!("win/overlay.rs"), include_str!("win/long.rs"), include_str!("win/thumb.rs"), include_str!("win/pin.rs"), include_str!("win/rec.rs")] {
            for said in source.split("notify_error(\"").skip(1) {
                let said = said.split('"').next().unwrap();
                assert!(say(1., said).is_some(), "{said}");
            }
        }
        for message in [
            "Copied. Press Ctrl + V to paste the words.",
            "QR code copied. Press Ctrl + V to paste what it says.",
            "No words or QR code found there. Try a bigger box.",
            "Could not pin the picture. Try again.",
            "Could not record the screen. Try again.",
            "This Windows has no video encoder. Record a GIF instead.",
            "Could not save the recording. Check that the disk has space.",
            "That is too small to record. Drag a bigger box.",
            "That is too big to record. Pick one screen.",
        ] {
            assert!(say(1., message).is_some(), "{message}");
        }
        assert!(say(1., "something else").is_none());
    }

    #[test]
    fn concurrent_bar_requests_share_one_panel() {
        // The Wayland warm-up worker can race the first user interaction.
        let start = std::sync::Barrier::new(2);
        let request = || {
            start.wait();
            bar_base(1.375, Buttons::Labeled)
        };
        std::thread::scope(|scope| {
            let worker = scope.spawn(request);
            let panel = request();
            assert!(Arc::ptr_eq(&panel, &worker.join().unwrap()));
        });
    }

    #[test]
    fn bar_over_cached_panel_matches_one_pass() {
        let (w, h) = bar_size(Buttons::Labeled);
        for state in [(None, None, None), (Some(1), Some(0), None), (Some(2), None, Some(2))] {
            let composed = bar(2., Buttons::Labeled, state.0, state.1, state.2);
            let one = sprite(&bright_panel(w, h, 12., true, &bar_buttons(Buttons::Labeled, state.0, state.1, state.2)), w, h, 2., SHADOW);
            let worst = composed.rgba.iter().zip(&one.rgba).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(worst <= 2, "differs by {worst}");
        }
    }

    /// Each button's icon-and-label ink should sit visually centered: the gaps to the button's
    /// edges may differ by the optical allowance, not by a mis-measured label.
    #[test]
    fn button_content_looks_centered() {
        let k = 2.;
        for buttons in [Buttons::Labeled, Buttons::IconOnly] {
        let sprite = bar(k, buttons, None, None, None);
        for (action, (x, w)) in Action::ALL.into_iter().zip(button_spans(buttons)) {
            let (left, right) = ((x * k) as u32 + sprite.inset as u32, ((x + w) * k) as u32 + sprite.inset as u32);
            let ink: Vec<u32> = (left..right)
                .filter(|&px| {
                    // The middle of the button, clear of its round corners.
                    (sprite.height * 2 / 5..sprite.height * 3 / 5).any(|py| {
                        let p = &sprite.rgba[((py * sprite.width + px) * 4) as usize..][..4];
                        let primary = action == Action::Copy;
                        p[3] == 255 && if primary { p[0] > 200 } else { p[0] < 90 }
                    })
                })
                .collect();
            let gap_left = (ink[0] - left) as f32 / k;
            let gap_right = (right - 1 - ink[ink.len() - 1]) as f32 / k;
            println!("{buttons:?} {action:?}: {gap_left} | {gap_right}");
            assert!((gap_left - gap_right).abs() <= 2., "{action:?}: {gap_left} vs {gap_right}");
        }
        }
    }

    #[test]
    fn bar_layout_places_and_hit_tests_buttons() {
        let area = [0, 0, 1920, 1080];
        for (buttons, scale) in [(Buttons::Labeled, 1.), (Buttons::Labeled, 2.), (Buttons::IconOnly, 1.5)] {
            let layout = BarLayout::place([200, 100, 600, 400], area, buttons, scale);
            assert!(layout.origin.1 > 400, "places below selection when room allows");
            for (i, &[x0, y0, x1, y1]) in layout.buttons.iter().enumerate() {
                assert_eq!(layout.button_at(((x0 + x1) / 2, (y0 + y1) / 2)), Some(i));
            }
            // Outside bar returns None.
            assert_eq!(layout.button_at((layout.origin.0 - 1, layout.origin.1)), None);
            assert_eq!(layout.button_at((layout.origin.0, layout.origin.1 + layout.size.1 + 1)), None);
        }
        // Selection touching bottom edge places bar inside selection's bottom edge.
        let bottom = BarLayout::place([200, 700, 600, 1080], area, Buttons::Labeled, 1.);
        assert!(bottom.origin.1 + bottom.size.1 <= 1080);
        assert!(bottom.origin.1 < 1080);
    }

    #[test]
    fn bar_renders_at_scale() {
        let sprite = bar(1.5, Buttons::Labeled, Some(1), Some(0), None);
        let (w, h) = bar_size(Buttons::Labeled);
        let margin = 2 * sprite.inset as u32;
        assert_eq!((sprite.width, sprite.height), ((w * 1.5).ceil() as u32 + margin, (h * 1.5).ceil() as u32 + margin));
        // The website's yellow, with ink on it.
        assert!(sprite.rgba.chunks_exact(4).any(|p| p == [0xfb, 0xb5, 0x18, 255]));
        assert!(sprite.rgba.chunks_exact(4).any(|p| p == [0x1c, 0x18, 0x30, 255]));
        if let Ok(dir) = std::env::var("CHROME_PNG") {
            let unpremultiply = |s: &Sprite| {
                image::RgbaImage::from_fn(s.width, s.height, |x, y| {
                    let i = ((y * s.width + x) * 4) as usize;
                    let p = &s.rgba[i..i + 4];
                    let a = p[3].max(1) as u32;
                    image::Rgba([
                        (p[0] as u32 * 255 / a) as u8,
                        (p[1] as u32 * 255 / a) as u8,
                        (p[2] as u32 * 255 / a) as u8,
                        p[3],
                    ])
                })
            };
            unpremultiply(&sprite).save(format!("{dir}/bar.png")).unwrap();
            unpremultiply(&bar(1.5, Buttons::IconOnly, None, Some(0), None)).save(format!("{dir}/bar-icons.png")).unwrap();
            #[cfg(windows)]
            {
                let all = [Tool::Area, Tool::Free, Tool::Screen, Tool::Long, Tool::Words, Tool::Record, Tool::Several, Tool::Delay, Tool::Close];
                unpremultiply(&tools(1.5, &all, &[Tool::Area], None)).save(format!("{dir}/strip.png")).unwrap();
                let picture = image::RgbaImage::from_pixel(300, 160, image::Rgba([120, 190, 240, 255]));
                unpremultiply(&thumb(1.5, &[thumb_picture(1.5, &picture)], 1, ThumbKind::Shot, None)).save(format!("{dir}/thumb.png")).unwrap();
                let look = RecLook { mic: true, ..Default::default() };
                unpremultiply(&rec_bar(1.5, 0, look, None)).save(format!("{dir}/rec.png")).unwrap();
                unpremultiply(&rec_bar(1.5, 42, RecLook { recording: true, ..look }, None)).save(format!("{dir}/rec-on.png")).unwrap();
            }
            unpremultiply(&face(3., true)).save(format!("{dir}/puppy.png")).unwrap();
            unpremultiply(&face(3., false)).save(format!("{dir}/glad.png")).unwrap();
            unpremultiply(&badge(1.5, "934 × 583")).save(format!("{dir}/badge.png")).unwrap();
            unpremultiply(&loupe_badge(2., 1240, 680, [0x3b, 0x82, 0xf6])).save(format!("{dir}/loupe-badge.png")).unwrap();
        }
    }

    #[cfg(windows)]
    #[test]
    fn strip_and_thumbnail_buttons_are_where_they_are_drawn() {
        let all = [Tool::Area, Tool::Free, Tool::Long];
        let (w, h) = tools_size(&all);
        let strip = tools(1.5, &all, &[Tool::Area], None);
        assert_eq!((strip.width, strip.height), ((w * 1.5).ceil() as u32, (h * 1.5).ceil() as u32));
        assert_eq!(tool_at(1.5, &all, (20, 30)), Some(0));
        assert_eq!(tool_at(1.5, &all, (strip.width as i32 - 20, 30)), Some(2));
        assert_eq!(tool_at(1.5, &all, (20, strip.height as i32 + 1)), None);
        for scale in [1., 1.25, 2.] {
            let picture = image::RgbaImage::from_pixel(3000, 9000, image::Rgba([9, 200, 9, 255]));
            let small = thumb_picture(scale, &picture);
            let art = thumb(scale, std::slice::from_ref(&small), 3, ThumbKind::Shot, None);
            let (w, h) = ((art.width as i32) - 2 * art.inset, (art.height as i32) - 2 * art.inset);
            assert_eq!(thumb_part(scale, ThumbKind::Shot, (w / 2, h / 4)), Some(ThumbPart::Paste));
            // The bar's buttons are where they are drawn, and the clock is not one of them.
            let (asks, runs) = (RecLook::default(), RecLook { recording: true, ..Default::default() });
            let bar = rec_bar(scale, 0, asks, None);
            let end = bar.width as i32 - 2 * bar.inset - 14;
            assert_eq!(bar.inset, rec_inset(scale));
            assert_eq!((rec_part(scale, asks, (20, 20)), rec_part(scale, asks, (end, 20))), (Some(RecPart::Video), Some(RecPart::Cancel)));
            let bar = rec_bar(scale, 3599, runs, None);
            let end = bar.width as i32 - 2 * bar.inset - 14;
            assert_eq!((rec_part(scale, runs, (20, 20)), rec_part(scale, runs, (end, 20))), (None, Some(RecPart::Pause)));
            assert_eq!(thumb_part(scale, ThumbKind::Film, (w - 12, 12)), Some(ThumbPart::Close));
            assert_eq!(thumb_part(scale, ThumbKind::Shot, (w - 14, h - 14)), Some(ThumbPart::More));
            // Tall, wide and tiny pictures all stay inside the box, alone or in a pile.
            for (pw, ph) in [(4000, 30), (30, 4000), (1, 1), (1920, 1080)] {
                let small = thumb_picture(scale, &image::RgbaImage::from_pixel(pw, ph, image::Rgba([9, 9, 9, 255])));
                for n in 1..=THUMB_PILE {
                    thumb(scale, &vec![small.clone(); n], n, if n == 1 { ThumbKind::Film } else { ThumbKind::Made }, None);
                }
            }
            assert_eq!(thumb_part(scale, ThumbKind::Paper, (w + 1, 12)), None);
            // Every kind can be thrown away from its own row.
            for kind in [ThumbKind::Shot, ThumbKind::Film, ThumbKind::Gif, ThumbKind::Made, ThumbKind::Paper] {
                let parts = thumb_parts(kind);
                let at = parts.iter().position(|part| part.0 == ThumbPart::Delete).unwrap();
                let (x, wide) = row_spans(&parts.iter().map(|part| part.1).collect::<Vec<_>>(), THUMB_PAD)[at];
                let middle = (((x + wide / 2.) * scale) as i32, ((THUMB_ROW + BUTTON_H / 2.) * scale) as i32);
                assert_eq!(thumb_part(scale, kind, middle), Some(ThumbPart::Delete));
            }
        }
    }

    #[test]
    fn loupe_badge_formats_hex_and_renders_swatch() {
        assert_eq!(format_hex([0xe0, 0x7a, 0x95]), "#E07A95");
        assert_eq!(format_hex([0x00, 0x0f, 0xff]), "#000FFF");
        let s = loupe_badge(1., 1240, 680, [0x22, 0xcc, 0x44]);
        assert_eq!((s.width, s.height), (120, 42));
        // Swatch interior around (13, 12) should contain the vivid green sample color.
        let i = ((12 * s.width + 13) * 4) as usize;
        assert!(s.rgba[i + 1] > 180 && s.rgba[i] < 60 && s.rgba[i + 2] < 90);
        // Hex glyphs (#22CC44) put bright TEXT pixels on the upper row.
        assert!(
            (0..22).any(|y| (24..90).any(|x| {
                let p = &s.rgba[((y * s.width + x) * 4) as usize..][..4];
                p[0] > 220 && p[1] > 220 && p[2] > 220
            }))
        );
    }
}
