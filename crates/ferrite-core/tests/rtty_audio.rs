//! Generate continuous-phase RTTY audio independently of the receiver, including start/stop bits.
use ferrite_core::decoders::{Decoder, Found};
use ferrite_core::rtty::{Config, Profile, Receiver, Station};

fn config(station: Station) -> Config {
    Config { profile: Profile::Dwd(station), reverse: false, trim: 0, session: 1 }
}

struct Audio {
    samples: Vec<i16>,
    phase: f64,
    noise: u32,
}
impl Audio {
    fn tone(&mut self, hz: f64, samples: usize, amp: f64) {
        for _ in 0..samples {
            self.phase += hz * std::f64::consts::TAU / 24_000.0;
            self.noise = self.noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = f64::from((self.noise >> 16) as i16) * 0.04;
            self.samples.push((self.phase.sin() * amp + noise) as i16);
        }
    }
}

fn decode(cfg: Config, mark: f64, space: f64, words: &[u8]) -> Vec<u8> {
    decode_timed(cfg, mark, space, words, 479, 719, 1337)
}

fn decode_timed(cfg: Config, mark: f64, space: f64, words: &[u8], bit_len: usize, stop: usize, idle: usize) -> Vec<u8> {
    let a = message_audio(mark, space, words, bit_len, stop, idle, 2400.);
    let mut d = Decoder::Rtty(Receiver::new(cfg));
    let mut text = Vec::new();
    for block in a.samples.chunks(47) {
        d.push(block, |f| {
            if let Found::Rtty(tag, byte) = f {
                assert_eq!(tag, cfg);
                text.push(byte);
            }
        });
    }
    text
}

fn message_audio(mark: f64, space: f64, words: &[u8], bit_len: usize, stop: usize, idle: usize, amplitude: f64) -> Audio {
    let mut a = Audio { samples: Vec::new(), phase: 0.71, noise: 123 };
    a.tone(mark, idle, amplitude);
    for &word in words {
        a.tone(space, bit_len, amplitude);
        for bit in 0..5 {
            a.tone(if word & (1 << bit) != 0 { mark } else { space }, bit_len, amplitude);
        }
        a.tone(mark, stop, amplitude);
    }
    a
}

#[test]
fn weak_dwd_text_survives_fine_tuning() {
    // At amplitude 700 the signal RMS is below the broadband noise RMS (~757).
    let words = [31, 9, 19, 9, 27, 30, 17, 8, 2].repeat(6);
    let a = message_audio(775., 1225., &words, 480, 720, 1337, 700.);
    let mut cfg = config(Station::Ddk2);
    let mut rx = Receiver::new(cfg);
    let mut text = Vec::new();
    for (i, sample) in a.samples.into_iter().enumerate() {
        if i == 20_000 {
            cfg.trim = 1;
            rx.reconfigure(cfg);
        }
        text.extend(rx.push(sample));
    }
    assert_eq!(text, b"DWD=+\r\n".repeat(6));
}

#[test]
fn receives_dwd_text_numbers_and_line_endings() {
    let words = [31, 9, 19, 9, 4, 27, 23, 19, 8, 2, 31, 13, 7, 12, 15];
    for (station, mark, space) in [(Station::Ddk2, 775., 1225.), (Station::Ddk9, 575., 1025.), (Station::Ddh47, 1742.5, 1657.5)] {
        assert_eq!(decode(config(station), mark + 9., space + 9., &words), b"DWD 12\r\nFUNK");
    }
}
#[test]
fn reverse_and_audio_trim() {
    let cfg = Config { reverse: true, trim: 12, ..config(Station::Ddh47) };
    assert_eq!(decode(cfg, 1777.5, 1862.5, &[31, 1, 3, 16]), b"EAT");
}
#[test]
fn noise_and_idle_carrier_emit_no_characters() {
    let mut a = Audio { samples: Vec::new(), phase: 0.3, noise: 42 };
    a.tone(1000., 24_000 * 60, 0.);
    a.tone(775., 24_000 * 4, 4500.);
    let mut d = Receiver::new(config(Station::Ddk2));
    assert!(a.samples.into_iter().all(|x| d.push(x).is_none()));
}

fn guide_reports(d: &mut Decoder, audio: &Audio) -> Vec<Option<i16>> {
    let mut reports = Vec::new();
    for block in audio.samples.chunks(96) {
        d.push(block, |f| {
            if let Found::RttyGuide(_, hz) = f {
                reports.push(hz)
            }
        });
    }
    reports
}

#[test]
fn guide_measures_the_actual_tone_pair_across_the_trim_range() {
    for (station, centre, shift) in [
        (Station::Ddk2, 800., 450.),
        (Station::Ddk2, 1300., 450.),
        (Station::Ddk9, 500., 450.),
        (Station::Ddh47, 1540., 85.),
        (Station::Ddh47, 2000., 85.),
    ] {
        let mut a = Audio { samples: Vec::new(), phase: 0.2, noise: 356 };
        for i in 0..32 {
            let hz = centre + if i % 2 == 0 { shift / 2. } else { -shift / 2. };
            a.tone(hz, if i % 3 == 0 { 960 } else { 480 }, 2800.);
        }
        let mut d = Decoder::Rtty(Receiver::new(config(station)));
        let reports = guide_reports(&mut d, &a);
        assert!(reports[..2].iter().flatten().any(|f| f.abs_diff(centre as i16) <= 10), "{station:?} {centre}: {reports:?}");
        for f in reports.iter().skip(1) {
            assert!(f.is_some_and(|f| f.abs_diff(centre as i16) <= 10), "{station:?} {centre}: {reports:?}");
        }
        // No ongoing lock on a single idle tone; the previous tones age out of the rolling window.
        a.samples.clear();
        a.tone(centre + shift / 2., 24_000, 3000.);
        assert_eq!(guide_reports(&mut d, &a).last(), Some(&None));
    }
}

#[test]
fn guide_ignores_noise_and_wrong_tone_spacing() {
    let mut d = Decoder::Rtty(Receiver::new(config(Station::Ddk2)));
    let mut a = Audio { samples: Vec::new(), phase: 0.2, noise: 111 };
    a.tone(1000., 24_000, 0.);
    for i in 0..16 {
        a.tone(if i % 2 == 0 { 775. } else { 945. }, 960, 4000.);
    }
    assert!(guide_reports(&mut d, &a).into_iter().all(|r| r.is_none()));
}

#[test]
fn ham_rtty_reads_calls_and_figures_on_both_sidebands() {
    // ITA2: CQ DE DG7LAN 599, with consecutive letters/figures shifts.
    let words = [31, 14, 23, 4, 9, 1, 4, 9, 26, 27, 7, 31, 18, 3, 12, 4, 27, 16, 24, 24];
    for (profile, mark, space) in [(Profile::HamUsb, 1085., 915.), (Profile::HamLsb, 915., 1085.)] {
        for reverse in [false, true] {
            let cfg = Config { profile, reverse, trim: -10, session: 17 };
            let (mark, space) = if reverse { (space, mark) } else { (mark, space) };
            for (bit_len, stop, idle) in [(528, 792, 1203), (520, 1040, 1349), (536, 804, 1192)] {
                assert_eq!(decode_timed(cfg, mark - 100., space - 100., &words, bit_len, stop, idle), b"CQ DE DG7LAN 599");
            }
        }
    }
}

#[test]
fn ham_guide_requires_two_tones_170_hz_apart() {
    let cfg = Config { profile: Profile::HamLsb, reverse: false, trim: 0, session: 1 };
    for (centre, shift) in [(700., 170.), (1000., 170.), (1300., 170.), (1000., 450.)] {
        let mut d = Decoder::Rtty(Receiver::new(cfg));
        let mut a = Audio { samples: Vec::new(), phase: 0.37, noise: 22 };
        for i in 0..30 {
            a.tone(centre + if i % 2 == 0 { shift * 0.5 } else { -shift * 0.5 }, 1056, 2400.);
        }
        let reports = guide_reports(&mut d, &a);
        if shift == 170. {
            assert!(reports.last().unwrap().is_some_and(|hz| hz.abs_diff(centre as i16) <= 10), "{centre}: {reports:?}");
        } else {
            assert!(reports.iter().all(Option::is_none));
        }
        a.samples.clear();
        a.tone(centre + 85., 24_000, 2400.);
        assert_eq!(guide_reports(&mut d, &a).last(), Some(&None));
    }
}
