//! Pictures that take themselves while the recording bar is up: one for every new slide, or one
//! for every click, with a ring where the click was. They go to the gallery as they are taken.

use super::*;
use std::{sync::mpsc, time::{Duration, Instant}};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

/// Nobody makes a guide this long; something on the screen never stops changing.
const MOST: usize = 300;
/// The side of the squares two looks are compared by.
const BLOCK: usize = 16;

/// How light each square of the picture is. A shared screen is never quite the same twice, so
/// the dots themselves say too much.
fn squares(bgra: &[u8], width: usize) -> Vec<u8> {
    let height = bgra.len() / 4 / width.max(1);
    let mut all = Vec::with_capacity(width.div_ceil(BLOCK) * height.div_ceil(BLOCK));
    for top in (0..height).step_by(BLOCK) {
        for left in (0..width).step_by(BLOCK) {
            let (mut sum, mut count) = (0u32, 0u32);
            for y in top..(top + BLOCK).min(height) {
                let row = &bgra[(y * width + left) * 4..(y * width + (left + BLOCK).min(width)) * 4];
                for &[b, g, r, _] in row.as_chunks::<4>().0 {
                    sum += (u32::from(b) + 2 * u32::from(g) + u32::from(r)) / 4;
                    count += 1;
                }
            }
            all.push((sum / count.max(1)) as u8);
        }
    }
    all
}

/// The share of the picture that is different, from 0 to 1.
fn change(a: &[u8], b: &[u8]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 1.;
    }
    a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 6).count() as f32 / a.len() as f32
}

/// Knows a new slide from one that is still moving, or was there before.
#[derive(Default)]
struct Slides {
    last: Vec<u8>,
    kept: Vec<Vec<u8>>,
}

impl Slides {
    /// Whether this look is a slide to keep.
    fn fresh(&mut self, now: Vec<u8>) -> bool {
        let still = change(&self.last, &now) < 0.005;
        let fresh = still && self.kept.iter().all(|kept| change(kept, &now) >= 0.01);
        if fresh {
            self.kept.push(now.clone());
        }
        self.last = now;
        fresh
    }
}

/// A ring where the click was: red, with white around it so it shows on red too.
fn ring(image: &mut RgbaImage, (x, y): (i32, i32), scale: f32) {
    let (radius, half) = (20. * scale, 2. * scale);
    let reach = (radius + 3. * half) as i32;
    for py in (y - reach).max(0)..(y + reach + 1).min(image.height() as i32) {
        for px in (x - reach).max(0)..(x + reach + 1).min(image.width() as i32) {
            let off = (((px - x).pow(2) + (py - y).pow(2)) as f32).sqrt() - radius;
            let ink = |width: f32| (width + 0.5 - off.abs()).clamp(0., 1.);
            let pixel = &mut image.get_pixel_mut(px as u32, py as u32).0;
            for (colour, ink) in [([255., 255., 255.], ink(half * 2.) * 0.9), ([224., 36., 27.], ink(half))] {
                for c in 0..3 {
                    pixel[c] = (f32::from(pixel[c]) * (1. - ink) + colour[c] * ink) as u8;
                }
            }
        }
    }
}

/// Writes the pictures on a thread of its own, so a quick second click is not missed.
fn keeper() -> (mpsc::SyncSender<RgbaImage>, std::thread::JoinHandle<Result<Vec<PathBuf>, String>>) {
    let (give, take) = mpsc::sync_channel::<RgbaImage>(6);
    let writer = std::thread::spawn(move || {
        let folder = settings::gallery_folder();
        std::fs::create_dir_all(&folder).map_err(|error| format!("Could not save the pictures. {error}"))?;
        take.iter().map(|image| write_in(&folder, &image, Format::Png)).collect()
    });
    (give, writer)
}

/// Takes the pictures until `stop`, telling `count` how many there are. `wait` returns at once,
/// or when a pause is over. The files, and the first picture.
pub(super) fn take(eye: &mut rec::Eye, clicks: bool, bar: usize, scale: f32, stop: impl Fn() -> bool, wait: impl Fn() -> Duration, count: impl Fn(usize)) -> Result<(Vec<PathBuf>, RgbaImage), String> {
    let area = eye.area;
    let (w, h) = ((area.right - area.left) as u32, (area.bottom - area.top) as u32);
    let (give, writer) = keeper();
    let mut first: Option<RgbaImage> = None;
    let mut taken = 0;
    let mut keep = |image: RgbaImage| {
        first.get_or_insert_with(|| image.clone());
        taken += 1;
        count(taken);
        // The writer is gone only when a file could not be written: it says why at the end.
        give.send(image).is_ok() && taken < MOST
    };
    if clicks {
        // The button that clicks is the right one for people who swapped them.
        let button = i32::from(if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON });
        let mut was = unsafe { GetAsyncKeyState(button) } < 0;
        let mut last: Option<(Instant, POINT)> = None;
        while !stop() {
            if wait() > Duration::from_millis(5) {
                was = true;
            }
            let down = unsafe { GetAsyncKeyState(button) } < 0;
            if down && !was {
                let mut at = POINT::default();
                let ours = unsafe {
                    GetCursorPos(&mut at);
                    WindowFromPoint(at) as usize == bar
                };
                let again = last.is_some_and(|(then, there)| then.elapsed() < Duration::from_millis(500) && (there.x - at.x).abs() < 8 && (there.y - at.y).abs() < 8);
                if !ours && !again && contains(area, Point(at.x, at.y)) {
                    last = Some((Instant::now(), at));
                    // As it was when the button went down, before the app answers.
                    if let Some(now) = eye.plain() {
                        let mut image = rec::picture(now, w, h);
                        ring(&mut image, (at.x - area.left, at.y - area.top), scale);
                        if !keep(image) {
                            break;
                        }
                    }
                }
            }
            was = down;
            std::thread::sleep(Duration::from_millis(6));
        }
    } else {
        let mut slides = Slides::default();
        while !stop() {
            wait();
            if let Some(now) = eye.plain()
                && slides.fresh(squares(now, w as usize))
                && !keep(rec::picture(now, w, h))
            {
                break;
            }
            for _ in 0..10 {
                if stop() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        }
    }
    drop(give);
    let files = writer.join().map_err(|_| "Could not save the pictures.".to_owned())??;
    match first {
        Some(first) if !files.is_empty() => Ok((files, first)),
        _ if clicks => Err("No picture was taken, because nothing was clicked inside the box.".into()),
        _ => Err("No picture was taken, because the box never stood still. Drag it only over the slide.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 640;

    /// A white slide with `lines` lines of text that belong to slide `n`.
    fn slide(n: usize, lines: usize) -> Vec<u8> {
        let mut all = vec![250u8; W * 360 * 4];
        for line in 0..lines {
            for y in 30 + line * 40..50 + line * 40 {
                for x in (40..400).filter(|x| (x / 7 + n * 5 + line) % 3 != 0) {
                    all[(y * W + x) * 4..][..3].copy_from_slice(&[20, 20, (n * 40) as u8]);
                }
            }
        }
        all
    }

    #[test]
    fn every_slide_is_taken_once_when_it_stands_still() {
        let mut slides = Slides::default();
        let mut see = |look: &[u8]| slides.fresh(squares(look, W));
        assert!(!see(&slide(1, 3)), "the first look may be in the middle of something");
        assert!(see(&slide(1, 3)));
        assert!(!see(&slide(1, 3)));
        // One more line on the same slide is worth a picture.
        assert!(!see(&slide(1, 4)));
        assert!(see(&slide(1, 4)));
        // Another slide, while it is still coming in, then still.
        let mut half = slide(1, 4);
        let other = [0u8, 60, 90, 255].repeat(W * 360);
        half[..W * 180 * 4].copy_from_slice(&other[..W * 180 * 4]);
        assert!(!see(&half));
        assert!(!see(&other));
        assert!(see(&other));
        // Going back to an earlier slide is not a new one.
        assert!(!see(&slide(1, 4)));
        assert!(!see(&slide(1, 4)));
    }

    #[test]
    fn a_clock_or_a_noisy_shared_screen_is_not_a_new_slide() {
        let mut slides = Slides::default();
        let first = slide(2, 5);
        slides.fresh(squares(&first, W));
        assert!(slides.fresh(squares(&first, W)));
        for n in 0..5u8 {
            let mut now = first.clone();
            now.iter_mut().enumerate().for_each(|(i, v)| *v = v.saturating_sub(((i as u32).wrapping_mul(2654435761) >> 29) as u8 % 5));
            for y in 340..352 {
                for x in 600..624 {
                    now[(y * W + x) * 4 + 1] = n * 50;
                }
            }
            assert!(!slides.fresh(squares(&now, W)));
        }
    }

    #[test]
    fn the_ring_is_around_the_click_and_stays_inside() {
        let mut image = RgbaImage::from_pixel(100, 80, image::Rgba([10, 10, 10, 255]));
        ring(&mut image, (50, 40), 1.);
        assert_eq!(image.get_pixel(50, 40).0, [10, 10, 10, 255]);
        assert_eq!(image.get_pixel(70, 40).0, [224, 36, 27, 255]);
        ring(&mut image, (0, 0), 2.);
        ring(&mut image, (99, 79), 2.);
    }
}
