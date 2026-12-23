//! Offline replay. Read mono 24 kHz signed 16-bit LE PCM, 48 kHz 12-bit ADC in LE u16 (--adc), or dewhitened
//! standard hex frames with --hex. One line per valid candidate, before UI deduplication.
//! ID, frame, corrected symbols, lat/lon, altitude, SV, calibration pages, T/RH/P in tenths, repaired payload.
//! cargo run -p ferrite-core --release --example rs41 -- --hex < frames.txt
use ferrite_core::audio::{Decim, BLOCK_IN, BLOCK_OUT};
use ferrite_core::decoders::{Claim, Decoder, Found};
use ferrite_core::rs41::{Payload, Receiver};
use std::io::{self, Read};

fn candidate(rx: &mut Receiver, raw: &Payload) {
    let mut b = *raw;
    if let Some(f) = rx.decode(&mut b) {
        let id = core::str::from_utf8(&f.id).unwrap();
        print!("{id} {} {} ", f.number, f.corrected);
        if let Some(p) = f.position {
            print!("{} {} {} {} ", p.lat, p.lon, p.altitude, p.sats);
        } else {
            print!("- - - - ");
        }
        let w = f.weather;
        print!("{} ", w.pages);
        for value in [w.temperature, w.humidity, w.pressure] {
            match value {
                Some(x) => print!("{x} "),
                None => print!("- "),
            }
        }
        for x in b {
            print!("{x:02x}");
        }
        println!();
    }
}

fn main() -> io::Result<()> {
    let mut rx = Receiver::default();
    let mut input = io::stdin().lock();
    let mode = std::env::args().nth(1);
    if !matches!(mode.as_deref(), None | Some("--hex" | "--adc")) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected --adc, --hex or no argument"));
    }
    if mode.as_deref() == Some("--hex") {
        for (n, line) in io::BufRead::lines(input).enumerate() {
            let hex: String = line?.split_whitespace().collect();
            if hex.is_empty() {
                continue;
            }
            let invalid = || io::Error::new(io::ErrorKind::InvalidData, format!("invalid hex frame on line {}", n + 1));
            let mut raw: Payload = [0; 312];
            if !hex.is_ascii() || hex.len() < (8 + raw.len()) * 2 {
                return Err(invalid());
            }
            for (i, b) in raw.iter_mut().enumerate() {
                let j = (i + 8) * 2;
                *b = u8::from_str_radix(&hex[j..j + 2], 16).map_err(|_| invalid())?;
            }
            candidate(&mut rx, &raw);
        }
    } else {
        let mut audio = Vec::new();
        input.read_to_end(&mut audio)?;
        if !audio.len().is_multiple_of(2) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "truncated audio sample"));
        }
        let mut demod = Decoder::Off;
        demod.set(Claim::Rs41(1), ferrite_core::msg::DecoderKind::Off);
        let mut decim = Decim::new();
        let adc = mode.is_some();
        let size = if adc { BLOCK_IN } else { BLOCK_OUT };
        for block in audio.chunks(2 * size) {
            let mut x = [0; BLOCK_OUT];
            let mut n = 0;
            let mut emit = |v| {
                x[n] = v;
                n += 1;
            };
            for &s in block.as_chunks::<2>().0 {
                let v = u16::from_le_bytes(s);
                if adc {
                    if v >= 4096 {
                        return Err(io::Error::new(io::ErrorKind::InvalidData, "expected 12-bit ADC samples"));
                    }
                    decim.push(v, &mut emit);
                } else {
                    emit(v as i16);
                }
            }
            demod.push(&x[..n], |f| match f {
                Found::Rs41(1, b) => candidate(&mut rx, b),
                _ => unreachable!(),
            });
        }
    }
    Ok(())
}
