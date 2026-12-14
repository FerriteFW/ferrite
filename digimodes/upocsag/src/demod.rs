//! Discriminator audio to messages, at 512, 1200 and 2400 baud at once. Integer only.
//!
//! POCSAG is two-level FSK (±4.5 kHz), so after an FM discriminator the bits are the audio's level: no tones to
//! detect. For each rate:
//! 1. **Average over one bit** (a running sum over a shared ring of samples): the matched filter for square bits.
//! 2. **Threshold** half-way between a peak and a valley tracker, so a frequency offset (DC) does not matter.
//! 3. **Recover the clock** with a second-order digital PLL: pulled 1/32 of the way to each crossing (its time
//!    interpolated between samples, which matters at 4 samples a bit), its rate following the sender's clock
//!    within 1 %, sampling half-way between crossings. (A quarter of the way, before Nov 25, 2026, let noisy
//!    crossings shake the clock: the weaker pages were lost to it.)
//! 4. **Find the sync word**, either polarity (receivers differ), with up to two bit errors, or five right after
//!    a preamble.
//! 5. **Soft decoding**: a message word the code cannot correct gets its four least sure bits tried every way
//!    ([`chase`]), the nearest codeword kept.
//!
//! Each rate locks on its own sync word and checks its codewords; two uncorrectable codewords in a row (four after
//! a batch mostly good), or a missing sync word at the start of a batch (more than 4 errors, 7 after a good
//! batch), drop the lock (noise passes the code's correction about one time in four, so
//! a false lock lasts a few codewords). The first locked rate owns the [`Decoder`]; when it drops, another locked
//! rate takes over at its next batch.
//!
//! Audio must be flat, from a discriminator: a speaker output's high-pass and de-emphasis distort 512-baud bits.

use crate::decode::{Decoder, Message};
use crate::{bch, BAUDS, SYNC};

/// Longest bit, in samples: 512 baud at 32768 samples/s.
const RING: usize = 64;
const GP: u32 = 5;
const GF: u32 = 9;

#[derive(Clone, Copy)]
struct Channel {
    len: usize,
    sum: i32,
    peak: i32,
    valley: i32,
    pll: i32,
    step: i32,
    /// The rate's own step: `step` follows the sender's clock within 1 % of it.
    nom: i32,
    /// Last sample's distance from the threshold.
    d: i32,
    sr: u32,
    /// The 64 bits before `sr`: a preamble heard just before lets a noisier sync word lock.
    hist: u64,
}

#[derive(Clone, Copy)]
struct Lock {
    invert: u32,
    /// Uncorrectable codewords in a row.
    bad: u8,
    word: u32,
    nbits: u8,
    words: u8,
    /// Each bit's confidence (its distance from the threshold when sampled), bit 31 first: what the soft decoding
    /// ([`chase`]) flips first.
    soft: [u16; 32],
    /// Codewords of this batch the code corrected (a true lock's batch is mostly good).
    good: u8,
}

/// Audio in, messages out. RAM on a Cortex-M4 with the default `N` of 256: 564 bytes (128 of samples, about 180 of
/// state, and the decoder's `N`-byte message buffer).
pub struct Receiver<const N: usize = 256> {
    ring: [i16; RING],
    pos: usize,
    decay: u32,
    ch: [Channel; 3],
    locks: [Option<Lock>; 3],
    /// The rate whose lock feeds the decoder.
    owner: Option<usize>,
    dec: Decoder<N>,
}

impl<const N: usize> Receiver<N> {
    /// `rate_hz`: 9600 to 32768 samples/s.
    pub fn new(rate_hz: u32) -> Self {
        assert!((9600..=32768).contains(&rate_hz), "rate must be 9600 to 32768 samples/s");
        Receiver {
            ring: [0; RING],
            pos: 0,
            // Trackers decay with a time constant of about 0.1 s.
            decay: (rate_hz / 8).ilog2(),
            ch: BAUDS.map(|b| Channel {
                len: ((rate_hz + b as u32 / 2) / b as u32) as usize,
                sum: 0,
                peak: 0,
                valley: 0,
                pll: 0,
                step: ((b as u64) << 32).div_ceil(rate_hz as u64) as u32 as i32,
                nom: ((b as u64) << 32).div_ceil(rate_hz as u64) as u32 as i32,
                d: 0,
                sr: 0,
                hist: 0,
            }),
            locks: [None; 3],
            owner: None,
            dec: Decoder::new(),
        }
    }

    /// Feed one sample. `found` gets each message when it ends.
    pub fn push(&mut self, x: i16, mut found: impl FnMut(&Message)) {
        let pos = self.pos;
        self.pos = (pos + 1) % RING;
        for i in 0..3 {
            let c = &mut self.ch[i];
            c.sum += x as i32 - self.ring[(pos + RING - c.len) % RING] as i32;
            let y = c.sum;
            if y > c.peak {
                c.peak += (y - c.peak) >> 3;
            } else {
                c.peak -= (c.peak - y) >> self.decay;
            }
            if y < c.valley {
                c.valley -= (c.valley - y) >> 3;
            } else {
                c.valley += (y - c.valley) >> self.decay;
            }
            let d = y - ((c.peak >> 1) + (c.valley >> 1));
            let high = d > 0;
            let before = c.pll;
            c.pll = c.pll.wrapping_add(c.step);
            if high != (c.d > 0) {
                // The crossing was a fraction of a sample ago (linear interpolation, Q8); the clock should read
                // that fraction of a step now. Pull it 1/4 of the way there.
                let t = (d.unsigned_abs() << 8) / (d - c.d).unsigned_abs().max(1);
                let ideal = (c.step >> 8) * t as i32;
                let err = c.pll.wrapping_sub(ideal);
                c.pll = c.pll.wrapping_sub(err >> GP);
                c.step = (c.step - (err >> GF)).clamp(c.nom - c.nom / 100, c.nom + c.nom / 100);
            }
            c.d = d;
            if before >= 0 && c.pll < 0 {
                let bit = high as u32;
                c.hist = c.hist << 1 | (c.sr >> 31) as u64;
                c.sr = c.sr << 1 | bit;
                let sr = c.sr;
                let preamble = (c.hist ^ 0xAAAA_AAAA_AAAA_AAAA).count_ones().min((c.hist ^ 0x5555_5555_5555_5555).count_ones()) <= 14;
                let soft = d.unsigned_abs().min(u16::MAX as u32) as u16;
                self.bit(i, bit, soft, sr, preamble, &mut found);
            }
        }
        self.ring[pos] = x;
    }

    /// The transmission in progress, if any, ends now (the squelch closed): report its message.
    pub fn flush(&mut self, found: impl FnMut(&Message)) {
        self.locks = [None; 3];
        self.owner = None;
        self.dec.end(found);
    }

    fn bit(&mut self, i: usize, bit: u32, soft: u16, sr: u32, preamble: bool, found: &mut impl FnMut(&Message)) {
        let Some(l) = &mut self.locks[i] else {
            // up to two bit errors; five right after a preamble (64 bits of it, up to 14 wrong: noise alone
            // passes both about once in 10^10 bits)
            let most = if preamble { 5 } else { 2 };
            let invert = if (sr ^ SYNC).count_ones() <= most {
                0
            } else if (!sr ^ SYNC).count_ones() <= most {
                !0
            } else {
                return;
            };
            self.locks[i] = Some(Lock { invert, bad: 0, word: 0, nbits: 0, words: 0, soft: [0; 32], good: 8 });
            self.batch(i);
            return;
        };
        l.word = l.word << 1 | bit;
        l.soft[l.nbits as usize] = soft;
        l.nbits += 1;
        if l.nbits < 32 {
            return;
        }
        l.nbits = 0;
        let w = l.word ^ l.invert;
        let keep = if l.words < 16 {
            l.words += 1;
            let hard = bch::correct(w).is_some();
            l.bad = if hard { 0 } else { l.bad + 1 };
            l.good += hard as u8;
            if self.owner == Some(i) {
                // The code failed: the soft decoding's nearest codeword, for a message's words (an address or an
                // idle word only from the hard decision: a false one would cut a page or start one).
                // POCSAG-TXT2 (the owner, Nov 27, 2026: pages opened but their text read as nonsense): no soft
                // (Chase) correction any more. Flipping the weakest bits until the code accepts a word made words the
                // code took for right but that weren't: wrong characters. A word only the hard code (2 errors) puts
                // right is taken, as Ferrite does.
                let w = w;
                self.dec.word(w, &mut *found);
            }
            // a true lock's batch, mostly good, rides out a burst of three bad words
            l.bad < 2 // POCSAG-TXT2: two unreadable words end the page (Ferrite's), not four
        } else {
            // the batch's sync word: up to 4 bit errors, up to 7 after a batch mostly good (fading)
            let e = (w ^ SYNC).count_ones();
            let ok = e <= 4; // POCSAG-TXT2: a batch sync within 4 errors (Ferrite's); 7 could slip the words
            if ok {
                l.words = 0;
                l.good = 0;
                self.batch(i);
            }
            ok
        };
        if !keep {
            self.locks[i] = None;
            if self.owner == Some(i) {
                self.owner = None;
                self.dec.end(found);
            }
        }
    }

    /// Rate `i` starts a batch: it takes the decoder if no other rate holds it.
    #[inline(never)]
    fn batch(&mut self, i: usize) {
        if self.owner.is_none() {
            self.owner = Some(i);
            self.dec.baud = BAUDS[i];
        }
        if self.owner == Some(i) {
            self.dec.sync();
        }
    }
}
