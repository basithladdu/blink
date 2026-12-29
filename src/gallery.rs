//! The gallery (`Blink --gallery`): every kept screenshot, newest first, grouped by when it was
//! taken. Pick one, many or a whole group, then
//! copy, drag, edit, show or delete them. A process of its own, so it costs nothing while closed.
//! Only small pictures stay in memory; a full screenshot is read, shrunk and dropped again.

use crate::{
    settings,
    ui::{ACCENT, BG, EDGE, FOCUS, HOVER, PRESSED, QUIET, RAISED, TEXT, UI_FONT, primary_fill},
};
use gpui::prelude::*;
use gpui::{App, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, Window, div, img, px, rgb, rgba, size};
use std::{path::{Path, PathBuf}, sync::Arc, time::{Duration, SystemTime}};

/// Pictures shown at first, and added by each Show more.
const PAGE: usize = 48;
/// A thumbnail's largest size: twice the tile, so it stays sharp on a scaled display.
const THUMB: (u32, u32) = (352, 220);

struct Shot {
    taken: SystemTime,
    path: PathBuf,
    thumb: Option<Arc<gpui::RenderImage>>,
    picked: bool,
}

struct Gallery {
    shots: Vec<Shot>,
    shown: usize,
    keys: FocusHandle,
    say: gpui::SharedString,
    /// The groups on screen, to notice when time moves a picture into the next one.
    groups: Vec<(&'static str, usize)>,
    /// Everything in the folder; `shots` are the ones that match `query`.
    folder: Vec<(SystemTime, PathBuf)>,
    /// What the person typed to find a screenshot.
    query: String,
    /// What each picture says in small letters, and the second it was last changed. Read once,
    /// on this PC, when something is looked for.
    words: Words,
    reading: bool,
    /// Windows cannot read words here.
    unreadable: bool,
}

type Words = std::collections::HashMap<PathBuf, (u64, String)>;

fn second(time: SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn words_file() -> PathBuf {
    settings::dir().join("words.txt")
}

/// One picture a line: when it was changed, its path, its words.
fn load_words(text: &str) -> Words {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            Some((PathBuf::from(parts.nth(1)?), (line.split('\t').next()?.parse().ok()?, parts.next()?.to_owned())))
        })
        .collect()
}

fn format_words(words: &Words) -> String {
    words.iter().map(|(path, (time, text))| format!("{time}\t{}\t{text}\n", path.display())).collect()
}

/// What a picture says, on one line. Nothing when it cannot be opened or is too big to read.
fn read_words(path: &Path) -> Result<String, String> {
    let huge = image::image_dimensions(path).is_ok_and(|(w, h)| u64::from(w) * u64::from(h) > 60_000_000);
    let Some(image) = (!huge).then(|| image::open(path).ok()).flatten() else { return Ok(String::new()) };
    let text = crate::ocr::recognize(&image.into_rgba8())?;
    Ok(text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Whether every word of `query` is in the picture's words or its name.
fn says(path: &Path, words: &str, query: &str) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    query.to_lowercase().split_whitespace().all(|part| words.contains(part) || name.contains(part))
}

/// Which group a picture belongs to, from how old it is and how long ago today began.
fn group(age: Duration, today: Duration) -> &'static str {
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    match age {
        _ if age < Duration::from_secs(10 * 60) => "Just now",
        _ if age < Duration::from_secs(60 * 60) => "Last hour",
        _ if age <= today => "Earlier today",
        _ if age <= today + DAY => "Yesterday",
        _ => "Older",
    }
}

/// Each group with how many pictures it holds. Newest first, so a group is one unbroken run.
fn groups(shots: &[Shot]) -> Vec<(&'static str, usize)> {
    let today = crate::win::since_midnight();
    let mut found: Vec<(&'static str, usize)> = Vec::new();
    for shot in shots {
        // A date in the future counts as now.
        let name = group(shot.taken.elapsed().unwrap_or_default(), today);
        match found.last_mut() {
            Some((last, count)) if *last == name => *count += 1,
            _ => found.push((name, 1)),
        }
    }
    found
}

fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ["png", "jpg", "jpeg", "webp"].iter().any(|known| ext.eq_ignore_ascii_case(known)))
}

/// A picture, or a recording Blink made.
fn is_shown(path: &Path) -> bool {
    is_picture(path) || crate::win::is_film(path)
}

/// Opens a picture in the editor, and plays a recording.
fn open(path: &Path) {
    // Explorer makes the small picture of a very long page without filling the memory.
    let huge = image::image_dimensions(path).is_ok_and(|(w, h)| u64::from(w) * u64::from(h) > 60_000_000);
    if huge || crate::win::is_film(path) {
        crate::win::play(path);
    } else {
        crate::win::edit_file(path);
    }
}

/// Reads the small picture for a tile.
fn small(path: &Path) -> Option<image::RgbaImage> {
    if crate::win::is_film(path) {
        let whole = crate::win::film_picture(path, THUMB.0.max(THUMB.1))?;
        return Some(image::DynamicImage::from(whole).thumbnail(THUMB.0, THUMB.1).into_rgba8());
    }
    Some(image::open(path).ok()?.thumbnail(THUMB.0, THUMB.1).into_rgba8())
}

/// Copies `from` into `folder` as its newest picture, under a new name if that one is taken.
fn add(from: &Path, folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let stem = from.file_stem().unwrap_or_default().to_string_lossy();
    let ext = from.extension().unwrap_or_default().to_string_lossy();
    let mut to = folder.join(from.file_name().unwrap_or_default());
    let mut n = 2;
    while to.exists() {
        to = folder.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    std::fs::copy(from, &to)?;
    // The copy keeps the old date, which would hide it far down.
    if let Ok(file) = std::fs::OpenOptions::new().write(true).open(&to) {
        let _ = file.set_modified(SystemTime::now());
    }
    Ok(())
}

/// Pictures in `folder`, newest first.
fn pictures(folder: &Path) -> Vec<(SystemTime, PathBuf)> {
    let mut found: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| is_shown(&entry.path()))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found
}

impl Gallery {
    fn new(cx: &mut Context<Self>) -> Self {
        let folder = pictures(&settings::gallery_folder());
        let words = load_words(&std::fs::read_to_string(words_file()).unwrap_or_default());
        let shots = folder
            .iter()
            .cloned()
            .map(|(taken, path)| Shot { taken, path, thumb: None, picked: false })
            .collect::<Vec<_>>();
        let groups = groups(&shots);
        let mut gallery = Self { shots, shown: 0, keys: cx.focus_handle(), say: "".into(), groups, folder, query: String::new(), words, reading: false, unreadable: false };
        gallery.forget_words();
        gallery.more(cx);
        // New screenshots show up while it is open.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(1500)).await;
                let now = cx.background_executor().spawn(async { pictures(&settings::gallery_folder()) }).await;
                if this.update(cx, |this, cx| this.refresh(now, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        gallery
    }

    /// Shows what the folder holds `now`, keeping the picks and the pictures already read.
    fn refresh(&mut self, now: Vec<(SystemTime, PathBuf)>, cx: &mut Context<Self>) {
        let gone = now.len() < self.folder.len();
        self.folder = now;
        if gone {
            self.forget_words();
        }
        self.read_all(cx);
        let now: Vec<_> = self.folder.iter().filter(|(_, path)| self.matches(path)).cloned().collect();
        if now.iter().map(|(taken, path)| (taken, path)).eq(self.shots.iter().map(|shot| (&shot.taken, &shot.path))) {
            // Nothing new, but a picture may have grown older than its group.
            let groups = groups(&self.shots);
            if groups != self.groups {
                self.groups = groups;
                cx.notify();
            }
            return;
        }
        let seen = self.shown;
        let mut old: std::collections::HashMap<_, _> =
            std::mem::take(&mut self.shots).into_iter().map(|shot| (shot.path.clone(), shot)).collect();
        self.shots = now
            .into_iter()
            .map(|(taken, path)| match old.remove(&path) {
                Some(shot) => Shot { taken, ..shot },
                None => Shot { taken, path, thumb: None, picked: false },
            })
            .collect();
        self.groups = groups(&self.shots);
        self.shown = seen.max(PAGE).min(self.shots.len());
        let unread = self.shots[..self.shown].iter().filter(|shot| shot.thumb.is_none()).map(|shot| shot.path.clone()).collect();
        self.read(unread, cx);
        cx.notify();
    }

    fn matches(&self, path: &Path) -> bool {
        self.query.trim().is_empty() || says(path, self.words.get(path).map_or("", |known| &known.1), &self.query)
    }

    /// Drops the words of pictures that are gone, here and on the disk.
    fn forget_words(&mut self) {
        let before = self.words.len();
        let here: std::collections::HashSet<_> = self.folder.iter().map(|(_, path)| path).collect();
        self.words.retain(|path, _| here.contains(path));
        if self.words.len() < before {
            let _ = std::fs::write(words_file(), format_words(&self.words));
        }
    }

    fn unread(&self) -> impl Iterator<Item = &(SystemTime, PathBuf)> {
        self.folder.iter().filter(|(taken, path)| is_picture(path) && self.words.get(path).is_none_or(|known| known.0 != second(*taken)))
    }

    /// Looks for what is typed now.
    fn look(&mut self, cx: &mut Context<Self>) {
        self.say = "".into();
        self.refresh(self.folder.clone(), cx);
        cx.notify();
    }

    /// While something is looked for, reads the pictures not read before, newest first.
    fn read_all(&mut self, cx: &mut Context<Self>) {
        if self.reading || self.unreadable || self.query.trim().is_empty() || self.unread().next().is_none() {
            return;
        }
        self.reading = true;
        cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, _| (!this.query.trim().is_empty()).then(|| this.unread().next().cloned()).flatten());
                let Ok(next) = next else { return };
                let Some((taken, path)) = next else { break };
                let file = path.clone();
                let read = cx.background_executor().spawn(async move { read_words(&file) }).await;
                let go_on = this.update(cx, |this, cx| {
                    cx.notify();
                    match read {
                        Ok(text) => {
                            this.words.insert(path.clone(), (second(taken), text));
                            if this.matches(&path) {
                                this.refresh(this.folder.clone(), cx);
                            }
                            true
                        }
                        Err(error) => {
                            (this.say, this.unreadable) = (error.into(), true);
                            false
                        }
                    }
                });
                match go_on {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(_) => return,
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.reading = false;
                let _ = std::fs::write(words_file(), format_words(&this.words));
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows the next page and reads its pictures one at a time in the background.
    fn more(&mut self, cx: &mut Context<Self>) {
        let from = self.shown;
        self.shown = (from + PAGE).min(self.shots.len());
        let paths = self.shots[from..self.shown].iter().map(|shot| shot.path.clone()).collect();
        self.read(paths, cx);
        cx.notify();
    }

    fn read(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            for path in paths {
                let read_small = async || {
                    let read = path.clone();
                    cx.background_executor().spawn(async move { small(&read) }).await
                };
                let small = match read_small().await {
                    None => {
                        // Perhaps still being written.
                        cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                        read_small().await
                    }
                    read => read,
                };
                let Some(small) = small else { continue };
                let alive = this.update(cx, |this, cx| {
                    if let Some(shot) = this.shots.iter_mut().find(|shot| shot.path == path) {
                        shot.thumb = Some(crate::edit::display_frame(small));
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Drags tile `i` out, with every other picked one when it is picked itself.
    fn drag(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shot) = self.shots.get(i) else { return };
        let paths = if shot.picked { self.picked() } else { vec![shot.path.clone()] };
        let owner = crate::win::editor_hwnd(window) as usize;
        cx.spawn(async move |this, cx| {
            // Outside `update`: Windows runs its own message loop until the button is let go.
            if crate::win::drag_files(owner as _, &paths) {
                let _ = this.update(cx, |this, cx| {
                    this.shots.iter_mut().for_each(|shot| shot.picked = false);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Keeps a copy of the pictures dropped on the window.
    fn dropped(&mut self, paths: &gpui::ExternalPaths, cx: &mut Context<Self>) {
        let folder = settings::gallery_folder();
        // The editor keeps its own picture here when it is dragged out, so a second copy is not needed.
        let kept = settings::load().keep;
        let new: Vec<_> = paths
            .paths()
            .iter()
            .filter(|path| path.parent() != Some(&*folder) && !(kept && crate::win::dragged(path)))
            .cloned()
            .collect();
        if new.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let (added, now) = cx
                .background_executor()
                .spawn(async move {
                    let added = new.iter().filter(|path| is_shown(path) && add(path, &folder).is_ok()).count();
                    (added, pictures(&folder))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.say = if added > 0 { "Added to the gallery." } else { "Only pictures, GIFs and MP4 videos can be added." }.into();
                this.refresh(now, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn picked(&self) -> Vec<PathBuf> {
        self.shots.iter().filter(|shot| shot.picked).map(|shot| shot.path.clone()).collect()
    }

    /// Picks the pictures `from..to`, or lets them go when all of them are picked already.
    fn pick_group(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        self.say = "".into();
        let to = to.min(self.shown);
        if let Some(shots) = self.shots.get_mut(from..to) {
            let on = !shots.iter().all(|shot| shot.picked);
            shots.iter_mut().for_each(|shot| shot.picked = on);
        }
        cx.notify();
    }

    fn pick_all(&mut self, on: bool, cx: &mut Context<Self>) {
        let shown = self.shown;
        self.shots.iter_mut().take(shown).for_each(|shot| shot.picked = on);
        cx.notify();
    }

    /// Runs `work` on the picked files after this event: Windows' clipboard and Recycle Bin
    /// calls may run their own message loop.
    fn with_picked(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mut Self, windows_sys::Win32::Foundation::HWND, Vec<PathBuf>) + 'static,
    ) {
        let paths = self.picked();
        if paths.is_empty() {
            return;
        }
        let owner = crate::win::editor_hwnd(window) as usize;
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |this, cx| {
                work(this, owner as _, paths);
                cx.notify();
            });
        })
        .detach();
    }

    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_picked(window, cx, |this, owner, paths| {
            let copied = crate::win::copy_pictures(owner, &paths);
            if copied {
                // Picks left behind would be swept up by the next Delete.
                this.shots.iter_mut().for_each(|shot| shot.picked = false);
            }
            this.say = if copied { "Copied. Paste anywhere." } else { "Could not copy. Try again." }.into();
        });
    }

    /// The More menu for the picked pictures, oldest first as they were taken.
    fn menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut paths = self.picked();
        paths.reverse();
        let owner = crate::win::editor_hwnd(window) as usize;
        cx.spawn(async move |this, cx| {
            // Outside `update`: the menu runs its own message loop.
            let Some(task) = crate::win::ask(owner as _, paths.len(), false) else { return };
            let _ = this.update(cx, |this, cx| {
                this.say = "Working on it...".into();
                cx.notify();
            });
            let (made, now) = cx
                .background_executor()
                .spawn(async move { (crate::win::make(&task, &paths, &[]), pictures(&settings::gallery_folder())) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.say = match made {
                    Ok(made) if crate::win::give(owner as _, &made) => made.say.into(),
                    Ok(_) => "Could not copy it. Try again.".into(),
                    Err(error) => error.into(),
                };
                this.shots.iter_mut().for_each(|shot| shot.picked = false);
                this.refresh(now, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_picked(window, cx, |this, owner, paths| {
            let moved = crate::win::recycle(owner, &paths);
            let before = this.shots.len();
            this.shots.retain(|shot| shot.path.exists());
            this.shown = this.shown.saturating_sub(before - this.shots.len());
            this.groups = groups(&this.shots);
            this.say = if moved { "Moved to the Recycle Bin." } else { "Could not delete." }.into();
        });
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ctrl = event.keystroke.modifiers.control;
        match event.keystroke.key.as_str() {
            "a" if ctrl => self.pick_all(true, cx),
            "c" if ctrl => self.copy(window, cx),
            "delete" => self.delete(window, cx),
            "v" if ctrl => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.query.extend(text.chars().filter(|c| !c.is_control()).take(80));
                    self.look(cx);
                }
            }
            "escape" if !self.query.is_empty() => {
                self.query.clear();
                self.look(cx);
            }
            "escape" => self.pick_all(false, cx),
            "backspace" => {
                if self.query.pop().is_some() {
                    self.look(cx);
                }
            }
            // AltGr counts as Ctrl and Alt together, and types letters.
            _ if ctrl == event.keystroke.modifiers.alt => {
                let typed = event.keystroke.key_char.as_deref().unwrap_or_default();
                if !typed.is_empty() && !typed.chars().any(char::is_control) && self.query.len() < 200 {
                    self.query.push_str(typed);
                    self.look(cx);
                }
            }
            _ => {}
        }
    }

    fn button(id: &'static str, label: String, on: bool, primary: bool) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .flex()
            .items_center()
            .h(px(32.))
            .px(px(14.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgba(EDGE))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .when(!on, |b| b.text_color(rgb(QUIET)))
            .when(on, |b| b.cursor_pointer())
            .when(on && primary, primary_fill)
            .when(on && !primary, |b| b.hover(|s| s.bg(rgba(HOVER))).active(|s| s.bg(rgba(PRESSED))))
            .child(label)
    }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.shots.iter().filter(|shot| shot.picked).count();
        let copy = if count > 1 { format!("Copy {count}") } else { "Copy".to_owned() };
        let status = match (count, self.shots.len()) {
            _ if !self.say.is_empty() => self.say.to_string(),
            _ if self.reading => format!("Reading your screenshots, {} left", self.unread().count()),
            (0, all) if !self.query.trim().is_empty() => format!("{all} found"),
            (0, 1) => "1 screenshot".to_owned(),
            (0, all) => format!("{all} screenshots. Drag any of them into an app."),
            (picked, _) => format!("{picked} picked"),
        };
        let film = self.shots.iter().any(|shot| shot.picked && crate::win::is_film(&shot.path));
        let bar = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .p(px(12.))
            .child(
                Self::button("copy", copy, count > 0, true)
                    .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
            )
            .child(Self::button("edit", if film { "Play" } else { "Edit" }.into(), count == 1, false).on_click(cx.listener(|this, _, _, _| {
                if let [path] = &this.picked()[..] {
                    open(path);
                }
            })))
            .child(Self::button("more", "More".into(), count > 0 && !film, false).when(count > 0 && !film, |b| {
                b.on_click(cx.listener(|this, _, window, cx| this.menu(window, cx)))
            }))
            .child(Self::button("show", "Show in folder".into(), count == 1, false).on_click(cx.listener(|this, _, _, _| {
                if let [path] = &this.picked()[..] {
                    crate::win::reveal(path);
                }
            })))
            .child(
                Self::button("delete", "Delete".into(), count > 0, false)
                    .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))),
            )
            .child(div().flex_1())
            .child(div().text_size(px(13.)).text_color(rgb(QUIET)).child(status));

        let mut tiles = self.shots.iter().take(self.shown).enumerate().map(|(i, shot)| {
            div()
                .id(i)
                .relative()
                .w(px(184.))
                .h(px(118.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded(px(8.))
                .bg(rgb(RAISED))
                .border_2()
                .border_color(if shot.picked { rgb(ACCENT) } else { rgba(0) })
                .cursor_pointer()
                .hover(|s| s.border_color(if shot.picked { rgb(ACCENT) } else { rgba(FOCUS) }))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    this.say = "".into();
                    if let Some(shot) = this.shots.get_mut(i) {
                        if event.click_count() == 2 {
                            shot.picked = true;
                            open(&shot.path);
                        } else {
                            shot.picked = !shot.picked;
                        }
                    }
                    cx.notify();
                }))
                .on_drag((), {
                    let view = cx.entity();
                    move |_, _, window, cx| {
                        view.update(cx, |this, cx| this.drag(i, window, cx));
                        crate::ui::hand_drag_to_windows(window, cx)
                    }
                })
                .when_some(shot.thumb.clone(), |tile, thumb| {
                    tile.child(img(thumb).w(px(176.)).h(px(110.)).object_fit(gpui::ObjectFit::ScaleDown))
                })
                .when(crate::win::is_film(&shot.path), |tile| {
                    let gif = shot.path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("gif"));
                    tile.child(
                        div()
                            .absolute()
                            .left(px(6.))
                            .bottom(px(6.))
                            .px(px(6.))
                            .rounded(px(4.))
                            .bg(rgba(0x141416e0))
                            .text_size(px(12.))
                            .child(if gif { "GIF" } else { "Video" }),
                    )
                })
        });
        let mut from = 0;
        let mut sections = Vec::new();
        for (n, &(name, count)) in self.groups.iter().enumerate() {
            let row: Vec<_> = tiles.by_ref().take(count).collect();
            if row.is_empty() {
                break;
            }
            let (first, last) = (from, from + count);
            from = last;
            let title = div()
                .id(("group", n))
                .flex()
                .items_center()
                .gap(px(8.))
                .w_full()
                .pt(px(if n == 0 { 2. } else { 18. }))
                .pb(px(8.))
                .cursor_pointer()
                .hover(|s| s.text_color(rgb(ACCENT)))
                .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(name))
                .child(div().text_size(px(13.)).text_color(rgb(QUIET)).child(count.to_string()))
                .on_click(cx.listener(move |this, _, _, cx| this.pick_group(first, last, cx)));
            sections.push(div().child(title).child(div().flex().flex_wrap().gap(px(10.)).children(row)));
        }
        let left = self.shots.len() - self.shown;
        let grid = div()
            .id("grid")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(12.))
            .pb(px(12.))
            .children(sections)
            .when(left > 0, |grid| {
                grid.child(div().flex().justify_center().pt(px(14.)).child(
                    Self::button("more", format!("Show more ({left})"), true, false)
                        .on_click(cx.listener(|this, _, _, cx| this.more(cx))),
                ))
            });
        let asked = !self.query.is_empty();
        let find = div()
            .id("find")
            .flex()
            .items_center()
            .h(px(36.))
            .mx(px(12.))
            .mb(px(12.))
            .px(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(if asked { rgb(ACCENT) } else { rgba(EDGE) })
            .bg(rgb(RAISED))
            .overflow_hidden()
            .when(asked, |view| view.child(self.query.clone()))
            .child(div().w(px(1.5)).h(px(18.)).mx(px(1.)).flex_none().bg(rgb(ACCENT)))
            .when(!asked, |view| view.child(div().text_color(rgb(QUIET)).child("Type a word to find the screenshot that has it")))
            .child(div().flex_1())
            .when(asked, |view| {
                view.child(
                    div().id("clear").flex_none().cursor_pointer().text_size(px(13.)).text_color(rgb(QUIET)).hover(|s| s.text_color(rgb(TEXT))).child("Clear")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.query.clear();
                            this.look(cx);
                        })),
                )
            });
        let nothing = div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(QUIET))
            .child(if self.reading { "Looking..." } else { "No screenshot has these words." });
        let empty = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(div().w(px(260.)).mb(px(14.)).child(crate::ui::face_card(true, 150.)))
            .child("No screenshots yet")
            .child(div().text_size(px(13.)).text_color(rgb(QUIET)).child("Press Win + Shift + S to take the first one."));

        div()
            .track_focus(&self.keys)
            .on_key_down(cx.listener(Self::key))
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| this.dropped(paths, cx)))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .font_family(UI_FONT)
            .text_size(px(14.))
            .text_color(rgb(TEXT))
            .child(bar)
            .when(!self.folder.is_empty(), |view| view.child(find))
            .map(|view| match (self.shots.is_empty(), self.query.trim().is_empty()) {
                (true, true) => view.child(empty),
                (true, false) => view.child(nothing),
                _ => view.child(grid),
            })
    }
}

pub fn run() {
    crate::ui::run_windowed(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(812.), px(560.)), cx);
        let options = gpui::WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions { title: Some("Blink gallery".into()), ..Default::default() }),
            window_min_size: Some(size(px(420.), px(300.))),
            ..Default::default()
        };
        let _ = cx.open_window(options, |window, cx| {
            let view = cx.new(Gallery::new);
            window.focus(&view.read(cx).keys);
            view
        });
        cx.activate(true);
    });
}

#[test]
fn lists_only_pictures_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    for (name, age) in [("old.png", 60), ("new.PNG", 1), ("note.txt", 0), ("mid.webp", 30)] {
        let file = std::fs::File::create(dir.path().join(name)).unwrap();
        file.set_modified(SystemTime::now() - std::time::Duration::from_secs(age)).unwrap();
    }
    let names: Vec<_> = pictures(dir.path()).iter().map(|(_, p)| p.file_name().unwrap().to_owned()).collect();
    assert_eq!(names, ["new.PNG", "mid.webp", "old.png"]);
    assert!(pictures(&dir.path().join("missing")).is_empty());

    // One dropped in twice is kept twice, as the newest.
    let folder = dir.path().join("gallery");
    let from = dir.path().join("old.png");
    add(&from, &folder).unwrap();
    add(&from, &folder).unwrap();
    let mut names: Vec<_> = pictures(&folder).iter().map(|(_, p)| p.file_name().unwrap().to_owned()).collect();
    names.sort();
    assert_eq!(names, ["old (2).png", "old.png"]);
    let age = std::fs::metadata(folder.join("old.png")).unwrap().modified().unwrap().elapsed().unwrap();
    assert!(age.as_secs() < 30);
}

#[test]
fn finds_pictures_by_their_words() {
    let path = Path::new("C:/Pictures/Blink/Blink_2026-12-29_10-00-00 Invoice.png");
    let words = "total due 1,240.00 acme traders";
    for (query, found) in [("acme", true), ("ACME total", true), ("invoice 1,240", true), ("2026-12-29", true), ("acme paid", false), ("", true)] {
        assert_eq!(says(path, words, query), found, "{query}");
    }
    let known: Words = [(path.to_owned(), (17, words.to_owned())), (PathBuf::from("b.png"), (9, String::new()))].into();
    assert_eq!(load_words(&format_words(&known)), known);
    assert!(load_words("broken\nx\ty\tz\n").is_empty());
}

#[test]
fn groups_by_when_it_was_taken() {
    let minutes = |n: u64| Duration::from_secs(n * 60);
    // At three in the afternoon.
    let today = minutes(15 * 60);
    for (age, name) in [
        (0, "Just now"), (9, "Just now"), (10, "Last hour"), (59, "Last hour"), (60, "Earlier today"),
        (15 * 60, "Earlier today"), (15 * 60 + 1, "Yesterday"), (39 * 60, "Yesterday"), (39 * 60 + 1, "Older"),
    ] {
        assert_eq!(group(minutes(age), today), name, "{age} minutes");
    }
    // Just after midnight the last minutes still come first, then yesterday.
    assert_eq!(group(minutes(8), minutes(5)), "Just now");
    assert_eq!(group(minutes(30), minutes(5)), "Last hour");
    assert_eq!(group(minutes(61), minutes(5)), "Yesterday");

    let shot = |age| Shot { taken: SystemTime::now() - minutes(age), path: PathBuf::new(), thumb: None, picked: false };
    let days = 24 * 60;
    let found = groups(&[shot(0), shot(1), shot(20), shot(3 * days), shot(9 * days)]);
    assert_eq!(found, [("Just now", 2), ("Last hour", 1), ("Older", 2)]);
}
