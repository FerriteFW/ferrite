//! The backlights' PWM as numbers (DISP-23.1, DISP-23.2, decisions 472 and 505): the screen light's frequency, the dither
//! table, the periods the firmware's `hal::backlight` loads into TMR8 and the compares of both lights, worked out
//! here so they are tested on the PC.
//!
//! The screen's light runs at about 31.7 kHz, above the audio band: at 2 kHz (decision 427) some radios heard its
//! second harmonic, 4 kHz, in the receive audio (supply ripple reaching the audio amplifier). The keypad light
//! followed it (decision 505): at 2 kHz it put a 2 kHz line into the transmitted audio (about 70 Hz deviation at
//! brightness 10 on black). TMR2, the keypad's timer, is reset by TMR8's every overflow, so it runs at the screen's
//! period, dithered with it; its pulse sits at the end of each period, the screen's at the start, so the two
//! overlap only when their duties add to more than the period ([`keys_compare`]).
//!
//! The frequency is "odd": 120 MHz / 3787 (3787 = 7 x 541, sharing no factor with 2, 3 or 5), so no harmonic of it
//! lands exactly on a 5, 6.25, 8.33, 12.5 or 25 kHz channel grid (nor the 9 or 10 kHz broadcast grids) other than
//! the timer clock's own multiples (there whatever the PWM does), and no small multiple of it (up to the 24th) comes within 1 % of a grid
//! step: no harmonic family that walks slowly across the channels. At Low Power Mode's 24 MHz the period is 757
//! (31.70 kHz; 757 is prime), the same property. Picked by scoring every period from 27 to 33 kHz coprime to 30 at
//! both clocks (the script is in decision 472).
//!
//! Each period is then dithered by up to about 1 %, from [`DITHER`] in turn: the n-th harmonic is spread over n %
//! of its frequency instead of sitting still as a carrier that can open squelch. On 2 m (146 MHz, n about 4600)
//! that's about +/-1.5 MHz, on 70 cm (446 MHz) about +/-4.4 MHz. The dither runs while either light has edges.

/// The screen light's nominal PWM frequency (DISP-23.1): 120 MHz / 3787 and 24 MHz / 757 by [`counts`].
pub const SCREEN_HZ: u32 = 31_687;
/// The dither's depth in tenths of a percent (DISP-23.1): +/-1.0 %.
pub const DITHER_TENTHS: u16 = 10;
/// The most a bench build lets the dither be (`lcd dither`, TERM-40): +/-5 %.
pub const DITHER_MAX: u16 = 50;
/// The bench's frequency range (`lcd hz`, TERM-40): the period fits TMR8's 16 bits at 120 MHz with the dither.
pub const HZ_MIN: u32 = 2_000;
pub const HZ_MAX: u32 = 60_000;
/// Periods in one turn of the dither table.
pub const STEPS: usize = 32;

/// The dither (DISP-23.1): 32 evenly spaced offsets from -127 to 127 (-1 to 1 of the depth), summing to 0 so the
/// mean period is the nominal one, in a fixed shuffled order (seeded 472). One turn is about 1 ms.
pub static DITHER: [i8; STEPS] = [
    12, 111, -20, -37, -45, -111, -127, -70, 94, 53, 4, 78, 70, -4, 20, 61, 86, 127, 29, 102, -94, -61, -29, -102,
    -86, 45, -119, -12, 37, -78, 119, -53,
];

/// The nominal period in timer counts for `hz` from a timer clock of `tmr_hz` (rounded): 3787 at 120 MHz, 757 at
/// 24 MHz for [`SCREEN_HZ`].
pub const fn counts(tmr_hz: u32, hz: u32) -> u32 {
    (tmr_hz + hz / 2) / hz
}

/// The period of one dither step (DISP-23.1): `nominal` moved by `v` / 127 of `tenths` / 1000, rounded.
pub const fn step(nominal: u32, tenths: u16, v: i8) -> u32 {
    let num = nominal as i64 * tenths as i64 * v as i64;
    let den = 127 * 1000;
    let off = if num >= 0 { (num + den / 2) / den } else { -((-num + den / 2) / den) };
    (nominal as i64 + off) as u32
}

/// Thousandths to compare counts of a period `p`: 0 dark, 1000 full on (the whole period, DISP-23.1).
pub const fn duty(p: u32, permille: u16) -> u32 {
    if permille >= 1000 {
        p
    } else {
        p * permille as u32 / 1000
    }
}

/// A light at `permille` has PWM edges: neither dark nor full on.
pub const fn edges(permille: u16) -> bool {
    permille != 0 && permille < 1000
}

/// Neither light needs PWM edges (DISP-23.1): each dark or full on, or no dither asked for, so nothing to dither.
/// The keypad's period is the screen's (decision 505), so a lit keypad keeps the dither running with the screen
/// dark or full on.
pub const fn plain(screen: u16, keys: u16, tenths: u16) -> bool {
    (!edges(screen) && !edges(keys)) || tenths == 0
}

/// A compare no count reaches: TMR2 is reset every TMR8 period, and no period (even the bench's longest, 2 kHz
/// at 120 MHz with the most dither) comes near it. Also TMR2's period register (its reset value).
pub const NEVER: u32 = 0xFFFF;

/// The screen light's compare (TMR8 C1DT, PWM mode A: high while the count is below it) for a nominal period `n`:
/// 0 dark, [`NEVER`] full on (above every dithered period, so high all the time whether the dither runs or not),
/// else the level's share of the nominal period, a pulse at the start of each period.
pub const fn screen_compare(n: u32, permille: u16) -> u32 {
    if permille >= 1000 {
        NEVER
    } else {
        duty(n, permille)
    }
}

/// The keypad light's compare (TMR2 C2DT, PWM mode B: high from it to the period's end) for a nominal period `n`
/// (DISP-23.2, decision 505): [`NEVER`] dark, 0 full on (high all the time), else the nominal period less the level's share
/// of it, a pulse at the end of each period. It ends where TMR8 resets TMR2, so in a dithered period it is longer
/// or shorter by what the period is (+/-1 %, the mean the level's). The screen's pulse is `[0, S)` and the
/// keypad's `[n - K, P)` for a period `P`: they overlap only when `S + K > n`.
pub const fn keys_compare(n: u32, permille: u16) -> u32 {
    if permille == 0 {
        NEVER
    } else if permille >= 1000 {
        0
    } else {
        n - duty(n, permille)
    }
}

/// What `hal::backlight::apply` does for the two lights (DISP-23.1), given whether the dither runs now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Stop the dither (if it runs) and load the nominal period.
    Plain,
    /// Fill the table and start the dither.
    Start,
    /// Running already: only the compares change.
    Keep,
}

/// [`Act`] for the screen at `screen` and the keypad at `keys` (thousandths) at depth `tenths`, the dither running
/// or not.
pub const fn act(running: bool, screen: u16, keys: u16, tenths: u16) -> Act {
    if plain(screen, keys, tenths) {
        Act::Plain
    } else if running {
        Act::Keep
    } else {
        Act::Start
    }
}

/// DMA2's users after `user` (a bit) starts (`on`) or stops using it: `hal::audio::dma2_use` clocks DMA2 while
/// the result isn't 0 (the playback and the screen light's dither, DISP-23.1, PWR-23).
pub const fn dma2_users(users: u8, user: u8, on: bool) -> u8 {
    if on { users | user } else { users & !user }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clocktree::{Tree, LOW};

    const FULL: Tree = Tree::new(15);

    /// DISP-23.1: the periods at both speeds, and the frequency they give.
    #[test]
    fn periods() {
        assert_eq!(FULL.tmr_hz(), 120_000_000);
        assert_eq!(counts(FULL.tmr_hz(), SCREEN_HZ), 3787);
        assert_eq!(counts(LOW.tmr_hz(), SCREEN_HZ), 757);
        // Both clear of the audio band and in the 27-33 kHz window.
        for p in [3787u32, 757 * 5] {
            let hz = 120_000_000 / p;
            assert!((27_000..=33_000).contains(&hz), "{hz}");
        }
        // The bench's range fits 16 bits with the most dither at 120 MHz, and keeps a usable period at 24 MHz.
        assert!(step(counts(FULL.tmr_hz(), HZ_MIN), DITHER_MAX, 127) <= 65_536);
        assert!(step(counts(LOW.tmr_hz(), HZ_MAX), DITHER_MAX, -127) >= 300);
    }

    /// DISP-23.1: no harmonic of the nominal frequency, at either clock, lies exactly on a 5, 6.25, 25/3, 12.5 or
    /// 25 kHz channel in 136-174 MHz or 400-480 MHz (exact in rationals: the timer's resolution is the period).
    /// Every p-th harmonic is a multiple of the timer clock itself (120 MHz: 480 MHz, the band's edge; 24 MHz: 144,
    /// 168, 408, 432, 456 MHz), on every grid but there from the clock whatever the PWM does: those are skipped.
    #[test]
    fn harmonics_off_grids() {
        // Grids in thousandths of a hertz (8.333 kHz = 25000/3 Hz exactly: 25_000_000/3 isn't whole, so scale by 3).
        for (tmr, p) in [(120_000_000u64, 3787u64), (24_000_000, 757)] {
            for (lo, hi) in [(136_000_000u64, 174_000_000u64), (400_000_000, 480_000_000)] {
                let k0 = (lo * p).div_ceil(tmr);
                let mut k = k0;
                while k * tmr < hi * p {
                    if k % p == 0 {
                        k += 1;
                        continue;
                    }
                    // Harmonic k is k * tmr / p hertz; on a grid g (in Hz * 3) when 3 * k * tmr is a multiple of p * g.
                    for g3 in [15_000u64, 18_750, 25_000, 37_500, 75_000] {
                        assert_ne!((3 * k * tmr) % (p * g3), 0, "harmonic {k} of {tmr}/{p} on the {} Hz grid", g3 / 3);
                    }
                    k += 1;
                }
                assert!(k > k0);
            }
        }
    }

    /// DISP-23.1: no small multiple of the frequency (up to the 24th) is within 1 % of a step of any channel grid,
    /// nor of the 9 and 10 kHz broadcast grids: harmonics don't drift slowly across the channels in families.
    #[test]
    fn not_commensurate() {
        let f = 120_000_000.0 / 3787.0;
        for g in [5_000.0, 6_250.0, 25_000.0 / 3.0, 12_500.0, 25_000.0, 9_000.0, 10_000.0] {
            for q in 1..=24 {
                let x = q as f64 * f / g;
                assert!((x - x.round()).abs() > 0.01, "{q} x {f} against {g}");
            }
        }
    }

    /// DISP-23.1: the table's mean is the nominal period, its spread +/-1 %, each value once.
    #[test]
    fn dither_table() {
        assert_eq!(DITHER.iter().map(|&v| v as i32).sum::<i32>(), 0);
        assert_eq!(DITHER.iter().min(), Some(&-127));
        assert_eq!(DITHER.iter().max(), Some(&127));
        let mut s = DITHER;
        s.sort();
        assert!(s.windows(2).all(|w| w[0] < w[1]));
        for (n, spread) in [(3787u32, 38u32), (757, 8)] {
            let ps: [u32; STEPS] = core::array::from_fn(|i| step(n, DITHER_TENTHS, DITHER[i]));
            assert_eq!(ps.iter().sum::<u32>(), n * STEPS as u32, "{n}: mean period");
            assert_eq!(*ps.iter().min().unwrap(), n - spread);
            assert_eq!(*ps.iter().max().unwrap(), n + spread);
        }
        // No dither: every step the nominal period.
        assert!(DITHER.iter().all(|&v| step(3787, 0, v) == 3787));
    }

    /// DISP-23.1: full brightness is the whole period (no edges), dark is none; both plain (no dither).
    #[test]
    fn duty_ends() {
        assert_eq!(duty(3787, 1000), 3787);
        assert_eq!(duty(3787, 0), 0);
        assert_eq!(duty(3787, 500), 1893);
        assert!(plain(0, 0, 10) && plain(1000, 0, 10) && plain(500, 500, 0));
        assert!(!plain(500, 0, 10));
    }

    /// DISP-23.1: the dither's start and stop as `hal::backlight` and `hal::audio::dma2_use` do them, against a
    /// model of the registers, through random levels, speed switches (`retime`: stop, then the level again), bench
    /// depth changes (`tune`) and playbacks starting and stopping. The flag the `lcd` readback shows always agrees
    /// with the hardware: DMA2 clocked, channel 1 on and TMR8's OVFDEN set exactly while it runs, and it runs
    /// exactly when either light has edges (the keypad's too, decision 505). (Black, Nov 25, 2026, read the flag set with DMA2 unclocked and OVFDEN
    /// clear: no sequence of these reaches that.)
    #[test]
    fn start_stop_agree_with_hardware() {
        const PLAY: u8 = 1;
        const LIGHT: u8 = 2;
        #[derive(Default)]
        struct Hw {
            flag: bool,
            users: u8,
            clock: bool,
            ovfden: bool,
            ch_en: bool,
            level: u16,
            keys: u16,
            depth: u16,
        }
        impl Hw {
            fn use_dma2(&mut self, user: u8, on: bool) {
                self.users = dma2_users(self.users, user, on);
                self.clock = self.users != 0;
            }
            fn stop(&mut self) {
                if !core::mem::replace(&mut self.flag, false) {
                    return;
                }
                self.ovfden = false;
                self.ch_en = false;
                self.use_dma2(LIGHT, false);
            }
            fn screen(&mut self) {
                match act(self.flag, self.level, self.keys, self.depth) {
                    Act::Plain => self.stop(),
                    Act::Start => {
                        self.use_dma2(LIGHT, true);
                        self.ch_en = self.clock; // an unclocked DMA2 drops the write
                        self.ovfden = true;
                        self.flag = true;
                    }
                    Act::Keep => {}
                }
            }
        }
        let mut hw = Hw { depth: DITHER_TENTHS, ..Default::default() };
        let mut x = 472u32;
        let levels = [0u16, 45, 90, 355, 999, 1000];
        for _ in 0..20_000 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            match x % 7 {
                0 | 1 => hw.level = levels[(x >> 8) as usize % levels.len()],
                6 => hw.keys = levels[(x >> 8) as usize % levels.len()],
                2 => hw.stop(), // retime's stop; the screen below is its second half
                3 => {
                    hw.depth = [0, DITHER_TENTHS, DITHER_MAX][(x >> 8) as usize % 3];
                    hw.stop();
                }
                4 => hw.use_dma2(PLAY, true),
                _ => hw.use_dma2(PLAY, false),
            }
            hw.screen();
            assert_eq!(hw.flag, !plain(hw.level, hw.keys, hw.depth));
            assert_eq!((hw.ovfden, hw.ch_en), (hw.flag, hw.flag));
            assert!(!hw.flag || hw.clock, "running with DMA2 unclocked");
            assert_eq!(hw.clock, hw.users != 0);
        }
    }

    /// The brightness curve (DISP-16.1, `ferrite_app::lights::BRIGHTNESS`), thousandths, and the keypad's at half
    /// (DISP-22.1), with dark.
    const CURVE: [u16; 10] = [45, 65, 90, 125, 180, 250, 355, 500, 710, 1000];
    fn levels() -> impl Iterator<Item = (u16, u16)> {
        let curve = core::iter::once(0).chain(CURVE);
        curve.clone().flat_map(move |s| curve.clone().flat_map(move |k| [(s, k), (s, k / 2)]))
    }

    /// DISP-23.2, decision 505: the keypad light runs at the screen's nominal period at both clocks (TMR2 is reset
    /// by TMR8's overflow), its compare the period less its duty: the values `mem32` reads at 120 MHz and 24 MHz.
    #[test]
    fn keypad_compare_at_both_clocks() {
        for (t, n) in [(FULL, 3787u32), (LOW, 757)] {
            assert_eq!(counts(t.tmr_hz(), SCREEN_HZ), n);
            for &c in &CURVE {
                let k = c / 2; // DISP-22.1
                assert_eq!(keys_compare(n, k), n - n * k as u32 / 1000);
                assert_eq!(keys_compare(n, c), if c == 1000 { 0 } else { n - n * c as u32 / 1000 });
                assert_eq!(screen_compare(n, c), if c == 1000 { NEVER } else { n * c as u32 / 1000 });
            }
            assert_eq!((screen_compare(n, 0), keys_compare(n, 0)), (0, NEVER));
        }
        // What the module header documents at 120 MHz: level 1 and 10 (the keypad at half), level 7 (default).
        assert_eq!((screen_compare(3787, 45), keys_compare(3787, 22)), (170, 3704));
        assert_eq!((screen_compare(3787, 355), keys_compare(3787, 177)), (1344, 3117));
        assert_eq!((screen_compare(3787, 1000), keys_compare(3787, 500)), (NEVER, 1894));
        assert_eq!((screen_compare(757, 355), keys_compare(757, 177)), (268, 624));
    }

    /// The pulses of one period `p` (counts high) for a screen compare `c1` (mode A: high while the count < c1)
    /// and a keypad compare `c2` (mode B: high while the count >= c2), the counts running 0 to p - 1: (screen,
    /// keypad, both).
    fn pulses(p: u32, c1: u32, c2: u32) -> (u32, u32, u32) {
        let s = c1.min(p);
        let k = p - c2.min(p);
        let both = s.saturating_sub(c2.min(p));
        (s, k, both)
    }

    /// DISP-23.2, decision 505: opposite phase. In every dithered period at both clocks, for every pair of levels
    /// (the curve, the keypad's half curve, dark): the screen's pulse at the start, the keypad's at the end, and they
    /// overlap only when the two duties add to more than the period. Dark is never lit, full on always.
    #[test]
    fn opposite_phase_overlap_only_over_full() {
        for n in [3787u32, 757] {
            let ps: [u32; STEPS] = core::array::from_fn(|i| step(n, DITHER_TENTHS, DITHER[i]));
            for (sl, kl) in levels() {
                let (c1, c2) = (screen_compare(n, sl), keys_compare(n, kl));
                let (sd, kd) = (duty(n, sl), duty(n, kl));
                for &p in &ps {
                    let (s, k, both) = pulses(p, c1, c2);
                    match sl {
                        0 => assert_eq!(s, 0),
                        1000 => assert_eq!(s, p),
                        _ => assert_eq!(s, sd, "the screen's pulse is its duty, whatever the period"),
                    }
                    match kl {
                        0 => assert_eq!(k, 0),
                        1000 => assert_eq!(k, p),
                        _ => assert!(k > 0 && k.abs_diff(kd) <= p.abs_diff(n), "{n} {kl}: {k} against {kd} in {p}"),
                    }
                    if sl < 1000 && kl < 1000 {
                        assert_eq!(both > 0, sd + kd > n, "{n}: {sl} + {kl} overlap {both} in {p}");
                    }
                }
            }
        }
        // At brightness 9 (71 %, the keypad 35.5 %) the two overlap; at 8 (50 %, 25 %) and below they don't.
        assert!(duty(3787, 710) + duty(3787, 355) > 3787);
        assert!(duty(3787, 500) + duty(3787, 250) <= 3787);
    }

    /// DISP-23.2, decision 505: the keypad's pulse ends where the period does, so it moves with the dither, but its mean over
    /// a turn of the table is the level's exactly (the table's mean is the nominal period).
    #[test]
    fn keypad_mean_is_the_level() {
        for n in [3787u32, 757] {
            for &c in &CURVE[..9] {
                for kl in [c, c / 2] {
                    let c2 = keys_compare(n, kl);
                    let sum: u32 = DITHER.iter().map(|&v| pulses(step(n, DITHER_TENTHS, v), 0, c2).1).sum();
                    assert_eq!(sum, duty(n, kl) * STEPS as u32, "{n} {kl}");
                }
            }
        }
    }

    /// DISP-23.1, DISP-23.2, decision 505: dark and full on are plain for both lights (no edges, the dither stopped only when
    /// neither has edges); a lit keypad keeps the dither running with the screen dark or full on, since it runs at
    /// the screen's period. [`NEVER`] lies past every period TMR8 can have, the bench's longest included.
    #[test]
    fn plain_needs_both_lights_plain() {
        for (s, k) in [(0, 0), (1000, 0), (0, 1000), (1000, 1000)] {
            assert!(plain(s, k, DITHER_TENTHS));
            assert_eq!(act(true, s, k, DITHER_TENTHS), Act::Plain);
        }
        assert!(!plain(1000, 500, DITHER_TENTHS) && !plain(0, 22, DITHER_TENTHS) && !plain(45, 0, DITHER_TENTHS));
        assert_eq!(act(false, 0, 22, DITHER_TENTHS), Act::Start);
        assert_eq!(act(true, 1000, 500, DITHER_TENTHS), Act::Keep);
        assert!(plain(45, 22, 0));
        let longest = step(counts(FULL.tmr_hz(), HZ_MIN), DITHER_MAX, 127);
        assert!(longest + 8 < NEVER, "{longest}"); // a few clocks for TMR2's reset to follow TMR8's overflow
        assert!(edges(1) && edges(999) && !edges(0) && !edges(1000));
    }
}
