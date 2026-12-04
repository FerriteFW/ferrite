//! Receive-only ITA2 for DWD weather stations and amateur HF RTTY.
mod guide;
use crate::freq::Freq10;
use udsp::trig::{cos_sin, phase_step};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Station {
    Ddk2,
    Ddh7,
    Ddk9,
    Ddh47,
}

impl Station {
    pub const ALL: [Self; 4] = [Self::Ddk2, Self::Ddh7, Self::Ddk9, Self::Ddh47];

    pub fn dial(self) -> Freq10 {
        match self {
            Self::Ddk2 => 458_200,
            Self::Ddh7 => 764_500,
            Self::Ddk9 => 1_010_000,
            Self::Ddh47 => 14_900,
        }
    }

    pub fn callsign(self) -> &'static [u8] {
        self.label().split(|&c| c == b' ').next().unwrap_or_default()
    }

    pub fn label(self) -> &'static [u8] {
        match self {
            Self::Ddk2 => b"DDK2   4583 kHz",
            Self::Ddh7 => b"DDH7   7646 kHz",
            Self::Ddk9 => b"DDK9   10100.8 kHz",
            Self::Ddh47 => b"DDH47   147.3 kHz",
        }
    }

    pub fn longwave(self) -> bool {
        self == Self::Ddh47
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Profile {
    Dwd(Station),
    HamUsb,
    HamLsb,
}

impl Profile {
    pub fn label(self) -> &'static [u8] {
        match self {
            Self::Dwd(station) => station.label(),
            _ => b"Ham RTTY",
        }
    }

    pub fn shift(self) -> i16 {
        match self {
            Self::Dwd(Station::Ddh47) => 85,
            Self::Dwd(_) => 450,
            _ => 170,
        }
    }

    pub fn nominal_centre(self) -> i16 {
        match self {
            Self::Dwd(Station::Ddk9) => 800,
            Self::Dwd(Station::Ddh47) => 1700,
            _ => 1000,
        }
    }

    fn mark_high(self) -> bool {
        matches!(self, Self::Dwd(Station::Ddh47) | Self::HamUsb)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Config {
    pub profile: Profile,
    pub reverse: bool,
    /// Audio centre correction in steps of 10 Hz.
    pub trim: i8,
    /// Distinguishes queued characters across screen entries.
    pub session: u8,
}

impl Config {
    pub fn same_stream(self, other: Self) -> bool {
        self.profile == other.profile && self.session == other.session && self.reverse == other.reverse
    }

    pub fn centre(self) -> i16 {
        self.profile.nominal_centre() + i16::from(self.trim) * 10
    }
}

/// Each bin covers 2 ms. Eight consecutive bins give the two tone correlators a 16 ms
/// window (one symbol is 20 ms), long enough to distinguish the 85 Hz pair on LW.
#[derive(Default, Clone, Copy)]
struct Bin {
    iq: [i32; 4],
    energy: i32,
}

// Named statics keep these per-symbol reads in zero-wait flash on the radio.
static DWD_TICKS: [u8; 7] = [6, 16, 26, 36, 46, 56, 66];
static HAM_TICKS: [u8; 7] = [6, 17, 28, 39, 50, 61, 72];

pub struct Receiver {
    pub config: Config,
    guide: guide::Guide,
    step: [u32; 2],
    phase: [u32; 2],
    bins: [Bin; 8],
    bin: Bin,
    at: usize,
    samples: u8,
    sum: i32,
    decim: u8,
    mark_seen: bool,
    ticks: u8,
    word: u8,
    figures: bool,
    lost: u8,
}

impl Receiver {
    fn tone_steps(config: Config) -> [u32; 2] {
        let centre = i32::from(config.centre()) * 2;
        let shift = i32::from(config.profile.shift());
        // Frequencies in half-Hz retain the LW tones' half-Hz offsets.
        [centre - shift, centre + shift].map(|f| phase_step(f as u64 * 500, 8_000_000))
    }

    pub fn new(config: Config) -> Self {
        let step = Self::tone_steps(config);
        Self {
            config,
            guide: guide::Guide::new(),
            step,
            phase: [0; 2],
            bins: [Bin::default(); 8],
            bin: Bin::default(),
            at: 0,
            samples: 0,
            sum: 0,
            decim: 0,
            mark_seen: false,
            ticks: 0,
            word: 0,
            figures: false,
            lost: 0,
        }
    }

    /// Fine tuning keeps oscillator phase, framing and the letters/figures shift.
    pub fn reconfigure(&mut self, config: Config) {
        if self.config.same_stream(config) {
            self.step = Self::tone_steps(config);
            self.config = config;
            return;
        }
        let mut next = Self::new(config);
        if self.config.profile == config.profile && self.config.session == config.session {
            core::mem::swap(&mut next.guide, &mut self.guide);
        }
        *self = next;
    }

    /// A new report every 128 ms; the inner None means no repeatable pair at the station's shift.
    pub fn take_guide(&mut self) -> Option<Option<i16>> {
        self.guide.take()
    }

    /// Input is Ferrite's continuous 24 kHz decoder stream. Time and phase carry across DMA blocks.
    pub fn push(&mut self, input: i16) -> Option<u8> {
        self.sum += i32::from(input);
        self.decim += 1;
        if self.decim < 3 {
            return None;
        }
        let x = self.sum >> 5;
        self.sum = 0;
        self.decim = 0;
        self.guide.push(x, self.config.profile);
        self.bin.energy += x * x;
        for n in 0..2 {
            let (c, s) = cos_sin((self.phase[n] >> 20) as usize);
            self.phase[n] = self.phase[n].wrapping_add(self.step[n]);
            self.bin.iq[2 * n] += (x * c) >> 15;
            self.bin.iq[2 * n + 1] += (x * s) >> 15;
        }
        self.samples += 1;
        if self.samples != 16 {
            return None;
        }
        self.samples = 0;
        self.bins[self.at] = core::mem::take(&mut self.bin);
        self.at = (self.at + 1) % 8;
        let mut total = Bin::default();
        for b in &self.bins {
            total.energy += b.energy;
            for (v, part) in total.iq.iter_mut().zip(b.iq) {
                *v += part;
            }
        }
        let [i, q, j, r] = total.iq.map(i64::from);
        let (low, high) = (i * i + q * q, j * j + r * r);
        let dominant = low.max(high);
        // Reject broadband noise and ambiguous transitions. A pure tone gives about 64 * energy.
        let valid = total.energy > 128 && dominant > i64::from(total.energy) * 3 && dominant > 2 * low.min(high);
        // DWD uses reverse polarity relative to amateur RTTY (fldigi SYNOP FAQ):
        // lower audio tone on USB, upper audio tone on LSB.
        let mark = (low > high) ^ self.config.profile.mark_high() ^ self.config.reverse;
        self.symbol(valid.then_some(mark))
    }

    fn symbol(&mut self, bit: Option<bool>) -> Option<u8> {
        if bit.is_none() {
            self.lost = self.lost.saturating_add(1);
            if self.lost >= 12 {
                self.mark_seen = false;
                self.ticks = 0;
                if self.lost >= 100 {
                    self.figures = false;
                }
                return None;
            }
        } else {
            self.lost = 0;
        }
        if self.ticks == 0 {
            if bit == Some(false) && self.mark_seen {
                self.ticks = 1;
                self.word = 0;
            }
        } else {
            self.ticks += 1;
            // Decision ticks counted from the detected start edge. DWD = 10 ticks/bit;
            // amateur 45.45 Bd = 11. Round the half-bit once per character.
            let samples = match self.config.profile {
                Profile::Dwd(_) => &DWD_TICKS,
                _ => &HAM_TICKS,
            };
            if self.ticks == samples[0] && bit != Some(false) {
                self.ticks = 0;
            } else if self.ticks == samples[6] {
                self.ticks = 0;
                self.mark_seen = bit == Some(true);
                if self.mark_seen {
                    return self.character();
                }
            } else if let Some(i) = samples[1..6].iter().position(|&t| t == self.ticks) {
                if let Some(mark) = bit {
                    self.word |= u8::from(mark) << i;
                } else {
                    self.ticks = 0;
                }
            }
        }
        if let Some(mark) = bit {
            self.mark_seen = mark;
        }
        None
    }

    fn character(&mut self) -> Option<u8> {
        const LETTERS: &[u8; 32] = b"\0E\nA SIU\rDRJNFCKTZLWHYPQOBG\0MXV\0";
        const FIGURES: &[u8; 32] = b"\x003\n- '87\r\x054\x07,!:(5+)2#6019?&\0./=\0";
        match self.word {
            0 | 27 | 31 => {
                if self.word != 0 {
                    self.figures = self.word == 27;
                }
                None
            }
            i => {
                let ch = if self.figures { FIGURES } else { LETTERS }[usize::from(i)];
                (ch >= b' ' || matches!(ch, b'\n' | b'\r')).then_some(ch)
            }
        }
    }
}
