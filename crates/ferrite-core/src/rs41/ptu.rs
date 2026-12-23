//! RS41-SG/SGP calibration. Only the 50 fixed pages participate in the configuration CRC.
//! Field map: bazjo/RS41_Decoding. PTU results checked against Project Horus rs41mod --ptu2.
use super::{parse, repair, Frame, Payload};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Weather {
    pub pages: u8,
    pub barometer: bool,
    /// Air temperature in tenths of a degree Celsius.
    pub temperature: Option<i16>,
    /// Relative humidity in tenths of a percent.
    pub humidity: Option<i16>,
    /// Barometer reading in tenths of a hPa. Absent on the SG.
    pub pressure: Option<i16>,
}

const PAGES: u8 = 50;
const FULL: u64 = (1 << PAGES) - 1;

impl Weather {
    pub fn ready(self) -> bool {
        self.pages == PAGES
    }
}

pub struct Receiver {
    id: [u8; 8],
    seen: u64,
    cal: [u8; 800],
}

impl Default for Receiver {
    fn default() -> Self {
        Self { id: [0; 8], seen: 0, cal: [0; 800] }
    }
}

impl Receiver {
    pub fn reset(&mut self) {
        self.seen = 0;
    }

    /// The packet may be partly repaired on error. Never accumulate a page before all block CRCs pass.
    #[inline(never)]
    pub fn decode(&mut self, b: &mut Payload) -> Option<Frame> {
        let corrected = repair(b)?;
        parse(b, corrected, self)
    }

    fn collect(&mut self, id: [u8; 8], status: &[u8]) {
        if self.id != id {
            self.reset();
            self.id = id;
        }
        let page = status[23];
        if page > PAGES || status[22] != PAGES {
            self.reset();
            return;
        }
        if page == PAGES {
            return; // Variable counters, outside the calibration CRC.
        }
        let mask = 1u64 << page;
        let i = page as usize * 16;
        let data = &status[24..40];
        if self.seen & mask != 0 {
            if &self.cal[i..i + 16] == data {
                return;
            }
            // A reconfigured sonde must not keep any pages from its previous calibration.
            self.reset();
        }
        self.cal[i..i + 16].copy_from_slice(data);
        self.seen |= mask;
        if self.seen == FULL && crate::link::crc16(&self.cal[2..]) != u16::from_le_bytes([self.cal[0], self.cal[1]]) {
            self.reset();
        }
    }

    pub(super) fn observe(&mut self, id: [u8; 8], status: &[u8], data: Option<&[u8]>, altitude: Option<i32>) -> Weather {
        self.collect(id, status);
        let mut w = Weather { pages: self.seen.count_ones() as u8, ..Weather::default() };
        if !w.ready() {
            return w;
        }
        w.barometer = &self.cal[536..544] == b"RS41-SGP";
        let Some(m) = data else { return w };
        let temp = self.thermometer(m, 77);
        let pressure = if w.barometer && m.len() == 42 { self.pressure(m) } else { None };
        w.temperature = temp.map(tenths);
        w.pressure = pressure.map(tenths);
        // An SG has no pressure transducer. Use ISA only inside the humidity compensation.
        let compensation = pressure.or_else(|| altitude.and_then(isa));
        w.humidity = self.humidity(m, temp, compensation).map(tenths);
        w
    }

    fn coef(&self, n: usize) -> f32 {
        f32::from_le_bytes([self.cal[n], self.cal[n + 1], self.cal[n + 2], self.cal[n + 3]])
    }

    fn polynomial(&self, offset: usize, n: usize, x: f32) -> f32 {
        (0..n).rev().fold(0.0, |v, i| v * x + self.coef(offset + 4 * i))
    }

    fn thermometer(&self, m: &[u8], offset: usize) -> Option<f32> {
        let r = self.coef(61) + ratio(m)? * (self.coef(65) - self.coef(61));
        let adjusted = self.polynomial(offset, 3, r * self.coef(offset + 12)) + self.coef(offset + 16);
        let t = adjusted * (1.0 + self.coef(offset + 20));
        (-110.0..=100.0).contains(&t).then_some(t)
    }

    fn pressure(&self, m: &[u8]) -> Option<f32> {
        let x = self.coef(630) / ratio(&m[27..])?;
        let t = i16::from_le_bytes([m[38], m[39]]) as f32 * 0.01;
        if !(-110.0..=100.0).contains(&t) || !(0.0..=20.0).contains(&x) {
            return None;
        }
        // The four columns of the pressure surface have unequal lengths in flash.
        let p = [(606, 6), (634, 4), (650, 4), (666, 3)].into_iter().rev().fold(0.0, |v, (at, len)| v * t + self.polynomial(at, len, x));
        (0.1..=1200.0).contains(&p).then_some(p)
    }

    fn humidity(&self, m: &[u8], ambient: Option<f32>, compensation: Option<f32>) -> Option<f32> {
        let air = ambient?;
        let film = self.thermometer(&m[18..], 293)?;
        let t = (film - 20.0) / 180.0;
        let c = self.coef(69) + ratio(&m[9..])? * (self.coef(73) - self.coef(69));
        let raw = (c / self.coef(117) - 1.0) * self.coef(121);
        let p = compensation? / 1000.0;
        let mut x = raw;
        for (i, power) in [1.0, raw, raw * raw].into_iter().enumerate() {
            let a = self.coef(678 + 4 * i);
            x -= self.polynomial(698 + 16 * i, 4, t) * a * (p / (1.0 + a * p) - power / (1.0 + a));
        }
        let rh = (0..7).rev().fold(0.0, |v, i| v * x + self.polynomial(125 + 24 * i, 6, t));
        let value = rh * saturation_ratio(film, air);
        (-20.0..=130.0).contains(&value).then(|| value.clamp(0.0, 100.0))
    }
}

// One 24-bit sensor counter and its two references.
fn ratio(bytes: &[u8]) -> Option<f32> {
    let count = |i| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], 0]) as f32;
    let (a, lo, hi) = (count(0), count(3), count(6));
    if a == 0.0 || lo == 0.0 || hi <= lo {
        return None;
    }
    let fraction = (a - lo) / (hi - lo);
    (-1.0..=2.0).contains(&fraction).then_some(fraction)
}

fn tenths(x: f32) -> i16 {
    (x * 10.0 + if x < 0.0 { -0.5 } else { 0.5 }) as i16
}

// Small no_std approximations, restricted to the temperature and altitude intervals above and below.
fn ln_ratio(a: f32, b: f32) -> f32 {
    let u = (a - b) / (a + b);
    let z = u * u;
    2.0 * u * (1.0 + z * (1.0 / 3.0 + z * (1.0 / 5.0 + z * (1.0 / 7.0 + z * (1.0 / 9.0 + z / 11.0)))))
}

fn exp(x: f32) -> f32 {
    let y = x / 32.0;
    let mut e = (1..=8).rev().fold(1.0, |v, n| 1.0 + y * v / n as f32);
    for _ in 0..5 {
        e *= e;
    }
    e
}

// Ratio of Hyland-Wexler saturation pressures over liquid water.
fn saturation_ratio(film: f32, air: f32) -> f32 {
    let (a, b) = (film + 273.15, air + 273.15);
    let slope = 5800.2207 / (a * b) - 0.04864024 + 4.176477e-5 * (a + b) - 1.4452093e-8 * (a * a + a * b + b * b);
    exp((film - air) * slope + 6.545967 * ln_ratio(a, b))
}

fn isa(h: i32) -> Option<f32> {
    let (base, pressure, temp, gradient) = match h {
        -1000..=11000 => (0, 1013.25, 288.15, -0.0065),
        11001..=20000 => (11000, 226.321, 216.65, 0.0),
        20001..=32000 => (20000, 54.7489, 216.65, 0.001),
        32001..=47000 => (32000, 8.6802, 228.65, 0.0028),
        _ => return None,
    };
    let dz = (h - base) as f32;
    let integral = if gradient == 0.0 { dz / temp } else { ln_ratio(temp + gradient * dz, temp) / gradient };
    Some(pressure * exp(-0.0341632 * integral))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(i: u8, cal: &[u8; 800]) -> [u8; 40] {
        let mut status = [0; 40];
        status[22] = PAGES;
        status[23] = i;
        let start = i as usize * 16;
        status[24..].copy_from_slice(&cal[start..start + 16]);
        status
    }

    #[test]
    fn complete_verified_calibration_belongs_to_one_sonde() {
        let mut rx = Receiver::default();
        let a = *b"T1234567";
        let b = *b"Z1234567";
        let mut cal = [0; 800];
        cal[536..544].copy_from_slice(b"RS41-SGP");
        for (i, c) in [
            (61, 750f32),
            (65, 1100.0),
            (73, 2.0),
            (77, -1.25),
            (89, 1.0),
            (117, 1.0),
            (121, 1.0),
            (125, 60.0),
            (293, -1.25),
            (305, 1.0),
            (606, 800.0),
            (610, 100.0),
            (630, 1.0),
        ] {
            cal[i..i + 4].copy_from_slice(&c.to_le_bytes());
        }
        let crc = crate::link::crc16(&cal[2..]);
        cal[..2].copy_from_slice(&crc.to_le_bytes());
        let mut m = [0u8; 42];
        for triple in m[..36].as_chunks_mut::<9>().0 {
            triple.copy_from_slice(&[150, 0, 0, 100, 0, 0, 200, 0, 0]);
        }
        for i in (0..50).rev() {
            let w = rx.observe(a, &page(i, &cal), Some(&m), None);
            assert_eq!(w.pages, 50 - i);
            if i > 0 {
                assert_eq!((w.temperature, w.humidity, w.pressure), (None, None, None));
            } else {
                assert_eq!((w.temperature, w.humidity, w.pressure), (Some(-13), Some(600), Some(10000)));
            }
        }
        let mut last = page(49, &cal);
        last[23] = 50;
        assert!(rx.observe(a, &last, None, None).ready());
        let mut invalid = m;
        invalid[6] = 100;
        invalid[33] = 100;
        let w = rx.observe(a, &last, Some(&invalid), None);
        assert!(w.ready());
        assert_eq!((w.temperature, w.humidity, w.pressure), (None, None, None));
        assert_eq!(rx.observe(b, &page(0, &cal), Some(&m), None).pages, 1);
        assert_eq!(rx.observe(b, &page(0, &cal), Some(&m), None).pages, 1);
        cal[31] ^= 1;
        for i in 1..50 {
            rx.collect(b, &page(i, &cal));
        }
        assert_eq!(rx.seen, 0);
        rx.collect(b, &page(0, &cal));
        rx.collect(b, &page(1, &cal));
        cal[31] ^= 1;
        rx.collect(b, &page(1, &cal));
        assert_eq!(rx.seen, 2);
        last[23] = 51;
        rx.collect(b, &last);
        assert_eq!(rx.seen, 0);
    }

    #[test]
    fn humidity_compensation_matches_f64_over_flight_range() {
        for (h, p) in [(0, 1013.25), (5000, 540.20), (11000, 226.32), (15000, 120.45), (20000, 54.75), (32000, 8.68), (47000, 1.109)] {
            assert!((isa(h).unwrap() - p).abs() < 0.02);
        }
        assert!(isa(50_000).is_none());
        let vapor = |t: f64| {
            let k = t + 273.15;
            (-5800.2206 / k + 1.3914993 + 6.5459673 * k.ln() - 0.048640239 * k + 4.1764768e-5 * k * k - 1.4452093e-8 * k * k * k).exp()
        };
        for air in (-110..=100).step_by(5) {
            for film in (-110..=100).step_by(5) {
                let r = vapor(film as f64) / vapor(air as f64);
                assert!((saturation_ratio(film as f32, air as f32) as f64 / r - 1.0).abs() < 0.00005);
            }
        }
    }
}
