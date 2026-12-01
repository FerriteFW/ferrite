//! SAT-SSTV (local build, the owner, Nov 25, 2026): an SSTV picture's leader heard on a satellite's downlink while
//! another decoder (APRS) has the DSP slot. Every picture starts with its VIS header: 300 ms of 1900 Hz, a 10 ms
//! break, 300 ms more, then the mode's bits. When 150 ms of steady 1900 Hz have been heard the SSTV decoder takes
//! the slot: it needs about 100 ms of leader before the start bit, and the second leader gives it 300.
//!
//! A Goertzel filter on 1900 Hz over 10 ms blocks (240 samples at the decoders' 24 000 samples/s,
//! [`crate::decoders::RATE_HZ`]: the first version assumed 12 000 and listened at 3800 Hz, so it never heard a
//! leader on the air, the owner, Nov 25, 2026): a block is leader when most of its power is in that bin and it is
//! not near silence; one weak block (a satellite's fade or a noise burst) doesn't break the run. Voice and noise
//! spread their power; a whistle held on 1900 Hz would pass, and the SSTV screen then closes again for want of a
//! picture.

/// The decoders' sample rate.
pub const RATE: u32 = crate::decoders::RATE_HZ;
/// Samples a block (10 ms).
pub const BLOCK: u16 = (RATE / 100) as u16;
/// Blocks of leader that call it a picture's start (120 ms: room left in the first leader's 300 ms).
pub const RUN: u16 = 12;
/// 2 cos(2π 1900 / 24 000): the Goertzel filter's coefficient for 1900 Hz at 24 000 samples/s.
const COEFF: f32 = 1.757_634_2;
const _: () = assert!(RATE == 24_000, "COEFF is for 24 000 samples/s");
/// A block's share of power at 1900 Hz to count as leader (a pure tone: 1; white noise: about 2 / BLOCK). A noisy
/// satellite downlink spreads some of it.
const SHARE: f32 = 0.35;
/// Below this RMS (about -40 dBFS) a block is silence, whatever its spectrum.
const FLOOR: f32 = 300.0;

#[derive(Clone, Copy, Debug)]
pub struct Leader {
    s1: f32,
    s2: f32,
    energy: f32,
    n: u16,
    run: u16,
    /// A weak block inside the run: one is let pass, a second in a row ends it.
    miss: bool,
}

impl Default for Leader {
    fn default() -> Self {
        Self::new()
    }
}

impl Leader {
    pub const fn new() -> Self {
        Leader { s1: 0.0, s2: 0.0, energy: 0.0, n: 0, run: 0, miss: false }
    }

    /// One sample at [`RATE`]: true once, when a leader has lasted [`RUN`] blocks.
    pub fn push(&mut self, x: i16) -> bool {
        let x = x as f32;
        let s0 = x + COEFF * self.s1 - self.s2;
        self.s2 = self.s1;
        self.s1 = s0;
        self.energy += x * x;
        self.n += 1;
        if self.n < BLOCK {
            return false;
        }
        let power = self.s1 * self.s1 + self.s2 * self.s2 - COEFF * self.s1 * self.s2;
        let full = self.energy * BLOCK as f32 / 2.0;
        let tone = self.energy > FLOOR * FLOOR * BLOCK as f32 && power > SHARE * full;
        let (run, miss) = match (tone, self.miss) {
            (true, _) => (self.run.saturating_add(1), false),
            (false, false) if self.run > 0 => (self.run, true), // one weak block let pass
            _ => (0, false),
        };
        *self = Leader { run, miss, ..Leader::new() };
        tone && run == RUN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(samples: impl IntoIterator<Item = i16>) -> Option<usize> {
        let mut l = Leader::new();
        samples.into_iter().position(|x| l.push(x))
    }

    fn rng(seed: &mut u64) -> f32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        (*seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5
    }

    /// A real picture's start (the encoder's own VIS header, Robot 36 and Martin M1), with noise: heard inside
    /// the first leader, about 150 ms in, so the decoder still gets the second leader whole.
    #[test]
    fn hears_a_pictures_leader() {
        for vis in [8u8, 44] {
            let mode = usstv::Mode::by_vis(vis).unwrap();
            let mut e = usstv::Encoder::new(mode, RATE, 8000);
            struct Grey;
            impl usstv::Picture for Grey {
                fn rgb(&mut self, _: usize, _: usize) -> (u8, u8, u8) {
                    (128, 128, 128)
                }
            }
            let mut seed = 7u64;
            let mut a: std::vec::Vec<i16> = (0..12_000).map(|_| (3000.0 * rng(&mut seed)) as i16).collect();
            let lead = a.len();
            for _ in 0..24_000 {
                let Some(s) = e.next(&mut Grey) else { break };
                a.push((s as f32 + 2000.0 * rng(&mut seed)) as i16);
            }
            let found = heard(a.iter().copied()).expect("heard");
            let at = found - lead;
            assert!((2400..6000).contains(&at), "{vis}: {at} samples in");
            // the SSTV decoder taking over 100 ms later (the UI's turn and the DSP's command) still reads the VIS
            struct Starts(std::vec::Vec<u8>);
            impl usstv::Sink for Starts {
                fn start(&mut self, m: &'static usstv::Mode) {
                    self.0.push(m.vis);
                }
                fn line(&mut self, _: u16, _: &[u16; usstv::mode::WIDTH]) {}
                fn end(&mut self, _: bool) {}
            }
            let mut d = usstv::Decoder::new(RATE);
            let mut got = Starts(std::vec::Vec::new());
            d.feed(&a[found + 2400..], &mut got);
            assert_eq!(got.0.first(), Some(&vis), "{vis}: the decoder still gets its VIS");
        }
    }

    /// Noise, silence, a voice-like mix of tones, and a short 1900 Hz beep (100 ms): nothing.
    #[test]
    fn not_noise_voice_or_a_beep() {
        let mut seed = 3u64;
        assert_eq!(heard((0..240_000).map(|_| (20_000.0 * rng(&mut seed)) as i16)), None, "noise");
        assert_eq!(heard(std::iter::repeat_n(0, 24_000)), None, "silence");
        let tone = |f: f32, n: usize| (0..n).map(move |i| (6000.0 * libm_sin(2.0 * core::f32::consts::PI * f * i as f32 / RATE as f32)) as i16);
        let voice: std::vec::Vec<i16> = (0..240_000)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let f0 = 140.0 + 40.0 * libm_sin(3.0 * t);
                (2000.0 * (libm_sin(2.0 * core::f32::consts::PI * f0 * t) + 0.7 * libm_sin(2.0 * core::f32::consts::PI * 3.0 * f0 * t) + 0.5 * libm_sin(2.0 * core::f32::consts::PI * 13.0 * f0 * t))) as i16
            })
            .collect();
        assert_eq!(heard(voice), None, "voice-like");
        assert_eq!(heard(tone(1900.0, 2400).chain(std::iter::repeat_n(0, 4800))), None, "a 100 ms beep");
        assert!(heard(tone(1900.0, 4800)).is_some(), "200 ms of 1900 Hz: a leader");
        assert_eq!(heard(tone(3800.0, 24_000)), None, "3800 Hz (what the first version listened for): nothing");
        // the leader as a satellite gives it: 1900 Hz under heavy noise, with a dropout
        let mut seed = 11u64;
        let weak: std::vec::Vec<i16> = tone(1900.0, 7200)
            .enumerate()
            .map(|(i, x)| if (2400..2640).contains(&i) { (3000.0 * rng(&mut seed)) as i16 } else { (x as f32 * 0.6 + 3000.0 * rng(&mut seed)) as i16 })
            .collect();
        assert!(heard(weak).is_some(), "a noisy leader with a 10 ms dropout");
    }

    fn libm_sin(x: f32) -> f32 {
        (x as f64).sin() as f32
    }
}
