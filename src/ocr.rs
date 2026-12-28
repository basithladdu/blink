//! Text recognition with the operating system's own engine, so nothing heavy ships with
//! Blink: Windows.Media.Ocr on Windows, Vision on macOS, and the `tesseract` command on
//! Linux (installed separately; Linux has no system OCR).
//!
//! `recognize` blocks for a few hundred milliseconds; call it off the UI thread.

use image::RgbaImage;

/// One recognized word and its box in image pixels: left, top, right, bottom.
pub struct Word {
    pub text: String,
    pub area: [f32; 4],
}

/// Every word in `image` with its place, line by line.
pub fn words(image: &RgbaImage) -> Result<Vec<Vec<Word>>, String> {
    // Small letters are read far better at twice the size.
    let k = if u64::from(image.width()) * u64::from(image.height()) <= 4_000_000 { 2 } else { 1 };
    let large = image::imageops::resize(image, image.width() * k, image.height() * k, image::imageops::FilterType::CatmullRom);
    let mut lines = platform::words(&large)?;
    for word in lines.iter_mut().flatten() {
        word.area = word.area.map(|v| v / k as f32);
    }
    Ok(lines)
}

/// What the QR codes in `image` say, and where they are: left, top, right, bottom.
pub fn codes(image: &RgbaImage) -> Vec<(String, [f32; 4])> {
    let (w, h) = image.dimensions();
    if w < 21 || h < 21 {
        return Vec::new();
    }
    let mut found = Vec::new();
    // A code can be light on dark, as in dark themes.
    for flip in [false, true] {
        let mut seen = rqrr::PreparedImage::prepare_from_greyscale(w as usize, h as usize, |x, y| {
            let [r, g, b, a] = image.get_pixel(x as u32, y as u32).0.map(u32::from);
            let light = (r * 299 + g * 587 + b * 114) / 1000;
            let light = ((light * a + 255 * (255 - a)) / 255) as u8;
            if flip { 255 - light } else { light }
        });
        for grid in seen.detect_grids() {
            if let Ok((_, text)) = grid.decode()
                && !text.is_empty()
            {
                let xs = grid.bounds.map(|p| p.x as f32);
                let ys = grid.bounds.map(|p| p.y as f32);
                let least = |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min);
                let most = |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max);
                found.push((text, [least(xs), least(ys), most(xs), most(ys)]));
            }
        }
    }
    found
}

/// The text in `image`, one line per recognized line. Small captures are enlarged first: every
/// engine reads screen-sized text far better at twice the size.
pub fn recognize(image: &RgbaImage) -> Result<String, String> {
    let span = crate::debug::span("ocr.system");
    let (src_w, src_h) = image.dimensions();
    let enlarged;
    let did_enlarge = src_w < 1200 && src_h < 1200;
    let image = if did_enlarge {
        enlarged = image::imageops::resize(
            image,
            src_w * 2,
            src_h * 2,
            image::imageops::FilterType::CatmullRom,
        );
        &enlarged
    } else {
        image
    };
    let result = platform::recognize(image).map(|text| text.trim().to_owned());
    span.finish_with(|| format!("{src_w}x{src_h} enlarged={did_enlarge} ok={}", result.is_ok()));
    result
}

#[cfg(windows)]
mod platform {
    use image::RgbaImage;
    use windows::{
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::{OcrEngine, OcrResult},
        Storage::Streams::DataWriter,
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
    };

    pub fn recognize(image: &RgbaImage) -> Result<String, String> {
        let mut lines = Vec::new();
        for line in read(image)?.0.Lines().map_err(message)? {
            lines.push(line.Text().map_err(message)?.to_string());
        }
        Ok(lines.join("\n"))
    }

    pub fn words(image: &RgbaImage) -> Result<Vec<Vec<super::Word>>, String> {
        let (result, k) = read(image)?;
        let mut lines = Vec::new();
        for line in result.Lines().map_err(message)? {
            let mut words = Vec::new();
            for word in line.Words().map_err(message)? {
                let r = word.BoundingRect().map_err(message)?;
                let area = [r.X, r.Y, r.X + r.Width, r.Y + r.Height].map(|v| v / k);
                words.push(super::Word { text: word.Text().map_err(message)?.to_string(), area });
            }
            lines.push(words);
        }
        Ok(lines)
    }

    fn message(e: windows::core::Error) -> String {
        e.message().to_string()
    }

    /// What Windows read, and how much the picture was made smaller for it.
    fn read(image: &RgbaImage) -> Result<(OcrResult, f32), String> {
        let error = |e: windows::core::Error| e.message().to_string();
        // Runs on a worker thread, which needs the Windows Runtime before using it.
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| {
            "Windows has no text recognition for your languages. Add one under Settings > Time & language > Language.".to_owned()
        })?;
        let max = OcrEngine::MaxImageDimension().map_err(error)?;
        let fitted;
        let mut smaller = 1.;
        let image = if image.width() > max || image.height() > max {
            let k = max as f32 / image.width().max(image.height()) as f32;
            smaller = k;
            fitted = image::imageops::resize(
                image,
                (image.width() as f32 * k) as u32,
                (image.height() as f32 * k) as u32,
                image::imageops::FilterType::Triangle,
            );
            &fitted
        } else {
            image
        };
        let mut bgra = image.as_raw().clone();
        for pixel in bgra.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let writer = DataWriter::new().map_err(error)?;
        writer.WriteBytes(&bgra).map_err(error)?;
        let buffer = writer.DetachBuffer().map_err(error)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            image.width() as i32,
            image.height() as i32,
        )
        .map_err(error)?;
        let result = engine.RecognizeAsync(&bitmap).map_err(error)?.get().map_err(error)?;
        Ok((result, smaller))
    }
}

#[cfg(target_os = "macos")]
mod platform {
    pub fn words(_: &RgbaImage) -> Result<Vec<Vec<super::Word>>, String> {
        Err("Only on Windows for now.".to_owned())
    }

    use image::RgbaImage;
    use objc2::{AnyThread, rc::Retained};
    use objc2_foundation::{NSArray, NSData, NSDictionary};
    use objc2_vision::{
        VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
    };

    pub fn recognize(image: &RgbaImage) -> Result<String, String> {
        let mut png = Vec::new();
        crate::render::write_png(image, &mut png)
            .map_err(|e| e.to_string())?;
        let data = NSData::with_bytes(&png);
        let handler = VNImageRequestHandler::initWithData_options(
            VNImageRequestHandler::alloc(),
            &data,
            &NSDictionary::new(),
        );
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(true);
        let requests: Retained<NSArray<VNRequest>> =
            NSArray::from_retained_slice(&[Retained::into_super(Retained::into_super(request.clone()))]);
        handler
            .performRequests_error(&requests)
            .map_err(|e| e.localizedDescription().to_string())?;
        let mut lines = Vec::new();
        if let Some(results) = request.results() {
            for observation in results.iter() {
                if let Some(best) = observation.topCandidates(1).firstObject() {
                    lines.push(best.string().to_string());
                }
            }
        }
        Ok(lines.join("\n"))
    }
}

#[cfg(target_os = "linux")]
mod platform {
    pub fn words(_: &RgbaImage) -> Result<Vec<Vec<super::Word>>, String> {
        Err("Only on Windows for now.".to_owned())
    }

    use image::RgbaImage;
    use std::io::Write;
    use std::process::{Command, Stdio};

    pub fn recognize(image: &RgbaImage) -> Result<String, String> {
        let mut png = Vec::new();
        crate::render::write_png(image, &mut png)
            .map_err(|e| e.to_string())?;
        let mut child = Command::new("tesseract")
            .args(["-", "-", "--psm", "6"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Text recognition needs Tesseract: install the tesseract-ocr package.".to_owned())?;
        child
            .stdin
            .take()
            .ok_or("tesseract has no input")?
            .write_all(&png)
            .map_err(|e| e.to_string())?;
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err("tesseract could not read the image".into());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

#[cfg(test)]
mod tests {
    /// `BLINK_WORDS_IMAGE=path cargo test` prints what would be hidden; `BLINK_QR_IMAGE` what a code says.
    #[test]
    fn reads_samples() {
        if let Ok(path) = std::env::var("BLINK_WORDS_IMAGE") {
            let lines = super::words(&image::open(&path).unwrap().to_rgba8()).unwrap();
            for line in &lines {
                println!("LINE {}", line.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "));
            }
            let mut picture = image::open(&path).unwrap().to_rgba8();
            for area in crate::secrets::find(&picture, &lines) {
                println!("HIDE {area:?}");
                let [l, t, r, b] = area.map(|v| v.max(0.) as u32);
                for (_, _, pixel) in picture.enumerate_pixels_mut().filter(|(x, y, _)| (l..r).contains(x) && (t..b).contains(y)) {
                    pixel.0 = [pixel.0[0] / 4 + 190, 0, pixel.0[2] / 4, 255];
                }
            }
            if let Ok(out) = std::env::var("BLINK_WORDS_OUT") {
                picture.save(out).unwrap();
            }
        }
        if let Ok(path) = std::env::var("BLINK_QR_IMAGE") {
            println!("QR {:?}", super::codes(&image::open(path).unwrap().to_rgba8()));
        }
    }

    #[test]
    fn a_picture_without_a_code_has_none() {
        for (w, h) in [(1, 1), (20, 300), (640, 480)] {
            for shade in [0, 128, 255] {
                let image = image::RgbaImage::from_pixel(w, h, image::Rgba([shade, shade, shade, 255]));
                assert!(super::codes(&image).is_empty());
            }
        }
    }

    /// Recognizes text in an image on disk: `ENQUADRE_OCR_IMAGE=path cargo test ocr -- --nocapture`.
    /// Skipped without the variable, since it needs the platform engine.
    #[test]
    fn recognizes_a_sample() {
        let Ok(path) = std::env::var("ENQUADRE_OCR_IMAGE") else {
            return;
        };
        let image = image::open(path).unwrap().to_rgba8();
        let text = super::recognize(&image).unwrap();
        println!("OCR:\n{text}");
        assert!(!text.is_empty());
    }
}
