//! Find the centre of an alternating tone pair independently of the decoder's AF dial.
use super::Profile;
use udsp::{fft, trig::cos_sin};

const FRAME: usize = 128; // 16 ms at the RTTY receiver's 8 kHz rate
const HISTORY: usize = 16;
pub(super) struct Guide {
    frame: [i16; FRAME],
    used: usize,
    tones: [i16; HISTORY], // dominant tone in each frame, 0 for broadband audio or silence
    next: usize,
    pending: Option<Option<i16>>,
}

impl Guide {
    pub(super) fn new() -> Self {
        Self { frame: [0; FRAME], used: 0, tones: [0; HISTORY], next: 0, pending: None }
    }

    pub(super) fn push(&mut self, x: i32, profile: Profile) {
        // Hann window; the incoming samples have headroom from the receiver's 3:1 decimation.
        let (cos, _) = cos_sin(self.used * (4096 / FRAME));
        self.frame[self.used] = ((x * (32767 - cos)) >> 16) as i16;
        self.used += 1;
        if self.used == FRAME {
            self.used = 0;
            self.tones[self.next] = peak_hz(&mut self.frame);
            self.next = (self.next + 1) % HISTORY;
            if self.next.is_multiple_of(8) {
                self.pending = Some(pair_centre(&self.tones, profile));
            }
        }
    }

    pub(super) fn take(&mut self) -> Option<Option<i16>> {
        self.pending.take()
    }
}

// Take the strongest peak only if it carries a significant share of the audio power.
// A Hann peak's three magnitudes give its fractional bin, including tones between bins.
fn peak_hz(frame: &mut [i16; FRAME]) -> i16 {
    fft::cfft(frame, FRAME / 2);
    let mut peak = (0, 0);
    let mut sum = 0;
    fft::real_power(frame, FRAME / 2, 1, 1, FRAME / 2 - 1, |k, power| {
        sum += power;
        if power > peak.1 {
            peak = (k, power);
        }
    });
    let (k, power) = peak;
    // Plain compares: a range's `contains` puts a 12-byte constant in the slow flash, read here from the DSP
    // interrupt (slowcheck).
    #[allow(clippy::manual_range_contains)]
    if k < 4 || k > 33 || power < 256 || power * 5 < sum {
        return 0;
    }
    let mut mag = [0; 3];
    fft::real_power(frame, FRAME / 2, k - 1, 1, 3, |bin, p| mag[bin + 1 - k] = crate::sat::fmath::sqrt(p as f32) as i32);
    let [a, b, c] = mag;
    // 62.5 Hz/bin, delta = 2*(right-left)/(left+2*centre+right).
    ((k as i32 * 125 + 1) / 2 + 125 * (c - a) / (a + 2 * b + c)) as i16
}

fn pair_centre(tones: &[i16; HISTORY], profile: Profile) -> Option<i16> {
    let shift = profile.shift();
    let mut best = None;
    let mut best_score = (0, 0);
    for &lower in tones.iter().filter(|&&f| f != 0) {
        let mut count = [0i32; 2];
        let mut sum = [0i32; 2];
        for &f in tones {
            let side = if f.abs_diff(lower) <= 15 {
                0
            } else if f.abs_diff(lower + shift) <= 15 {
                1
            } else {
                continue;
            };
            count[side] += 1;
            sum[side] += i32::from(f);
        }
        // Require both tones in several independent frames; an idle carrier has no direction.
        let score = (count[0].min(count[1]), count[0] + count[1]);
        if score.0 < 3 || score.1 < 8 || score <= best_score {
            continue;
        }
        let hz = ((sum[0] / count[0] + sum[1] / count[1] + 10) / 20 * 10) as i16;
        if hz.abs_diff(profile.nominal_centre()) <= 300 {
            best = Some(hz);
            best_score = score;
        }
    }
    best
}
