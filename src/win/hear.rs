//! The sound of a recording: what the PC plays, the microphone, or both together. Windows gives
//! each in the same form, and what arrives is put in its place by the clock, as Windows sends
//! nothing at all while the PC is silent.

use std::collections::VecDeque;
use windows::Win32::{Media::Audio::*, System::Com::{CLSCTX_ALL, CoCreateInstance}};

/// Moments of sound a second, each a left and a right value.
pub(super) const RATE: u32 = 48_000;
/// How far behind the clock sound is written, so what is on its way still finds its place.
const LAG: u64 = RATE as u64 / 12;
/// A gap smaller than this is the clocks being a little apart, not silence.
const SLACK: u64 = RATE as u64 / 25;

type Moment = [i16; 2];

/// Sound that has arrived and is not yet in the file, in its right place.
#[derive(Default)]
struct Line {
    waiting: VecDeque<Moment>,
}

impl Line {
    /// `new` arrived when the clock said `now`, with everything before `written` in the file.
    fn arrive(&mut self, new: impl ExactSizeIterator<Item = Moment>, now: u64, written: u64) {
        let begins = now.saturating_sub(new.len() as u64);
        let have = written + self.waiting.len() as u64;
        if have + SLACK < begins {
            self.waiting.extend(std::iter::repeat_n([0; 2], (begins - have) as usize));
        }
        self.waiting.extend(new);
        // A device whose clock runs fast must not fall further and further behind.
        let most = (now + SLACK).saturating_sub(written) as usize;
        if self.waiting.len() > most {
            self.waiting.drain(..self.waiting.len() - most);
        }
    }

    /// The next `n` moments, silent where nothing came.
    fn take(&mut self, n: usize) -> impl Iterator<Item = Moment> + '_ {
        let there = n.min(self.waiting.len());
        self.waiting.drain(..there).chain(std::iter::repeat_n([0; 2], n - there))
    }
}

struct Ear {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    line: Line,
}

impl Ear {
    fn open(mic: bool) -> windows::core::Result<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(if mic { eCapture } else { eRender }, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            const PCM: u16 = 1;
            let form = WAVEFORMATEX {
                wFormatTag: PCM,
                nChannels: 2,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * 4,
                nBlockAlign: 4,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            let how = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
                | if mic { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK };
            const SECOND: i64 = 10_000_000;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, SECOND, 0, &form, None)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, line: Line::default() })
        }
    }

    /// Takes everything that has arrived. A device that was unplugged is silent from then on.
    fn listen(&mut self, now: u64, written: u64) {
        unsafe {
            while self.capture.GetNextPacketSize().is_ok_and(|size| size > 0) {
                let (mut data, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
                if self.capture.GetBuffer(&mut data, &mut count, &mut flags, None, None).is_err() {
                    return;
                }
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
                if silent {
                    self.line.arrive(std::iter::repeat_n([0; 2], count as usize), now, written);
                } else {
                    let new = std::slice::from_raw_parts(data.cast::<Moment>(), count as usize);
                    self.line.arrive(new.iter().copied(), now, written);
                }
                if self.capture.ReleaseBuffer(count).is_err() {
                    return;
                }
            }
        }
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

pub(super) struct Ears {
    ears: Vec<Ear>,
    /// Moments already handed over.
    written: u64,
}

impl Ears {
    /// Nothing to hear is fine: then there is no sound in the file.
    pub(super) fn open(computer: bool, mic: bool) -> Result<Option<Self>, String> {
        let mut ears = Vec::new();
        if computer {
            ears.push(Ear::open(false).map_err(|_| "Could not hear the PC's sound. Check that a speaker is on, or record without sound.")?);
        }
        if mic {
            ears.push(Ear::open(true).map_err(|_| "Could not use the microphone. Check Windows Settings > Privacy > Microphone, or switch it off here.")?);
        }
        Ok((!ears.is_empty()).then_some(Self { ears, written: 0 }))
    }

    /// The sound up to `seconds` into the recording, and which moment it begins at. All of it at
    /// the `end`, before that a little less.
    pub(super) fn hear(&mut self, seconds: f64, end: bool) -> (u64, Vec<Moment>) {
        let now = (seconds * f64::from(RATE)) as u64;
        let from = self.written;
        for ear in &mut self.ears {
            ear.listen(now, from);
        }
        let to = if end { now } else { now.saturating_sub(LAG) };
        let n = to.saturating_sub(from) as usize;
        let mut mixed = vec![[0i16; 2]; n];
        for ear in &mut self.ears {
            for (all, one) in mixed.iter_mut().zip(ear.line.take(n)) {
                *all = [all[0].saturating_add(one[0]), all[1].saturating_add(one[1])];
            }
        }
        self.written += n as u64;
        (from, mixed)
    }

    /// Throws away what was heard while the recording was paused.
    pub(super) fn forget(&mut self) {
        for ear in &mut self.ears {
            let kept = std::mem::take(&mut ear.line.waiting);
            ear.listen(0, 0);
            ear.line.waiting = kept;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(n: usize) -> impl ExactSizeIterator<Item = Moment> {
        std::iter::repeat_n([7, 7], n)
    }

    #[test]
    fn sound_after_silence_lands_at_its_time() {
        let mut line = Line::default();
        // Silent for a second, then 480 moments that ended just now.
        line.arrive(sound(480), 48_480, 0);
        let all: Vec<_> = line.take(48_480).collect();
        assert!(all[..48_000].iter().all(|m| *m == [0, 0]) && all[48_000..].iter().all(|m| *m == [7, 7]));
        // Nothing came: silence, and never fewer moments than asked for.
        assert_eq!(line.take(100).collect::<Vec<_>>(), vec![[0, 0]; 100]);
    }

    #[test]
    fn sound_that_keeps_coming_has_no_holes() {
        let mut line = Line::default();
        for i in 1..=10 {
            // Each piece comes a little late, as real ones do.
            line.arrive(sound(480), i * 480 + 300, 0);
        }
        assert_eq!(line.waiting.len(), 4800);
        assert!(line.waiting.iter().all(|m| *m == [7, 7]));
    }

    #[test]
    fn a_fast_clock_never_builds_up_a_delay() {
        let mut line = Line::default();
        line.arrive(sound(480_000), 48_000, 0);
        assert!(line.waiting.len() as u64 <= 48_000 + SLACK);
    }
}
