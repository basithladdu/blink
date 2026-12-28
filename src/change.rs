//! Pictures made into other pictures: what changed between two, a dark one made light, a
//! signature cut out of a photo, passport photos on a page, and a thin border.

use image::{Rgba, RgbaImage, imageops};

const RED: Rgba<u8> = Rgba([224, 30, 30, 255]);
const CELL: u32 = 8;

fn light([r, g, b, _]: [u8; 4]) -> i32 {
    (i32::from(r) * 299 + i32::from(g) * 587 + i32::from(b) * 114) / 1000
}

/// How far apart two dots are, by the colour that differs most.
fn apart(a: Rgba<u8>, b: Rgba<u8>) -> i32 {
    (0..3).map(|c| (i32::from(a.0[c]) - i32::from(b.0[c])).abs()).max().unwrap_or(0)
}

/// How far `b` was moved against `a`: two boxes are never dragged at exactly the same place.
fn moved(a: &RgbaImage, b: &RgbaImage) -> (i32, i32) {
    const FAR: i32 = 40;
    let (w, h) = (a.width().min(b.width()) as i32, a.height().min(b.height()) as i32);
    let far = (FAR.min(w / 4), FAR.min(h / 4));
    // Dots next to an edge say the most about the place.
    let step = (((w * h) as f32 / 60_000.).sqrt() as i32).max(1);
    let mut marks: Vec<(i32, i32)> = Vec::new();
    for y in (far.1..h - far.1).step_by(step as usize) {
        for x in (far.0 + 1..w - far.0).step_by(step as usize) {
            if apart(*a.get_pixel(x as u32, y as u32), *a.get_pixel(x as u32 - 1, y as u32)) > 40 {
                // Both sides of the edge: one alone also fits a little to the side.
                marks.extend([(x, y), (x - 1, y)]);
            }
        }
    }
    if marks.len() < 40 {
        return (0, 0);
    }
    let every = (marks.len() / 1500).max(1);
    let marks: Vec<_> = marks.chunks(2).step_by(every).flatten().copied().collect();
    let cost = |dx: i32, dy: i32| -> i64 {
        marks.iter().map(|&(x, y)| i64::from(apart(*a.get_pixel(x as u32, y as u32), *b.get_pixel((x + dx) as u32, (y + dy) as u32)).min(60))).sum()
    };
    let still = cost(0, 0);
    let (best, at) = (-far.1..=far.1).flat_map(|dy| (-far.0..=far.0).map(move |dx| (dx, dy))).map(|at| (cost(at.0, at.1), at)).min_by_key(|&(cost, at)| (cost, at.0.abs() + at.1.abs())).unwrap_or((still, (0, 0)));
    if best * 10 < still * 8 { at } else { (0, 0) }
}

/// Red boxes round what is different in the second picture, on both of them, and how many.
/// None when almost everything is different.
pub fn differences(a: &RgbaImage, b: &RgbaImage) -> Option<(RgbaImage, RgbaImage, usize)> {
    let (dx, dy) = moved(a, b);
    // The part that both show, in the places of `a`.
    let (l, t) = ((-dx).max(0), (-dy).max(0));
    let (r, e) = ((a.width() as i32).min(b.width() as i32 - dx), (a.height() as i32).min(b.height() as i32 - dy));
    if r - l < CELL as i32 || e - t < CELL as i32 {
        return None;
    }
    let (w, h) = ((r - l) as u32, (e - t) as u32);
    let (cols, rows) = (w.div_ceil(CELL), h.div_ceil(CELL));
    let mut changed = vec![false; (cols * rows) as usize];
    for cy in 0..rows {
        for cx in 0..cols {
            let mut count = 0;
            for y in cy * CELL..((cy + 1) * CELL).min(h) {
                for x in cx * CELL..((cx + 1) * CELL).min(w) {
                    let (ax, ay) = (l + x as i32, t + y as i32);
                    count += usize::from(apart(*a.get_pixel(ax as u32, ay as u32), *b.get_pixel((ax + dx) as u32, (ay + dy) as u32)) > 36);
                }
            }
            changed[(cy * cols + cx) as usize] = count > 2;
        }
    }
    if changed.iter().filter(|&&is| is).count() * 2 > changed.len() {
        return None;
    }
    // Cells close to each other are one place.
    const NEAR: i32 = 3;
    let mut boxes: Vec<[i32; 4]> = Vec::new();
    for start in 0..changed.len() {
        if !changed[start] {
            continue;
        }
        changed[start] = false;
        let mut area = [i32::MAX, i32::MAX, 0, 0];
        let mut open = vec![((start as u32 % cols) as i32, (start as u32 / cols) as i32)];
        while let Some((x, y)) = open.pop() {
            area = [area[0].min(x), area[1].min(y), area[2].max(x + 1), area[3].max(y + 1)];
            for ny in (y - NEAR).max(0)..=(y + NEAR).min(rows as i32 - 1) {
                for nx in (x - NEAR).max(0)..=(x + NEAR).min(cols as i32 - 1) {
                    if std::mem::take(&mut changed[(ny as u32 * cols + nx as u32) as usize]) {
                        open.push((nx, ny));
                    }
                }
            }
        }
        boxes.push(area.map(|v| v * CELL as i32));
    }
    let (mut a, mut b) = (a.clone(), b.clone());
    for area in &boxes {
        let area = [l + area[0], t + area[1], l + area[2], t + area[3]];
        frame(&mut a, area);
        frame(&mut b, [area[0] + dx, area[1] + dy, area[2] + dx, area[3] + dy]);
    }
    Some((a, b, boxes.len()))
}

fn frame(image: &mut RgbaImage, [l, t, r, b]: [i32; 4]) {
    const THICK: i32 = 3;
    let (w, h) = (image.width() as i32, image.height() as i32);
    let air = (w / 90).clamp(5, 12);
    // Always whole, also at the edge of the picture.
    let (l, t, r, b) = ((l - air).max(0), (t - air).max(0), (r + air).min(w), (b + air).min(h));
    for y in t..b {
        for x in l..r {
            if x < l + THICK || x >= r - THICK || y < t + THICK || y >= b - THICK {
                image.put_pixel(x as u32, y as u32, RED);
            }
        }
    }
}

/// A dark picture with a white background and dark words. Colours keep their colour: only
/// light and dark change places. None when it is light already.
pub fn lightened(image: &RgbaImage) -> Option<RgbaImage> {
    let mut count = [0u32; 256];
    for pixel in image.pixels() {
        count[light(pixel.0) as usize] += 1;
    }
    let half = image.width() as u64 * u64::from(image.height()) / 2;
    let mut below = 0u64;
    let middle = count.iter().position(|&n| { below += u64::from(n); below > half }).unwrap_or(255);
    if middle > 110 {
        return None;
    }
    // The most common dark shade is the background, and becomes white.
    let back = (0..=110).max_by_key(|&v: &usize| count[v]).unwrap_or(0) as f32;
    let most = 255. / (255. - back - 4.);
    Some(RgbaImage::from_fn(image.width(), image.height(), |x, y| {
        let [r, g, b, a] = image.get_pixel(x, y).0;
        let turn = 255 - i32::from(r.max(g).max(b)) - i32::from(r.min(g).min(b));
        let new = |v: u8| ((i32::from(v) + turn) as f32 * most).min(255.) as u8;
        Rgba([new(r), new(g), new(b), a])
    }))
}

/// The ink of a signature on white, cut out. The paper may be grey or partly in the shade.
/// None when no ink is found.
pub fn signature(image: &RgbaImage) -> Option<RgbaImage> {
    let k = (1600. / image.width().max(image.height()) as f32).min(1.);
    let side = |v: u32| ((v as f32 * k) as u32).max(1);
    let image = if k < 1. { imageops::resize(image, side(image.width()), side(image.height()), imageops::FilterType::Triangle) } else { image.clone() };
    let (w, h) = image.dimensions();
    // The paper round every place: its lightest dots, made smooth.
    let block = (w.max(h) / 40).max(4);
    let (cols, rows) = (w.div_ceil(block), h.div_ceil(block));
    let paper = image::GrayImage::from_fn(cols, rows, |cx, cy| {
        let mut all: Vec<i32> = (cy * block..((cy + 1) * block).min(h)).flat_map(|y| (cx * block..((cx + 1) * block).min(w)).map(move |x| (x, y))).map(|(x, y)| light(image.get_pixel(x, y).0)).collect();
        all.sort_unstable();
        image::Luma([all[all.len() * 9 / 10] as u8])
    });
    let paper = imageops::resize(&imageops::blur(&paper, 1.2), w, h, imageops::FilterType::Triangle);
    let ink = |x: u32, y: u32| {
        let paper = f32::from(paper.get_pixel(x, y).0[0]).max(1.);
        ((1. - light(image.get_pixel(x, y).0) as f32 / paper - 0.16) / 0.24).clamp(0., 1.)
    };
    let strong: Vec<bool> = (0..w * h).map(|i| ink(i % w, i / w) > 0.6).collect();
    // Groups of ink; dust does not count.
    let mut seen = vec![false; strong.len()];
    let mut groups: Vec<(usize, [u32; 4])> = Vec::new();
    for start in 0..strong.len() {
        if !strong[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let (mut open, mut count, mut area) = (vec![start as u32], 0, [w, h, 0, 0]);
        while let Some(i) = open.pop() {
            let (x, y) = (i % w, i / w);
            count += 1;
            area = [area[0].min(x), area[1].min(y), area[2].max(x + 1), area[3].max(y + 1)];
            for ny in y.saturating_sub(2)..(y + 3).min(h) {
                for nx in x.saturating_sub(2)..(x + 3).min(w) {
                    let next = (ny * w + nx) as usize;
                    if strong[next] && !std::mem::replace(&mut seen[next], true) {
                        open.push(next as u32);
                    }
                }
            }
        }
        groups.push((count, area));
    }
    let most = groups.iter().map(|group| group.0).max()?;
    let kept: Vec<[u32; 4]> = groups.into_iter().filter(|&(count, _)| count * 40 >= most && count > 12).map(|group| group.1).collect();
    let area = kept.iter().fold([w, h, 0, 0], |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
    if area[2] <= area[0] {
        return None;
    }
    let air = ((area[2] - area[0]).max(area[3] - area[1]) / 14).max(6);
    let (l, t) = (area[0].saturating_sub(3), area[1].saturating_sub(3));
    let (r, b) = ((area[2] + 3).min(w), (area[3] + 3).min(h));
    let mut out = RgbaImage::from_pixel(r - l + 2 * air, b - t + 2 * air, Rgba([255; 4]));
    for y in t..b {
        for x in l..r {
            let near = kept.iter().any(|k| x + 3 >= k[0] && x < k[2] + 3 && y + 3 >= k[1] && y < k[3] + 3);
            let a = if near { ink(x, y) } else { 0. };
            if a > 0. {
                let own = image.get_pixel(x, y).0;
                // A little darker than the camera saw it, still blue when the pen was blue.
                let mix = |c: usize| (255. * (1. - a) + f32::from(own[c]) * 0.75 * a) as u8;
                out.put_pixel(x - l + air, y - t + air, Rgba([mix(0), mix(1), mix(2), 255]));
            }
        }
    }
    Some(out)
}

/// One A4 page at 300 dots to the inch, full of `photos` of `w` x `h` tenths of a millimetre,
/// with thin lines to cut along. Also says how many fit.
pub fn photo_page(photos: &[RgbaImage], w: u32, h: u32) -> (RgbaImage, usize) {
    const PAGE_W: u32 = 2480;
    const PAGE_H: u32 = 3508;
    let dots = |tenths: u32| (tenths as f32 / 254. * 300.).round() as u32;
    let (w, h, gap, edge) = (dots(w), dots(h), dots(30), dots(50));
    let (cols, rows) = ((PAGE_W - 2 * edge + gap) / (w + gap), (PAGE_H - 2 * edge + gap) / (h + gap));
    let ready: Vec<RgbaImage> = photos
        .iter()
        .map(|photo| {
            // Filled, never stretched: what is too much is cut off evenly at both sides.
            let k = (w as f32 / photo.width() as f32).max(h as f32 / photo.height() as f32);
            let (cw, ch) = ((w as f32 / k).min(photo.width() as f32) as u32, (h as f32 / k).min(photo.height() as f32) as u32);
            let part = imageops::crop_imm(photo, (photo.width() - cw) / 2, (photo.height() - ch) / 2, cw.max(1), ch.max(1)).to_image();
            let mut one = RgbaImage::from_pixel(w, h, Rgba([255; 4]));
            imageops::overlay(&mut one, &imageops::resize(&part, w, h, imageops::FilterType::CatmullRom), 0, 0);
            one
        })
        .collect();
    let mut page = RgbaImage::from_pixel(PAGE_W, PAGE_H, Rgba([255; 4]));
    let (left, top) = ((PAGE_W - cols * (w + gap) + gap) / 2, edge);
    for i in 0..cols * rows {
        let (x, y) = (left + i % cols * (w + gap), top + i / cols * (h + gap));
        for ly in y - 1..=y + h {
            for lx in x - 1..=x + w {
                page.put_pixel(lx, ly, Rgba([170, 170, 170, 255]));
            }
        }
        imageops::overlay(&mut page, &ready[i as usize % ready.len()], i64::from(x), i64::from(y));
    }
    (page, (cols * rows) as usize)
}

/// A thin grey line round the picture, so a white one does not vanish on a white page.
pub fn bordered(image: &RgbaImage) -> RgbaImage {
    let line = (image.width().max(image.height()) / 900).clamp(1, 4);
    let mut out = RgbaImage::from_pixel(image.width() + 2 * line, image.height() + 2 * line, Rgba([140, 140, 140, 255]));
    imageops::replace(&mut out, image, i64::from(line), i64::from(line));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            // Looks random, so that it matches itself at one place only.
            let n = (x / 3 + y / 4 * 1000).wrapping_mul(2_654_435_761);
            let n = (n ^ n >> 15).wrapping_mul(3_266_489_917);
            if (n ^ n >> 13) % 4 == 0 { Rgba([20, 20, 20, 255]) } else { Rgba([250, 250, 250, 255]) }
        })
    }

    fn fill(image: &mut RgbaImage, [l, t, r, b]: [u32; 4], colour: [u8; 4]) {
        for y in t..b { for x in l..r { image.put_pixel(x, y, Rgba(colour)); } }
    }

    #[test]
    fn finds_each_change_also_when_the_box_was_moved() {
        let whole = page(500, 400);
        let mut other = whole.clone();
        fill(&mut other, [100, 100, 140, 120], [0, 120, 255, 255]);
        fill(&mut other, [350, 300, 380, 330], [255, 120, 0, 255]);
        let (a, _, count) = differences(&whole, &other).unwrap();
        assert_eq!(count, 2);
        assert!(a.pixels().any(|&p| p == RED));
        let cut = |image: &RgbaImage, x, y| imageops::crop_imm(image, x, y, 440, 340).to_image();
        assert_eq!(moved(&cut(&whole, 20, 20), &cut(&other, 27, 14)), (-7, 6));
        assert_eq!(differences(&cut(&whole, 20, 20), &cut(&other, 27, 14)).unwrap().2, 2);
        assert_eq!(differences(&whole, &whole).unwrap().2, 0);
        assert!(differences(&whole, &RgbaImage::from_pixel(500, 400, RED)).is_none());
        assert!(differences(&page(5, 5), &page(900, 3)).is_none());
    }

    #[test]
    fn makes_dark_light_and_keeps_the_colour() {
        let mut dark = RgbaImage::from_pixel(100, 60, Rgba([30, 30, 30, 255]));
        fill(&mut dark, [10, 10, 30, 20], [230, 230, 230, 255]);
        fill(&mut dark, [40, 10, 60, 20], [120, 200, 255, 255]);
        let made = lightened(&dark).unwrap();
        assert_eq!(made.get_pixel(0, 0).0, [255; 4]);
        assert!(made.get_pixel(15, 15).0[0] < 40);
        let [r, _, b, _] = made.get_pixel(45, 15).0;
        assert!(b > r + 60);
        assert!(lightened(&made).is_none());
    }

    #[test]
    fn cuts_a_signature_out_of_grey_paper_in_the_shade() {
        let mut photo = RgbaImage::from_fn(900, 600, |x, y| { let v = (215 - x / 9 - y / 20) as u8; Rgba([v, v, v, 255]) });
        for x in 300..600u32 {
            let y = 300 + ((x as f32 / 25.).sin() * 40.) as u32;
            fill(&mut photo, [x, y, x + 4, y + 5], [25, 35, 110, 255]);
        }
        fill(&mut photo, [40, 40, 42, 42], [20, 20, 20, 255]);
        let made = signature(&photo).unwrap();
        assert!((300..380).contains(&made.width()) && (90..160).contains(&made.height()), "{:?}", made.dimensions());
        assert_eq!(made.get_pixel(0, 0).0, [255; 4]);
        assert!(made.pixels().any(|p| p.0[2] > p.0[0].saturating_add(30)));
        assert!(signature(&RgbaImage::from_pixel(300, 200, Rgba([200, 200, 200, 255]))).is_none());
    }

    #[test]
    fn fills_a_page_with_photos() {
        let (page, count) = photo_page(&[RgbaImage::from_pixel(300, 300, RED)], 350, 450);
        assert_eq!((page.dimensions(), count), ((2480, 3508), 30));
        assert_eq!(photo_page(&[RgbaImage::from_pixel(30, 90, RED)], 508, 508).1, 15);
        assert_eq!(bordered(&page).dimensions(), (2480 + 6, 3508 + 6));
    }
}
