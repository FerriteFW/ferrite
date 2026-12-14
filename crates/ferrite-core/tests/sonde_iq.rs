//! SONDE-13: RS41 frames from a real recording (complex float32 I/Q at 96 kHz, as radiosonde_auto_rx's test samples,
//! e.g. `rs41_96k_float.bin`), FM-demodulated, through the chip's 3.1 kHz wall, then the board's coupling as
//! Ferrite's bench measured it (`tools/bench-blade/rxdata.py`: first-order high-passes at 450 and 220 Hz), into
//! [`ferrite_core::sonde::Audio`]. Run by hand (the recording isn't ours to ship):
//! `IQ=path cargo test --release -p ferrite-core --test sonde_iq -- --ignored --nocapture`.
//! Nov 27, 2026, 40 s of N3920808 (39 frames): no coupling 39, the board's 39, at -25 % 39, +25 % 39, +50 % 39
//! (-50 %: 8, not asserted); the plain slicer alone (before SONDE-12/13) through the board's: 0.

use ferrite_core::sonde::{frame, Audio, BOARD_HP_HZ};
use std::f32::consts::PI;

const FS_IN: f32 = 96_000.0;
const FS: f32 = 24_000.0;

fn audio(path: &str, secs: usize) -> Vec<f32> {
    let b = std::fs::read(path).unwrap();
    let iq: Vec<(f32, f32)> = b
        .chunks_exact(8)
        .take(secs * FS_IN as usize)
        .map(|c| (f32::from_le_bytes(c[0..4].try_into().unwrap()), f32::from_le_bytes(c[4..8].try_into().unwrap())))
        .collect();
    // channel filter (+-6 kHz): a 4-pole low-pass on I and Q
    let k = 1.0 - (-2.0 * PI * 6000.0 / FS_IN).exp();
    let (mut si, mut sq) = ([0f32; 4], [0f32; 4]);
    let mut prev = (0f32, 0f32);
    let mut out = Vec::new();
    let mut acc = 0f32;
    for (n, &(i, q)) in iq.iter().enumerate() {
        let (mut yi, mut yq) = (i, q);
        for s in 0..4 {
            si[s] += (yi - si[s]) * k;
            yi = si[s];
            sq[s] += (yq - sq[s]) * k;
            yq = sq[s];
        }
        // FM discriminator, in Hz
        let d = (yq * prev.0 - yi * prev.1).atan2(yi * prev.0 + yq * prev.1) * FS_IN / (2.0 * PI);
        prev = (yi, yq);
        acc += d;
        if n % 4 == 3 {
            out.push(acc / 4.0);
            acc = 0.0;
        }
    }
    // the chip's wall: flat to 2.5 kHz, steep past 3.1 (Ferrite's bench, clean_body.html): a 4th-order
    // Butterworth at 3.1 kHz, two biquads
    let mut w = [Biquad::low(3100.0, 0.5412), Biquad::low(3100.0, 1.3066)];
    out.iter().map(|&v| w.iter_mut().fold(v, |y, b| b.step(y))).collect()
}

struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn low(fc: f32, q: f32) -> Self {
        let w = 2.0 * PI * fc / FS;
        let (c, al) = (w.cos(), w.sin() / (2.0 * q));
        let a0 = 1.0 + al;
        Biquad { b: [(1.0 - c) / 2.0 / a0, (1.0 - c) / a0, (1.0 - c) / 2.0 / a0], a: [-2.0 * c / a0, (1.0 - al) / a0], z: [0.0; 2] }
    }
    fn step(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

fn hp(x: &[f32], fc: f32) -> Vec<f32> {
    let a = (-2.0 * PI * fc / FS).exp();
    let (mut px, mut py) = (0f32, 0f32);
    x.iter()
        .map(|&v| {
            py = a * (py + v - px);
            px = v;
            py
        })
        .collect()
}

fn frames(x: &[f32]) -> usize {
    let mut a = Audio::new(FS as u32);
    let mut seen = std::collections::BTreeSet::new();
    for &v in x {
        a.push((v * 3.0).clamp(-32767.0, 32767.0) as i16, |raw, inv| {
            if let Some(f) = frame(raw, inv) {
                seen.insert(f.frame);
            }
        });
    }
    seen.len()
}

#[test]
#[ignore]
fn real_rs41_through_the_boards_coupling() {
    let Ok(path) = std::env::var("IQ") else { return };
    let a = audio(&path, 40);
    let plain = frames(&a);
    let board = frames(&hp(&hp(&a, BOARD_HP_HZ[0]), BOARD_HP_HZ[1]));
    let lower = frames(&hp(&hp(&a, BOARD_HP_HZ[0] * 0.75), BOARD_HP_HZ[1] * 0.75));
    let much_lower = frames(&hp(&hp(&a, BOARD_HP_HZ[0] * 0.5), BOARD_HP_HZ[1] * 0.5));
    let much_higher = frames(&hp(&hp(&a, BOARD_HP_HZ[0] * 1.5), BOARD_HP_HZ[1] * 1.5));
    let higher = frames(&hp(&hp(&a, BOARD_HP_HZ[0] * 1.25), BOARD_HP_HZ[1] * 1.25));
    println!("frames: no coupling {plain}, the board's {board}, -50 % {much_lower}, -25 % {lower}, +25 % {higher}, +50 % {much_higher}");
    let need: usize = std::env::var("NEED").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
    assert!(plain >= need && board >= need && lower >= need && higher >= need);
}
