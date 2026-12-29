//! A date that other people can check. blink.wedevit.in signs the fingerprint of a picture
//! together with the time on its own clock, and the answer is kept inside the PNG. The picture
//! itself is never sent. It proves that this exact file existed at that time and was not changed
//! since. It does not prove that what the picture shows is true.

use sha2::{Digest, Sha256};

const KEY: &[u8] = b"Blink-Seal\0";
pub const HOST: &str = "blink.wedevit.in";
const PATH: &str = "/api/seal";

pub fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |mut crc, &byte| {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = crc >> 1 ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
        }
        crc
    })
}

pub fn print(png: &[u8]) -> String {
    Sha256::digest(png).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `png` with the seal put in just before its end.
fn with_seal(png: &[u8], seal: &str) -> Option<Vec<u8>> {
    let end = png.len().checked_sub(12)?;
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || &png[end + 4..end + 8] != b"IEND" {
        return None;
    }
    let body = [b"tEXt", KEY, seal.as_bytes()].concat();
    let length = (body.len() - 4) as u32;
    Some([&png[..end], &length.to_be_bytes(), &body, &crc32(&body).to_be_bytes(), &png[end..]].concat())
}

/// "1 <time in UTC> <signature>"
fn good(seal: &str) -> bool {
    let parts: Vec<&str> = seal.split(' ').collect();
    matches!(parts[..], ["1", time, sign] if time.len() == 20 && time.ends_with('Z') && sign.len() == 128 && sign.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Asks for the signature. Slow: it waits for the internet.
#[cfg(windows)]
pub fn sealed(png: &[u8]) -> Result<Vec<u8>, String> {
    let (status, answer) = crate::update::https(HOST, PATH, Some(print(png).as_bytes()), 4096)
        .map_err(|_| format!("Could not reach {HOST}. Check your internet and try again."))?;
    let seal = answer.trim();
    match status {
        200 if good(seal) => with_seal(png, seal).ok_or_else(|| "Could not add the date.".into()),
        429 => Err("That was a lot at once. Try again in a minute.".into()),
        _ => Err(format!("{HOST} could not sign it. Try again later.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_the_seal_in_and_the_picture_still_opens() {
        let mut png = Vec::new();
        crate::render::write_png(&image::RgbaImage::from_pixel(9, 7, image::Rgba([1, 2, 3, 255])), &mut png).unwrap();
        let seal = format!("1 2026-12-28T09:00:00Z {}", "ab".repeat(64));
        assert!(good(&seal) && !good("1 now abc") && !good(""));
        let made = with_seal(&png, &seal).unwrap();
        assert_eq!(image::load_from_memory(&made).unwrap().into_rgba8().dimensions(), (9, 7));
        assert_eq!(made.len(), png.len() + 12 + KEY.len() + seal.len());
        assert!(with_seal(b"not a picture at all", &seal).is_none());
        // For the check page: BLINK_SEAL_TEST=1 asks the real address.
        #[cfg(windows)]
        if std::env::var_os("BLINK_SEAL_TEST").is_some() {
            assert!(sealed(&png).unwrap().len() > png.len());
        }
    }
}
