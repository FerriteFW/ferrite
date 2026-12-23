//! Standard (320 byte) Vaisala RS41 frames, after the 64-bit sync word.
//! Wire layout and whitening sequence: github.com/bazjo/RS41_Decoding.
//! The interrupt only slices audio. The consumer repairs and checks each candidate.
mod ptu;
use crate::freq::Freq10;
use crate::sat::fmath::{atan2, deg, sin_cos, sqrt};
pub use ptu::{Receiver, Weather};
use ufx25::rs::Rs;

pub const AVAILABLE: bool = crate::model::MODEL.id == 1;
pub static BAND: core::ops::RangeInclusive<Freq10> = 40_016_000..=40_599_000;
pub type Payload = [u8; 312];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    pub lat: i32,
    pub lon: i32,
    /// Metres above the WGS84 ellipsoid.
    pub altitude: i32,
    pub sats: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Frame {
    pub id: [u8; 8],
    pub number: u16,
    pub position: Option<Position>,
    pub corrected: u8,
    pub weather: Weather,
}

/// Each half is an RS(156,132) word. The 48 check bytes are contiguous,
/// the data alternate. On air, the constant term comes first.
fn repair(b: &mut Payload) -> Option<u8> {
    let mut word = [0; 156];
    let mut count = 0;
    for lane in 0..2 {
        let start = 24 * lane;
        for i in 0..24 {
            word[155 - i] = b[start + i];
        }
        for i in 0..132 {
            word[131 - i] = b[48 + 2 * i + lane];
        }
        let n = Rs::decode_rs41(&mut word).ok()?;
        if n != 0 {
            count += n as u8;
            for i in 0..24 {
                b[start + i] = word[155 - i];
            }
            for i in 0..132 {
                b[48 + 2 * i + lane] = word[131 - i];
            }
        }
    }
    Some(count)
}

fn parse(b: &Payload, corrected: u8, rx: &mut Receiver) -> Option<Frame> {
    if b[48] != 0x0f || b[49] != 0x79 {
        return None;
    }
    let mut rest = &b[49..];
    let mut status = None;
    let mut position = None;
    let mut measurements = None;
    let mut gps_seen = false;
    while !rest.is_empty() {
        let kind = rest[0];
        let n = *rest.get(1)? as usize;
        let data = rest.get(2..2 + n)?;
        let check = u16::from_le_bytes(rest.get(2 + n..4 + n)?.try_into().ok()?);
        if n == 0 || crate::link::crc16(data) != check {
            return None;
        }
        match kind {
            0x79 => {
                if n != 40 || status.is_some() || !data[2..10].iter().all(u8::is_ascii_alphanumeric) {
                    return None;
                }
                status = Some(data);
            }
            0x7a | 0x7f => {
                if !matches!((kind, n), (0x7a, 42) | (0x7f, 27)) || measurements.replace(data).is_some() {
                    return None;
                }
            }
            0x7b => {
                if n != 21 || gps_seen {
                    return None;
                }
                gps_seen = true;
                position = gps(data);
            }
            _ => {}
        }
        rest = &rest[4 + n..];
    }
    let data = status?;
    let id = data[2..10].try_into().ok()?;
    let number = u16::from_le_bytes([data[0], data[1]]);
    let weather = rx.observe(id, data, measurements, position.map(|p| p.altitude));
    Some(Frame { id, number, position, corrected, weather })
}

fn gps(data: &[u8]) -> Option<Position> {
    let sats = data[18];
    let coord = |i| i32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as f32 * 0.01;
    let (x, y, z) = (coord(0), coord(4), coord(8));
    let p = sqrt(x * x + y * y);
    if !(4..=64).contains(&sats) || !(6.3e6..6.5e6).contains(&sqrt(p * p + z * z)) {
        return None;
    }
    const E2: f32 = 0.006_694_38;
    const A: f32 = 6_378_137.0;
    let mut lat = atan2(z, p * (1.0 - E2));
    for _ in 0..2 {
        let s = sin_cos(lat).0;
        lat = atan2(z + A * E2 * s / sqrt(1.0 - E2 * s * s), p);
    }
    // Project on the surface normal, avoiding division by zero at the poles.
    let (s, c) = sin_cos(lat);
    let altitude = p * c + z * s - A * sqrt(1.0 - E2 * s * s);
    if !(-1000.0..=60000.0).contains(&altitude) {
        return None;
    }
    Some(Position { lat: (deg(lat) * 1e7) as i32, lon: (deg(atan2(y, x)) * 1e7) as i32, altitude: altitude as i32, sats })
}

static WHITEN: [u8; 64] = [
    0x96, 0x83, 0x3E, 0x51, 0xB1, 0x49, 0x08, 0x98, 0x32, 0x05, 0x59, 0x0E, 0xF9, 0x44, 0xC6, 0x26, 0x21, 0x60, 0xC2, 0xEA, 0x79, 0x5D, 0x6D, 0xA1, 0x54, 0x69,
    0x47, 0x0C, 0xDC, 0xE8, 0x5C, 0xF1, 0xF7, 0x76, 0x82, 0x7F, 0x07, 0x99, 0xA2, 0x2C, 0x93, 0x7C, 0x30, 0x63, 0xF5, 0x10, 0x2E, 0x61, 0xD0, 0xBC, 0xB4, 0xB6,
    0x06, 0xAA, 0xF4, 0x23, 0x78, 0x6E, 0x3B, 0xAE, 0xBF, 0x7B, 0x4C, 0xC1,
];

const SYNC: u64 = 0x086d_5388_4469_481f;
const _: () = assert!(crate::decoders::RATE_HZ == 5 * 4800);

/// A five-sample symbol clock. Correct phase on transitions; sample the
/// filtered eye near its centre even when a symbol spans two DMA halves.
#[derive(Default)]
struct Clock {
    previous: f32,
    phase: f32,
    recent: u64,
    bits: u16,
    invert: u8,
}

impl Clock {
    fn sample(&mut self, value: f32, packet: &mut Payload) -> bool {
        let high = value > 0.0;
        self.phase += 1.0;
        if high != (self.previous > 0.0) {
            let since_edge = value / (value - self.previous);
            let mut delta = self.phase - since_edge;
            if delta > 2.5 {
                delta -= 5.0;
            }
            self.phase -= 0.13 * delta;
        }
        self.previous = value;
        if self.phase >= 5.0 {
            self.phase -= 5.0;
        }
        if !(2.0..3.0).contains(&self.phase) {
            return false;
        }
        self.recent = (self.recent << 1) | high as u64;
        if self.bits == 0 {
            let errors = self.recent ^ SYNC;
            // Count all 64 bits only on a plausible final byte.
            if (errors as u8).count_ones() <= 3 && errors.count_ones() <= 3 {
                self.invert = 0;
            } else if (!errors as u8).count_ones() <= 3 && (!errors).count_ones() <= 3 {
                self.invert = 0xff;
            } else {
                return false;
            }
            self.bits = 312 * 8;
        } else {
            self.bits -= 1;
            if self.bits & 7 == 0 {
                let i = 311 - self.bits as usize / 8;
                packet[i] = (self.recent as u8).reverse_bits() ^ self.invert ^ WHITEN[(i + 8) & 63];
                return self.bits == 0;
            }
        }
        false
    }
}

#[derive(Default)]
struct Filter {
    low: [f32; 2],
    last: f32,
    avg: f32,
    baseline: f32,
}

impl Filter {
    fn sample(&mut self, x: f32, strength: f32, rate: f32) -> f32 {
        // Compensate the two measured coupling poles (tools/bench-blade/rxdata.py).
        // Each section is (s + a)/(s + b), with finite DC gain.
        const K: f32 = core::f32::consts::PI / 24000.0;
        const B: f32 = K * 15.0;
        let mut y = x;
        for (z, hz) in self.low.iter_mut().zip([450.0, 220.0]) {
            let t = (y + *z) / (1.0 + B);
            *z = 2.0 * t - *z;
            y += (hz * strength * K - B) * t;
        }
        let v = (self.last + y) * 0.5;
        self.last = y;
        let decision = v + self.baseline;
        self.avg += 0.003 * (decision.abs() - self.avg);
        let target = if decision > 0.0 { self.avg } else { -self.avg };
        self.baseline += rate * (target - self.baseline);
        decision
    }
}

struct Reader {
    filter: Filter,
    clock: Clock,
    packet: Payload,
}

// The coupling varies between radios. Keep one eye per response and let FEC + CRC select a valid frame.
const PROFILES: [(f32, f32); 4] = [(0.95, 0.010), (0.80, 0.014), (1.22, 0.014), (0.55, 0.010)];
pub const CANDIDATES: usize = PROFILES.len();

pub struct Demod {
    readers: [Reader; CANDIDATES],
}

impl Demod {
    pub fn new() -> Self {
        Self { readers: core::array::from_fn(|_| Reader { filter: Filter::default(), clock: Clock::default(), packet: [0; 312] }) }
    }

    #[inline(never)]
    pub fn push(&mut self, samples: &[i16], mut got: impl FnMut(&Payload)) {
        for &x in samples {
            for (r, (gain, rate)) in self.readers.iter_mut().zip(PROFILES) {
                let y = r.filter.sample(x as f32, gain, rate);
                if r.clock.sample(y, &mut r.packet) {
                    got(&r.packet);
                } else if r.clock.bits == 0 && matches!(r.clock.recent, 0 | u64::MAX) {
                    // A DC step on retune can latch the slicer on one level. Reacquire after 64 identical bits.
                    r.filter.avg = 0.0;
                    r.filter.baseline = 0.0;
                }
            }
        }
    }
}

impl Default for Demod {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic sonde at the equator. Parity computed by polynomial division over GF(0x11d).
    fn clean() -> Payload {
        let mut b = [0; 312];
        b[..48].copy_from_slice(&[
            246, 120, 40, 189, 14, 58, 9, 180, 94, 52, 112, 196, 223, 113, 160, 14, 93, 247, 227, 170, 59, 125, 152, 124, 89, 41, 154, 194, 40, 75, 136, 102,
            204, 156, 105, 171, 6, 86, 139, 7, 111, 85, 64, 151, 223, 170, 155, 123,
        ]);
        b[48..53].copy_from_slice(&[15, 0x79, 40, 255, 255]);
        b[53..61].copy_from_slice(b"T1234567");
        b[91..95].copy_from_slice(&[0xd4, 0xcd, 0x7b, 21]);
        b[95..99].copy_from_slice(&637813700i32.to_le_bytes());
        b[113] = 9;
        b[116..120].copy_from_slice(&[0xf5, 0xbd, 0x76, 190]);
        b[310..].copy_from_slice(&[0xeb, 0x14]);
        b
    }

    #[test]
    fn separate_error_budgets_include_parity() {
        let b = clean();
        for n in 0..=12 {
            let mut damaged = b;
            for lane in 0..2 {
                for j in 0..n {
                    let i = if j < 2 { lane * 24 + j * 23 } else { 48 + lane + 2 * ((j - 2) * 131 / 9) };
                    damaged[i] ^= 31 + j as u8;
                }
            }
            let f = Receiver::default().decode(&mut damaged).unwrap();
            assert_eq!(damaged, b);
            assert_eq!((f.number, f.corrected), (65535, 2 * n as u8));
            let p = f.position.unwrap();
            assert_eq!((p.lat, p.lon, p.sats), (0, 0, 9));
            assert!(p.altitude.abs() <= 1);
        }
        let mut damaged = b;
        for i in 0..13 {
            damaged[49 + i * 2] ^= 1;
        }
        assert!(Receiver::default().decode(&mut damaged).is_none());
    }

    #[test]
    fn crc_bounds_and_no_fix() {
        for (i, v) in [(48, 0xf0), (49, 0x7b), (50, 255), (53, 0), (91, 0), (116, 0), (119, 191), (311, 0)] {
            let mut b = clean();
            b[i] = v;
            assert!(parse(&b, 0, &mut Receiver::default()).is_none(), "offset {i}");
        }
        let mut b = clean();
        b[95..116].fill(0);
        let crc = crate::link::crc16(&b[95..116]);
        b[116..118].copy_from_slice(&crc.to_le_bytes());
        assert_eq!(parse(&b, 0, &mut Receiver::default()).unwrap().position, None);
        b[103..107].copy_from_slice(&635675231i32.to_le_bytes());
        b[113] = 8;
        let pole = gps(&b[95..116]).unwrap();
        assert!((pole.lat - 900000000).abs() <= 128 && pole.altitude.abs() <= 2);
    }

    #[test]
    fn a_bad_trailing_block_cannot_seed_calibration() {
        let mut rx = Receiver::default();
        let mut b = clean();
        b[73] = 50;
        for page in [0, 1] {
            b[74] = page;
            let crc = crate::link::crc16(&b[51..91]);
            b[91..93].copy_from_slice(&crc.to_le_bytes());
            if page == 0 {
                b[311] ^= 1;
                assert!(parse(&b, 0, &mut rx).is_none());
                b[311] ^= 1;
            } else {
                assert_eq!(parse(&b, 0, &mut rx).unwrap().weather.pages, 1);
            }
        }
    }

    #[test]
    fn retune_recovers_from_a_saturated_slicer() {
        let mut d = Demod::new();
        for r in &mut d.readers {
            r.filter.avg = 20000.0;
            r.filter.baseline = 20000.0;
            r.clock.recent = 0x5555_5555_5555_5555;
        }
        d.push(&[0; 400], |_| panic!("no packet in silence"));
        for r in &d.readers {
            assert_eq!(r.filter.baseline, 0.0);
            assert_eq!(r.filter.avg, 0.0);
        }
    }

    #[test]
    fn both_polarities_across_dma_blocks() {
        for sign in [1, -1] {
            let b = clean();
            let mut d = Demod::new();
            let mut audio = [0; crate::audio::BLOCK_OUT];
            let mut n = 0;
            let mut seen = false;
            let mut low = [0.0; 2];
            let mut send = |high: bool| {
                for _ in 0..5 {
                    let mut x = if high { 5000.0 } else { -5000.0 };
                    for (state, k) in low.iter_mut().zip([0.111, 0.056]) {
                        *state += k * (x - *state);
                        x -= *state;
                    }
                    audio[n] = sign * x as i16;
                    n += 1;
                    if n == audio.len() {
                        d.push(&audio, |raw| {
                            let mut p = *raw;
                            seen |= Receiver::default().decode(&mut p).is_some();
                        });
                        n = 0;
                    }
                }
            };
            for i in 0..320 {
                send(i & 1 == 0);
            }
            for i in (0..64).rev() {
                send(SYNC >> i & 1 != 0);
            }
            for (j, v) in b.iter().enumerate() {
                let wire = *v ^ WHITEN[(j + 8) & 63];
                for k in 0..8 {
                    send(wire >> k & 1 != 0);
                }
            }
            for _ in 0..48 {
                send(false);
            }
            assert!(seen);
        }
    }
}
