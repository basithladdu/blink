//! Reads pictures and sound back with Media Foundation: from the camera while recording, and from
//! a finished video that is cut shorter.

use super::rec::{from_nv12, made};
use super::*;
use windows::{Win32::Media::MediaFoundation::*, core::{GUID, HRESULT, Interface}};

/// Media Foundation's unit of time, in a second.
pub(super) const SECOND: i64 = 10_000_000;
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const OTHER_APP: &str = "The camera did not start. Close other apps that use it and try again.";

type Raw = *mut core::ffi::c_void;
type NewObject = unsafe extern "system" fn(*mut Raw) -> HRESULT;
type NewOptions = unsafe extern "system" fn(*mut Raw, u32) -> HRESULT;

/// A function of a Windows library, looked up when needed: "N" editions come without these.
unsafe fn find<T: Copy>(library: PCWSTR, name: windows_sys::core::PCSTR) -> Option<T> {
    const { assert!(size_of::<T>() == size_of::<usize>()) };
    unsafe {
        let library = LoadLibraryExW(library, null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if library.is_null() {
            return None;
        }
        GetProcAddress(library, name).map(|found| std::mem::transmute_copy(&found))
    }
}

/// Makes Media Foundation ready on this thread. Never the one with the windows: dragging a picture
/// out needs it in the other mode.
fn begin() -> Option<()> {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        let start: unsafe extern "system" fn(u32, u32) -> HRESULT = find(w!("mfplat.dll"), windows_sys::s!("MFStartup"))?;
        const VERSION: u32 = 0x0002_0070;
        const LITE: u32 = 1;
        start(VERSION, LITE).is_ok().then_some(())
    }
}

fn options(room: u32) -> Option<IMFAttributes> {
    let new: NewOptions = unsafe { find(w!("mfplat.dll"), windows_sys::s!("MFCreateAttributes"))? };
    made(|out| unsafe { new(out, room) }).ok()
}

/// A kind of picture or sound to ask a reader for.
fn kind(major: GUID, sub: GUID) -> Option<IMFMediaType> {
    let new: NewObject = unsafe { find(w!("mfplat.dll"), windows_sys::s!("MFCreateMediaType"))? };
    let kind: IMFMediaType = made(|out| unsafe { new(out) }).ok()?;
    unsafe {
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &major).ok()?;
        kind.SetGUID(&MF_MT_SUBTYPE, &sub).ok()?;
    }
    Some(kind)
}

fn size_of_kind(kind: &IMFMediaType) -> Option<(u32, u32)> {
    let both = unsafe { kind.GetUINT64(&MF_MT_FRAME_SIZE) }.ok()?;
    Some(((both >> 32) as u32, both as u32)).filter(|&(w, h)| w > 1 && h > 1)
}

/// Pictures from a camera or a file, one after another.
pub(super) struct Pictures {
    reader: IMFSourceReader,
    pub(super) size: (u32, u32),
    /// How long a file is; 0 for a camera.
    pub(super) long: i64,
}

impl Pictures {
    pub(super) fn file(path: &std::path::Path) -> Option<Self> {
        begin()?;
        let reader = open_file(path)?;
        unsafe {
            let size = size_of_kind(&reader.GetNativeMediaType(VIDEO, 0).ok()?)?;
            reader.SetCurrentMediaType(VIDEO, None, &kind(MFMediaType_Video, MFVideoFormat_NV12)?).ok()?;
            // Sound is read by a reader of its own.
            let _ = reader.SetStreamSelection(AUDIO, false);
            let long = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).ok()?;
            const { assert!(size_of::<windows::Win32::System::Com::StructuredStorage::PROPVARIANT>() == 24) };
            let long: [i64; 3] = std::mem::transmute_copy(&long);
            Some(Self { reader, size, long: long[1] })
        }
    }

    /// The first camera Windows has.
    pub(super) fn camera() -> Result<Self, &'static str> {
        const NONE: &str = "No camera found. Plug one in, then press Camera again.";
        const DENIED: HRESULT = HRESULT(0x8007_0005u32 as i32);
        begin().ok_or(NONE)?;
        let list: unsafe extern "system" fn(Raw, *mut *mut Option<IMFActivate>, *mut u32) -> HRESULT =
            unsafe { find(w!("mf.dll"), windows_sys::s!("MFEnumDeviceSources")) }.ok_or(NONE)?;
        let ask = options(1).ok_or(NONE)?;
        unsafe {
            ask.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID).map_err(|_| NONE)?;
            let (mut found, mut count) = (null_mut(), 0);
            if list(ask.as_raw(), &mut found, &mut count).is_err() || found.is_null() {
                return Err(NONE);
            }
            let cameras: Vec<IMFActivate> = std::slice::from_raw_parts_mut(found, count as usize).iter_mut().filter_map(Option::take).collect();
            windows::Win32::System::Com::CoTaskMemFree(Some(found.cast()));
            let source: IMFMediaSource = match cameras.first().ok_or(NONE)?.ActivateObject() {
                Ok(source) => source,
                Err(error) if error.code() == DENIED => {
                    return Err("Windows does not let apps use the camera. Switch it on in Settings > Privacy & security > Camera.");
                }
                Err(_) => return Err(OTHER_APP),
            };
            let opened = Self::of_source(&source);
            if opened.is_none() {
                // Or its light could stay on.
                let _ = source.Shutdown();
            }
            opened.ok_or(OTHER_APP)
        }
    }

    unsafe fn of_source(source: &IMFMediaSource) -> Option<Self> {
        type Open = unsafe extern "system" fn(Raw, Raw, *mut Raw) -> HRESULT;
        unsafe {
            let open: Open = find(w!("mfreadwrite.dll"), windows_sys::s!("MFCreateSourceReaderFromMediaSource"))?;
            let how = options(1)?;
            how.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).ok()?;
            let reader: IMFSourceReader = made(|out| open(source.as_raw(), how.as_raw(), out)).ok()?;
            // The smallest picture that is sharp enough for a circle, so the PC has little to do.
            let sizes = (0..200).map_while(|i| reader.GetNativeMediaType(VIDEO, i).ok()).filter_map(|kind| size_of_kind(&kind));
            let size = best_size(sizes)?;
            let wanted = kind(MFMediaType_Video, MFVideoFormat_NV12)?;
            wanted.SetUINT64(&MF_MT_FRAME_SIZE, u64::from(size.0) << 32 | u64::from(size.1)).ok()?;
            if reader.SetCurrentMediaType(VIDEO, None, &wanted).is_err() {
                reader.SetCurrentMediaType(VIDEO, None, &kind(MFMediaType_Video, MFVideoFormat_NV12)?).ok()?;
            }
            let size = size_of_kind(&reader.GetCurrentMediaType(VIDEO).ok()?)?;
            Some(Self { reader, size, long: 0 })
        }
    }

    /// Goes to the last whole picture before `at`; the next ones lead up to it.
    pub(super) fn go(&self, at: i64) -> Option<()> {
        go(&self.reader, at)
    }

    /// The next picture as the encoder takes it, NV12 with even sides, and when it is shown. None at the end.
    pub(super) fn next(&self) -> Option<(Vec<u8>, i64)> {
        let (bytes, at) = next(&self.reader, VIDEO)?;
        let wide = size_of_kind(&unsafe { self.reader.GetCurrentMediaType(VIDEO) }.ok()?)?.0 as usize;
        let (w, h) = (self.size.0 as usize & !1, self.size.1 as usize & !1);
        // Decoders round the height up, to 1088 for 1080.
        let tall = bytes.len() * 2 / 3 / wide;
        if tall < h || wide < w {
            return None;
        }
        let mut out = Vec::with_capacity(w * h * 3 / 2);
        (0..h).for_each(|y| out.extend_from_slice(&bytes[y * wide..][..w]));
        (0..h / 2).for_each(|y| out.extend_from_slice(&bytes[(tall + y) * wide..][..w]));
        Some((out, at))
    }

    /// What is on the screen at `at`.
    pub(super) fn look(&self, at: i64) -> Option<RgbaImage> {
        self.go(at)?;
        let mut last = None;
        while let Some((planes, from)) = self.next() {
            if from > at && last.is_some() {
                break;
            }
            last = Some(planes);
        }
        Some(from_nv12(&last?, self.size.0 & !1, self.size.1 & !1, true))
    }
}

/// The smallest at least 480 high, else the biggest there is.
fn best_size(sizes: impl Iterator<Item = (u32, u32)>) -> Option<(u32, u32)> {
    let area = |&(w, h): &(u32, u32)| w * h;
    let sizes: Vec<_> = sizes.collect();
    sizes.iter().copied().filter(|size| size.1 >= 480).min_by_key(area).or_else(|| sizes.iter().copied().max_by_key(area))
}

/// The sound of a file, 16-bit stereo.
pub(super) struct Sounds(IMFSourceReader);

impl Sounds {
    /// None when the file has no sound.
    pub(super) fn file(path: &std::path::Path) -> Option<Self> {
        begin()?;
        let reader = open_file(path)?;
        unsafe {
            let wanted = kind(MFMediaType_Audio, MFAudioFormat_PCM)?;
            wanted.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2).ok()?;
            wanted.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, hear::RATE).ok()?;
            wanted.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).ok()?;
            reader.SetCurrentMediaType(AUDIO, None, &wanted).ok()?;
            let _ = reader.SetStreamSelection(VIDEO, false);
        }
        Some(Self(reader))
    }

    pub(super) fn go(&self, at: i64) -> Option<()> {
        go(&self.0, at)
    }

    pub(super) fn next(&self) -> Option<(Vec<[i16; 2]>, i64)> {
        let (bytes, at) = next(&self.0, AUDIO)?;
        Some((bytes.as_chunks::<4>().0.iter().map(|&[a, b, c, d]| [i16::from_le_bytes([a, b]), i16::from_le_bytes([c, d])]).collect(), at))
    }
}

fn open_file(path: &std::path::Path) -> Option<IMFSourceReader> {
    use std::os::windows::ffi::OsStrExt;
    type Open = unsafe extern "system" fn(*const u16, Raw, *mut Raw) -> HRESULT;
    let open: Open = unsafe { find(w!("mfreadwrite.dll"), windows_sys::s!("MFCreateSourceReaderFromURL"))? };
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    made(|out| unsafe { open(name.as_ptr(), null_mut(), out) }).ok()
}

fn go(reader: &IMFSourceReader, at: i64) -> Option<()> {
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    // A 64-bit number, which holds nothing that must be freed.
    const NUMBER: i64 = 20;
    let place = std::mem::ManuallyDrop::new(unsafe { std::mem::transmute::<[i64; 3], PROPVARIANT>([NUMBER, at.max(0), 0]) });
    unsafe { reader.SetCurrentPosition(&GUID::zeroed(), &*place) }.ok()
}

fn next(reader: &IMFSourceReader, stream: u32) -> Option<(Vec<u8>, i64)> {
    loop {
        let (mut flags, mut at, mut sample) = (0, 0, None);
        unsafe {
            reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)).ok()?;
            let Some(sample) = sample else {
                const OVER: i32 = MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0;
                if flags as i32 & OVER != 0 {
                    return None;
                }
                continue;
            };
            let buffer: IMFMediaBuffer = sample.ConvertToContiguousBuffer().ok()?;
            let (mut from, mut long) = (null_mut(), 0);
            buffer.Lock(&mut from, None, Some(&mut long)).ok()?;
            let bytes = std::slice::from_raw_parts(from, long as usize).to_vec();
            let _ = buffer.Unlock();
            return Some((bytes, at));
        }
    }
}

#[test]
fn the_camera_picture_is_sharp_enough_and_no_bigger() {
    assert_eq!(best_size([(1920, 1080), (640, 480), (1280, 720), (320, 240)].into_iter()), Some((640, 480)));
    assert_eq!(best_size([(160, 120), (320, 240)].into_iter()), Some((320, 240)));
    assert_eq!(best_size([].into_iter()), None);
}

/// Switches the real camera on for a moment and says only what it sends; no picture is kept. Run by
/// hand with BLINK_CAMERA_TEST, as its light goes on.
#[test]
fn the_real_camera_gives_pictures() {
    if std::env::var_os("BLINK_CAMERA_TEST").is_none() {
        return;
    }
    let begun = std::time::Instant::now();
    let camera = Pictures::camera().unwrap();
    println!("camera {:?} opened in {:?}", camera.size, begun.elapsed());
    let begun = std::time::Instant::now();
    let mut last = Vec::new();
    for _ in 0..60 {
        last = camera.next().unwrap().0;
    }
    let area = (camera.size.0 & !1) as usize * (camera.size.1 & !1) as usize;
    let took = begun.elapsed();
    let average = |part: &[u8]| part.iter().map(|&v| u64::from(v)).sum::<u64>() / part.len() as u64;
    let mut sorted = last[..area].to_vec();
    sorted.sort_unstable();
    let (dark, bright) = (sorted[area / 20], sorted[area * 19 / 20]);
    let (one, two): (Vec<u8>, Vec<u8>) = last[area..].chunks_exact(2).map(|c| (c[0], c[1])).unzip();
    println!("60 pictures in {took:?}, brightness {}, from {dark} to {bright}, colours {} {}", average(&last[..area]), average(&one), average(&two));
    let begun = std::time::Instant::now();
    chrome::camera_circle(300, Some(&rec::square(&last, camera.size, 300)));
    println!("one circle in {:?}", begun.elapsed());
    assert_eq!(last.len(), area * 3 / 2);
    // A covered camera sends pictures too, all of one dark grey.
    assert!(bright - dark > 20, "the picture is all one shade: the camera is covered or the room is dark");
}
