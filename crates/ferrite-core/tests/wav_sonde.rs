//! SONDE-1: RS41 frames from a recording of the FM discriminator, through a stand-in for the BK4829's modem (a
//! slicer and a bit clock at 4800 baud, the 4-byte sync in either polarity, then 312 bytes most significant bit
//! first), into [`ferrite_core::sonde::frame`]. Run by hand:
//! `WAV=path cargo test -p ferrite-core --test wav_sonde -- --ignored --nocapture` (NEED=n: at least n positions).

use ferrite_core::sonde::{frame, Calib, BAUD, LEN, SYNC};

fn read_wav(p: &str) -> (u32, Vec<f32>) {
    let b = std::fs::read(p).unwrap();
    let f = b.windows(4).position(|w| w == b"fmt ").unwrap() + 8;
    let chans = u16::from_le_bytes([b[f + 2], b[f + 3]]) as usize;
    let rate = u32::from_le_bytes(b[f + 4..f + 8].try_into().unwrap());
    let bits = u16::from_le_bytes([b[f + 14], b[f + 15]]) as usize;
    let i = b.windows(4).position(|w| w == b"data").unwrap() + 8;
    let bps = bits / 8;
    let x = b[i..]
        .chunks_exact(bps * chans)
        .map(|fr| match bps {
            1 => (fr[0] as f32 - 128.0) * 256.0,
            3 => i16::from_le_bytes([fr[1], fr[2]]) as f32,
            _ => i16::from_le_bytes([fr[0], fr[1]]) as f32,
        })
        .collect();
    (rate, x)
}

/// The modem stand-in: hard decisions at the bit clock (zero crossings pull it), a 32-bit shift register against the
/// sync and its inverse, then a frame's bytes.
fn modem(rate: u32, x: &[f32], mut out: impl FnMut(&[u8; LEN], bool)) {
    let spb = rate as f32 / BAUD as f32;
    // DC: a slow average; a short low-pass against the noise
    let (mut dc, mut lp) = (0.0f32, 0.0f32);
    let mut phase = 0.0f32;
    let mut last = false;
    let mut sr: u32 = 0;
    let sync = u32::from_be_bytes(SYNC);
    let mut collecting: Option<(bool, usize, [u8; LEN], u8, u8)> = None;
    for &s in x {
        dc += (s - dc) * 0.0005;
        lp += (s - dc - lp) * 0.5;
        let bit = lp > 0.0;
        if bit != last {
            // a crossing: the bit edge should be at phase 0
            let err = if phase > spb / 2.0 { phase - spb } else { phase };
            phase -= err * 0.3;
            last = bit;
        }
        phase += 1.0;
        if phase >= spb / 2.0 && phase - 1.0 < spb / 2.0 {
            // mid-bit: a decision
            let b = bit as u8;
            match &mut collecting {
                None => {
                    sr = sr << 1 | b as u32;
                    if sr == sync || sr == !sync {
                        collecting = Some((sr != sync, 0, [0; LEN], 0, 0));
                    }
                }
                Some((inv, n, buf, acc, k)) => {
                    *acc = *acc << 1 | b;
                    *k += 1;
                    if *k == 8 {
                        buf[*n] = *acc;
                        *n += 1;
                        *k = 0;
                        if *n == LEN {
                            out(buf, *inv);
                            collecting = None;
                            sr = 0;
                        }
                    }
                }
            }
        }
        if phase >= spb {
            phase -= spb;
        }
    }
}

#[test]
#[ignore]
fn decode_recording() {
    let p = std::env::var("WAV").unwrap();
    let need: usize = std::env::var("NEED").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    let (rate, x) = read_wav(&p);
    let (mut frames, mut named, mut pos) = (0, 0, 0);
    let mut cal = Calib::default();
    let mut each = |raw: &[u8; LEN], inv: bool, f: &mut dyn FnMut(&[u8; LEN], bool)| f(raw, inv);
    let _ = &mut each;
    let use_audio = std::env::var("AUDIO").is_ok();
    let feed = |cb: &mut dyn FnMut(&[u8; LEN], bool)| {
        if use_audio {
            // SONDE-7: the firmware's own decoder, on 24 kHz samples
            let mut a = ferrite_core::sonde::Audio::new(rate);
            for &s in &x {
                a.push(s.clamp(-32768.0, 32767.0) as i16, |r, i| cb(r, i));
            }
        } else {
            modem(rate, &x, |r, i| cb(r, i));
        }
    };
    feed(&mut |raw, inv| {
        frames += 1;
        if frames == 3 && std::env::var("DUMP").is_ok() {
            let f = ferrite_core::sonde::unwhiten(raw, inv);
            for (k, c) in f.chunks(16).enumerate() {
                println!("{:3}: {:02X?}", k * 16 + 8, c);
            }
        }
        if let Some(f) = frame(raw, inv) {
            named += 1;
            pos += f.pos as usize;
            cal.take(&f);
            let t = f.meas.and_then(|m| cal.temperature(m));
            println!(
                "T {:?} {} #{} inv {} week {} tow {} lat {:.5} lon {:.5} alt {} climb {:.1} speed {:.1} course {} sats {}",
                t,
                std::str::from_utf8(&f.serial).unwrap_or("?"),
                f.frame,
                inv,
                f.week,
                f.tow_ms,
                f.lat_e7 as f64 / 1e7,
                f.lon_e7 as f64 / 1e7,
                f.alt_m,
                f.climb_cms as f32 / 100.0,
                f.speed_cms as f32 / 100.0,
                f.course,
                f.sats
            );
            let _ = t;
        }
    });
    println!("syncs {frames}, frames named {named}, positions {pos}");
    assert!(pos >= need, "{pos} positions, {need} wanted");
}
