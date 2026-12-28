//! The gallery (`Blink --gallery`): every kept screenshot, newest first. Pick one or many, then
//! copy, drag, edit, show or delete them. A process of its own, so it costs nothing while closed.
//! Only small pictures stay in memory; a full screenshot is read, shrunk and dropped again.

use crate::{
    settings,
    ui::{ACCENT, BG, EDGE, FOCUS, HOVER, PRESSED, QUIET, RAISED, TEXT, UI_FONT, primary_fill},
};
use gpui::prelude::*;
use gpui::{App, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, Window, div, img, px, rgb, rgba, size};
use std::{path::{Path, PathBuf}, sync::Arc, time::SystemTime};

/// Pictures shown at first, and added by each Show more.
const PAGE: usize = 48;
/// A thumbnail's largest size: twice the tile, so it stays sharp on a scaled display.
const THUMB: (u32, u32) = (352, 220);

struct Shot {
    path: PathBuf,
    thumb: Option<Arc<gpui::RenderImage>>,
    picked: bool,
}

struct Gallery {
    shots: Vec<Shot>,
    shown: usize,
    keys: FocusHandle,
    say: &'static str,
}

fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ["png", "jpg", "jpeg", "webp"].iter().any(|known| ext.eq_ignore_ascii_case(known)))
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
fn pictures(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| is_picture(&entry.path()))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|(_, path)| path).collect()
}

impl Gallery {
    fn new(cx: &mut Context<Self>) -> Self {
        let shots = pictures(&settings::gallery_folder())
            .into_iter()
            .map(|path| Shot { path, thumb: None, picked: false })
            .collect();
        let mut gallery = Self { shots, shown: 0, keys: cx.focus_handle(), say: "" };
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
    fn refresh(&mut self, now: Vec<PathBuf>, cx: &mut Context<Self>) {
        if now.iter().eq(self.shots.iter().map(|shot| &shot.path)) {
            return;
        }
        let seen = self.shown;
        let mut old: std::collections::HashMap<_, _> =
            std::mem::take(&mut self.shots).into_iter().map(|shot| (shot.path.clone(), shot)).collect();
        self.shots = now
            .into_iter()
            .map(|path| old.remove(&path).unwrap_or(Shot { path, thumb: None, picked: false }))
            .collect();
        self.shown = seen.max(PAGE).min(self.shots.len());
        let unread = self.shots[..self.shown].iter().filter(|shot| shot.thumb.is_none()).map(|shot| shot.path.clone()).collect();
        self.read(unread, cx);
        cx.notify();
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
                let small = async || {
                    let read = path.clone();
                    let small = async move { Some(image::open(read).ok()?.thumbnail(THUMB.0, THUMB.1).into_rgba8()) };
                    cx.background_executor().spawn(small).await
                };
                let small = match small().await {
                    None => {
                        // Perhaps still being written.
                        cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                        small().await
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
        let new: Vec<_> = paths.paths().iter().filter(|path| path.parent() != Some(&*folder)).cloned().collect();
        if new.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let (added, now) = cx
                .background_executor()
                .spawn(async move {
                    let added = new.iter().filter(|path| is_picture(path) && add(path, &folder).is_ok()).count();
                    (added, pictures(&folder))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.say = if added > 0 { "Added to the gallery." } else { "Only pictures can be added." };
                this.refresh(now, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn picked(&self) -> Vec<PathBuf> {
        self.shots.iter().filter(|shot| shot.picked).map(|shot| shot.path.clone()).collect()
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
            this.say = if copied { "Copied. Paste anywhere." } else { "Could not copy. Try again." };
        });
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_picked(window, cx, |this, owner, paths| {
            let moved = crate::win::recycle(owner, &paths);
            let before = this.shots.len();
            this.shots.retain(|shot| shot.path.exists());
            this.shown = this.shown.saturating_sub(before - this.shots.len());
            this.say = if moved { "Moved to the Recycle Bin." } else { "Could not delete." };
        });
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ctrl = event.keystroke.modifiers.control;
        match event.keystroke.key.as_str() {
            "a" if ctrl => self.pick_all(true, cx),
            "c" if ctrl => self.copy(window, cx),
            "delete" => self.delete(window, cx),
            "escape" => self.pick_all(false, cx),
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
            _ if !self.say.is_empty() => self.say.to_owned(),
            (0, 1) => "1 screenshot".to_owned(),
            (0, all) => format!("{all} screenshots. Drag any of them into an app."),
            (picked, _) => format!("{picked} picked"),
        };
        let bar = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .p(px(12.))
            .child(
                Self::button("copy", copy, count > 0, true)
                    .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
            )
            .child(Self::button("edit", "Edit".into(), count == 1, false).on_click(cx.listener(|this, _, _, _| {
                if let [path] = &this.picked()[..] {
                    crate::win::edit_file(path);
                }
            })))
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

        let tiles = self.shots.iter().take(self.shown).enumerate().map(|(i, shot)| {
            div()
                .id(i)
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
                    this.say = "";
                    if let Some(shot) = this.shots.get_mut(i) {
                        if event.click_count() == 2 {
                            shot.picked = true;
                            crate::win::edit_file(&shot.path);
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
        });
        let left = self.shots.len() - self.shown;
        let grid = div()
            .id("grid")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(12.))
            .pb(px(12.))
            .child(div().flex().flex_wrap().gap(px(10.)).children(tiles))
            .when(left > 0, |grid| {
                grid.child(div().flex().justify_center().pt(px(14.)).child(
                    Self::button("more", format!("Show more ({left})"), true, false)
                        .on_click(cx.listener(|this, _, _, cx| this.more(cx))),
                ))
            });
        let empty = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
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
            .map(|view| if self.shots.is_empty() { view.child(empty) } else { view.child(grid) })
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
    let names: Vec<_> = pictures(dir.path()).iter().map(|p| p.file_name().unwrap().to_owned()).collect();
    assert_eq!(names, ["new.PNG", "mid.webp", "old.png"]);
    assert!(pictures(&dir.path().join("missing")).is_empty());

    // One dropped in twice is kept twice, as the newest.
    let folder = dir.path().join("gallery");
    let from = dir.path().join("old.png");
    add(&from, &folder).unwrap();
    add(&from, &folder).unwrap();
    let mut names: Vec<_> = pictures(&folder).iter().map(|p| p.file_name().unwrap().to_owned()).collect();
    names.sort();
    assert_eq!(names, ["old (2).png", "old.png"]);
    let age = std::fs::metadata(folder.join("old.png")).unwrap().modified().unwrap().elapsed().unwrap();
    assert!(age.as_secs() < 30);
}
