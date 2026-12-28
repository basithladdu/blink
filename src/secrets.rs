//! Finds what should not be in a shared screenshot: email addresses, phone, card and ID numbers,
//! and secret keys. It would rather hide too much than too little: every box can be undone.

use crate::ocr::Word;
use image::RgbaImage;

/// Everything to cover in `image`, whose text is `lines`.
pub fn find(image: &RgbaImage, lines: &[Vec<Word>]) -> Vec<[f32; 4]> {
    let mut boxes = private(lines);
    let codes = crate::ocr::codes(image);
    for area in unread(image, lines) {
        let (x, y) = ((area[0] + area[2]) / 2., (area[1] + area[3]) / 2.);
        if codes.iter().any(|(_, c)| x > c[0] && x < c[2] && y > c[1] && y < c[3]) {
            continue;
        }
        match second_look(image, area) {
            Some(lines) => boxes.extend(private(&lines)),
            None => boxes.push(area),
        }
    }
    // Word boxes are sometimes too short, and one address can be cut into several words. So each
    // cover grows over everything that touches it, up to the first real space.
    boxes.into_iter().map(|area| padded(grown(image, area))).collect()
}

/// `area` made wider, left and right, until a gap wide enough to be a space.
fn grown(image: &RgbaImage, [l, t, r, b]: [f32; 4]) -> [f32; 4] {
    let space = ((b - t) * 0.28).ceil().max(3.) as i32;
    let far = ((b - t) * 40.) as i32;
    let (top, bottom) = (t.max(0.) as u32, ((b + (b - t) * 0.3) as u32 + 2).min(image.height()));
    let light = |x: i32, y: u32| image.get_pixel(x as u32, y).0[..3].iter().map(|&v| i32::from(v)).sum::<i32>();
    let ink = |x: i32| x > 0 && x < image.width() as i32 && (top..bottom).any(|y| (light(x, y) - light(x - 1, y)).abs() > 72);
    let reach = |from: i32, way: i32| {
        let mut last = from;
        let mut x = from + way;
        while (x - last).abs() <= space && (x - from).abs() < far {
            if ink(x) {
                last = x;
            }
            x += way;
        }
        last
    };
    [reach(l as i32, -1) as f32 - 1., t, reach(r as i32, 1) as f32 + 1., b]
}

fn padded([l, t, r, b]: [f32; 4]) -> [f32; 4] {
    // A little more than the letters, so no edge of one shows.
    let pad = (b - t) * 0.2 + 1.;
    [l - pad, t - pad, r + pad, b + pad]
}

/// Reads one missed piece again, larger and alone. None when it still cannot be read as ordinary
/// words, so it has to be covered.
fn second_look(image: &RgbaImage, area: [f32; 4]) -> Option<Vec<Vec<Word>>> {
    let lines = read_alone(image, area)?;
    let read = lines.iter().flatten().map(|word| word.area[2] - word.area[0]).sum::<f32>();
    let digits = lines.iter().flatten().filter_map(|word| digits_of(&word.text)).sum::<usize>();
    let ordinary = digits < 8 && lines.iter().flatten().all(|word| is_ordinary(&word.text));
    (ordinary && read > (area[2] - area[0]) * 0.65).then_some(lines)
}

/// The words in one part of the picture, read larger and with space around them.
pub fn read_alone(image: &RgbaImage, [l, t, r, b]: [f32; 4]) -> Option<Vec<Vec<Word>>> {
    const TIMES: u32 = 3;
    let (x, y) = ((l - 6.).max(0.) as u32, (t - 4.).max(0.) as u32);
    let (w, h) = ((r as u32 + 6).min(image.width()) - x, (b as u32 + 4).min(image.height()) - y);
    // Some empty space around it: letters touching the edge are not read.
    let paper = *image.get_pixel(x, y);
    let mut alone = RgbaImage::from_pixel(w + 40, h + 40, paper);
    image::imageops::replace(&mut alone, &*image::imageops::crop_imm(image, x, y, w, h), 20, 20);
    let large = image::imageops::resize(&alone, (w + 40) * TIMES, (h + 40) * TIMES, image::imageops::FilterType::CatmullRom);
    let mut lines = crate::ocr::words(&large).ok()?;
    let k = TIMES as f32;
    for word in lines.iter_mut().flatten() {
        let [wl, wt, wr, wb] = word.area.map(|v| v / k - 20.);
        word.area = [wl + x as f32, wt + y as f32, wr + x as f32, wb + y as f32];
    }
    Some(lines)
}

/// A word a person would write, not a piece of a key.
fn is_ordinary(word: &str) -> bool {
    let mixed = word.chars().any(|c| c.is_ascii_digit()) && word.chars().any(|c| c.is_ascii_alphabetic());
    // Capitals inside a word are how random letters look: aBcDe.
    let turns = word.as_bytes().windows(2).filter(|pair| pair[0].is_ascii_lowercase() && pair[1].is_ascii_uppercase()).count();
    word.len() < 18 && !(mixed && word.len() >= 5) && turns < 2
}

/// Long runs of letters that text recognition left out. Windows drops exactly the long random
/// strings that keys are made of, without a word, so what it could not read is covered too.
fn unread(image: &RgbaImage, lines: &[Vec<Word>]) -> Vec<[f32; 4]> {
    /// Between letters, and between words close together.
    const GAP: usize = 20;
    const LONG: usize = 90;
    let (w, h) = (image.width() as usize, image.height() as usize);
    let light: Vec<i32> = image.pixels().map(|p| (i32::from(p.0[0]) * 3 + i32::from(p.0[1]) * 6 + i32::from(p.0[2])) / 10).collect();
    // Letters change from dark to light all along a row; lines, bars and empty space do not.
    let runs = |y: usize| {
        let row = &light[y * w..(y + 1) * w];
        let mut runs: Vec<(usize, usize, usize)> = Vec::new();
        for x in (1..w).filter(|&x| (row[x] - row[x - 1]).abs() > 24) {
            match runs.last_mut() {
                Some((_, end, edges)) if x - *end <= GAP => (*end, *edges) = (x, *edges + 1),
                _ => runs.push((x, x, 1)),
            }
        }
        runs.retain(|&(from, to, edges)| to - from >= LONG && edges * 8 >= to - from);
        runs
    };
    // Rows on top of each other make a line of text.
    let mut open: Vec<([usize; 4], usize)> = Vec::new();
    let mut done = Vec::new();
    for y in 0..=h {
        for (from, to, _) in if y < h { runs(y) } else { Vec::new() } {
            match open.iter_mut().find(|(b, _)| from < b[2] && to > b[0]) {
                Some((b, seen)) => (*b, *seen) = ([b[0].min(from), b[1], b[2].max(to), y + 1], y),
                None => open.push(([from, y, to, y + 1], y)),
            }
        }
        open.retain(|&(b, seen)| {
            let keep = y < h && y - seen < 2;
            if !keep && (4..=40).contains(&(b[3] - b[1])) {
                done.push(b.map(|v| v as f32));
            }
            keep
        });
    }
    let mut boxes = Vec::new();
    for [l, t, r, b] in done {
        let tall = b - t;
        // What is left of the line once the words that were read are taken out.
        let mut read: Vec<(f32, f32)> = lines.iter().flatten()
            .filter(|word| word.area[1] < b && word.area[3] > t && word.area[0] < r && word.area[2] > l)
            .map(|word| (word.area[0], word.area[2]))
            .collect();
        read.push((r, r));
        read.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut from = l;
        for (start, end) in read {
            if start - from >= LONG as f32 * 0.8 && start - from >= tall * 5. {
                // Room for the letters that reach above and below the rest.
                let pad = tall * 0.35 + 1.;
                boxes.push([from, t - pad, start, b + pad]);
            }
            from = from.max(end);
        }
    }
    boxes
}

/// Boxes over the private parts of `lines`, `[left, top, right, bottom]` in image pixels.
pub fn private(lines: &[Vec<Word>]) -> Vec<[f32; 4]> {
    let mut boxes = Vec::new();
    for line in rows(lines) {
        let texts: Vec<&str> = line.iter().map(|word| word.text.as_str()).collect();
        let hide = marks(&texts);
        let mut run: Option<[f32; 4]> = None;
        for (word, hide) in line.iter().zip(hide) {
            if !hide {
                boxes.extend(run.take());
                continue;
            }
            let [l, t, r, b] = word.area;
            run = Some(run.map_or([l, t, r, b], |o| [o[0].min(l), o[1].min(t), o[2].max(r), o[3].max(b)]));
        }
        boxes.extend(run);
    }
    boxes
}

/// The lines again, with the ones that are pieces of one row put together, left to right.
fn rows(lines: &[Vec<Word>]) -> Vec<Vec<&Word>> {
    let mut rows: Vec<Vec<&Word>> = Vec::new();
    let mut lines: Vec<&Vec<Word>> = lines.iter().filter(|line| !line.is_empty()).collect();
    lines.sort_by(|a, b| a[0].area[0].total_cmp(&b[0].area[0]));
    for line in lines {
        let next = line[0].area;
        let row = rows.iter_mut().find(|row| {
            let last = row[row.len() - 1].area;
            let tall = (last[3] - last[1]).max(next[3] - next[1]);
            let shared = last[3].min(next[3]) - last[1].max(next[1]);
            // A dash is much flatter than the letters around it.
            shared > (last[3] - last[1]).min(next[3] - next[1]) * 0.6 && next[0] >= last[2] - 2. && next[0] - last[2] < tall * 3.
        });
        match row {
            Some(row) => row.extend(line),
            None => rows.push(line.iter().collect()),
        }
    }
    rows
}

fn marks(words: &[&str]) -> Vec<bool> {
    let mut hide: Vec<bool> = words.iter().map(|word| pieces(word).any(|p| is_key(p) || digits_of(p).is_some_and(|n| n >= 10))).collect();
    for i in 0..words.len() {
        let next = words.get(i + 1).copied().unwrap_or("");
        // Text recognition often puts a space inside an address.
        if let Some((name, host)) = words[i].split_once('@') {
            let mut whole = host.to_owned();
            let split = host.ends_with('.') || next.starts_with('.');
            if split {
                whole += next;
            }
            if is_host(&whole) {
                hide[i] = true;
                if split {
                    hide[i + 1] = true;
                }
                if name.is_empty() && i > 0 {
                    hide[i - 1] = true;
                }
            }
        }
        // `password: hunter2`, `API_KEY=abc`, with or without spaces.
        if let Some(value) = after_secret_name(words[i]) {
            let here = value.len() >= 3;
            if here {
                hide[i] |= is_value(value);
            }
            if words[i].contains('=') && (if here { hide[i] } else { is_value(next) }) {
                // As in a .env file: the rest of the line is the value, however it was split.
                hide[i + 1..].fill(true);
            } else if !here && is_value(next) {
                hide[i + 1] = true;
            }
        } else if names_secret(words[i]) && matches!(next, ":" | "=" | "-" | "—") && words.get(i + 2).is_some_and(|word| is_value(word)) {
            hide[i + 2] = true;
        }
    }
    // Numbers written in groups: +91 95533 21211, 4111 1111 1111 1111.
    let mut from = 0;
    while from < words.len() {
        let groups = words[from..].iter().map_while(|word| digits_of(word.trim_matches([',', ';', ':']))).collect::<Vec<_>>();
        if groups.len() > 1 && (10..=19).contains(&groups.iter().sum::<usize>()) {
            hide[from..from + groups.len()].fill(true);
        }
        from += groups.len().max(1);
    }
    hide
}

fn pieces(word: &str) -> impl Iterator<Item = &str> {
    word.split(|c: char| "=:/\\\"'`,;<>[]{}|?&".contains(c)).filter(|piece| !piece.is_empty())
}

/// How many digits, when the word is only a number as phones and cards write it. Not a date, a
/// decimal or an address like 10.0.0.1.
fn digits_of(word: &str) -> Option<usize> {
    let real = word.chars().any(|c| c.is_ascii_digit());
    // What a 0 and a 1 are often read as.
    let word: String = word.chars().map(|c| match c { 'O' | 'o' | 'Ø' | 'ø' | '€' => '0', 'l' | 'I' | '|' => '1', c => c }).collect();
    let digits = word.chars().filter(char::is_ascii_digit).count();
    let plain = word.chars().all(|c| c.is_ascii_digit() || "+-().".contains(c));
    let dots = word.matches('.').count();
    let groups: Vec<usize> = word.split(['-', '.']).map(str::len).collect();
    let date = matches!(groups[..], [4, 1..=2, 1..=2] | [1..=2, 1..=2, 4]);
    (real && plain && !date && (dots == 0 || dots == 2)).then_some(digits)
}

fn is_host(host: &str) -> bool {
    let host = host.trim_end_matches([',', ';', '.', ')', '>', '"', '\'']);
    host.rsplit_once('.').is_some_and(|(name, end)| {
        !name.is_empty() && !name.contains('/') && end.len() >= 2 && end.chars().all(|c| c.is_ascii_alphabetic())
    })
}

fn is_key(piece: &str) -> bool {
    const STARTS: [&str; 16] = [
        "sk-", "sk_", "pk_live", "rk_live", "ghp_", "gho_", "ghs_", "github_pat_", "glpat-", "AKIA", "ASIA", "AIza", "xox", "eyJ", "npm_", "hf_",
    ];
    if piece.len() >= 14 && STARTS.iter().any(|start| piece.starts_with(start)) {
        return true;
    }
    if piece.len() >= 32 && piece.chars().all(|c| c.is_ascii_hexdigit()) {
        return true;
    }
    if piece.len() < 20 || !piece.chars().all(|c| c.is_ascii_alphanumeric() || "_-+.".contains(c)) {
        return false;
    }
    // Random letters change kind all the time; names of files and functions do not.
    let kind = |c: char| if c.is_ascii_digit() { 0 } else if c.is_ascii_uppercase() { 1 } else if c.is_ascii_lowercase() { 2 } else { 3 };
    let kinds: Vec<u8> = piece.chars().map(kind).filter(|&k| k < 3).collect();
    let changes = kinds.windows(2).filter(|pair| pair[0] != pair[1]).count();
    kinds.contains(&0) && changes * 10 >= kinds.len() * 3
}

fn names_secret(word: &str) -> bool {
    let word = word.to_lowercase().replace(['-', ' '], "_");
    if word == "key" || word.ends_with("_key") {
        return true;
    }
    ["password", "passwd", "secret", "token", "api_key", "apikey", "access_key", "private_key"].iter().any(|name| word.contains(name))
}

fn after_secret_name(word: &str) -> Option<&str> {
    let (name, value) = word.split_once(['=', ':'])?;
    names_secret(name).then_some(value)
}

/// Not the word for a type or a setting, which code puts in the same place.
fn is_value(word: &str) -> bool {
    let word = word.trim_matches(|c: char| "\"'`,;".contains(c));
    let ordinary = ["string", "str", "null", "none", "true", "false", "undefined", "required", "optional", "number", "boolean", "text", "any"];
    word.len() >= 3 && !ordinary.contains(&word.to_lowercase().as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hidden(line: &str) -> String {
        let words: Vec<&str> = line.split(' ').collect();
        words.iter().zip(marks(&words)).filter(|(_, hide)| *hide).map(|(word, _)| *word).collect::<Vec<_>>().join(" ")
    }

    // Keys are put together here, so no scanner takes them for real ones.
    #[test]
    fn private_details_are_found() {
        assert_eq!(hidden("Write to asha@example.com today"), "asha@example.com");
        assert_eq!(hidden("Write to asha@example. com today"), "asha@example. com");
        assert_eq!(hidden("Write to asha @example.com today"), "asha @example.com");
        assert_eq!(hidden("Call +91 98765 43210 now"), "+91 98765 43210");
        assert_eq!(hidden("Call (555) 123-4567 now"), "(555) 123-4567");
        assert_eq!(hidden("Aadhaar: 2345 6789 Ø123 ok"), "2345 6789 Ø123");
        assert_eq!(hidden("Phone:9876543210"), "Phone:9876543210");
        assert_eq!(hidden("Card 4111 1111 1111 1111 ends"), "4111 1111 1111 1111");
        let key = format!("sk-{}", "proj-abcdefghijkl");
        assert_eq!(hidden(&format!("use {key} here")), key);
        let random = "aB3xK9mQ2rT7wZ5pL8nV";
        assert_eq!(hidden(&format!("use {random} here")), random);
        assert_eq!(hidden("password: hunter2 ok"), "hunter2");
        assert_eq!(hidden("password = hunter2 ok"), "hunter2");
        assert_eq!(hidden("API_KEY=abc123"), "API_KEY=abc123");
        assert_eq!(hidden("STRIPE KEY=ab1 2c d"), "KEY=ab1 2c d");
        assert!(["Show", "folder", "screenshots.", "iPhone", "2026"].into_iter().all(is_ordinary));
        assert!(!["4eC39HqLyj", "WDarjtTzdpC", "winter7", "abcdefghijklmnopqrs"].into_iter().any(is_ordinary));
    }

    #[test]
    fn ordinary_code_is_left_alone() {
        for line in [
            "npm install react@18.2.0", "import x from '@types/node'", "2026-12-28 10:45:33", "28-12-2026", "192.168.1.100",
            "let password: string = value", "pi is 3.14159265358979", "Screenshot_2026-12-28_104533.png", "fn background_copy_preserves_pixels_and_dirty_bounds",
            "@basithladdu likes this", "Total 1200 rows", "https://github.com/basithladdu/blink/blob/main/README.md",
        ] {
            assert_eq!(hidden(line), "", "{line}");
        }
    }

    /// Letters as short strokes, `count` of them from `x`.
    fn strokes(image: &mut RgbaImage, x: u32, y: u32, count: u32) {
        for i in 0..count {
            for dy in 0..10 {
                for dx in 0..2 {
                    image.put_pixel(x + i * 7 + dx, y + dy, image::Rgba([230, 230, 230, 255]));
                }
            }
        }
    }

    #[test]
    fn long_text_that_was_not_read_is_covered() {
        let mut image = RgbaImage::from_pixel(500, 120, image::Rgba([30, 30, 30, 255]));
        strokes(&mut image, 20, 20, 50); // "KEY=" was read, the rest was not
        strokes(&mut image, 20, 60, 50); // all read
        strokes(&mut image, 20, 90, 5); // short
        for x in 0..500 {
            image.put_pixel(x, 45, image::Rgba([200, 200, 200, 255])); // a line across
        }
        let word = |l, t, r, b| Word { text: "x".into(), area: [l, t, r, b] };
        let boxes = unread(&image, &[vec![word(18., 18., 60., 32.)], vec![word(18., 58., 200., 72.), word(204., 58., 380., 72.)]]);
        assert_eq!(boxes.len(), 1, "{boxes:?}");
        let [l, t, r, b] = padded(grown(&image, boxes[0]));
        assert!((10. ..20.).contains(&l) && t < 20. && r > 364. && b > 30. && b < 45., "{boxes:?}");
    }

    #[test]
    fn neighbours_share_a_box_and_it_covers_them() {
        let word = |text: &str, x: f32| Word { text: text.into(), area: [x, 10., x + 40., 20.] };
        let boxes = private(&[vec![word("Call", 0.), word("98765", 50.), word("43210", 100.), word("now", 150.)]]);
        assert_eq!(boxes.len(), 1);
        assert_eq!(boxes[0], [50., 10., 140., 20.]);
        // The same row, read as two lines.
        let boxes = private(&[vec![word("secret", 0.), word("=", 50.)], vec![word("9)VguVGr", 100.)]]);
        assert_eq!(boxes, [[100., 10., 140., 20.]]);
    }
}
