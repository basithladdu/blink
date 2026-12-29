//! Turns screenshots into what other people ask for: a JPG under a size limit, one PDF on A4
//! pages, a Word file with numbered steps, an Excel sheet, two pictures side by side; and turns
//! the words read from one into a table, a total or a clean paragraph. No windows and no files
//! here, so all of it can be tested.

use crate::ocr::Word;
use image::{RgbImage, Rgba, RgbaImage, imageops};

const WHITE: Rgba<u8> = Rgba([255; 4]);
/// The space between joined pictures.
const GAP: u32 = 16;

fn on_white(image: &RgbaImage) -> RgbImage {
    let mut flat = RgbImage::new(image.width(), image.height());
    for (to, from) in flat.pixels_mut().zip(image.pixels()) {
        let a = u16::from(from.0[3]);
        to.0 = [0, 1, 2].map(|c| ((u16::from(from.0[c]) * a + 255 * (255 - a) + 127) / 255) as u8);
    }
    flat
}

fn jpeg(image: &RgbImage, quality: u8) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(image).ok()?;
    Some(out)
}

/// The pictures as JPGs that together stay under `limit` bytes, as sharp as that allows: first
/// the quality goes down, and only when words would suffer from more of that, the size.
fn fit(images: &[RgbImage], limit: usize) -> Option<Vec<(Vec<u8>, u32, u32)>> {
    const WORST: u8 = 45;
    const BEST: u8 = 95;
    let mut k = 1f32;
    loop {
        let small: Vec<RgbImage> = images
            .iter()
            .map(|image| {
                if k == 1. {
                    return image.clone();
                }
                let side = |v: u32| ((v as f32 * k) as u32).max(1);
                imageops::resize(image, side(image.width()), side(image.height()), imageops::FilterType::Triangle)
            })
            .collect();
        let all = |quality| small.iter().map(|image| jpeg(image, quality)).collect::<Option<Vec<_>>>();
        let size = |jpegs: &Vec<Vec<u8>>| jpegs.iter().map(Vec::len).sum::<usize>();
        let mut best = all(WORST)?;
        if size(&best) <= limit {
            let (mut low, mut high) = (WORST, BEST);
            while low < high {
                let middle = (low + high).div_ceil(2);
                let tried = all(middle)?;
                if size(&tried) <= limit {
                    (best, low) = (tried, middle);
                } else {
                    high = middle - 1;
                }
            }
            return Some(best.into_iter().zip(&small).map(|(jpeg, image)| (jpeg, image.width(), image.height())).collect());
        }
        if small.iter().all(|image| image.width().max(image.height()) < 24) {
            return None;
        }
        // A picture's bytes follow its area, so its side follows the square root.
        k *= ((limit as f32 / size(&best) as f32).sqrt() * 0.97).clamp(0.3, 0.95);
    }
}

/// One picture as a JPG of at most `limit` bytes, with the size it has now.
pub fn under(image: &RgbaImage, limit: usize) -> Option<(Vec<u8>, u32, u32)> {
    fit(&[on_white(image)], limit)?.pop()
}

/// Cuts a tall picture into pieces at most `most` high, through empty rows where it can, so no
/// line of words is cut in half.
pub fn cut(image: &RgbaImage, most: u32) -> Vec<RgbaImage> {
    let (w, h) = image.dimensions();
    let most = most.max(1);
    let busy = |y: u32| -> u64 {
        let at = (y * w * 4) as usize;
        let row = &image.as_raw()[at..at + w as usize * 4];
        row.chunks_exact(4).zip(row[4..].chunks_exact(4)).map(|(a, b)| (0..3).map(|c| u64::from(a[c].abs_diff(b[c]))).sum::<u64>()).sum()
    };
    let mut pieces = Vec::new();
    let mut from = 0;
    while h - from > most {
        let last = from + most;
        let to = ((last - most / 4).max(from + 1)..=last).rev().min_by_key(|&y| busy(y)).unwrap_or(last);
        pieces.push(imageops::crop_imm(image, 0, from, w, to - from).to_image());
        from = to;
    }
    pieces.push(imageops::crop_imm(image, 0, from, w, h - from).to_image());
    pieces
}

/// The pictures in one, next to each other or one below another, on white.
pub fn join(images: &[RgbaImage], across: bool) -> RgbaImage {
    let (along, side): (fn(&RgbaImage) -> u32, fn(&RgbaImage) -> u32) =
        if across { (RgbaImage::width, RgbaImage::height) } else { (RgbaImage::height, RgbaImage::width) };
    let long = images.iter().map(|image| along(image) + GAP).sum::<u32>().saturating_sub(GAP).max(1);
    let wide = images.iter().map(side).max().unwrap_or(1);
    let (w, h) = if across { (long, wide) } else { (wide, long) };
    let mut all = RgbaImage::from_pixel(w, h, WHITE);
    let mut at = 0;
    for image in images {
        let (x, y) = if across { (at, 0) } else { (0, at) };
        imageops::overlay(&mut all, image, i64::from(x), i64::from(y));
        at += along(image) + GAP;
    }
    all
}

/// The compressed rows inside a PNG, which a PDF can hold as they are.
fn png_rows(image: &RgbImage) -> Option<Vec<u8>> {
    let mut png = Vec::new();
    image.write_with_encoder(image::codecs::png::PngEncoder::new(&mut png)).ok()?;
    let mut rows = Vec::new();
    let mut at = 8;
    while let Some(head) = png.get(at..at + 8) {
        let length = u32::from_be_bytes(head[..4].try_into().unwrap()) as usize;
        if &head[4..] == b"IDAT" {
            rows.extend_from_slice(png.get(at + 8..at + 8 + length)?);
        }
        at += length + 12;
    }
    Some(rows)
}

/// The pictures on A4 pages, a tall one on as many as it needs. `limit` is the most bytes the
/// whole file may have; without one, every picture keeps its full quality.
const PAGE: (f32, f32) = (595., 842.);
const EDGE: f32 = 28.;

pub fn pdf(images: &[RgbaImage], limit: Option<usize>) -> Option<Vec<u8>> {
    // A screen has 96 dots to the inch and a page 72 points.
    const NATURAL: f32 = 0.75;
    let mut pages = Vec::new();
    for image in images {
        let (w, h) = (image.width() as f32, image.height() as f32);
        // Only a really wide one turns the page; a little too wide is made smaller.
        let turned = w > h && w * NATURAL > (PAGE.0 - 2. * EDGE) * 1.35;
        let page = if turned { (PAGE.1, PAGE.0) } else { PAGE };
        let room = (page.0 - 2. * EDGE, page.1 - 2. * EDGE);
        let k = (room.0 / w).min(NATURAL);
        // A little too tall is made smaller; much too tall is cut.
        if h * k <= room.1 * 1.25 {
            pages.push((page, k.min(room.1 / h), on_white(image)));
        } else {
            pages.extend(cut(image, (room.1 / k) as u32).iter().map(|piece| (page, k, on_white(piece))));
        }
    }
    paged(&pages, limit, EDGE)
}

/// Whole A4 pages drawn at 300 dots to the inch, printed at their real size.
pub fn print_pages(images: &[RgbaImage]) -> Option<Vec<u8>> {
    paged(&images.iter().map(|image| (PAGE, 72. / 300., on_white(image))).collect::<Vec<_>>(), None, 0.)
}

fn paged(pages: &[((f32, f32), f32, RgbImage)], limit: Option<usize>, edge: f32) -> Option<Vec<u8>> {
    // What the file needs besides the pictures.
    let extra = 400 + pages.len() * 700;
    let pictures: Vec<(Vec<u8>, u32, u32, bool)> = match limit {
        Some(limit) => {
            let flat: Vec<RgbImage> = pages.iter().map(|page| page.2.clone()).collect();
            fit(&flat, limit.checked_sub(extra)?)?.into_iter().map(|(jpeg, w, h)| (jpeg, w, h, true)).collect()
        }
        None => pages.iter().map(|(_, _, image)| Some((png_rows(image)?, image.width(), image.height(), false))).collect::<Option<_>>()?,
    };
    let mut out = b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut starts = Vec::new();
    let mut add = |out: &mut Vec<u8>, head: String, stream: Option<&[u8]>| {
        starts.push(out.len());
        out.extend(format!("{} 0 obj\n{head}\n", starts.len()).bytes());
        if let Some(stream) = stream {
            out.extend(b"stream\n");
            out.extend(stream);
            out.extend(b"\nendstream\n");
        }
        out.extend(b"endobj\n");
    };
    add(&mut out, "<</Type/Catalog/Pages 2 0 R>>".into(), None);
    let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", 3 + i * 3)).collect();
    add(&mut out, format!("<</Type/Pages/Count {}/Kids[{}]>>", pages.len(), kids.trim_end()), None);
    for (i, ((page, k, full), (bytes, w, h, is_jpeg))) in pages.iter().zip(&pictures).enumerate() {
        let (pw, ph) = (full.width() as f32 * k, full.height() as f32 * k);
        let own = 3 + i * 3;
        add(
            &mut out,
            format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 {} {}]/Resources<</XObject<</P {} 0 R>>>>/Contents {} 0 R>>",
                page.0, page.1, own + 2, own + 1
            ),
            None,
        );
        let draw = format!("q {pw:.2} 0 0 {ph:.2} {:.2} {:.2} cm /P Do Q", (page.0 - pw) / 2., page.1 - edge - ph);
        add(&mut out, format!("<</Length {}>>", draw.len()), Some(draw.as_bytes()));
        let how = if *is_jpeg {
            "/Filter/DCTDecode".to_owned()
        } else {
            format!("/Filter/FlateDecode/DecodeParms<</Predictor 15/Colors 3/BitsPerComponent 8/Columns {w}>>")
        };
        add(
            &mut out,
            format!("<</Type/XObject/Subtype/Image/Width {w}/Height {h}/ColorSpace/DeviceRGB/BitsPerComponent 8{how}/Length {}>>", bytes.len()),
            Some(bytes),
        );
    }
    let table = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", starts.len() + 1).bytes());
    for start in &starts {
        out.extend(format!("{start:010} 00000 n \n").bytes());
    }
    out.extend(format!("trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF\n", starts.len() + 1).bytes());
    (limit.is_none_or(|limit| out.len() <= limit)).then_some(out)
}

pub fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |mut crc, &byte| {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = crc >> 1 ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
        }
        crc
    })
}

/// A zip file with its entries stored as they are: pictures do not get smaller anyway.
fn zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, bytes) in entries {
        let at = out.len() as u32;
        let mut about = Vec::new();
        about.extend([20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
        for number in [crc32(bytes), bytes.len() as u32, bytes.len() as u32] {
            about.extend(number.to_le_bytes());
        }
        about.extend((name.len() as u16).to_le_bytes());
        about.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&about);
        out.extend(name.bytes());
        out.extend(bytes);
        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(&about);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.bytes());
    }
    let (at, count) = (out.len() as u32, (entries.len() as u16).to_le_bytes());
    let size = (list.len() as u32).to_le_bytes();
    out.append(&mut list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count);
    out.extend(count);
    out.extend(size);
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

fn escaped(text: &str) -> String {
    text.chars()
        .filter(|&c| c >= ' ' || c == '\t')
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            c => c.to_string(),
        })
        .collect()
}

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006";
/// One screen dot in the units Office measures with.
const EMU: f32 = 9525.;

fn rels(list: &[(String, &str, String)]) -> Vec<u8> {
    let all: String = list.iter().map(|(id, kind, to)| format!(r#"<Relationship Id="{id}" Type="{OFFICE}/{kind}" Target="{to}"/>"#)).collect();
    format!(r#"{XML}<Relationships xmlns="{RELS}">{all}</Relationships>"#).into_bytes()
}

fn types(main: &str, kind: &str, others: &str) -> Vec<u8> {
    format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/{main}" ContentType="application/vnd.openxmlformats-officedocument.{kind}.main+xml"/>{others}</Types>"#
    )
    .into_bytes()
}

fn png(image: &RgbaImage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    crate::render::write_png(image, &mut out).ok()?;
    Some(out)
}

/// The picture itself, as Word and Excel both write it.
fn picture(id: usize, cx: u64, cy: u64) -> String {
    format!(
        r#"<pic:blipFill><a:blip r:embed="p{id}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>"#
    )
}

/// A Word file: a numbered line to write on, then the picture, for each one.
pub fn word(images: &[RgbaImage]) -> Option<Vec<u8>> {
    // Inside A4 with normal margins, leaving room for the line above.
    const ROOM: (f32, f32) = (5_731_510., 7_900_000.);
    let mut body = String::new();
    let mut parts = Vec::new();
    let mut links = vec![("n1".to_owned(), "numbering", "numbering.xml".to_owned())];
    for (i, image) in images.iter().enumerate() {
        body += r#"<w:p><w:pPr><w:keepNext/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr><w:spacing w:before="240" w:after="120"/></w:pPr><w:sdt><w:sdtPr><w:showingPlcHdr/><w:text/></w:sdtPr><w:sdtContent><w:r><w:rPr><w:color w:val="808080"/></w:rPr><w:t>Click here and write this step.</w:t></w:r></w:sdtContent></w:sdt></w:p>"#;
        let wide = (image.width() as f32 * EMU).min(ROOM.0);
        let pieces = cut(image, (ROOM.1 / (wide / image.width() as f32)) as u32);
        for piece in &pieces {
            let id = parts.len() + 1;
            let (cx, cy) = (wide as u64, (wide / piece.width() as f32 * piece.height() as f32) as u64);
            body += &format!(
                r#"<w:p><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{id}" name="Step {step}" descr="Screenshot for step {step}"/><a:graphic><a:graphicData uri="{DRAWING}/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="Step {step}"/><pic:cNvPicPr/></pic:nvPicPr>{}</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#,
                picture(id, cx, cy),
                step = i + 1
            );
            links.push((format!("p{id}"), "image", format!("media/{id}.png")));
            parts.push((format!("word/media/{id}.png"), png(piece)?));
        }
    }
    let words = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let document = format!(
        r#"{XML}<w:document xmlns:w="{words}" xmlns:r="{OFFICE}" xmlns:wp="{DRAWING}/wordprocessingDrawing" xmlns:a="{DRAWING}/main" xmlns:pic="{DRAWING}/picture"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let numbering = format!(
        r#"{XML}<w:numbering xmlns:w="{words}"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="425" w:hanging="425"/></w:pPr><w:rPr><w:b/></w:rPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let mut all = vec![
        (
            "[Content_Types].xml".to_owned(),
            types(
                "word/document.xml",
                "wordprocessingml.document",
                r#"<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#,
            ),
        ),
        ("_rels/.rels".to_owned(), rels(&[("d".to_owned(), "officeDocument", "word/document.xml".to_owned())])),
        ("word/document.xml".to_owned(), document.into_bytes()),
        ("word/numbering.xml".to_owned(), numbering.into_bytes()),
        ("word/_rels/document.xml.rels".to_owned(), rels(&links)),
    ];
    all.extend(parts);
    Some(zip(&all))
}

/// An Excel file: each picture at its real size below the one before, with its note above it.
pub fn excel(images: &[RgbaImage], notes: &[String]) -> Option<Vec<u8>> {
    /// A row's normal height in screen dots.
    const ROW: u32 = 20;
    let sheet_words = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let (mut rows, mut drawn, mut parts, mut links) = (String::new(), String::new(), Vec::new(), Vec::new());
    let mut row = 1;
    for (i, image) in images.iter().enumerate() {
        let id = i + 1;
        let note = notes.get(i).map(|note| format!("{id}. {note}")).unwrap_or_else(|| id.to_string());
        rows += &format!(r#"<row r="{row}"><c r="A{row}" t="inlineStr"><is><t>{}</t></is></c></row>"#, escaped(note.trim()));
        let (cx, cy) = (image.width() as u64 * EMU as u64, image.height() as u64 * EMU as u64);
        drawn += &format!(
            r#"<xdr:oneCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="{cx}" cy="{cy}"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="{}" name="Picture {id}"/><xdr:cNvPicPr><a:picLocks noChangeAspect="1"/></xdr:cNvPicPr></xdr:nvPicPr>{}</xdr:pic><xdr:clientData/></xdr:oneCellAnchor>"#,
            id + 1,
            picture(id, cx, cy).replace("pic:", "xdr:")
        );
        links.push((format!("p{id}"), "image", format!("../media/{id}.png")));
        parts.push((format!("xl/media/{id}.png"), png(image)?));
        row += image.height().div_ceil(ROW) + 3;
    }
    let mut all = vec![
        (
            "[Content_Types].xml".to_owned(),
            types(
                "xl/workbook.xml",
                "spreadsheetml.sheet",
                r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#,
            ),
        ),
        ("_rels/.rels".to_owned(), rels(&[("d".to_owned(), "officeDocument", "xl/workbook.xml".to_owned())])),
        (
            "xl/workbook.xml".to_owned(),
            format!(r#"{XML}<workbook xmlns="{sheet_words}" xmlns:r="{OFFICE}"><sheets><sheet name="Screenshots" sheetId="1" r:id="s1"/></sheets></workbook>"#).into_bytes(),
        ),
        ("xl/_rels/workbook.xml.rels".to_owned(), rels(&[("s1".to_owned(), "worksheet", "worksheets/sheet1.xml".to_owned())])),
        (
            "xl/worksheets/sheet1.xml".to_owned(),
            format!(r#"{XML}<worksheet xmlns="{sheet_words}" xmlns:r="{OFFICE}"><sheetPr><pageSetUpPr fitToPage="1"/></sheetPr><sheetData>{rows}</sheetData><pageSetup paperSize="9" fitToWidth="1" fitToHeight="0"/><drawing r:id="d1"/></worksheet>"#).into_bytes(),
        ),
        ("xl/worksheets/_rels/sheet1.xml.rels".to_owned(), rels(&[("d1".to_owned(), "drawing", "../drawings/drawing1.xml".to_owned())])),
        (
            "xl/drawings/drawing1.xml".to_owned(),
            format!(r#"{XML}<xdr:wsDr xmlns:xdr="{DRAWING}/spreadsheetDrawing" xmlns:a="{DRAWING}/main" xmlns:r="{OFFICE}">{drawn}</xdr:wsDr>"#).into_bytes(),
        ),
        ("xl/drawings/_rels/drawing1.xml.rels".to_owned(), rels(&links)),
    ];
    all.extend(parts);
    Some(zip(&all))
}

fn height(word: &Word) -> f32 {
    word.area[3] - word.area[1]
}

/// One reading made of two, as text recognition drops small numbers and mixes up 0 and O. What
/// only one of them saw is kept, and a number they do not agree on gets a "?" at its end.
pub fn agreed(first: Vec<Vec<Word>>, second: Vec<Vec<Word>>) -> Vec<Vec<Word>> {
    let (first, second) = (joined(first), joined(second));
    let mut seen = vec![false; second.len()];
    let mut all = Vec::new();
    for mut word in first {
        let over: Vec<usize> = (0..second.len()).filter(|&i| overlap(&word, &second[i])).collect();
        over.iter().for_each(|&i| seen[i] = true);
        let other = over.iter().map(|&i| second[i].text.as_str()).collect::<Vec<_>>().join(" ");
        match (number(&word.text), number(&other)) {
            (Seen::Number(a), Seen::Number(b)) if a == b => {}
            // A date or a time, which are not amounts, or read alike.
            _ if other == word.text || other.is_empty() => {}
            // Account and payment numbers have to be right to the last digit.
            (Seen::Words, Seen::Words) if !other.is_empty() && word.text.chars().filter(char::is_ascii_digit).count() > 7 => word.text.push('?'),
            (Seen::Unclear, Seen::Number(_)) => word.text = other,
            (Seen::Number(_), Seen::Unclear) => {}
            (Seen::Words, _) => {}
            _ => word.text.push('?'),
        }
        all.push(word);
    }
    all.extend(second.into_iter().zip(seen).filter(|(_, seen)| !seen).map(|(word, _)| word));
    all.into_iter().map(|word| vec![word]).collect()
}

fn overlap(a: &Word, b: &Word) -> bool {
    let shared = |low: usize, high: usize| a.area[high].min(b.area[high]) - a.area[low].max(b.area[low]);
    shared(0, 2) > (a.area[2] - a.area[0]).min(b.area[2] - b.area[0]) * 0.4 && shared(1, 3) > height(a).min(height(b)) * 0.4
}

/// The words one after another, with an amount that was read in two pieces whole again, and the
/// letter O in one a zero.
fn joined(lines: Vec<Vec<Word>>) -> Vec<Word> {
    let mut all: Vec<Word> = Vec::new();
    for mut line in lines {
        line.sort_by(|a, b| a.area[0].total_cmp(&b.area[0]));
        let start = all.len();
        for word in line {
            let piece = |before: &Word| {
                let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
                let point = |c: Option<char>| c.is_some_and(|c| c == ',' || c == '.');
                let (end, begin) = (before.text.chars().last(), word.text.chars().next());
                word.area[0] - before.area[2] < height(&word).max(height(before)) * 0.5
                    && (digit(end) && point(begin) && word.text.len() > 1 || point(end) && digit(begin) && before.text.chars().filter(char::is_ascii_digit).count() > 0)
            };
            if all.len() > start && all.last().is_some_and(piece) {
                let before = all.last_mut().unwrap();
                before.text += &word.text;
                before.area = [before.area[0], before.area[1].min(word.area[1]), word.area[2], before.area[3].max(word.area[3])];
            } else {
                all.push(word);
            }
        }
    }
    for word in &mut all {
        // Text recognition does not know the rupee sign and makes a letter of it.
        let mut letters = word.text.chars();
        if letters.next().is_some_and(char::is_alphabetic)
            && letters.as_str().starts_with(|c: char| c.is_ascii_digit())
            && letters.as_str().contains([',', '.'])
            && letters.as_str().chars().all(|c| c.is_ascii_digit() || ",.oO".contains(c))
        {
            word.text = format!("₹{}", letters.as_str());
        }
        let digits = word.text.chars().filter(char::is_ascii_digit).count();
        if digits > 1 && word.text.contains([',', '.']) && word.text.chars().all(|c| c.is_ascii_digit() || ",.oO₹$€£()-".contains(c)) {
            word.text = word.text.replace(['o', 'O'], "0");
        }
        if number(&word.text) == Seen::Unclear && !word.text.ends_with('?') {
            word.text.push('?');
        }
    }
    all
}

/// The words in rows, top to bottom and left to right, whatever lines they were read in.
fn rows(lines: &[Vec<Word>]) -> Vec<Vec<&Word>> {
    let middle = |word: &Word| (word.area[1] + word.area[3]) / 2.;
    let mut words: Vec<&Word> = lines.iter().flatten().collect();
    words.sort_by(|a, b| middle(a).total_cmp(&middle(b)));
    let mut rows: Vec<Vec<&Word>> = Vec::new();
    for word in words {
        match rows.last_mut() {
            Some(row) if middle(word) - row.iter().map(|w| middle(w)).sum::<f32>() / (row.len() as f32) < height(row[0]).max(height(word)) * 0.6 => row.push(word),
            _ => rows.push(vec![word]),
        }
    }
    rows.iter_mut().for_each(|row| row.sort_by(|a, b| a.area[0].total_cmp(&b.area[0])));
    rows
}

/// The words as a table. Empty when they do not stand in columns.
pub fn table(lines: &[Vec<Word>]) -> Vec<Vec<String>> {
    grid(lines).0
}

/// Where the empty cells of the table are, to look there again.
pub fn gaps(lines: &[Vec<Word>]) -> Vec<[f32; 4]> {
    let (table, columns) = grid(lines);
    let mut found = Vec::new();
    for (row, words) in table.iter().zip(rows(lines)) {
        // A heading over the whole table has nothing missing.
        if row.iter().filter(|cell| !cell.is_empty()).count() < 2 {
            continue;
        }
        let top = words.iter().map(|word| word.area[1]).fold(f32::MAX, f32::min);
        let bottom = words.iter().map(|word| word.area[3]).fold(f32::MIN, f32::max);
        found.extend(row.iter().zip(&columns).filter(|(cell, _)| cell.is_empty()).map(|(_, column)| [column.0, top, column.1, bottom]));
    }
    found
}

type Grid = (Vec<Vec<String>>, Vec<(f32, f32)>);

fn grid(lines: &[Vec<Word>]) -> Grid {
    // One cell: its words and where it begins and ends.
    type Cell = (String, f32, f32);
    let cells: Vec<Vec<Cell>> = rows(lines)
        .iter()
        .map(|row| {
            let mut cells: Vec<Cell> = Vec::new();
            for word in row {
                match cells.last_mut() {
                    // A space between words is about a third of the letters' height.
                    Some(cell) if word.area[0] - cell.2 < height(word) * 0.95 => {
                        cell.0 += " ";
                        cell.0 += &word.text;
                        cell.2 = cell.2.max(word.area[2]);
                    }
                    _ => cells.push((word.text.clone(), word.area[0], word.area[2])),
                }
            }
            cells
        })
        .collect();
    let most = cells.iter().map(Vec::len).max().unwrap_or(0);
    if most < 2 {
        return Default::default();
    }
    // The fuller rows say where the columns are; a heading across several would hide them.
    let mut spans: Vec<(f32, f32)> = cells.iter().filter(|row| row.len() * 2 > most).flatten().map(|cell| (cell.1, cell.2)).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut columns: Vec<(f32, f32)> = Vec::new();
    for span in spans {
        match columns.last_mut() {
            Some(column) if span.0 < column.1 => column.1 = column.1.max(span.1),
            _ => columns.push(span),
        }
    }
    let table = cells
        .iter()
        .map(|row| {
            let mut out = vec![String::new(); columns.len()];
            for (text, from, to) in row {
                let shared = |c: &(f32, f32)| to.min(c.1) - from.max(c.0);
                let at = (0..columns.len()).max_by(|&a, &b| shared(&columns[a]).total_cmp(&shared(&columns[b]))).unwrap_or(0);
                if !out[at].is_empty() {
                    out[at] += " ";
                }
                out[at] += text;
            }
            out
        })
        .collect();
    (table, columns)
}

pub fn tabbed(table: &[Vec<String>]) -> String {
    table.iter().map(|row| row.join("\t")).collect::<Vec<_>>().join("\r\n")
}

/// The table as developers write it in a README or an issue.
pub fn markdown(table: &[Vec<String>]) -> String {
    let wide = table.iter().map(Vec::len).max().unwrap_or(0);
    let line = |row: &[String]| format!("|{}", (0..wide).map(|i| format!(" {} |", row.get(i).map_or(String::new(), |cell| cell.replace('|', "\\|")))).collect::<String>());
    let mut lines: Vec<String> = table.iter().map(|row| line(row)).collect();
    lines.insert(1.min(lines.len()), format!("|{}", " --- |".repeat(wide)));
    lines.join("\r\n")
}

/// The table as a CSV file. The mark at the start tells Excel that it is UTF-8, and a quote mark
/// keeps words that look like a formula from running as one.
pub fn csv(table: &[Vec<String>]) -> String {
    let cell = |cell: &String| {
        let formula = cell.starts_with(['=', '+', '-', '@']) && number(cell) == Seen::Words;
        let cell = format!("{}{cell}", if formula { "'" } else { "" });
        if cell.contains([',', '"', '\n', '\r']) { format!("\"{}\"", cell.replace('"', "\"\"")) } else { cell }
    };
    let rows = table.iter().map(|row| row.iter().map(cell).collect::<Vec<_>>().join(",") + "\r\n");
    std::iter::once("\u{feff}".to_owned()).chain(rows).collect()
}

/// The table for Excel, where long numbers and ones that begin with 0 must stay as written, and
/// nothing read from a picture may run as a formula.
pub fn html(table: &[Vec<String>]) -> String {
    let mut out = String::from("<table>");
    for row in table {
        out += "<tr>";
        for cell in row {
            let digits = cell.chars().filter(char::is_ascii_digit).count();
            let whole = cell.chars().all(|c| c.is_ascii_digit());
            let keep = digits > 11 || whole && digits > 1 && cell.starts_with('0') || number(cell) == Seen::Words;
            out += if keep { r#"<td style="mso-number-format:'\@'">"# } else { "<td>" };
            out += &escaped(cell);
            out += "</td>";
        }
        out += "</tr>";
    }
    out + "</table>"
}

/// What one word is, for adding up.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Seen {
    /// In ten-thousandths, so no cent is lost.
    Number(i64),
    /// Nearly a number, but a letter stands in it.
    Unclear,
    Words,
}

pub fn number(word: &str) -> Seen {
    let mut text = word.trim_matches(|c: char| "₹$€£|:;*'\"".contains(c) || c.is_whitespace());
    for sign in ["Rs.", "Rs", "INR", "USD"] {
        text = text.strip_prefix(sign).unwrap_or(text);
    }
    let text = text.strip_suffix("/-").unwrap_or(text);
    let (minus, text) = match text.strip_prefix(['-', '−', '–']) {
        Some(rest) => (true, rest),
        None => match text.strip_prefix('(').and_then(|text| text.strip_suffix(')')) {
            Some(inner) => (true, inner),
            None => (false, text),
        },
    };
    let text = text.trim_start_matches(['₹', '$', '€', '£']).trim_end_matches(['.', ',']);
    let digits = text.chars().filter(char::is_ascii_digit).count();
    if word.trim() == "?" {
        return Seen::Unclear;
    }
    if digits == 0 {
        return Seen::Words;
    }
    if !text.chars().all(|c| c.is_ascii_digit() || c == ',' || c == '.') {
        let mistaken = text.chars().all(|c| c.is_ascii_digit() || ",.OolISB?".contains(c));
        // Q,500 was ₹2,500.
        let sign = text.contains(',') && text.chars().filter(|c| !c.is_ascii_digit() && !",.".contains(*c)).count() < 3 && text.starts_with(char::is_alphabetic);
        return if text.ends_with('?') || (mistaken || sign) && digits >= 2 { Seen::Unclear } else { Seen::Words };
    }
    // A long run of digits is a phone, an account or a payment number, not an amount.
    if text.split([',', '.']).any(|run| run.len() > 8) {
        return Seen::Words;
    }
    let point = match text.rfind([',', '.']) {
        None => None,
        Some(at) => {
            let (after, comma) = (text.len() - at - 1, text.as_bytes()[at] == b',');
            let only = text.matches(if comma { ',' } else { '.' }).count() == 1;
            // 1.234,56 as in much of Europe; 1,234 is a thousand.
            (only && (!comma || after < 3)).then_some(at)
        }
    };
    let (whole, part) = point.map_or((text, ""), |at| (&text[..at], &text[at + 1..]));
    if part.len() > 4 {
        return Seen::Words;
    }
    let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
    let all = format!("{whole}{part:0<4}");
    all.parse::<i64>().map_or(Seen::Words, |value| Seen::Number(if minus { -value } else { value }))
}

/// Every amount added up.
#[derive(Debug, PartialEq, Default)]
pub struct Total {
    pub sum: i64,
    pub numbers: Vec<i64>,
    /// Words that look like numbers but were not read clearly.
    pub unclear: usize,
    /// In a table only its last column of numbers is added; this is the heading over it.
    pub column: Option<String>,
    /// The last number is the total of the others, so it was left out of the sum.
    pub shown: bool,
}

pub fn total(lines: &[Vec<Word>]) -> Total {
    let mut found = Total::default();
    let table = table(lines);
    let numbers_in = |column: usize| {
        table.iter().filter(|row| row[column].split_whitespace().any(|word| matches!(number(word), Seen::Number(_)))).count()
    };
    let column = (0..table.first().map_or(0, Vec::len)).rev().find(|&column| numbers_in(column) > 1);
    let words: Vec<String> = match column {
        Some(column) => {
            let cells = || table.iter().map(|row| row[column].as_str()).filter(|cell| !cell.is_empty());
            let is_number = |cell: &&str| cell.split_whitespace().any(|word| number(word) != Seen::Words);
            found.column = Some(cells().take_while(|cell| !is_number(cell)).last().unwrap_or("").to_owned());
            cells().flat_map(str::split_whitespace).map(str::to_owned).collect()
        }
        None => rows(lines).iter().flatten().map(|word| word.text.clone()).collect(),
    };
    for word in &words {
        match number(word) {
            Seen::Number(value) => found.numbers.push(value),
            Seen::Unclear => found.unclear += 1,
            Seen::Words => {}
        }
    }
    if let [before @ .., last] = &found.numbers[..]
        && before.len() > 1
        && before.iter().sum::<i64>() == *last
    {
        found.shown = true;
        found.numbers.pop();
    }
    found.sum = found.numbers.iter().sum();
    found
}

/// 1234567.5 written as 1234567.50, without separators, so any sheet or form takes it.
pub fn plain(value: i64) -> String {
    let (whole, part) = (value.unsigned_abs() / 10_000, value.unsigned_abs() % 10_000);
    let sign = if value < 0 { "-" } else { "" };
    match part {
        0 => format!("{sign}{whole}"),
        part if part % 100 == 0 => format!("{sign}{whole}.{:02}", part / 100),
        part => format!("{sign}{whole}.{}", format!("{part:04}").trim_end_matches('0')),
    }
}

/// The words with the line breaks of the screen taken out. A gap, a bullet or a number at the
/// start of a line still begins a new one.
pub fn paragraphs(lines: &[Vec<Word>]) -> String {
    let mut out = String::new();
    let mut before: Option<(f32, f32)> = None;
    for line in rows(lines) {
        let text = line.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" ");
        let top = line.iter().map(|word| word.area[1]).fold(f32::MAX, f32::min);
        let bottom = line.iter().map(|word| word.area[3]).fold(f32::MIN, f32::max);
        let first = line[0].text.as_str();
        let item = ["•", "-", "–", "*", "·", "▪", "o"].contains(&first)
            || first.trim_end_matches(['.', ')']).chars().all(|c| c.is_ascii_digit()) && first.ends_with(['.', ')']) && first.len() < 5;
        match before {
            None => {}
            Some((last, tall)) if top - last > tall.max(bottom - top) * 1.1 => out += "\r\n\r\n",
            Some(_) if item => out += "\r\n",
            Some(_) => {
                // A word cut in two at the edge is one word again.
                let cut = out.ends_with('-') && out.chars().rev().nth(1).is_some_and(char::is_alphabetic) && text.starts_with(char::is_lowercase);
                if cut {
                    out.pop();
                } else {
                    out.push(' ');
                }
            }
        }
        out += &text;
        before = Some((bottom, bottom - top));
    }
    out
}

fn bare(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Where `name` stands: one word or several in a row, whatever the capitals and commas.
pub fn places(lines: &[Vec<Word>], name: &str) -> Vec<[f32; 4]> {
    runs(lines, name, |word, wanted, _| word.contains(wanted))
}

/// The same for looking something up: several words must follow each other as they are written, as
/// with Ctrl + F, so "month 3" is not found in "Month 23".
pub fn finds(lines: &[Vec<Word>], name: &str) -> Vec<[f32; 4]> {
    runs(lines, name, |word, wanted, (first, last)| match (first, last) {
        (true, true) => word.contains(wanted),
        (true, false) => word.ends_with(wanted),
        (false, true) => word.starts_with(wanted),
        (false, false) => word == wanted,
    })
}

#[test]
fn looking_up_two_words_is_not_looser_than_ctrl_f() {
    let line = |text: &str| text.split(' ').enumerate().map(|(i, word)| Word { text: word.into(), area: [i as f32 * 50., 0., i as f32 * 50. + 40., 10.] }).collect::<Vec<_>>();
    let count = |text: &str, name: &str| finds(&[line(text)], name).len();
    assert_eq!(count("Month 23", "month 3"), 0);
    assert_eq!(count("Month 31", "month 3"), 1);
    assert_eq!(count("Invoice INV-2031", "2031"), 1);
    assert_eq!(count("a last month 3 b", "Month 3"), 1);
}

/// Where the words of `name` follow each other; `fits` is told whether a word is the first and the last.
fn runs(lines: &[Vec<Word>], name: &str, fits: impl Fn(&str, &str, (bool, bool)) -> bool) -> Vec<[f32; 4]> {
    let wanted: Vec<String> = name.split_whitespace().map(bare).filter(|word| !word.is_empty()).collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for line in rows(lines) {
        for run in line.windows(wanted.len()) {
            if run.iter().zip(&wanted).enumerate().all(|(i, (word, one))| fits(&bare(&word.text), one, (i == 0, i + 1 == wanted.len()))) {
                found.push(run.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |all, word| {
                    let a = word.area;
                    [all[0].min(a[0]), all[1].min(a[1]), all[2].max(a[2]), all[3].max(a[3])]
                }));
            }
        }
    }
    found
}

/// Paints solid black over `places`, a little wider than the letters.
pub fn cover(image: &mut RgbaImage, places: &[[f32; 4]]) {
    for &[l, t, r, b] in places {
        let pad = (b - t) * 0.25 + 2.;
        let (l, t) = ((l - pad).max(0.) as u32, (t - pad).max(0.) as u32);
        let (r, b) = (((r + pad).max(0.) as u32).min(image.width()), ((b + pad).max(0.) as u32).min(image.height()));
        for y in t..b {
            for x in l..r {
                image.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
    }
}

/// The 12 digit numbers UPI gives every payment, each once.
pub fn payments(lines: &[Vec<Word>]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in lines.iter().flatten() {
        let text = word.text.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '?');
        if text.len() == 12 && text.bytes().all(|b| b.is_ascii_digit()) && !found.iter().any(|seen| seen == text) {
            found.push(text.to_owned());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture with something on it: lines of blocks, like words.
    fn page(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            let ink = y % 24 < 12 && (x / 5 + y / 24 * 7) % 9 < 6 && (x * 7 + y * 13) % 5 < 3;
            Rgba(if ink { [20, (x % 200) as u8, 60, 255] } else { [255; 4] })
        })
    }

    /// Words at (x, y), 10 high and 6 wide for each letter.
    fn words(all: &[(&str, f32, f32)]) -> Vec<Vec<Word>> {
        all.iter().map(|&(text, x, y)| vec![Word { text: text.into(), area: [x, y, x + text.chars().count() as f32 * 6., y + 10.] }]).collect()
    }

    #[test]
    fn a_picture_fits_every_limit_and_opens_again() {
        let image = page(1366, 768);
        for limit in [20_000, 50_000, 200_000, 2_000_000] {
            let (jpeg, w, h) = under(&image, limit).unwrap();
            assert!(jpeg.len() <= limit, "{} is over {limit}", jpeg.len());
            let back = image::load_from_memory(&jpeg).unwrap();
            assert_eq!((back.width(), back.height()), (w, h));
        }
        assert_eq!(under(&image, 2_000_000).map(|small| small.1), Some(1366));
        assert_eq!(under(&image, 10), None);
    }

    #[test]
    fn cuts_between_lines_and_loses_nothing() {
        let image = page(300, 2000);
        let pieces = cut(&image, 700);
        assert!(pieces.len() == 3 || pieces.len() == 4);
        assert!(pieces.iter().all(|piece| piece.height() <= 700));
        let raw: Vec<u8> = pieces.iter().flat_map(|piece| piece.as_raw().clone()).collect();
        assert_eq!(&raw, image.as_raw());
        // Every cut is in the empty half between two lines.
        let mut at = 0;
        for piece in &pieces[..pieces.len() - 1] {
            at += piece.height();
            assert!(at % 24 >= 12, "cut at {at}");
        }
        assert_eq!(cut(&image, 5000).len(), 1);
    }

    #[test]
    fn a_pdf_has_a_page_for_each_and_more_for_a_tall_one() {
        let pages = |pdf: &[u8]| String::from_utf8_lossy(pdf).matches("/Type/Page/").count();
        assert_eq!(pages(&pdf(&[page(800, 600), page(400, 300)], None).unwrap()), 2);
        assert!(pages(&pdf(&[page(700, 4000)], None).unwrap()) > 3);
        let small = pdf(&[page(1366, 768), page(1366, 768), page(700, 3000)], Some(500_000)).unwrap();
        assert!(small.len() <= 500_000 && small.ends_with(b"%%EOF\n"));
        assert_eq!(pdf(&[page(800, 600)], Some(100)), None);
    }

    #[test]
    fn zips_have_the_right_checksum() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert!(word(&[page(100, 80)]).unwrap().starts_with(b"PK\x03\x04"));
        assert!(excel(&[page(100, 80)], &["a & b".into()]).unwrap().windows(9).any(|w| w == b"a &amp; b"));
    }

    #[test]
    fn joins_across_and_down() {
        let (a, b) = (page(30, 10), page(20, 40));
        assert_eq!(join(&[a.clone(), b.clone()], true).dimensions(), (50 + GAP, 40));
        assert_eq!(join(&[a, b], false).dimensions(), (30, 50 + GAP));
    }

    #[test]
    fn reads_amounts_as_people_write_them() {
        let amount = |text| match number(text) {
            Seen::Number(value) => plain(value),
            other => format!("{other:?}"),
        };
        for (text, is) in [
            ("1,23,456.50", "123456.50"), ("₹500", "500"), ("(1,200)", "-1200"), ("-45.5", "-45.50"), ("1.234,56", "1234.56"),
            ("500/-", "500"), ("Rs.99", "99"), ("0.0625", "0.0625"), ("12,50", "12.50"), ("1,234", "1234"), ("$1,234.00", "1234"),
            ("1S0.50", "Unclear"), ("1,240?", "Unclear"), ("Q,500", "Unclear"), ("RI,018.80", "Unclear"), ("28-12-2026", "Words"), ("412345678901", "Words"), ("12:30", "Words"), ("Total", "Words"), ("5%", "Words"),
        ] {
            assert_eq!(amount(text), is, "{text}");
        }
    }

    #[test]
    fn adds_up_and_does_not_count_the_total_twice() {
        let all = total(&words(&[("Tea", 0., 0.), ("120.10", 100., 0.), ("Milk", 0., 20.), ("60.20", 100., 20.), ("Total", 0., 40.), ("180.30", 100., 40.)]));
        assert_eq!((plain(all.sum), all.numbers.len(), all.shown, all.unclear), ("180.30".into(), 2, true, 0));
        let all = total(&words(&[("5", 0., 0.), ("7", 0., 20.), ("9", 0., 40.)]));
        assert_eq!((plain(all.sum), all.shown), ("21".into(), false));
    }

    #[test]
    fn adds_only_the_last_column_of_a_table() {
        let all = total(&words(&[
            ("Bill", 0., 0.), ("Qty", 80., 0.), ("Amount", 160., 0.), ("101", 0., 20.), ("2", 90., 20.), ("50.00", 166., 20.),
            ("102", 0., 40.), ("4", 90., 40.), ("20.50", 166., 40.),
        ]));
        assert_eq!((plain(all.sum), all.column.as_deref()), ("70.50".into(), Some("Amount")));
    }

    #[test]
    fn two_readings_repair_or_doubt_each_other() {
        let first = vec![vec![
            Word { text: "1".into(), area: [0., 0., 6., 10.] }, Word { text: ",240.oo".into(), area: [8., 0., 48., 10.] },
            Word { text: "350.50".into(), area: [100., 0., 140., 10.] }, Word { text: "Tea".into(), area: [200., 0., 230., 10.] },
        ]];
        let second = words(&[("1,240.00", 0., 0.), ("850.50", 101., 0.), ("Tea", 200., 0.), ("200", 300., 0.)]);
        let read: Vec<String> = agreed(first, second).into_iter().flatten().map(|word| word.text).collect();
        assert_eq!(read, ["1,240.00", "350.50?", "Tea", "200"]);
        let one = |a: &str, b: &str| agreed(words(&[(a, 0., 0.)]), words(&[(b, 0., 0.)])).remove(0).remove(0).text;
        assert_eq!(one("X18,ooo.oo", "X18,000.00"), "₹18,000.00");
        assert_eq!(one("412345678901", "412345678907"), "412345678901?");
        assert!(payments(&words(&[("412345678901?", 0., 0.)])).is_empty());
    }

    #[test]
    fn puts_words_in_the_right_columns() {
        let read = table(&words(&[
            ("Purchase", 0., 0.), ("register", 51., 0.),
            ("Item", 0., 20.), ("Qty", 120., 21.), ("Amount", 200., 20.),
            ("Green", 0., 40.), ("tea", 33., 40.), ("2", 126., 40.), ("1,200.00", 188., 41.),
            ("Milk", 0., 60.), ("45.00", 206., 60.),
        ]));
        assert_eq!(read[0], ["Purchase register", "", ""]);
        assert_eq!(read[1], ["Item", "Qty", "Amount"]);
        assert_eq!(read[2], ["Green tea", "2", "1,200.00"]);
        assert_eq!(read[3], ["Milk", "", "45.00"]);
        assert_eq!(gaps(&words(&[("a", 0., 0.), ("b", 100., 0.), ("c", 0., 20.), ("d", 100., 20.), ("e", 200., 20.)])), [[200., 0., 206., 10.]]);
        assert!(table(&words(&[("only", 0., 0.), ("words", 0., 20.)])).is_empty());
        let sheet = html(&[vec!["001234".into(), "1200".into(), "=1+1".into(), "501234567890123".into()]]);
        assert_eq!(sheet.matches("mso-number-format").count(), 3);
    }

    #[test]
    fn joins_broken_lines_but_keeps_paragraphs_and_lists() {
        let text = paragraphs(&words(&[("The quick brown", 0., 0.), ("fox was run-", 0., 14.), ("ning.", 0., 28.), ("Next part", 0., 60.), ("1. one", 0., 74.)]));
        assert_eq!(text, "The quick brown fox was running.\r\n\r\nNext part 1. one");
        let list = vec![
            vec![Word { text: "1.".into(), area: [0., 0., 10., 10.] }, Word { text: "one".into(), area: [14., 0., 30., 10.] }],
            vec![Word { text: "2.".into(), area: [0., 14., 10., 24.] }, Word { text: "two".into(), area: [14., 14., 30., 24.] }],
        ];
        assert_eq!(paragraphs(&list), "1. one\r\n2. two");
    }

    #[test]
    fn writes_a_table_for_developers() {
        let table = vec![vec!["Name".into(), "Size".into()], vec!["a|b".into()]];
        let rows = [vec!["=A1+B1".to_owned(), "Rs 1,200".to_owned()], vec!["say \"hi\"".to_owned(), "-5".to_owned()]];
        assert_eq!(csv(&rows), "\u{feff}'=A1+B1,\"Rs 1,200\"\r\n\"say \"\"hi\"\"\",-5\r\n");
        assert_eq!(markdown(&table), "| Name | Size |\r\n| --- | --- |\r\n| a\\|b |  |");
        assert!(print_pages(&[page(2480, 3508)]).unwrap().starts_with(b"%PDF"));
    }

    #[test]
    fn finds_a_name_everywhere() {
        let lines = words(&[("Asha", 0., 0.), ("Rao,", 28., 0.), ("paid", 60., 0.), ("ASHA", 0., 20.), ("Kumar", 28., 20.), ("asha@mail.in", 0., 40.)]);
        assert_eq!(places(&lines, "asha rao").len(), 1);
        assert_eq!(places(&lines, "Asha").len(), 3);
        assert!(places(&lines, "  ").is_empty());
        let mut image = page(100, 60);
        cover(&mut image, &places(&lines, "Asha"));
        assert_eq!(image.get_pixel(10, 5).0, [0, 0, 0, 255]);
    }

    #[test]
    fn finds_the_payment_number_only() {
        let lines = words(&[("UTR:", 0., 0.), ("412345678901", 40., 0.), ("9876543210", 0., 20.), ("412345678901.", 0., 40.)]);
        assert_eq!(payments(&lines), ["412345678901"]);
    }
}
