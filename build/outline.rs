use ab_glyph::{Font, FontRef, ScaleFont};
use std::{fmt::Write, path::Path, sync::Arc};

fn outline(text: &str, name: &str, size: usize, fonts: &usvg::Options<'_>) -> String {
    let input = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="256" height="128"><text x="0" y="0" font-size="{size}" font-family="{name}" font-weight="500">{text}</text></svg>"#
    );
    let xml = usvg::Tree::from_str(&input, fonts)
        .unwrap()
        .to_string(&Default::default());
    let doc = roxmltree::Document::parse(&xml).unwrap();
    assert!(!doc.descendants().any(|n| n.has_attribute("transform")));
    let paths = doc.descendants().filter(|n| n.has_tag_name("path"));
    paths
        .map(|n| n.attribute("d").unwrap())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn generate(out: &Path) {
    let dir = Path::new("assets/fonts");
    let mut db = usvg::fontdb::Database::new();
    for name in ["Inter-Medium.ttf", "ioskeley-mono-medium.ttf"] {
        let path = dir.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        db.load_font_data(std::fs::read(path).unwrap());
    }
    let fonts = usvg::Options {
        fontdb: Arc::new(db),
        ..Default::default()
    };
    let bytes = std::fs::read(dir.join("Inter-Medium.ttf")).unwrap();
    let face = FontRef::try_from_slice(&bytes).unwrap();
    let font = face.as_scaled(14. * face.height_unscaled() / face.units_per_em().unwrap());
    let mut rust = String::new();
    let advance = |label: &str| -> f32 {
        let mut previous = None;
        label
            .chars()
            .map(|ch| {
                let id = font.glyph_id(ch);
                let kern = previous.map_or(0., |p| font.kern(p, id));
                previous = Some(id);
                kern + font.h_advance(id)
            })
            .sum()
    };
    // Messages Blink shows on the screen itself, since many people switch Windows notifications off.
    let says = [
        "Copied. Press Ctrl + V to paste the words.",
        "No words or QR code found there. Try a bigger box.",
        "QR code copied. Press Ctrl + V to paste what it says.",
        "Could not pin the picture. Try again.",
        "Could not record the screen. Try again.",
        "This Windows has no video encoder. Record a GIF instead.",
        "Could not save the recording. Check that the disk has space.",
        "That is too small to record. Drag a bigger box.",
        "That is too big to record. Pick one screen.",
        "The camera did not start. Close other apps that use it and try again.",
        "Could not copy the words. Try again.",
        "Could not take the long page.",
        "Nothing scrolled there. Pick Long page, then click the part that scrolls.",
        "Nothing scrolled sideways there. Click the sheet itself.",
        "The page changed while scrolling, so the picture stops there.",
        "This page is very long, so the picture stops there.",
        "Could not copy the long page. It is in the gallery.",
        "That is too small to scroll. Click the page itself.",
        "Could not copy the path. Try again.",
        "Could not open the picture.",
        "Moved to the Recycle Bin.",
        "Could not delete it.",
        "Could not open the editor.",
        "Still writing the picture. Try again in a second.",
        "Click where it should go, then press Ctrl + V. It is copied.",
        "Windows has no text recognition for your languages. Add one under Settings > Time & language > Language.",
    ]
    .map(|label| {
        let safe = label.replace('&', "&amp;").replace('>', "&gt;");
        (label, outline(&safe, "Inter", 14, &fonts), advance(label))
    });
    writeln!(rust, "#[cfg(windows)]\nconst SAYS: [(&str, &str, f32); {}] = {says:?};", says.len()).unwrap();
    for (name, label) in [("COPY", "Copy"), ("SAVE", "Save"), ("EDIT", "Edit"), ("ADD", "Add"), ("SHOTS_HINT", "Drag the next one. Press Enter or click here to copy them all."), ("ACTIVATE_CAPTURE", "Click or drag to activate"),
        ("SEVERAL_HINT", "Drag a box for each picture. Press Enter when you are done."),
        ("LONG_HINT", "Click the page, or drag a box over what scrolls. Hold Shift to go sideways, for a wide sheet."),
        ("LONG_BUSY", "Scrolling and joining. Press Esc to stop."),
        ("T_AREA", "Area or window"), ("T_FREE", "Freehand"), ("T_SCREEN", "Full screen"), ("T_ALL", "All screens"),
        ("T_AGAIN", "Same area"), ("T_LONG", "Long page"), ("T_PAGE", "Whole web page"), ("T_WORDS", "Copy words"), ("WORDS_HINT", "Drag a box over words or a QR code. The text is copied. Ctrl + F finds a word on the screen."),
        ("WIDE_HINT", "Click the sheet, or drag a box over the part that scrolls sideways."), ("T_SEVERAL", "Several"), ("T_DELAY", "In 3 seconds"),
        ("PASTE", "Paste"), ("PASTE_PATH", "Paste path"), ("THUMB_TIP", "Click to paste, or drag it anywhere"),
        ("THUMB_TIP_ALL", "Drag them all anywhere, or click to paste"), ("GALLERY", "Gallery"), ("PIN", "Pin"),
        ("T_RECORD", "Record"), ("RECORD_HINT", "Click a window, or drag a box over what you want to record."),
        ("REC_VIDEO", "Record video"), ("REC_GIF", "Record GIF"), ("REC_SLIDES", "Every slide"), ("REC_CLICKS", "Every click"), ("REC_CANCEL", "Cancel"), ("SOUND_ON", "Sound: on"), ("SOUND_OFF", "Sound: off"), ("MIC_ON", "Mic: on"), ("MIC_OFF", "Mic: off"), ("CAM_ON", "Camera: on"), ("CAM_OFF", "Camera: off"), ("CUT", "Cut"), ("CUT_KEEP", "Keep this part"), ("CUT_HINT", "Drag the yellow ends. The part in between is kept."), ("REC_STOP", "Stop"), ("REC_PAUSE", "Pause"), ("REC_RESUME", "Continue"),
        ("PLAY", "Play"), ("FOLDER", "Folder"), ("OPEN", "Open"), ("DELETE", "Delete"), ("MORE", "More")] {
        let width = advance(label);
        let path = outline(label, "Inter", 14, &fonts);
        if !["COPY", "SAVE", "EDIT"].contains(&name) {
            writeln!(rust, "#[cfg(windows)]").unwrap();
        }
        writeln!(rust, "const {name}: (&str, f32) = ({path:?}, {width:?});").unwrap();
    }
    for (name, size, chars) in [
        ("BADGE_GLYPHS", 12, "0123456789-,×#ABCDEF:."),
        ("COUNTDOWN_GLYPHS", 18, "0123456789-,×"),
    ] {
        let glyphs: Vec<_> = chars
            .chars()
            .map(|c| outline(&c.to_string(), "Ioskeley Mono", size, &fonts))
            .collect();
        let count = glyphs.len();
        writeln!(rust, "const {name}: [&str; {count}] = {glyphs:?};").unwrap();
    }
    std::fs::write(out.join("capture-type.rs"), rust).unwrap();
}
