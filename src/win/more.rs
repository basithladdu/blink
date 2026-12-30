//! The More menu on the little picture and in the gallery: what people do with a screenshot
//! after taking it. Each choice makes a new file or puts text on the clipboard; the screenshot
//! itself is never changed. Nothing leaves the PC, except the fingerprint of a picture when the
//! person asks for a date that others can check, and the picture itself when they upload it.

use super::*;
use crate::{ocr::Word, office, render};
use image::GrayImage;
use std::path::Path;
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Task {
    Fit(usize),
    Pdf(Option<usize>),
    Word,
    Excel,
    Across,
    Down,
    Cut,
    Size(u32, u32),
    Stamp,
    Seal,
    Changed,
    Light,
    Border,
    Signature,
    /// The size of one photo, in tenths of a millimetre.
    Photos(u32, u32),
    Markdown,
    Csv,
    OnlyFor(String),
    Hide(String),
    Table,
    Total,
    Text,
    Payment,
    Fingerprint,
    /// Puts the picture on the internet and copies the link.
    Link,
    /// Paste the picture and move its file to the Recycle Bin.
    Once,
    /// Opens the window that cuts a recording.
    Shorter,
    /// A smaller copy of a GIF.
    Smaller(usize),
}

/// What came out: files, or words for the clipboard, and what to tell the person.
pub(crate) struct Made {
    pub files: Vec<PathBuf>,
    /// The words, and the same as a web table for Excel.
    text: Option<(String, Option<String>)>,
    pub say: String,
    /// A picture for the corner.
    small: Option<RgbaImage>,
    /// Not pictures but a document.
    paper: bool,
}

/// Uploading. Off until blink.wedevit.in has a place for the pictures; then this is all to change.
const LINK_READY: bool = false;
/// The most the website takes.
const LINK_MOST: usize = 5_000_000;

const LIMITS: [(usize, &str); 7] = [
    (20_000, "20 KB"), (50_000, "50 KB"), (100_000, "100 KB"), (200_000, "200 KB"), (500_000, "500 KB"), (1_000_000, "1 MB"), (2_000_000, "2 MB"),
];

/// What GitHub, Discord and most mail take.
const GIF_LIMITS: [(usize, &str); 4] = [(2_000_000, "2 MB"), (5_000_000, "5 MB"), (10_000_000, "10 MB"), (25_000_000, "25 MB")];

fn limit_name(limit: usize) -> &'static str {
    LIMITS.iter().find(|known| known.0 == limit).map_or("the limit", |known| known.1)
}

/// Shows the menu at the pointer and asks for what the choice still needs. It runs its own
/// message loop, so nothing of the app may be borrowed.
pub(crate) fn ask(owner: HWND, count: usize, corner: bool) -> Option<Task> {
    const PDF: usize = 20;
    const FIRST: usize = 40;
    let mut groups: [(&str, Vec<(Task, &str)>); 5] = [
        ("For a form or an office", vec![
            (Task::Size(0, 0), "Set the exact size..."),
            (Task::Signature, "Clean up a signature"),
            (Task::Photos(350, 450), "Fill an A4 page with 35 x 45 mm photos"),
            (Task::Photos(508, 508), "Fill an A4 page with 2 x 2 inch photos"),
        ]),
        ("For proof", vec![
            (Task::Seal, "Add a date that others can check"),
            (Task::Stamp, "Write the date, time and window on it"),
            (Task::OnlyFor(String::new()), "Write \"Only for ...\" across it..."),
            (Task::Fingerprint, "Copy the file's fingerprint (SHA-256)"),
        ]),
        ("For a report or a guide", vec![
            (Task::Word, "Word file with numbered steps"),
            (Task::Excel, "Excel file with the pictures"),
            (Task::Across, "Put side by side"),
            (Task::Down, "Put one below another"),
            (Task::Changed, "Mark what changed between two"),
            (Task::Light, "Make a dark picture light, for printing"),
            (Task::Border, "Add a thin border"),
        ]),
        ("Copy the words or numbers", vec![
            (Task::Table, "Copy as a table for Excel"),
            (Task::Markdown, "Copy as a table for Markdown"),
            (Task::Csv, "Make a CSV file of the table"),
            (Task::Total, "Copy the total of the numbers"),
            (Task::Text, "Copy the words without line breaks"),
            (Task::Payment, "Copy the payment number (UTR)"),
        ]),
        ("", vec![
            (Task::Hide(String::new()), "Black out a word everywhere..."),
            (Task::Cut, "Cut a long page for WhatsApp"),
        ]),
    ];
    // Only the corner knows where a paste goes, and a pile is pasted as files.
    if corner && count == 1 {
        groups[4].1.push((Task::Once, "Paste it, and don't keep the file"));
    }
    if LINK_READY && count == 1 {
        groups[4].1.push((Task::Link, "Upload it and copy a link..."));
    }
    let choice = unsafe {
        let menu = CreatePopupMenu();
        let (fit, pdf) = (CreatePopupMenu(), CreatePopupMenu());
        AppendMenuW(pdf, MF_STRING, PDF, w!("Best quality"));
        for (i, (_, name)) in LIMITS.iter().enumerate() {
            let name = text16(&format!("Under {name}"));
            AppendMenuW(fit, MF_STRING, 1 + i, name.as_ptr());
            if i > 1 {
                AppendMenuW(pdf, MF_STRING, PDF + 1 + i, name.as_ptr());
            }
        }
        AppendMenuW(menu, MF_POPUP, fit as usize, w!("Make it fit a file limit"));
        AppendMenuW(menu, MF_POPUP, pdf as usize, w!("One PDF on A4 pages"));
        let mut id = FIRST;
        for (name, tasks) in &groups {
            // A choice without a group stands in the menu itself.
            let list = if name.is_empty() { menu } else { CreatePopupMenu() };
            for (task, name) in tasks {
                let off = match task {
                    Task::Across | Task::Down => count < 2,
                    Task::Changed => count != 2,
                    _ => false,
                };
                AppendMenuW(list, MF_STRING | if off { MF_GRAYED } else { 0 }, id, text16(name).as_ptr());
                id += 1;
            }
            if !name.is_empty() {
                AppendMenuW(menu, MF_POPUP, list as usize, text16(name).as_ptr());
            }
        }
        let mut at = POINT::default();
        GetCursorPos(&mut at);
        front_for_menu(owner);
        let choice = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, at.x, at.y, 0, owner, null());
        DestroyMenu(menu);
        PostMessageW(owner, WM_NULL, 0, 0);
        choice as usize
    };
    let task = match choice {
        0 => return None,
        PDF => Task::Pdf(None),
        n if n < PDF => Task::Fit(LIMITS.get(n - 1)?.0),
        n if n < FIRST => Task::Pdf(Some(LIMITS.get(n - PDF - 1)?.0)),
        n => groups.into_iter().flat_map(|group| group.1).nth(n - FIRST)?.0,
    };
    Some(match task {
        Task::OnlyFor(_) => Task::OnlyFor(question("Who is this copy for?", "For example: Only for my bank loan, 28 Dec 2026", "Write it")?),
        Task::Hide(_) => Task::Hide(question("Black out a word", "The name or word to cover everywhere in the picture", "Cover it")?),
        Task::Size(..) => {
            let answer = question("Set the exact size", "Width x height in pixels, for example 1280 x 720", "Make it")?;
            // A size that makes no sense is told when it is made.
            let (w, h) = size_of_answer(&answer).unwrap_or((0, 0));
            Task::Size(w, h)
        }
        Task::Seal if !agreed(owner) => return None,
        Task::Link if !upload(owner) => return None,
        task => task,
    })
}

/// The menu for a GIF: how small it must be, or cut it shorter.
fn ask_gif(owner: HWND) -> Option<Task> {
    const SHORTER: usize = 100;
    unsafe {
        let menu = CreatePopupMenu();
        for (i, (_, name)) in GIF_LIMITS.iter().enumerate() {
            AppendMenuW(menu, MF_STRING, 1 + i, text16(&format!("Make this GIF under {name}")).as_ptr());
        }
        AppendMenuW(menu, MF_STRING, SHORTER, w!("Cut it shorter..."));
        let mut at = POINT::default();
        GetCursorPos(&mut at);
        front_for_menu(owner);
        let choice = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, at.x, at.y, 0, owner, null());
        DestroyMenu(menu);
        PostMessageW(owner, WM_NULL, 0, 0);
        if choice as usize == SHORTER {
            return Some(Task::Shorter);
        }
        GIF_LIMITS.get((choice as usize).checked_sub(1)?).map(|limit| Task::Smaller(limit.0))
    }
}

/// Asks every time: this is the one choice that sends the picture itself.
fn upload(owner: HWND) -> bool {
    let text = text16("This picture will go on the internet, at blink.wedevit.in.\n\nAnyone who has the link can see it. It is deleted after 7 days. Look for names, numbers and passwords in it first.");
    unsafe { MessageBoxW(owner, text.as_ptr(), w!("Upload this picture?"), MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONWARNING | MB_TOPMOST) == IDOK }
}

/// The first time, says what is sent.
fn agreed(owner: HWND) -> bool {
    if crate::settings::load().seal_told {
        return true;
    }
    let text = text16("Blink will ask blink.wedevit.in to sign the date.\n\nYour picture stays on this PC. Only its fingerprint is sent: 64 letters and numbers that nobody can turn back into the picture.");
    let yes = unsafe { MessageBoxW(owner, text.as_ptr(), w!("Add a date that others can check"), MB_OKCANCEL | MB_ICONINFORMATION | MB_TOPMOST) } == IDOK;
    if yes {
        let _ = crate::settings::update(|settings| settings.seal_told = true);
    }
    yes
}

fn size_of_answer(answer: &str) -> Option<(u32, u32)> {
    let mut sides = answer.split(|c: char| !c.is_ascii_digit()).filter(|side| !side.is_empty()).map(str::parse::<u32>);
    let (Some(Ok(w)), Some(Ok(h)), None) = (sides.next(), sides.next(), sides.next()) else { return None };
    ((1..=10_000).contains(&w) && (1..=10_000).contains(&h)).then_some((w, h))
}

/// A small window with one line to fill in. None when it is closed, or left empty.
pub(super) fn question(title: &str, hint: &str, button: &str) -> Option<String> {
    const LINE: usize = 100;
    // DWLP_USER: a place for our own pointer, after the answer and the procedure.
    const USER: i32 = 2 * size_of::<usize>() as i32;
    unsafe extern "system" fn told(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
        unsafe {
            match msg {
                WM_INITDIALOG => {
                    SetWindowLongPtrW(hwnd, USER, lp);
                    1
                }
                WM_COMMAND if wp & 0xffff == 1 => {
                    let mut text = [0u16; 200];
                    let length = GetDlgItemTextW(hwnd, LINE as i32, text.as_mut_ptr(), text.len() as i32) as usize;
                    let answer = GetWindowLongPtrW(hwnd, USER) as *mut String;
                    *answer = String::from_utf16_lossy(&text[..length]);
                    EndDialog(hwnd, 1);
                    1
                }
                WM_COMMAND if wp & 0xffff == 2 => {
                    EndDialog(hwnd, 0);
                    1
                }
                _ => 0,
            }
        }
    }
    let mut form: Vec<u16> = Vec::new();
    let long = |form: &mut Vec<u16>, value: u32| form.extend([value as u16, (value >> 16) as u16]);
    const LOOK: u32 = WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_SETFONT | DS_CENTER | DS_MODALFRAME | DS_SETFOREGROUND) as u32;
    long(&mut form, LOOK);
    long(&mut form, WS_EX_TOPMOST);
    form.extend([4, 0, 0, 230, 68, 0, 0]);
    form.extend(text16(title));
    form.push(9);
    form.extend(text16("Segoe UI"));
    let shown = WS_CHILD | WS_VISIBLE;
    let items: [(u32, [u16; 4], usize, u16, &str); 4] = [
        (shown, [8, 7, 214, 10], 101, 0x82, hint),
        (shown | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32, [8, 21, 214, 14], LINE, 0x81, ""),
        (shown | WS_TABSTOP | BS_DEFPUSHBUTTON as u32, [114, 46, 52, 15], 1, 0x80, button),
        (shown | WS_TABSTOP, [170, 46, 52, 15], 2, 0x80, "Cancel"),
    ];
    for (style, at, id, class, text) in items {
        form.resize(form.len().next_multiple_of(2), 0);
        long(&mut form, style);
        long(&mut form, 0);
        form.extend(at);
        form.extend([id as u16, 0xffff, class]);
        form.extend(text16(text));
        form.push(0);
    }
    // Windows wants the whole form to begin at a multiple of four.
    let form: Vec<u32> = form.chunks(2).map(|pair| u32::from(pair[0]) | u32::from(*pair.get(1).unwrap_or(&0)) << 16).collect();
    let mut answer = String::new();
    let done = unsafe { DialogBoxIndirectParamW(GetModuleHandleW(null()), form.as_ptr().cast(), null_mut(), Some(told), &raw mut answer as LPARAM) };
    let answer = answer.trim().to_owned();
    (done == 1 && !answer.is_empty()).then_some(answer)
}

/// When the picture was taken: from its name, or when its file was written.
fn taken(path: &Path) -> String {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let numbers: Vec<u16> = name
        .strip_prefix("Blink_")
        .and_then(|rest| rest.get(..19))
        .map(|rest| rest.split(['-', '_']).filter_map(|part| part.parse().ok()).collect())
        .unwrap_or_default();
    let at = if let [year, month, day, hour, minute, second] = numbers[..] {
        [year, month, day, hour, minute, second]
    } else {
        let written = std::fs::metadata(path).map(|about| about.last_write_time()).unwrap_or(0);
        let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        let written = FILETIME { dwLowDateTime: written as u32, dwHighDateTime: (written >> 32) as u32 };
        unsafe {
            FileTimeToSystemTime(&written, &mut utc);
            SystemTimeToTzSpecificLocalTime(null(), &utc, &mut here);
        }
        [here.wYear, here.wMonth, here.wDay, here.wHour, here.wMinute, here.wSecond]
    };
    let month = MONTHS.get(usize::from(at[1]).wrapping_sub(1)).copied().unwrap_or("");
    format!("{} {month} {}, {:02}:{:02}:{:02}", at[2], at[0], at[3], at[4], at[5])
}

/// Paints letters onto `image` with their top left at (`x`, `y`).
fn put(image: &mut RgbaImage, letters: &GrayImage, (x, y): (u32, u32)) {
    for (lx, ly, ink) in letters.enumerate_pixels() {
        if let Some(pixel) = image.get_pixel_mut_checked(x + lx, y + ly) {
            let a = u16::from(ink.0[0]);
            for c in 0..3 {
                pixel.0[c] = ((u16::from(pixel.0[c]) * (255 - a) + 28 * a) / 255) as u8;
            }
        }
    }
}

/// A white strip under the picture with when it was taken and the window that was in front.
fn stamped(image: &RgbaImage, when: &str, window: &str) -> RgbaImage {
    let (w, h) = image.dimensions();
    let size = (w as f32 / 60.).clamp(13., 30.);
    let edge = (size * 0.6) as u32;
    let room = w.saturating_sub(2 * edge).max(1);
    let mut line = if window.is_empty() { when.to_owned() } else { format!("{when}   {window}") };
    let mut letters = pixels::letters(&line, size);
    while letters.width() > room && line.chars().count() > when.chars().count() + 4 {
        line = line.trim_end_matches("...").to_owned();
        line.pop();
        line = line.trim_end().to_owned() + "...";
        letters = pixels::letters(&line, size);
    }
    // On a very narrow picture the letters get smaller instead.
    if letters.width() > room {
        letters = pixels::letters(&line, size * room as f32 / letters.width() as f32);
    }
    let mut out = RgbaImage::from_pixel(w, h + letters.height() + edge, image::Rgba([255; 4]));
    image::imageops::overlay(&mut out, image, 0, 0);
    put(&mut out, &letters, (edge, h + edge / 2));
    out
}

/// `text` across the whole picture again and again, so it cannot be cut off.
fn marked(image: &RgbaImage, text: &str) -> RgbaImage {
    let (w, h) = image.dimensions();
    let first = (w.min(h) as f32 / 14.).clamp(14., 90.);
    // Long words still fit in once.
    let size = (first * (w.max(h) as f32 * 0.8 / pixels::letters(text, first).width() as f32).min(1.)).max(11.);
    let tile = pixels::letters(text, size);
    let (step_x, step_y) = (tile.width() as f32 + size * 2., tile.height() as f32 + size * 1.8);
    let (sin, cos) = (-0.42f32).sin_cos();
    let mut out = image.clone();
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let (x, y) = (x as f32, y as f32);
        let v = y * cos - x * sin;
        let row = (v / step_y).floor();
        let u = x * cos + y * sin + row * step_x * 0.5;
        let at = (u.rem_euclid(step_x) as u32, (v - row * step_y) as u32);
        let ink = tile.get_pixel_checked(at.0, at.1).map_or(0, |ink| ink.0[0]);
        if ink > 0 {
            let a = f32::from(ink) / 255. * 0.38;
            for (c, to) in [205., 25., 25.].into_iter().enumerate() {
                pixel.0[c] = (f32::from(pixel.0[c]) * (1. - a) + to * a) as u8;
            }
            pixel.0[3] = pixel.0[3].max((a * 255.) as u8);
        }
    }
    out
}

/// The picture at exactly `w` by `h`: made to fit, with white around it when the shape differs.
fn sized(image: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    let k = (w as f32 / image.width() as f32).min(h as f32 / image.height() as f32);
    let side = |v: u32, most: u32| ((v as f32 * k).round() as u32).clamp(1, most);
    let small = image::imageops::resize(image, side(image.width(), w), side(image.height(), h), image::imageops::FilterType::CatmullRom);
    let mut out = RgbaImage::from_pixel(w, h, image::Rgba([255; 4]));
    image::imageops::overlay(&mut out, &small, i64::from(w - small.width()) / 2, i64::from(h - small.height()) / 2);
    out
}

/// A new file next to the screenshot, named after it.
fn write(beside: &Path, what: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    use std::io::{ErrorKind, Write};
    let folder = beside.parent().ok_or("Could not find the folder.")?;
    let stem = beside.file_stem().unwrap_or_default().to_string_lossy();
    loop {
        let path = crate::protocol::free_path_with_ext(folder, &format!("{stem} {what}"), ext);
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                return file.write_all(bytes).map(|()| path.clone()).map_err(|error| {
                    let _ = std::fs::remove_file(&path);
                    format!("Could not save the file. {error}")
                });
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("Could not save the file. {error}")),
        }
    }
}

/// The words, read at two sizes, as a missed or wrong number is worse than a slow one.
fn read_twice(image: &RgbaImage) -> Result<Vec<Vec<Word>>, String> {
    let first = crate::ocr::words(image)?;
    let k = if u64::from(image.width()) * u64::from(image.height()) < 1_700_000 { 1.5 } else { 0.8 };
    let side = |v: u32| ((v as f32 * k) as u32).max(1);
    let other = image::imageops::resize(image, side(image.width()), side(image.height()), image::imageops::FilterType::Lanczos3);
    let mut second = crate::ocr::words(&other)?;
    second.iter_mut().flatten().for_each(|word| word.area = word.area.map(|v| v / k));
    let mut lines = office::agreed(first, second);
    // An empty cell with something in it was missed twice: read it alone, or say so.
    for area in office::gaps(&lines) {
        if !has_ink(image, area) {
            continue;
        }
        let alone = crate::secrets::read_alone(image, area).filter(|lines| !lines.is_empty()).unwrap_or_default();
        let found = office::agreed(Vec::new(), alone);
        if found.is_empty() {
            lines.push(vec![Word { text: "?".into(), area }]);
        }
        lines.extend(found);
    }
    Ok(lines)
}

/// Whether something is written in `area`: letters go from dark to light and back.
fn has_ink(image: &RgbaImage, [l, t, r, b]: [f32; 4]) -> bool {
    let (r, b) = ((r as u32).min(image.width()), (b as u32).min(image.height()));
    let light = |x: u32, y: u32| image.get_pixel(x, y).0[..3].iter().map(|&v| i32::from(v)).sum::<i32>();
    let turns = |y: u32| (l.max(0.) as u32 + 1..r).filter(|&x| (light(x, y) - light(x - 1, y)).abs() > 90).count();
    (t.max(0.) as u32..b).filter(|&y| turns(y) > 1).count() > 4
}

fn weight(bytes: usize) -> String {
    if bytes < 1_000_000 { format!("{} KB", bytes.div_ceil(1000)) } else { format!("{:.1} MB", bytes as f32 / 1e6) }
}

fn several(count: usize, one: &str) -> String {
    if count == 1 { format!("1 {one}") } else { format!("{count} {one}s") }
}

/// Does `task` to the pictures in `files`; `windows` are the titles that belong to them. Slow:
/// not for a window's own thread.
pub(crate) fn make(task: &Task, files: &[PathBuf], windows: &[String]) -> Result<Made, String> {
    let Some(first) = files.first() else { return Err("Pick a picture first.".into()) };
    if let Task::Smaller(limit) = task {
        let name = GIF_LIMITS.iter().find(|known| known.0 == *limit).map_or("the limit", |known| known.1);
        let (gif, first_look, w, h) = rec::smaller(first, *limit)?;
        let say = format!("Now {}, {w} x {h}. Paste it or drag it.", weight(gif.len()));
        return Ok(Made { files: vec![write(first, &format!("under {name}"), "gif", &gif)?], text: None, say, small: Some(first_look), paper: true });
    }
    if files.iter().any(|file| is_film(file)) {
        return Err("This works on pictures, not on recordings.".into());
    }
    if *task == Task::Fingerprint {
        return fingerprint(files);
    }
    if *task == Task::Link {
        return link(first);
    }
    let dots: u64 = files.iter().filter_map(|file| image::image_dimensions(file).ok()).map(|(w, h)| u64::from(w) * u64::from(h)).sum();
    // Running out of memory would take the whole app down.
    if dots * 10 > free_memory() {
        return Err("This is too big for the memory that is free now. Close some apps and try again.".into());
    }
    let images = files
        .iter()
        .map(|file| open(file))
        .collect::<Option<Vec<_>>>()
        .ok_or("Could not open the picture.")?;
    let small = |image: &RgbaImage| Some(image::imageops::thumbnail(
        image,
        image.width().min(900).max(1),
        ((u64::from(image.height()) * u64::from(image.width().min(900)) / u64::from(image.width().max(1))) as u32).max(1),
    ));
    let paper = |what: &str, ext: &str, bytes: Vec<u8>, say: String| -> Result<Made, String> {
        Ok(Made { files: vec![write(first, what, ext, &bytes)?], text: None, say, small: small(&images[0]), paper: true })
    };
    // New pictures, each named after the one it was made from.
    let pictures = |made: Vec<(usize, RgbaImage)>, what: &str, say: String| -> Result<Made, String> {
        let mut paths = Vec::new();
        for (from, image) in &made {
            let mut png = Vec::new();
            render::write_png(image, &mut png).map_err(|error| error.to_string())?;
            paths.push(write(&files[*from], what, "png", &png)?);
        }
        Ok(Made { files: paths, text: None, say, small: small(&made[0].1), paper: false })
    };
    let words = |text: String, html: Option<String>, say: String| Ok(Made { files: Vec::new(), text: Some((text, html)), say, small: None, paper: false });
    let read = || -> Result<Vec<Vec<Vec<Word>>>, String> { images.iter().map(read_twice).collect() };
    match task {
        Task::Fit(limit) => {
            let mut paths = Vec::new();
            let mut say = String::new();
            for (file, image) in files.iter().zip(&images) {
                let (jpeg, w, h) = office::under(image, *limit).ok_or("That limit is too small for this picture.")?;
                say = format!("Now {}, {w} x {h}. Paste it or drag it.", weight(jpeg.len()));
                if w * 2 < image.width() {
                    say = format!("Now {}, but much smaller: {w} x {h}. Check that you can still read it.", weight(jpeg.len()));
                }
                paths.push(write(file, &format!("under {}", limit_name(*limit)), "jpg", &jpeg)?);
            }
            if paths.len() > 1 {
                say = format!("{} pictures, each under {}. Paste them or drag them.", paths.len(), limit_name(*limit));
            }
            Ok(Made { files: paths, text: None, say, small: small(&images[0]), paper: false })
        }
        Task::Pdf(limit) => {
            let pdf = office::pdf(&images, *limit).ok_or("That limit is too small for these pictures.")?;
            let say = format!("PDF ready, {}. Paste it or drag it.", weight(pdf.len()));
            paper("on A4", "pdf", pdf, say)
        }
        Task::Word => {
            let file = office::word(&images).ok_or("Could not make the Word file.")?;
            paper("steps", "docx", file, format!("Word file ready with {}. Press Open.", several(images.len(), "step")))
        }
        Task::Excel => {
            let notes: Vec<String> = files.iter().enumerate().map(|(i, file)| format!("{}  {}", taken(file), windows.get(i).map_or("", String::as_str))).collect();
            let file = office::excel(&images, &notes).ok_or("Could not make the Excel file.")?;
            paper("pictures", "xlsx", file, format!("Excel file ready with {}. Press Open.", several(images.len(), "picture")))
        }
        Task::Across | Task::Down => {
            let across = *task == Task::Across;
            let one = office::join(&images, across);
            pictures(vec![(0, one)], if across { "side by side" } else { "together" }, format!("{} pictures in one. Paste it or drag it.", images.len()))
        }
        Task::Cut => {
            // WhatsApp makes a picture smaller until its longer side is about this.
            const SIDE: u32 = 1600;
            let pieces: Vec<_> = images.iter().enumerate().flat_map(|(i, image)| office::cut(image, SIDE.max(image.width())).into_iter().map(move |piece| (i, piece))).collect();
            if pieces.len() == images.len() {
                return Err("This picture is short enough already. Send it as it is.".into());
            }
            let say = format!("Cut into {} pictures, in order. Paste them or drag them.", pieces.len());
            pictures(pieces, "part", say)
        }
        Task::Size(w, h) => {
            if *w == 0 || *h == 0 {
                return Err("Write the size as two numbers, for example 1280 x 720.".into());
            }
            pictures(images.iter().map(|image| sized(image, *w, *h)).enumerate().collect(), &format!("{w}x{h}"), format!("Now exactly {w} x {h}. Paste it or drag it."))
        }
        Task::Stamp => {
            let made = images.iter().enumerate().map(|(i, image)| (i, stamped(image, &taken(&files[i]), windows.get(i).map_or("", String::as_str)))).collect();
            pictures(made, "with date", "The date and time are under the picture. Paste it or drag it.".into())
        }
        Task::Seal => {
            let mut paths = Vec::new();
            let mut shown = None;
            for (i, image) in images.iter().enumerate() {
                let line = format!("{} on this PC's clock", taken(&files[i]));
                let image = stamped(image, &line, windows.get(i).map_or("", String::as_str));
                let image = stamped(&image, &format!("Check the date: {}/check", crate::seal::HOST), "");
                let mut png = Vec::new();
                render::write_png(&image, &mut png).map_err(|error| error.to_string())?;
                let png = crate::seal::sealed(&png)?;
                paths.push(write(&files[i], "with checked date", "png", &png)?);
                shown.get_or_insert(image);
            }
            let say = "Date signed. Send it as a file or document: a chat that shrinks photos breaks it.".to_owned();
            Ok(Made { files: paths, text: None, say, small: shown.as_ref().and_then(small), paper: false })
        }
        Task::Changed => {
            let [a, b] = &images[..] else { return Err("Pick two pictures of the same thing.".into()) };
            match crate::change::differences(a, b) {
                None => Err("Almost everything is different. Take the same part of the screen twice.".into()),
                Some((_, _, 0)) => Err("No difference found. The two pictures look the same.".into()),
                Some((a, b, count)) => pictures(vec![(0, office::join(&[a, b], true))], "what changed", format!("Marked {} in red. Paste it or drag it.", several(count, "change"))),
            }
        }
        Task::Light => {
            let made: Vec<_> = images.iter().map(crate::change::lightened).enumerate().filter_map(|(i, image)| Some((i, image?))).collect();
            if made.is_empty() {
                return Err("This picture is light already.".into());
            }
            pictures(made, "light", "Light now, ready to print. A photo inside it will look wrong.".into())
        }
        Task::Border => pictures(images.iter().map(crate::change::bordered).enumerate().collect(), "border", "It has a thin border now. Paste it or drag it.".into()),
        Task::Signature => {
            let made: Option<Vec<_>> = images.iter().map(crate::change::signature).collect();
            let made = made.ok_or("No signature found. Take only the signature, on plain paper.")?;
            pictures(made.into_iter().enumerate().collect(), "signature", "Signature cut out on white. Paste it or drag it.".into())
        }
        Task::Photos(w, h) => {
            let (page, count) = crate::change::photo_page(&images, *w, *h);
            let pdf = office::print_pages(&[page]).ok_or("Could not make the page.")?;
            paper("photos on A4", "pdf", pdf, format!("{count} photos on one page. Print it at 100%, not \"Fit to page\"."))
        }
        Task::Markdown => {
            let tables: Vec<_> = read()?.iter().map(|lines| office::table(lines)).filter(|table| !table.is_empty()).collect();
            if tables.is_empty() {
                return Err("No table found there. Take only the rows and columns.".into());
            }
            let text = tables.iter().map(|table| office::markdown(table)).collect::<Vec<_>>().join("\r\n\r\n");
            words(text, None, "Table copied as Markdown. Paste it, then check the numbers.".into())
        }
        Task::Csv => {
            let rows: Vec<Vec<String>> = read()?.iter().flat_map(|lines| office::table(lines)).collect();
            if rows.is_empty() {
                return Err("No table found there. Take only the rows and columns.".into());
            }
            let say = format!("CSV file with {} made. Check the numbers before you use it.", several(rows.len(), "row"));
            paper("table", "csv", office::csv(&rows).into_bytes(), say)
        }
        Task::OnlyFor(text) => {
            let made = images.iter().map(|image| marked(image, text)).enumerate().collect();
            pictures(made, "marked", "Written across the whole picture. Paste it or drag it.".into())
        }
        Task::Hide(name) => {
            let mut count = 0;
            let mut made = Vec::new();
            for (i, image) in images.iter().enumerate() {
                let mut image = image.clone();
                // Once more over the result, for a place that was read wrongly the first time.
                for _ in 0..2 {
                    let found = office::places(&crate::ocr::words(&image)?, name);
                    if found.is_empty() {
                        break;
                    }
                    count += found.len();
                    office::cover(&mut image, &found);
                }
                made.push((i, image));
            }
            if count == 0 {
                return Err("Could not find that word in the picture.".into());
            }
            pictures(made, "covered", format!("Covered {}. Look at the picture before you send it.", several(count, "place")))
        }
        Task::Table => {
            let tables: Vec<_> = read()?.iter().map(|lines| office::table(lines)).filter(|table| !table.is_empty()).collect();
            let rows: Vec<Vec<String>> = tables.concat();
            if rows.is_empty() {
                return Err("No table found there. Take only the rows and columns.".into());
            }
            let mut say = format!("Copied {} with {}. Paste in Excel, then check them.", several(rows.len(), "row"), several(rows.iter().map(Vec::len).max().unwrap_or(0), "column"));
            let doubts = rows.iter().flatten().filter(|cell| office::number(cell) == office::Seen::Unclear).count();
            if doubts > 0 {
                say = format!("Copied {}. {} not clear: look for \"?\" in Excel.", several(rows.len(), "row"), several(doubts, "number"));
            }
            words(office::tabbed(&rows), Some(office::html(&rows)), say)
        }
        Task::Total => {
            let all: Vec<_> = read()?.iter().map(|lines| office::total(lines)).collect();
            let count: usize = all.iter().map(|one| one.numbers.len()).sum();
            if count == 0 {
                return Err("No numbers found there.".into());
            }
            let sum = office::plain(all.iter().map(|one| one.sum).sum());
            let unclear: usize = all.iter().map(|one| one.unclear).sum();
            // A short sum is shown in full, so it can be checked at a glance.
            let mut say = if (2..8).contains(&count) {
                let parts: Vec<String> = all.iter().flat_map(|one| &one.numbers).map(|&value| office::plain(value)).collect();
                format!("Copied {sum} = {}.", parts.join(" + "))
            } else {
                format!("Total {sum}, copied. Added {}.", several(count, "number"))
            };
            if let Some(name) = all.iter().find_map(|one| one.column.as_deref()) {
                say += &if name.is_empty() { " Only the last column.".to_owned() } else { format!(" Only the column \"{name}\".") };
            }
            if all.iter().any(|one| one.shown) {
                say += " It matches the total in the picture.";
            }
            if unclear > 0 {
                say += &format!(" {} not clear, so left out.", if unclear == 1 { "1 was".to_owned() } else { format!("{unclear} were") });
            }
            words(sum, None, say)
        }
        Task::Text => {
            let lines = images.iter().map(crate::ocr::words).collect::<Result<Vec<_>, _>>()?;
            let text = lines.iter().map(|lines| office::paragraphs(lines)).filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\r\n\r\n");
            if text.is_empty() {
                return Err("No words found there.".into());
            }
            words(text, None, "Words copied without the line breaks. Paste anywhere.".into())
        }
        Task::Payment => {
            let found: Vec<String> = read()?.iter().flat_map(|lines| office::payments(lines)).collect();
            match &found[..] {
                [] => Err("No 12 digit payment number found there.".into()),
                // It only reads the picture, and pictures of payments can be made up.
                [one] => words(one.clone(), None, format!("Copied {one}. Check it in your bank before you trust it.")),
                many => words(many.join("\r\n"), None, format!("Copied {} payment numbers. Check them in your bank.", many.len())),
            }
        }
        Task::Fingerprint | Task::Link | Task::Once | Task::Shorter | Task::Smaller(_) => unreachable!("done above"),
    }
}

/// A picture of any size; the caller has checked that it fits in the memory.
fn open(file: &Path) -> Option<RgbaImage> {
    let mut reader = image::ImageReader::open(file).ok()?.with_guessed_format().ok()?;
    reader.no_limits();
    Some(reader.decode().ok()?.into_rgba8())
}

fn free_memory() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut about = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut about) } == 0 { u64::MAX } else { about.ullAvailPhys }
}

/// The link and the key that deletes the picture, from the website's answer.
fn link_and_key(answer: &str) -> Option<(&str, &str)> {
    let (link, key) = answer.trim().split_once(' ')?;
    let code = |text: &str| text.len() == 22 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let id = link.strip_prefix("https://")?.strip_prefix(crate::seal::HOST)?.strip_prefix("/s/")?;
    (code(id) && code(key)).then_some((link, key))
}

/// Uploads the file as it is, so a date that others can check stays good. Slow.
fn link(path: &Path) -> Result<Made, String> {
    let picture = std::fs::read(path).map_err(|_| "Could not open the picture.")?;
    if picture.len() > LINK_MOST {
        return Err("This picture is over 5 MB. First press More, then Make it fit a file limit.".into());
    }
    let host = crate::seal::HOST;
    let (status, answer) = crate::update::https(host, "/api/shot?days=7", Some(&picture), 4096)
        .map_err(|_| format!("Could not reach {host}. The picture was not uploaded. Check your internet and try again."))?;
    let (link, key) = match status {
        201 => link_and_key(&answer).ok_or_else(|| format!("{host} gave no link. Try again later."))?,
        415 => return Err("Only PNG and JPG pictures can be uploaded.".into()),
        429 => return Err("That was a lot at once. Try again in a minute.".into()),
        507 => return Err("There is no room for more pictures today. Try again tomorrow.".into()),
        _ => return Err(format!("{host} could not take the picture. Try again later.")),
    };
    // The only place the key is kept.
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let line = format!("{name}\r\nSee it: {link}\r\nDelete it: {link}#{key}\r\n\r\n");
    let kept = std::fs::OpenOptions::new().create(true).append(true).open(path.with_file_name("Blink links.txt")).and_then(|mut file| std::io::Write::write_all(&mut file, line.as_bytes()));
    let say = if kept.is_ok() {
        "Link copied. It works for 7 days. To delete it sooner, open \"Blink links.txt\" next to the picture."
    } else {
        "Link copied. It works for 7 days."
    };
    Ok(Made { files: Vec::new(), text: Some((link.to_owned(), None)), say: say.into(), small: None, paper: false })
}

fn fingerprint(files: &[PathBuf]) -> Result<Made, String> {
    let mut text = Vec::new();
    for file in files {
        let bytes = std::fs::read(file).map_err(|_| "Could not open the picture.".to_owned())?;
        let print = crate::seal::print(&bytes);
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        text.push(format!("File: {name}\r\nTaken: {}\r\nSize: {} bytes\r\nSHA-256: {print}", taken(file), bytes.len()));
    }
    let say = "Fingerprint copied. It changes if anyone changes the file.".to_owned();
    Ok(Made { files: Vec::new(), text: Some((text.join("\r\n\r\n"), None)), say, small: None, paper: false })
}

/// Puts what was made on the clipboard. False when another app holds it.
pub(crate) fn give(owner: HWND, made: &Made) -> bool {
    match &made.text {
        Some((text, Some(html))) => pixels::copy_table(owner, text, html),
        Some((text, None)) => pixels::copy_text(owner, text),
        None => pixels::copy_files(owner, &made.files),
    }
}

type Done = (Result<Made, String>, usize);
static DONE: Mutex<Vec<Done>> = Mutex::new(Vec::new());

/// The little picture's More button.
pub(super) fn start(files: Vec<PathBuf>, windows: Vec<String>, target: HWND) {
    let tray = APP.with(|app| app.borrow().tray);
    let before = unsafe { GetForegroundWindow() };
    let gif = files.first().is_some_and(|file| is_film(file));
    let task = if gif { ask_gif(tray) } else { ask(tray, files.len(), true) };
    // The box being typed in gets the keyboard back, ready for the paste.
    if unsafe { IsWindow(before) } != 0 {
        unsafe { SetForegroundWindow(before) };
    }
    let Some(task) = task else { return };
    if task == Task::Once {
        return thumb::paste_once();
    }
    if task == Task::Shorter {
        thumb::hide();
        return trim::open(files[0].clone(), target);
    }
    tell("Working on it...");
    let (tray, target) = (tray as usize, target as usize);
    run_worker(move || {
        let made = make(&task, &files, &windows);
        DONE.lock().unwrap().push((made, target));
        unsafe { PostMessageW(tray as HWND, MORE_DONE, 0, 0) };
    });
}

/// The file is made: shows it in the corner, ready to paste or drag.
pub(super) fn finished() {
    let done: Vec<Done> = DONE.lock().unwrap().drain(..).collect();
    let tray = APP.with(|app| app.borrow().tray);
    for (made, target) in done {
        match made {
            Ok(made) => {
                let copied = give(tray, &made);
                tell(if copied { &made.say } else { "Could not copy it. Close any app using the clipboard and try again." });
                if let Some(small) = made.small {
                    thumb::after_made(made.files, small, made.paper, copied, target as HWND);
                }
            }
            Err(error) => tell(&error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(name: &str, w: u32, h: u32) -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(name);
        RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x % 251) as u8, (y % 241) as u8, 90, 255])).save(&path).unwrap();
        (folder, path)
    }

    #[test]
    fn reads_the_time_from_the_name() {
        assert_eq!(taken(Path::new("C:\\a\\Blink_2026-12-28_14-05-09.png")), "28 Dec 2026, 14:05:09");
        assert_eq!(taken(Path::new("C:\\a\\Blink_2026-12-28_14-05-09 My window (2).png")), "28 Dec 2026, 14:05:09");
    }

    #[test]
    fn understands_a_size() {
        assert_eq!(size_of_answer("1280 x 720"), Some((1280, 720)));
        assert_eq!(size_of_answer("35×45 px"), Some((35, 45)));
        assert_eq!((size_of_answer("1280"), size_of_answer("0x5"), size_of_answer("99999 x 5")), (None, None, None));
    }

    /// With BLINK_TRY set to a folder of pictures, does everything to them, to look at by hand.
    #[test]
    fn everything_on_real_pictures() {
        let Some(folder) = std::env::var_os("BLINK_TRY") else { return };
        let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()).filter(|file| file.extension().is_some_and(|ext| ext == "png")).collect();
        files.sort();
        let titles = vec!["Purchase register - Excel".to_owned(); files.len()];
        let show = |task: Task, files: &[PathBuf]| {
            let begun = std::time::Instant::now();
            let made = make(&task, files, &titles);
            println!("\n== {task:?} {:?} in {} ms", files.iter().map(|file| file.file_stem().unwrap()).collect::<Vec<_>>(), begun.elapsed().as_millis());
            match made {
                Ok(made) => println!("{}\n{:?}\n{}", made.say, made.files, made.text.map_or(String::new(), |text| text.0)),
                Err(error) => println!("said: {error}"),
            }
        };
        for task in [Task::Pdf(None), Task::Pdf(Some(500_000)), Task::Word, Task::Excel, Task::Across, Task::Down] {
            show(task, &files);
        }
        if files.len() == 2 {
            show(Task::Changed, &files);
        }
        // This one asks blink.wedevit.in.
        if std::env::var_os("BLINK_SEAL_TEST").is_some() {
            show(Task::Seal, &files[..1]);
        }
        for file in &files {
            for task in [
                Task::Fit(50_000), Task::Fit(200_000), Task::Cut, Task::Size(1280, 720), Task::Stamp, Task::OnlyFor("Only for my bank loan, 28 Dec 2026".into()),
                Task::Hide("Sharma".into()), Task::Light, Task::Border, Task::Signature, Task::Photos(350, 450), Task::Table, Task::Markdown, Task::Csv, Task::Total, Task::Text, Task::Payment, Task::Fingerprint,
            ] {
                show(task, std::slice::from_ref(file));
            }
        }
    }

    #[test]
    fn only_our_own_links_are_copied() {
        let (id, key) = ("bZ9H3TfL6S-aqf8ZRHlNww", "-tVrUCkXADt3CDUFjrtMxw");
        let link = format!("https://blink.wedevit.in/s/{id}");
        assert_eq!(link_and_key(&format!("{link} {key}")), Some((&*link, key)));
        for wrong in [String::new(), link.clone(), format!("{link} short"), format!("https://evil.example/s/{id} {key}"), format!("{link}/x {key}"), format!("https://blink.wedevit.in.evil.example/s/{id} {key}")] {
            assert_eq!(link_and_key(&wrong), None, "{wrong}");
        }
    }

    #[test]
    fn makes_new_files_and_leaves_the_screenshot_alone() {
        let (_folder, path) = picture("Blink_2026-12-28_14-05-09.png", 800, 5000);
        let before = std::fs::read(&path).unwrap();
        let one = std::slice::from_ref(&path);
        let made = |task| make(&task, one, &["A window".into()]).unwrap();
        for limit in [50_000, 200_000] {
            let small = made(Task::Fit(limit)).files.remove(0);
            assert!(std::fs::metadata(&small).unwrap().len() <= limit as u64);
        }
        assert_eq!(made(Task::Cut).files.len(), 4);
        let sized = image::open(&made(Task::Size(300, 200)).files[0]).unwrap();
        assert_eq!((sized.width(), sized.height()), (300, 200));
        let stamped = image::open(&made(Task::Stamp).files[0]).unwrap();
        assert!(stamped.width() == 800 && stamped.height() > 5000);
        assert_ne!(image::open(&made(Task::OnlyFor("Only for SBI".into())).files[0]).unwrap().into_rgba8(), image::open(&path).unwrap().into_rgba8());
        assert!(made(Task::Pdf(Some(200_000))).paper);
        assert!(made(Task::Fingerprint).text.unwrap().0.contains("SHA-256: "));
        assert!(make(&Task::Size(0, 0), one, &[]).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}
