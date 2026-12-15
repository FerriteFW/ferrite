//! DEC-20 (local build): the Sondes screen, MENU 0 3 9.

use super::*;
use crate::screens::decode::Decode;
use crate::screens::nav::Dest;

/// MENU 0 3 9 opens it on Sondes; ◀▶ walk Sondes and SSTV, round; OK on SSTV opens Ferrite's SSTV screen and BACK
/// comes back; BACK leaves. 0.9.8: ACARS and POCSAG are Ferrite's own (0 3 8, 0 4 2), no pages here.
#[test]
fn decode_screen() {
    let mut t = T::new();
    t.wake();
    t.open(Dest::Decode);
    assert_eq!(t.app.screen, Screen::Decode(Decode { mode: crate::screens::decode::SONDE }));
    assert!(t.app.sonde_wanted() && t.app.page_monitor_wanted());
    let mut fb = FrameBuffer::new();
    t.render(&mut fb);
    t.tap(Key::Right);
    assert_eq!(t.app.screen, Screen::Decode(Decode { mode: crate::screens::decode::SSTV }));
    assert!(!t.app.sonde_wanted() && !t.app.page_monitor_wanted(), "SSTV: the squelch as set");
    t.render(&mut fb);
    t.tap(Key::Menu);
    assert!(matches!(t.app.screen, Screen::Sstv(_)), "SSTV: Ferrite's own screen");
    t.tap(Key::Exit);
    assert_eq!(t.app.screen, Screen::Decode(Decode { mode: crate::screens::decode::SSTV }), "back to the Sondes screen");
    t.tap(Key::Right);
    assert_eq!(t.app.screen, Screen::Decode(Decode { mode: crate::screens::decode::SONDE }), "round");
    t.tap(Key::Exit);
    assert!(!matches!(t.app.screen, Screen::Decode(_)));
}

/// SSTV on the Decode screen: hold OK tunes the active slot to the ISS's SSTV downlink (145.800, FM) and opens
/// Ferrite's SSTV screen there.
#[test]
fn sstv_hold_ok_tunes_the_iss() {
    let mut t = T::new();
    t.wake();
    t.open(Dest::Decode);
    t.tap(Key::Left);
    t.hold(Key::Menu);
    assert_eq!(t.freq(), crate::screens::decode::SSTV_GROUP[0]);
    assert!(matches!(t.app.screen, Screen::Sstv(_)));
}

/// SONDE-1: an RS41 frame as the modem gives it (a status block with the serial, the GPS time and a position near
/// Troyes, 12 000 m, climbing 5 m/s).
fn rs41_raw(serial: &[u8; 8], frame_no: u16) -> [u8; ferrite_core::sonde::LEN] {
    rs41_raw_at(serial, frame_no, 12_000.0, 500.0)
}

/// An RS41 frame at a height and climb (m, m/s x 100).
fn rs41_raw_at(serial: &[u8; 8], frame_no: u16, h: f64, up: f64) -> [u8; ferrite_core::sonde::LEN] {
    use ferrite_core::sonde::{crc16, LEN, MASK};
    let mut f = [0u8; 320];
    f[56] = 0x0F;
    let mut i = 57;
    let mut put = |f: &mut [u8; 320], id: u8, d: &[u8]| {
        f[i] = id;
        f[i + 1] = d.len() as u8;
        f[i + 2..i + 2 + d.len()].copy_from_slice(d);
        f[i + 2 + d.len()..i + 4 + d.len()].copy_from_slice(&crc16(d).to_le_bytes());
        i += 4 + d.len();
    };
    let mut st = [0u8; 40];
    st[..2].copy_from_slice(&frame_no.to_le_bytes());
    st[2..10].copy_from_slice(serial);
    put(&mut f, 0x79, &st);
    let (lat, lon) = (48.40f64.to_radians(), 4.20f64.to_radians());
    let (a, e2) = (6_378_137.0f64, 0.006_694_38f64);
    let n = a / (1.0 - e2 * lat.sin().powi(2)).sqrt();
    let xyz = [(n + h) * lat.cos() * lon.cos(), (n + h) * lat.cos() * lon.sin(), (n * (1.0 - e2) + h) * lat.sin()];
    let mut p = [0u8; 21];
    for (k, c) in xyz.iter().enumerate() {
        p[k * 4..k * 4 + 4].copy_from_slice(&((c * 100.0) as i32).to_le_bytes());
    }
    let v = [up * lat.cos() * lon.cos(), up * lat.cos() * lon.sin(), up * lat.sin()];
    for (k, c) in v.iter().enumerate() {
        p[12 + k * 2..14 + k * 2].copy_from_slice(&(*c as i16).to_le_bytes());
    }
    p[18] = 10;
    put(&mut f, 0x7B, &p);
    let mut raw = [0u8; LEN];
    for k in 0..LEN {
        raw[k] = (f[k + 8] ^ MASK[(k + 8) % 64]).reverse_bits();
    }
    raw
}

/// SONDE-1: the Sondes page (the screen opens on it); the modem wanted there only, the watch paused; hold OK walks the band's
/// frequencies in FM wide; a frame from the modem shows (serial, height, climb, position, distance from the fixed
/// position here) with a toast for a new sonde; a damaged one counts as bad; off the page, dropped.
#[test]
fn sondes_page() {
    use crate::screens::decode::{SONDE, SONDE_GROUP};
    use ferrite_core::sonde::Raw;
    let mut t = T::new();
    t.wake();
    t.app.set.fixed_on = true;
    t.app.set.fixed = crate::data::Pos { lat: 483_125_000, lon: 41_250_000 }; // JN28BH
    t.open(Dest::Decode);
    assert_eq!(t.app.screen, Screen::Decode(Decode { mode: SONDE }));
    assert!(t.app.sonde_wanted());
    assert_eq!(t.app.watch_mask(), 1 << t.app.active, "the watch paused");
    let mut fb = FrameBuffer::new();
    t.render(&mut fb);
    t.hold(Key::Menu);
    assert_eq!(t.freq(), SONDE_GROUP[0]);
    assert_eq!((t.app.slots[t.app.active as usize].cfg.mode, t.app.slots[t.app.active as usize].cfg.narrow), (0, false), "FM wide");
    t.hold(Key::Menu);
    assert_eq!(t.freq(), SONDE_GROUP[1]);
    t.render(&mut fb);
    let r = Raw { bytes: rs41_raw(b"W1234567", 777), inv: false, freq: SONDE_GROUP[1], variant: 0 };
    t.app.sonde_raw(&r);
    let f = t.app.sonde.fix.expect("read");
    assert_eq!((&f.serial, f.frame, t.app.sonde.count), (b"W1234567", 777, 1));
    assert!(t.app.toast.is_some_and(|x| x.body.as_bytes() == b"W1234567"));
    assert!((f.alt_m - 12_000).abs() < 20 && (f.climb_cms - 500).abs() < 5);
    t.app.toast = None;
    t.render(&mut fb);
    if std::env::var("SONDE_SHOT").is_ok() {
        fb.write_ppm(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/sondes-screen.ppm"))).unwrap();
    }
    // the same sonde again: no toast; a damaged frame: bad
    t.app.sonde_raw(&Raw { bytes: rs41_raw(b"W1234567", 778), ..r });
    assert!(t.app.toast.is_none() && t.app.sonde.count == 2);
    let mut bad = r;
    bad.bytes[60] ^= 0x55;
    t.app.sonde_raw(&bad);
    assert_eq!(t.app.sonde.bad, 1);
    // the list now starts from the last sonde's frequency (on it already: the next, 402.700)
    t.hold(Key::Menu);
    assert_eq!(t.freq(), SONDE_GROUP[0]);
    t.hold(Key::Menu);
    assert_eq!(t.freq(), SONDE_GROUP[2], "403.000 skipped: it is the list's first");
    t.tap(Key::Right);
    assert!(!t.app.sonde_wanted());
    t.app.sonde_raw(&r);
    assert_eq!(t.app.sonde.count, 2, "off the page: dropped");
}

/// SONDE-4: the event log gets the sonde's first frame with its position, then one every 30 s; the burst (rising,
/// then falling fast a hundred metres under its highest) logs at once with a popup, once.
#[test]
fn sonde_log_and_burst() {
    use crate::data::Src;
    use crate::screens::decode::SONDE_GROUP;
    use ferrite_core::sonde::Raw;
    let mut t = T::new();
    t.wake();
    t.open(Dest::Decode);
    let raw = |h: f64, up: f64, n: u16| Raw { bytes: rs41_raw_at(b"W7654321", n, h, up), inv: false, freq: SONDE_GROUP[0], variant: 0 };
    let e = t.app.sonde_raw(&raw(30_000.0, 500.0, 1)).expect("the first frame logged");
    assert_eq!((e.src, e.name.as_bytes(), e.x, e.text.as_bytes()), (Src::Sonde, &b"W7654321"[..], 30_000, &b"Up 4.9 m/s"[..]));
    assert!(e.pos.is_some_and(|p| (p.lat - 484_000_000).abs() < 2_000));
    t.wait(10_000);
    assert!(t.app.sonde_raw(&raw(30_050.0, 500.0, 2)).is_none(), "not again within 30 s");
    t.wait(21_000);
    assert!(t.app.sonde_raw(&raw(30_200.0, 500.0, 3)).is_some(), "30 s on");
    t.app.toast = None;
    let b = t.app.sonde_raw(&raw(30_050.0, -1500.0, 4)).expect("the burst, at once");
    assert_eq!(b.text.as_bytes(), b"Burst at 30200 m");
    assert!(t.app.toast.is_some_and(|x| x.head.as_bytes() == b"Sonde burst"));
    t.wait(5_000);
    assert!(t.app.sonde_raw(&raw(29_900.0, -1500.0, 5)).is_none(), "once");
    assert!((e.y as i16 - 500).abs() < 3);
}

/// SONDE-5: * walks the modem's set-ups A to D and back (the counts from zero), the Radio task told 1 + the set-up;
/// a frame from a least-significant-first set-up (B) reads too; the counts show on the waiting page.
#[test]
fn sonde_modem_setups() {
    use crate::screens::decode::SONDE_GROUP;
    use ferrite_core::sonde::Raw;
    let mut t = T::new();
    t.wake();
    t.open(Dest::Decode);
    t.hold(Key::Menu); // into the band
    assert_eq!(t.app.sonde_cmd(), 1);
    t.app.sonde_counts(7, 2);
    let mut fb = FrameBuffer::new();
    t.render(&mut fb);
    t.tap(Key::Star);
    assert_eq!((t.app.sonde.variant, t.app.sonde.syncs, t.app.sonde_cmd()), (1, 0, 2));
    // B: the bytes as sent (least significant bit first): no reversal
    let msb = rs41_raw(b"L1234567", 9);
    let lsb = msb.map(|b| b.reverse_bits());
    assert!(t.app.sonde_raw(&Raw { bytes: lsb, inv: false, freq: SONDE_GROUP[0], variant: 1 }).is_some());
    assert_eq!(t.app.sonde.fix.map(|f| f.serial), Some(*b"L1234567"));
    for _ in 0..3 {
        t.tap(Key::Star);
    }
    assert_eq!(t.app.sonde.variant, 0, "round");
    t.tap(Key::Right);
    assert_eq!(t.app.sonde_cmd(), 0, "off the page");
}

/// SONDE-6: ▲▼ walk the sonde types; only the RS41 runs the modem, the others say why on the page.
#[test]
fn sonde_types() {
    let mut t = T::new();
    t.wake();
    t.open(Dest::Decode);
    t.hold(Key::Menu);
    assert_eq!(t.app.sonde_cmd(), 1);
    t.tap(Key::Down);
    assert_eq!(t.app.sonde.kind, 1);
    assert_eq!(t.app.sonde_cmd(), 0, "M10: the modem off");
    assert!(t.app.toast.is_some_and(|x| x.head.as_bytes() == b"M10"));
    let mut fb = FrameBuffer::new();
    t.render(&mut fb);
    if std::env::var("SONDE_SHOT").is_ok() {
        fb.write_ppm(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/sondes-m10.ppm"))).unwrap();
    }
    t.tap(Key::Up);
    assert_eq!((t.app.sonde.kind, t.app.sonde_cmd()), (0, 1));
    t.tap(Key::Up);
    assert_eq!(t.app.sonde.kind, 3, "round: DFM");
}
