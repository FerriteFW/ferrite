//! SONDE-1 (local build): Vaisala RS41 radiosonde frames, as the BK4829's own FSK modem hands them over.
//!
//! The RS41 sends 4800 baud GFSK on 400-406 MHz: a frame each second, 320 bytes, each byte least significant bit
//! first, the whole frame (its 8-byte header too) XOR-whitened with a 64-byte mask. The chip's modem reads bits most
//! significant first and finds a 4-byte sync word; it is given the header's last four bytes as they come off the air
//! ([`SYNC`]), so the 312 bytes after them are the frame's bytes 8 to 319 with their bit order reversed ([`LEN`]).
//! A sync found inverted (the chip says so) means every bit is: [`frame`] takes that too.
//!
//! The frame after the header: 48 bytes of Reed-Solomon check (not used here: each block has its own CRC), the
//! frame type, then blocks: an id byte, a length byte, the data and a CRC-16/CCITT (0x1021, from 0xFFFF) over the
//! data, little-endian. The blocks read: 0x79 status (frame number, serial), 0x7C GPS time (week, time of week),
//! 0x7B position (ECEF in cm, velocity in cm/s, satellites). Written from the RS41's published frame description
//! (the frame layout as documented by the radiosonde community); no decoder's code is in here.

use crate::sat::fmath::{atan2, deg, sin_cos, sqrt};

/// The sync word the modem looks for: the header's bytes 4-7 (0x22 0x96 0x12 0xF8 on the air) in the modem's bit
/// order.
pub const SYNC: [u8; 4] = [0x44, 0x69, 0x48, 0x1F];
/// The bytes after the sync: the rest of a standard frame.
pub const LEN: usize = 312;
/// The symbol rate.
pub const BAUD: u16 = 4800;
/// A standard frame's length, its header included.
const FRAME: usize = 320;
/// Where the first block is (the frame type byte just before it).
const BLOCKS: usize = 57;

/// The whitening mask (the frame's byte i is XORed with `MASK[i % 64]`).
pub static MASK: [u8; 64] = [
    0x96, 0x83, 0x3E, 0x51, 0xB1, 0x49, 0x08, 0x98, 0x32, 0x05, 0x59, 0x0E, 0xF9, 0x44, 0xC6, 0x26, //
    0x21, 0x60, 0xC2, 0xEA, 0x79, 0x5D, 0x6D, 0xA1, 0x54, 0x69, 0x47, 0x0C, 0xDC, 0xE8, 0x5C, 0xF1, //
    0xF7, 0x76, 0x82, 0x7F, 0x07, 0x99, 0xA2, 0x2C, 0x93, 0x7C, 0x30, 0x63, 0xF5, 0x10, 0x2E, 0x61, //
    0xD0, 0xBC, 0xB4, 0xB6, 0x06, 0xAA, 0xF4, 0x23, 0x78, 0x6E, 0x3B, 0xAE, 0xBF, 0x7B, 0x4C, 0xC1,
];

/// SONDE-5 (local build): the modem set-ups tried in the field (\* on the Sondes page), as nothing yet tells which
/// the BK4829 wants: its bit order (most significant first: the sync is the header's last bytes bit-reversed; least
/// significant first: the bytes as sent), and its receive bandwidth (REG_58 bits 3:1: stock's 2400 set-up, or the
/// widest). The REG_58 value, the sync, whether the bytes come least significant bit first.
pub const VARIANTS: [(u16, [u8; 4], bool); 4] = [
    (0x00C8, SYNC, false),
    (0x00C8, [0x22, 0x96, 0x12, 0xF8], true),
    (0x00CE, SYNC, false),
    (0x00CE, [0x22, 0x96, 0x12, 0xF8], true),
];

/// SONDE-7: [`Raw::variant`] for a frame from the audio decoder (its bytes in the modem's order).
pub const AUDIO: u8 = 0xFF;

/// A frame as the modem gave it, on its way from the Radio task to the UI task: the 312 bytes after the sync, whether
/// the sync was found inverted, and the frequency it came on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Raw {
    pub bytes: [u8; LEN],
    pub inv: bool,
    pub freq: crate::freq::Freq10,
    /// SONDE-5: the set-up it came with (an index into [`VARIANTS`]).
    pub variant: u8,
}

/// SONDE-1: the band the RS41s use: the modem is set up only on a slot tuned inside it.
pub static BAND: core::ops::RangeInclusive<crate::freq::Freq10> = 40_000_000..=40_600_000;

/// What a frame told: the sonde's serial, the frame number, and (when its blocks checked) the GPS time and the
/// position: degrees x 1e7, metres above the ellipsoid, the climb and ground speed in cm/s, the course in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Fix {
    pub serial: [u8; 8],
    pub frame: u16,
    /// GPS week and time of week (ms); week 0: no time block.
    pub week: u16,
    pub tow_ms: u32,
    /// Whether the position block checked.
    pub pos: bool,
    pub lat_e7: i32,
    pub lon_e7: i32,
    pub alt_m: i32,
    pub climb_cms: i16,
    pub speed_cms: u16,
    pub course: u16,
    pub sats: u8,
    /// The status block's piece of the calibration (51 pieces of 16 bytes, one a frame, round), and the
    /// temperature sensor's three counts (the sensor, the two reference resistors) from the measurement block.
    pub cal: Option<(u8, [u8; 16])>,
    pub meas: Option<[u32; 3]>,
}

/// SONDE-2 (local build): the calibration pieces the temperature needs (3 to 6: the reference resistors, the
/// sensor's polynomial and its correction; about a minute to gather, a piece a second in a round of 51), kept per
/// sonde.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Calib {
    pub serial: [u8; 8],
    pub bytes: [u8; 32],
    pub have: u8,
}

impl Default for Calib {
    fn default() -> Self {
        Calib { serial: [0; 8], bytes: [0; 32], have: 0 }
    }
}

impl Calib {
    const FIRST: u8 = 3;
    const PIECES: u8 = 4;
    const OFFSETS: [usize; 8] = [61, 65, 77, 81, 85, 89, 93, 97];

    pub fn take(&mut self, f: &Fix) {
        if f.serial != self.serial {
            *self = Calib { serial: f.serial, ..Default::default() };
        }

        if let Some((k, b)) = f.cal {
            if (Self::FIRST..Self::FIRST + Self::PIECES).contains(&k) {
                let base = k as usize * 16;

                for (i, &offset) in Self::OFFSETS.iter().enumerate() {
                    for j in 0..4 {
                        let absolute = offset + j;
                        if absolute >= base && absolute < base + 16 {
                            self.bytes[i * 4 + j] = b[absolute - base];
                        }
                    }
                }

                self.have |= 1 << (k - Self::FIRST);
            }
        }
    }

    pub fn ready(&self) -> bool {
        self.have == (1 << Self::PIECES) - 1
    }

    fn float(&self, at: usize) -> f32 {
        let i = Self::OFFSETS.iter()
            .position(|&offset| offset == at)
            .expect("unknown calibration offset") * 4;

        f32::from_le_bytes([
            self.bytes[i],
            self.bytes[i + 1],
            self.bytes[i + 2],
            self.bytes[i + 3],
        ])
    }

    pub fn temperature(&self, m: [u32; 3]) -> Option<f32> {
        if !self.ready() {
            return None;
        }

        let (rf1, rf2) = (self.float(61), self.float(65));
        let p = [self.float(77), self.float(81), self.float(85)];
        let c = [self.float(89), self.float(93), self.float(97)];
        let (f, f1, f2) = (m[0] as f32, m[1] as f32, m[2] as f32);

        if f2 == f1 || rf2 == rf1 {
            return None;
        }

        let g = (f2 - f1) / (rf2 - rf1);
        let rb = (f1 * rf2 - f2 * rf1) / (f2 - f1);
        let r = (f / g - rb) * c[0];
        let t = (p[0] + p[1] * r + p[2] * r * r + c[1]) * (1.0 + c[2]);

        (-120.0..60.0).contains(&t).then_some(t)
    }
}

/// CRC-16/CCITT-FALSE.
pub fn crc16(data: &[u8]) -> u16 {
    let mut c: u16 = 0xFFFF;
    for &b in data {
        c ^= (b as u16) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 { c << 1 ^ 0x1021 } else { c << 1 };
        }
    }
    c
}

fn le16(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn le32(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// The frame's bytes 8-319 from the modem's (bit order reversed unless the modem reads least significant first,
/// inverted if the sync was, de-whitened).
pub fn unwhiten(raw: &[u8; LEN], inverted: bool) -> [u8; LEN] {
    unwhiten_as(raw, inverted, false)
}

/// [`unwhiten`] for a modem reading either bit order.
pub fn unwhiten_as(raw: &[u8; LEN], inverted: bool, lsb: bool) -> [u8; LEN] {
    let mut f = [0u8; LEN];
    for (i, (o, &b)) in f.iter_mut().zip(raw).enumerate() {
        let b = if inverted { !b } else { b };
        *o = if lsb { b } else { b.reverse_bits() } ^ MASK[(i + 8) % MASK.len()];
    }
    f
}

/// A frame from the modem's bytes: None when its status block (the serial) doesn't check.
pub fn frame(raw: &[u8; LEN], inverted: bool) -> Option<Fix> {
    frame_as(raw, inverted, false)
}

/// [`frame`] for a modem reading either bit order (SONDE-5).
pub fn frame_as(raw: &[u8; LEN], inverted: bool, lsb: bool) -> Option<Fix> {
    let f = unwhiten_as(raw, inverted, lsb);
    let at = |i: usize| i - 8; // the frame's byte i in `f`
    let mut fix = Fix::default();
    let mut status = false;
    let mut i = BLOCKS;
    while i + 2 <= FRAME {
        let id = f[at(i)];
        let len = f[at(i + 1)] as usize;
        if i + 2 + len + 2 > FRAME {
            break;
        }
        let d = &f[at(i + 2)..at(i + 2 + len)];
        let ok = crc16(d) == le16(&f, at(i + 2 + len));
        if ok {
            match id {
                0x79 if len >= 10 => {
                    fix.frame = le16(d, 0);
                    fix.serial.copy_from_slice(&d[2..10]);
                    status = fix.serial.iter().all(|c| c.is_ascii_alphanumeric());
                    if len >= 40 && d[23] < 51 {
                        let mut b = [0u8; 16];
                        b.copy_from_slice(&d[24..40]);
                        fix.cal = Some((d[23], b));
                    }
                }
                0x7A if len >= 9 => {
                    let u3 = |k: usize| d[k] as u32 | (d[k + 1] as u32) << 8 | (d[k + 2] as u32) << 16;
                    fix.meas = Some([u3(0), u3(3), u3(6)]);
                }
                0x7C if len >= 6 => {
                    fix.week = le16(d, 0);
                    fix.tow_ms = le32(d, 2);
                }
                0x7B if len >= 19 => {
                    let x = le32(d, 0) as i32;
                    let y = le32(d, 4) as i32;
                    let z = le32(d, 8) as i32;
                    let v = [le16(d, 12) as i16, le16(d, 14) as i16, le16(d, 16) as i16];
                    fix.sats = d[18];
                    fix.pos = place(&mut fix, [x, y, z], v);
                }
                _ => {}
            }
        } else if id == 0x79 {
            return None; // the status block is the frame's name: a damaged one isn't worth showing
        }
        i += 2 + len + 2;
    }
    status.then_some(fix)
}

/// ECEF (cm) to latitude, longitude and height (WGS84, Bowring's formula), and the velocity (cm/s, ECEF) to climb,
/// ground speed and course. False for a position off the Earth (a zero fix).
fn place(fix: &mut Fix, p: [i32; 3], v: [i16; 3]) -> bool {
    const A: f32 = 6_378_137.0;
    const B: f32 = 6_356_752.3;
    let e2 = 1.0 - (B * B) / (A * A);
    let ep2 = (A * A) / (B * B) - 1.0;
    let (x, y, z) = (p[0] as f32 / 100.0, p[1] as f32 / 100.0, p[2] as f32 / 100.0);
    let r = sqrt(x * x + y * y);
    if !(6.0e6..7.0e6).contains(&sqrt(r * r + z * z)) {
        return false;
    }
    let th = atan2(z * A, r * B);
    let (st, ct) = sin_cos(th);
    let lat = atan2(z + ep2 * B * st * st * st, r - e2 * A * ct * ct * ct);
    let lon = atan2(y, x);
    let (sl, cl) = sin_cos(lat);
    let n = A / sqrt(1.0 - e2 * sl * sl);
    let alt = r / cl - n;
    fix.lat_e7 = (deg(lat) * 1.0e7) as i32;
    fix.lon_e7 = (deg(lon) * 1.0e7) as i32;
    fix.alt_m = alt as i32;
    // velocity: east, north, up
    let (so, co) = sin_cos(lon);
    let (vx, vy, vz) = (v[0] as f32, v[1] as f32, v[2] as f32);
    let ve = -so * vx + co * vy;
    let vn = -sl * co * vx - sl * so * vy + cl * vz;
    let vu = cl * co * vx + cl * so * vy + sl * vz;
    fix.climb_cms = vu as i16;
    fix.speed_cms = sqrt(ve * ve + vn * vn) as u16;
    let c = deg(atan2(ve, vn));
    fix.course = (if c < 0.0 { c + 360.0 } else { c }) as u16 % 360;
    true
}

/// SONDE-7 (local build): RS41 frames from the receive audio (the FM discriminator at [`crate::decoders::RATE_HZ`],
/// the chip's 300 Hz high-pass and de-emphasis off, its 3.1 kHz wall left: 4800 baud GFSK keeps its fundamental under
/// it). A short low-pass takes the noise off; then [`LANES`] slicers read the same audio, each with its bit clock
/// (following the zero crossings), a 32-bit register watching for the sync both ways up, then the 312 bytes, handed
/// over as the modem would ([`Raw`]'s order: most significant bit first).
///
/// SONDE-12 (the owner, Nov 27, 2026: an RS41 on the air, the sync now and then, never a frame): something on the
/// way from the chip to the ADC still takes the low end off (a high-pass the data set-up doesn't reach: the audio
/// path's coupling). On a real RS41 recording (radiosonde_auto_rx's test sample, FM-demodulated, 3.1 kHz wall)
/// a first-order 300 Hz high-pass left the plain slicer 0 frames of 39 (the low end of long runs gone, the level
/// wanders off the threshold). Two lanes put it back (decision feedback): the low-pass of the levels already
/// decided, at 60 and 100 Hz, added to the audio before the threshold; one lane keeps the plain slicer (its own DC
/// average: best with no high-pass, and off-tune). A frame goes out from the lane that reads it whole (its blocks'
/// CRCs), once; a frame no lane reads goes out from the plain lane only (the page counts it).
pub struct Audio {
    /// SONDE-13: the board's two coupling high-passes undone (each `s/(s+a)` by `(s+a)/(s+b)`).
    undo: [Undo; 2],
    /// The short low-passes: the audio as it came, and undone.
    lp: [f32; 2],
    lanes: [Lane; LANES],
    /// The last frame read whole, by its number (the same frame from another lane isn't handed twice).
    last: Option<u16>,
}

/// SONDE-13 (Nov 27, 2026): the board's coupling between the BK4829 and the ADC, measured by Ferrite's bench
/// (`tools/bench-blade/rxdata.py`: two first-order high-passes, 450 and 220 Hz, within 1 dB of the measured low
/// end; "no register moves it", `clean_body.html`). On the real RS41 recording through that pair every slicer read
/// 0 frames of 39; undone (each pole moved to [`UNDO_TO_HZ`], as rxdata.py's `hp` does) 39 of 39.
pub const BOARD_HP_HZ: [f32; 2] = [450.0, 220.0];
/// Where the undone poles go: low enough for 4800 Bd's runs, high enough to keep DC and hum out.
pub const UNDO_TO_HZ: f32 = 15.0;
/// How much of the measured coupling is undone: under the measurement, so a board that couples a little lower isn't
/// overdone (the 60 Hz feedback lane takes what's left). Real RS41, 40 s, 39 frames, at 1.0: the measured board 39,
/// -25 % 2; at 0.85: the board 39, -25 % 39, +25 % 39, +50 % 39 (-50 %: 8).
pub const UNDO_SHARE: f32 = 0.85;

/// One first-order section `(s+a)/(s+b)`, by the bilinear transform at the decoder's rate.
struct Undo {
    b0: f32,
    b1: f32,
    a1: f32,
    x1: f32,
    y1: f32,
}

impl Undo {
    const fn new(rate_hz: u32, from_hz: f32) -> Self {
        let k = 2.0 * rate_hz as f32;
        let wa = 2.0 * core::f32::consts::PI * from_hz;
        let wb = 2.0 * core::f32::consts::PI * UNDO_TO_HZ;
        let d = k + wb;
        Undo { b0: (k + wa) / d, b1: (wa - k) / d, a1: (wb - k) / d, x1: 0.0, y1: 0.0 }
    }

    fn step(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 - self.a1 * self.y1;
        (self.x1, self.y1) = (x, y);
        y
    }
}

/// SONDE-12/13: the slicers: plain on the undone audio, decision feedback at 60 Hz on it (what's left of the low end past
/// SONDE-13's undoing), then plain and decision feedback at 100 Hz on the audio as it came (a board whose coupling
/// isn't the measured one's: a single high-pass, or none).
pub const LANES: usize = 4;
/// SONDE-13: each lane's audio (0 as it came, 1 the board's coupling undone) and its feedback (0: plain).
const LANE_INPUT: [usize; LANES] = [1, 1, 0, 0];
const FEEDBACK_HZ: [f32; LANES] = [0.0, 60.0, 0.0, 100.0];

struct Lane {
    spb: f32,
    /// The plain lane's DC average (the tuning offset).
    dc: f32,
    /// The feedback: the low-pass of the decided levels, its rate (0: the plain lane) and the level's size.
    base: f32,
    kb: f32,
    amp: f32,
    phase: f32,
    last: bool,
    sr: u32,
    taking: bool,
    inv: bool,
    n: usize,
    acc: u8,
    k: u8,
    buf: [u8; LEN],
}

impl Lane {
    const fn new(rate_hz: u32, fb_hz: f32) -> Self {
        // one pole at fb_hz: 1 - exp(-2 pi f / rate), close enough as 2 pi f / rate this far below the rate
        let kb = 2.0 * core::f32::consts::PI * fb_hz / rate_hz as f32;
        Lane { spb: rate_hz as f32 / BAUD as f32, dc: 0.0, base: 0.0, kb, amp: 1000.0, phase: 0.0, last: false, sr: 0, taking: false, inv: false, n: 0, acc: 0, k: 0, buf: [0; LEN] }
    }

    /// One low-passed sample; a whole frame read: Some(whether its sync came inverted).
    fn push(&mut self, s: f32) -> Option<bool> {
        let y = if self.kb == 0.0 {
            self.dc += (s - self.dc) * 0.001;
            s - self.dc
        } else {
            s + self.base
        };
        let bit = y > 0.0;
        if self.kb != 0.0 {
            self.amp += (y.abs() - self.amp) * 0.002;
            let level = if bit { self.amp } else { -self.amp };
            self.base += (level - self.base) * self.kb;
        }
        let half = self.spb / 2.0;
        if bit != self.last {
            // a crossing: the bit edge belongs at phase 0
            let err = if self.phase > half { self.phase - self.spb } else { self.phase };
            self.phase -= err * 0.3;
            self.last = bit;
        }
        self.phase += 1.0;
        let mut done = None;
        if self.phase >= half && self.phase - 1.0 < half {
            let b = bit as u8;
            if !self.taking {
                self.sr = self.sr << 1 | b as u32;
                let sync = u32::from_be_bytes(SYNC);
                if self.sr == sync || self.sr == !sync {
                    (self.taking, self.inv, self.n, self.k, self.acc) = (true, self.sr != sync, 0, 0, 0);
                }
            } else {
                self.acc = self.acc << 1 | b;
                self.k += 1;
                if self.k == 8 {
                    self.buf[self.n] = self.acc;
                    (self.n, self.k) = (self.n + 1, 0);
                    if self.n == LEN {
                        done = Some(self.inv);
                        (self.taking, self.sr) = (false, 0);
                    }
                }
            }
        }
        if self.phase >= self.spb {
            self.phase -= self.spb;
        }
        done
    }
}

impl Audio {
    pub const fn new(rate_hz: u32) -> Self {
        Audio {
            undo: [Undo::new(rate_hz, BOARD_HP_HZ[0] * UNDO_SHARE), Undo::new(rate_hz, BOARD_HP_HZ[1] * UNDO_SHARE)],
            lp: [0.0; 2],
            lanes: [
                Lane::new(rate_hz, FEEDBACK_HZ[0]),
                Lane::new(rate_hz, FEEDBACK_HZ[1]),
                Lane::new(rate_hz, FEEDBACK_HZ[2]),
                Lane::new(rate_hz, FEEDBACK_HZ[3]),
            ],
            last: None,
        }
    }

    /// One sample; `out` gets each frame (its bytes, and whether the sync came inverted).
    pub fn push(&mut self, x: i16, mut out: impl FnMut(&[u8; LEN], bool)) {
        let raw = x as f32;
        let mut und = raw;
        for u in &mut self.undo {
            und = u.step(und);
        }
        self.lp[0] += (raw - self.lp[0]) * 0.7;
        self.lp[1] += (und - self.lp[1]) * 0.7;
        for i in 0..LANES {
            let Some(inv) = self.lanes[i].push(self.lp[LANE_INPUT[i]]) else { continue };
            let buf = self.lanes[i].buf;
            match frame(&buf, inv) {
                Some(f) if self.last == Some(f.frame) => {} // another lane handed this one over
                Some(f) => {
                    self.last = Some(f.frame);
                    out(&buf, inv);
                }
                None if i == 0 => out(&buf, inv), // the undone plain lane's misses: the page counts them
                None => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The header de-whitens to the RS41's known header (0x86 0x35 0xF4 0x40 0x93 0xDF 0x1A 0x60).
    #[test]
    fn header_and_mask() {
        let air = [0x10u8, 0xB6, 0xCA, 0x11, 0x22, 0x96, 0x12, 0xF8];
        let plain: [u8; 8] = core::array::from_fn(|i| air[i] ^ MASK[i]);
        assert_eq!(plain, [0x86, 0x35, 0xF4, 0x40, 0x93, 0xDF, 0x1A, 0x60]);
        let modem: [u8; 4] = core::array::from_fn(|i| air[4 + i].reverse_bits());
        assert_eq!(modem, SYNC);
    }

    #[test]
    fn crc() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    /// A built frame reads back: serial, frame number, time, position (Paris-ish) and climb.
    #[test]
    fn built_frame_reads_back() {
        let mut f = [0u8; FRAME];
        f[56] = 0x0F;
        let mut i = BLOCKS;
        let mut put = |f: &mut [u8; FRAME], id: u8, d: &[u8]| {
            f[i] = id;
            f[i + 1] = d.len() as u8;
            f[i + 2..i + 2 + d.len()].copy_from_slice(d);
            let c = crc16(d).to_le_bytes();
            f[i + 2 + d.len()..i + 4 + d.len()].copy_from_slice(&c);
            i += 4 + d.len();
        };
        let mut st = [0u8; 40];
        st[..2].copy_from_slice(&1234u16.to_le_bytes());
        st[2..10].copy_from_slice(b"T1234567");
        put(&mut f, 0x79, &st);
        let mut t = [0u8; 30];
        t[..2].copy_from_slice(&2400u16.to_le_bytes());
        t[2..6].copy_from_slice(&3_600_000u32.to_le_bytes());
        put(&mut f, 0x7C, &t);
        // 48.85 N, 2.35 E, 10 000 m, climbing 5 m/s: ECEF from the same ellipsoid
        let (lat, lon, h) = (48.85f64.to_radians(), 2.35f64.to_radians(), 10_000.0f64);
        let (a, e2) = (6_378_137.0f64, 0.006_694_38f64);
        let n = a / (1.0 - e2 * lat.sin().powi(2)).sqrt();
        let x = (n + h) * lat.cos() * lon.cos();
        let y = (n + h) * lat.cos() * lon.sin();
        let z = (n * (1.0 - e2) + h) * lat.sin();
        let up = 500.0f64;
        let mut p = [0u8; 21];
        for (k, c) in [x, y, z].iter().enumerate() {
            p[k * 4..k * 4 + 4].copy_from_slice(&((c * 100.0) as i32).to_le_bytes());
        }
        let v = [up * lat.cos() * lon.cos(), up * lat.cos() * lon.sin(), up * lat.sin()];
        for (k, c) in v.iter().enumerate() {
            p[12 + k * 2..14 + k * 2].copy_from_slice(&(*c as i16).to_le_bytes());
        }
        p[18] = 9;
        put(&mut f, 0x7B, &p);
        // whiten, to the modem's order
        let mut raw = [0u8; LEN];
        for k in 0..LEN {
            raw[k] = (f[k + 8] ^ MASK[(k + 8) % 64]).reverse_bits();
        }
        for inv in [false, true] {
            let r = if inv { raw.map(|b| !b) } else { raw };
            let fx = frame(&r, inv).expect("reads");
            assert_eq!((&fx.serial, fx.frame, fx.week, fx.tow_ms, fx.sats), (b"T1234567", 1234, 2400, 3_600_000, 9));
            assert!(fx.pos);
            assert!((fx.lat_e7 - 488_500_000).abs() < 2_000, "{}", fx.lat_e7);
            assert!((fx.lon_e7 - 23_500_000).abs() < 2_000, "{}", fx.lon_e7);
            assert!((fx.alt_m - 10_000).abs() < 15, "{}", fx.alt_m);
            assert!((fx.climb_cms - 500).abs() < 5, "{}", fx.climb_cms);
        }
        raw[100] ^= 0xFF;
        assert!(frame(&raw, false).is_some_and(|f| !f.pos || f.serial == *b"T1234567"), "a damaged block alone");
    }

    /// SONDE-7: a frame sent as audio (preamble, header, the frame; NRZ at 4800 baud, low-passed under 3 kHz, noise,
    /// a DC offset, either polarity) reads back through [`Audio`].
    #[test]
    fn audio_reads_a_frame() {
        // the frame: header + a status block, whitened, on the air least significant bit first
        let mut f = [0u8; FRAME];
        f[..8].copy_from_slice(&[0x86, 0x35, 0xF4, 0x40, 0x93, 0xDF, 0x1A, 0x60]);
        f[56] = 0x0F;
        let mut st = [0u8; 40];
        st[..2].copy_from_slice(&42u16.to_le_bytes());
        st[2..10].copy_from_slice(b"S2345678");
        f[57] = 0x79;
        f[58] = 40;
        f[59..99].copy_from_slice(&st);
        f[99..101].copy_from_slice(&crc16(&st).to_le_bytes());
        let air: std::vec::Vec<u8> = f.iter().enumerate().map(|(i, &b)| b ^ MASK[i % 64]).collect();
        let mut bits = std::vec::Vec::new();
        for _ in 0..40 {
            bits.extend_from_slice(&[0u8, 1]);
        }
        for &b in &air {
            for i in 0..8 {
                bits.push(b >> i & 1);
            }
        }
        bits.extend(core::iter::repeat_n(0u8, 40));
        for inv in [false, true] {
            let rate = 24_000.0f32;
            let spb = rate / 4800.0 * 1.002; // a clock a little off
            let mut y = std::vec::Vec::new();
            let mut v = 0.0f32;
            let mut seed = 12345u32;
            for k in 0..(bits.len() as f32 * spb) as usize {
                let b = bits[(k as f32 / spb) as usize];
                let target = if (b == 1) != inv { 8000.0 } else { -8000.0 };
                v += (target - v) * 0.45; // a low-pass about 3 kHz
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let noise = ((seed >> 16) as f32 / 65536.0 - 0.5) * 3000.0;
                y.push((v + noise + 1500.0) as i16);
            }
            let mut a = Audio::new(24_000);
            let mut got = None;
            for &x in &y {
                a.push(x, |raw, i| got = frame(raw, i));
            }
            let fx = got.expect("read");
            assert_eq!((&fx.serial, fx.frame), (b"S2345678", 42));
        }
    }

    /// SONDE-12/13: a whole frame sent as on the air (header and whitened bytes least significant bit first, 4800
    /// baud, shaped, the chip's 3.1 kHz wall, at 24 000 samples/s) reads back, both ways up. The coupling cases are
    /// checked on a real RS41 recording instead (tests/sonde_iq.rs): this synthetic frame, mostly padding, doesn't
    /// stand for one through a high-pass.
    #[test]
    fn gfsk_audio_frame_reads_back() {
        let mut f = [0u8; FRAME];
        f[56] = 0x0F;
        let mut st = [0u8; 40];
        st[..2].copy_from_slice(&4321u16.to_le_bytes());
        st[2..10].copy_from_slice(b"S7654321");
        f[BLOCKS] = 0x79;
        f[BLOCKS + 1] = 40;
        f[BLOCKS + 2..BLOCKS + 42].copy_from_slice(&st);
        let c = crc16(&st).to_le_bytes();
        f[BLOCKS + 42..BLOCKS + 44].copy_from_slice(&c);
        let air: std::vec::Vec<u8> = (0..FRAME).map(|k| f[k] ^ MASK[k % 64]).collect();
        let head = [0x86u8, 0x35, 0xF4, 0x40, 0x93, 0xDF, 0x1A, 0x60];
        let mut bits = std::vec::Vec::new();
        for _ in 0..320 {
            bits.push(bits.len() as u8 & 1); // preamble (an RS41 sends 40 bytes of it)
        }
        for (k, &b) in air.iter().enumerate() {
            let b = if k < 8 { head[k] ^ MASK[k] } else { b };
            for j in 0..8 {
                bits.push(b >> j & 1);
            }
        }
        for _ in 0..200 {
            bits.push(0);
        }
        let spb = 24_000.0 / 4800.0;
        let n = (bits.len() as f32 * spb) as usize;
        let mut sm = 0.0f32;
        let k = 1.0 - (-2.0 * core::f32::consts::PI * 3100.0 / 24_000.0).exp();
        let mut wall = [0.0f32; 4];
        let tone: std::vec::Vec<f32> = (0..n)
            .map(|i| {
                let b = bits[(i as f32 / spb) as usize];
                sm += ((if b == 1 { 8000.0 } else { -8000.0 }) - sm) * 0.45;
                let mut y = sm;
                for w in &mut wall {
                    *w += (y - *w) * k;
                    y = *w;
                }
                y
            })
            .collect();
        for sign in [1.0f32, -1.0] {
            let mut a = Audio::new(24_000);
            let mut got = None;
            for &v in &tone {
                a.push((v * sign) as i16, |raw, inv| {
                    if let Some(fx) = frame(raw, inv) {
                        got = Some((fx.serial, fx.frame));
                    }
                });
            }
            assert_eq!(got, Some((*b"S7654321", 4321)), "sign {sign}");
        }
    }

}

#[cfg(test)]
mod vdp_calib_regression_tests {
    use super::*;

    #[test]
    fn compact_calibration_preserves_coefficients_out_of_order() {
        const OFFSETS: [usize; 8] =
            [61, 65, 77, 81, 85, 89, 93, 97];

        let serial = *b"RS410001";
        let mut original = [0u8; 64];

        for (i, byte) in original.iter_mut().enumerate() {
            *byte = (i as u8).wrapping_mul(17).wrapping_add(3);
        }

        let mut cal = Calib::default();

        for k in [6u8, 4, 3, 5] {
            let mut fix = Fix::default();
            fix.serial = serial;

            let mut block = [0u8; 16];
            let start = (k as usize - 3) * 16;
            block.copy_from_slice(&original[start..start + 16]);

            fix.cal = Some((k, block));
            cal.take(&fix);
        }

        assert!(cal.ready());

        for (i, offset) in OFFSETS.iter().enumerate() {
            let start = offset - 48;

            assert_eq!(
                &cal.bytes[i * 4..i * 4 + 4],
                &original[start..start + 4],
                "coefficient {i} incorrect"
            );
        }

        let mut other = Fix::default();
        other.serial = *b"RS410002";
        cal.take(&other);

        assert!(!cal.ready());
        assert_eq!(cal.have, 0);
        assert_eq!(cal.serial, other.serial);
    }
}
