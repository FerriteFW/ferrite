//! MDC1200 audio receiver. The 1200/1800 Hz symbols are sliced before differential decoding.

use crate::mdcrx::{decode_tones, Packet, PACKET_BYTES, SYNC_WIRE};

/// A routed slot is available to MDC unless it is reserved for data.
pub fn slot_available(slot: u8, held_slots: u8) -> bool {
    held_slots & (1 << slot) == 0
}

const SYMBOL: usize = 10; // 12 kHz after stepping down the DSP's 24 kHz input
const SYNC: u32 = u32::from_be_bytes(SYNC_WIRE);
// In-phase and quadrature weights at 12 kHz, scaled by 128. Each row sums to zero,
// so a DC offset in the audio cannot look like either tone.
static TONES: [[i32; SYMBOL]; 4] = [
    [128, 104, 40, -40, -104, -128, -104, -40, 40, 104],
    [0, 75, 122, 122, 75, 0, -75, -122, -122, -75],
    [115, 62, -52, -135, -116, -13, 91, 109, 27, -88],
    [-25, 78, 97, 14, -100, -153, -100, 14, 97, 78],
];

#[derive(Clone, Copy)]
struct Phase {
    sync: u32,
    data: [u8; PACKET_BYTES],
    bits: u8,
    inverted: bool,
}

impl Phase {
    const NEW: Self = Self { sync: 0, data: [0; PACKET_BYTES], bits: 0, inverted: false };

    fn push(&mut self, high: bool, #[cfg(feature = "bench")] stats: &mut Stats) -> Option<Packet> {
        if self.bits == 0 {
            self.sync = self.sync << 1 | u32::from(high);
            let distance = (self.sync ^ SYNC).count_ones();
            #[cfg(feature = "bench")]
            { stats.sync_errors = stats.sync_errors.min(distance.min(32 - distance)); }
            if distance <= 2 || distance >= 30 {
                self.inverted = distance >= 30;
                self.bits = 1;
                self.data = [0; PACKET_BYTES];
            }
        } else {
            let bit = self.bits as usize - 1;
            self.data[bit / 8] |= u8::from(high) << (7 - bit % 8);
            self.bits += 1;
            #[cfg(feature = "bench")]
            { stats.payload_bits = stats.payload_bits.max(self.bits - 1); }
            if self.bits as usize == PACKET_BYTES * 8 + 1 {
                self.bits = 0;
                self.sync = 0;
                let packet = decode_tones(&self.data, self.inverted);
                #[cfg(feature = "bench")]
                { stats.crc_rejects += u32::from(packet.is_none()); }
                return packet;
            }
        }
        None
    }
}

#[cfg(feature = "bench")]
#[derive(Clone, Copy)]
pub struct Stats {
    pub sync_errors: u32,
    pub payload_bits: u8,
    pub crc_rejects: u32,
}

/// A matched filter with one frame search per sample phase. A pure-tone leader gives no
/// symbol transitions, so hunt in all phases until the sync word selects a packet alignment.
pub struct Decoder {
    samples: [i16; SYMBOL],
    phases: [Phase; SYMBOL],
    next: usize,
    skip: bool,
    #[cfg(feature = "bench")]
    pub stats: Stats,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub const fn new() -> Self {
        Self {
            samples: [0; SYMBOL], phases: [Phase::NEW; SYMBOL], next: 0, skip: false,
            #[cfg(feature = "bench")]
            stats: Stats { sync_errors: 32, payload_bits: 0, crc_rejects: 0 },
        }
    }

    /// Drop any partial frame when the squelch closes or the input changes.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// A block of 24 kHz FM receive audio. Only feed this while the squelch is open.
    #[inline(never)]
    pub fn feed(&mut self, samples: &[i16], mut found: impl FnMut(Packet)) {
        for &sample in samples {
            self.skip = !self.skip;
            if self.skip {
                continue;
            }
            self.samples[self.next] = sample;
            self.next += 1;
            if self.next == SYMBOL {
                self.next = 0;
            }
            let high = high_tone(&self.samples, self.next);
            if let Some(packet) = self.phases[self.next].push(high, #[cfg(feature = "bench")] &mut self.stats) {
                // Adjacent phases can all decode this copy of the packet. Report it once.
                self.phases = [Phase::NEW; SYMBOL];
                found(packet);
            }
        }
    }
}

fn high_tone(samples: &[i16; SYMBOL], first: usize) -> bool {
    let mut sums = [0i32; 4];
    for (i, &sample) in samples[first..].iter().chain(&samples[..first]).enumerate() {
        let sample = i32::from(sample);
        for (sum, weight) in sums.iter_mut().zip(&TONES) {
            *sum += sample * weight[i];
        }
    }
    let [lo_i, lo_q, hi_i, hi_q] = sums.map(|v| v >> 12);
    hi_i * hi_i + hi_q * hi_q > lo_i * lo_i + lo_q * lo_q
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserving_c_for_data_leaves_a_and_b_available_for_mdc() {
        let slots = [0, 1, 2];
        let c = 1 << 2;
        assert_eq!(slots.map(|slot| slot_available(slot, 0)), [true; 3]);
        assert_eq!(slots.map(|slot| slot_available(slot, c)), [true, true, false]);
    }

    // Independent Post-ID tone bytes for ID 1234, including all five sync bytes.
    const POST_ID: [u8; 19] = [
        0x84, 0x8D, 0xBF, 0x66, 0x58, 0x4C, 0xC1, 0x8C, 0x0C, 0x03,
        0xD6, 0xB5, 0x30, 0x06, 0x14, 0x14, 0xF6, 0x36, 0xF0,
    ];

    fn audio(offset: usize, start_phase: f64, inverted: bool) -> std::vec::Vec<i16> {
        let mut out = std::vec![1700; offset];
        let mut phase = start_phase;
        for byte in [0xff; 7].into_iter().chain(POST_ID) {
            for bit in (0..8).rev() {
                let high = (byte & (1 << bit) != 0) ^ inverted;
                let hz = if high { 1800.0 } else { 1200.0 };
                for _ in 0..20 {
                    out.push(1700 + (9000.0 * phase.sin()) as i16);
                    phase += core::f64::consts::TAU * hz / 24_000.0;
                }
            }
        }
        out.extend([1700; 80]);
        out
    }

    #[test]
    fn decodes_streamed_post_id_once() {
        for offset in [0, 1, 9, 13] {
            for inverted in [false, true] {
                let mut decoder = Decoder::new();
                let mut received = std::vec::Vec::new();
                let input = audio(offset, 0.71, inverted);
                for block in input.chunks(191) {
                    decoder.feed(block, |p| received.push(p));
                }
                assert_eq!(received, [Packet { op: 1, arg: 0, id: 0x1234 }], "{offset} {inverted}");
            }
        }
    }

    #[test]
    fn resetting_discards_a_frame_cut_by_squelch_or_retune() {
        let input = audio(0, 1.23, false);
        let mut decoder = Decoder::new();
        let cut = 2200; // well inside the payload
        decoder.feed(&input[..cut], |_| panic!("a partial frame"));
        decoder.reset();
        decoder.feed(&input[cut..], |_| panic!("joined samples across a closed squelch"));
        let mut received = std::vec::Vec::new();
        decoder.feed(&input, |p| received.push(p.id));
        assert_eq!(received, [0x1234]);
    }
}
