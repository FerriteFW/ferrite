//! MENU 0 4 9. A receive-only session. Neither the VFO nor the channel is edited.
use super::activity::Mode;
use super::lists::{coord, dist_bearing, dist_short};
use super::shared::*;
use super::{Cx, Hints, View};
use crate::chan::ChannelStore;
use crate::data::Pos;
use crate::keys::{KeyEvent, Press};
use crate::{hints, App, Screen};
use ferrite_core::freq::Freq10;
use ferrite_core::keys::Key;
use ferrite_core::msg::{LiveAll, ModeLive};
use ferrite_core::rs41::{Frame, BAND};
use ferrite_ui::fonts::{BODY, BODY_B};
use ferrite_ui::gfx::*;
use ferrite_ui::panel::{Panel, W};
use ferrite_ui::text::Buf;
use ferrite_ui::widgets as w;
use ufmt::uwrite;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rs41 {
    entry: u32,
    digits: u8,
    pub(crate) ptu: bool,
}

mix_fields!(Rs41 { entry, digits, ptu });

#[derive(Clone, Debug, Default)]
struct Scan {
    start: Option<u32>,
    signal: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Tracker {
    pub freq: Freq10,
    pub frames: u32,
    pub last: Option<Frame>,
    at: u32,
    history: u32,
    session: u32,
    scan: Option<Scan>,
}

impl Tracker {
    pub(super) fn reset(&mut self, freq: Freq10) {
        *self = Self { freq, session: self.session.wrapping_add(1).max(1), ..Self::default() };
    }

    // Visit the usual 25 kHz centres first. Wrapping a 1167-point grid in strides of
    // five visits all 5 kHz centres once (including both endpoints).
    fn advance(&mut self) {
        let start = *BAND.start();
        let f = start + (self.freq - start + 2500) % (BAND.end() - start + 500);
        self.reset(f);
        self.scan = Some(Scan::default());
    }

    fn step(&mut self, now: u32, rssi: i16) {
        let Some(scan) = &mut self.scan else { return };
        let since = *scan.start.get_or_insert(now);
        let elapsed = now.wrapping_sub(since);
        // Ignore the old RSSI during settling. A carrier earns a whole second plus
        // a packet, but only a verified frame can hold the frequency.
        if elapsed >= 50 && rssi >= -115 {
            scan.signal = true;
        }
        let expired = if self.last.is_some() {
            now.wrapping_sub(self.at) >= 6000
        } else if scan.signal || self.session.is_multiple_of(8) {
            // Periodic long visits catch weak signals below the fast scan threshold.
            elapsed >= 1850
        } else {
            // A 1 Hz sonde is silent for about 400 ms. Leave room for that gap and RSSI settling.
            elapsed >= 500
        };
        if expired {
            self.advance();
        }
    }

    pub(crate) fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    fn history_at(&self, now: u32) -> u32 {
        // Two bits per second. Anchor at the last packet to tolerate timing jitter.
        let seconds = (now.wrapping_sub(self.at).min(10000) + 500) / 1000;
        (self.history << (2 * seconds)) & 0xfffff
    }
}

impl App {
    /// Start slicing only after the actual retune. Zero releases the DSP slot.
    pub fn rs41_session(&self, live: &LiveAll) -> u32 {
        if self.radio.mode == Mode::Rs41 && matches!(live.mode, ModeLive::Rs41 { freq, .. } if freq == self.rs41.freq) {
            self.rs41.session
        } else {
            0
        }
    }

    pub fn rs41_heard(&mut self, session: u32, f: Frame) {
        let t = &mut self.rs41;
        if session == 0 || session != t.session || self.radio.mode != Mode::Rs41 {
            return;
        }
        if let Some(last) = t.last {
            if last.id != f.id {
                t.history = 0;
            } else if last.number == f.number {
                return; // Several filters can deliver the same burst.
            }
        }
        t.history = (t.history_at(self.now) & !3) | if f.position.is_some() { 2 } else { 1 };
        t.at = self.now;
        t.last = Some(f);
        t.frames = t.frames.saturating_add(1);
    }
}

pub fn open(app: &mut App) -> Screen {
    if !ferrite_core::rs41::AVAILABLE || app.low_power() || app.relay_refuses(Mode::Rs41) {
        return app.screen;
    }
    let f = app.slot(app.active).freq();
    app.rs41.reset(if BAND.contains(&f) { (f + 50) / 100 * 100 } else { 40_300_000 });
    Screen::Rs41(Rs41::default())
}

impl View for Rs41 {
    fn name(self) -> &'static str {
        "RS41"
    }

    fn key(mut self, app: &mut App, e: KeyEvent, store: &impl ChannelStore) {
        match (e.key, e.press) {
            (Key::Menu, Press::Short) if self.digits == 0 => app.screen = Screen::Rs41(Self { ptu: !self.ptu, ..self }),
            (Key::Side(2), Press::Short) if self.digits == 0 => {
                let t = &mut app.rs41;
                if t.scan.take().is_none() {
                    let f = (t.freq + 250) / 500 * 500;
                    if f != t.freq {
                        t.reset(f);
                    }
                    t.scan = Some(Scan::default());
                }
            }
            (Key::Star, Press::Short) if self.digits == 0 && app.rs41.scanning() => app.rs41.advance(),
            (Key::Digit(d @ 0..=9), Press::Short) => {
                app.rs41.scan = None;
                self.entry = 10 * self.entry + d as u32;
                self.digits += 1;
                if self.digits == 6 {
                    let f = self.entry * 100;
                    if !BAND.contains(&f) {
                        app.show_toast(b"RS41", b"400.160-405.990 MHz", false);
                    } else if f != app.rs41.freq {
                        app.rs41.reset(f);
                    }
                    self = Self { ptu: self.ptu, ..Self::default() };
                }
                app.screen = Screen::Rs41(self);
            }
            (Key::Up | Key::Down, Press::Short | Press::Repeat) => self.knob(app, if e.key == Key::Up { 1 } else { -1 }, store),
            (Key::Exit, Press::Short) if self.digits != 0 => app.screen = Screen::Rs41(Self { ptu: self.ptu, ..Self::default() }),
            (Key::Exit, Press::Short) if self.ptu => app.screen = Screen::Rs41(Self::default()),
            (Key::Exit, Press::Short) => app.back(),
            _ => {}
        }
    }

    fn knob(self, app: &mut App, d: i32, _: &impl ChannelStore) {
        app.rs41.scan = None;
        let f = app.rs41.freq.saturating_add_signed(d.saturating_mul(100)).clamp(*BAND.start(), *BAND.end());
        if f != app.rs41.freq {
            app.rs41.reset(f);
        }
        app.screen = Screen::Rs41(Self { ptu: self.ptu, ..Self::default() });
    }

    fn tick(self, app: &mut App, live: &LiveAll) {
        app.seen = app.now;
        if let ModeLive::Rs41 { rssi, .. } = live.mode {
            if app.rs41_session(live) != 0 {
                app.rs41.step(app.now, rssi);
                return;
            }
        }
        if let Some(scan) = &mut app.rs41.scan {
            *scan = Scan::default();
        }
    }

    fn render(self, app: &mut App, lcd: &mut impl Panel, cx: &Cx<impl ChannelStore>) {
        let t = &app.rs41;
        let mut rows = [const { Buf::<24>::new() }; 9];
        let mut title = Buf::<16>::new();
        title.push(b"RS41  ");
        if self.digits == 0 {
            title.push(w::freq3(t.freq).as_bytes());
        } else {
            let mut digits = *b"___.___";
            let mut n = self.entry;
            for i in (0..self.digits as usize).rev() {
                digits[i + (i >= 3) as usize] = b'0' + (n % 10) as u8;
                n /= 10;
            }
            title.push(&digits);
        }
        let mut labels: [&[u8]; 9] = [title.as_bytes(), b"Sonde", b"Frame", b"Latitude", b"Longitude", b"Altitude", b"Range", b"Received", b"Last 10 s"];
        match cx.live.mode {
            ModeLive::Rs41 { rssi, .. } if app.rs41_session(cx.live) != 0 => {
                let _ = uwrite!(rows[0], "{} dBm", rssi);
            }
            _ => rows[0].push(b"Paused"),
        }
        if self.ptu {
            labels[3..7].copy_from_slice(&[b"Temp", b"Humidity", b"Pressure", b"Cal pages"]);
        }
        if let Some(f) = t.last {
            rows[1].push(&f.id);
            let _ = uwrite!(rows[2], "{}  RS {}", f.number, f.corrected);
            if self.ptu {
                let weather = f.weather;
                let fmt = |row: &mut Buf<24>, v: Option<i16>, unit: &[u8]| {
                    if let Some(v) = v {
                        if v < 0 {
                            row.push(b"-");
                        }
                        let n = v.unsigned_abs();
                        let _ = uwrite!(row, "{}.{}", n / 10, n % 10);
                        row.push(unit);
                    } else {
                        row.push(b"-");
                    }
                };
                fmt(&mut rows[3], weather.temperature, " °C".as_bytes());
                fmt(&mut rows[4], weather.humidity, b" %");
                if weather.ready() && !weather.barometer {
                    rows[5].push(b"No sensor");
                } else {
                    fmt(&mut rows[5], weather.pressure, b" hPa");
                }
                let _ = uwrite!(rows[6], "{}/50", weather.pages);
            } else if let Some(p) = f.position {
                coord(p.lat, "N", "S", 0, &mut rows[3]);
                coord(p.lon, "E", "W", 0, &mut rows[4]);
                let _ = uwrite!(rows[5], "{} m {} SV", p.altitude, p.sats);
                if let Some(fix) = cx.store.data().fix().filter(|x| x.age_s <= 10) {
                    let (m, deg) = dist_bearing(fix.pos, Pos { lat: p.lat, lon: p.lon });
                    let mut dist = Buf::<12>::new();
                    dist_short(m, app.set.units, &mut dist);
                    rows[6].push(dist.as_bytes());
                    let _ = uwrite!(rows[6], " {}°", deg);
                } else {
                    rows[6].push(b"No local fix");
                }
            } else {
                rows[3].push(b"No GPS fix");
            }
            let age = app.now.wrapping_sub(t.at) / 1000;
            if age >= 3 {
                labels[7] = b"Last RX";
                if !self.ptu {
                    labels[3] = b"Last lat";
                    labels[4] = b"Last lon";
                }
            }
            if age >= 3600 {
                let _ = uwrite!(rows[7], "{} {}h", t.frames, age / 3600);
            } else {
                let _ = uwrite!(rows[7], "{} {}s", t.frames, age);
            }
        } else {
            rows[1].push(if app.rs41_session(cx.live) == 0 {
                b"-"
            } else if t.scanning() {
                b"Searching"
            } else {
                b"Listening"
            });
            rows[7].push(b"0");
        }
        if t.scanning() {
            labels[8] = if t.last.is_some() {
                b"Locked"
            } else if t.scan.as_ref().is_some_and(|s| s.signal) {
                b"Checking"
            } else {
                b"Scanning"
            };
        }
        let h = t.history_at(app.now);
        for i in (0..10).rev() {
            rows[8].push(match (h >> (i * 2)) & 3 {
                2 => b"G",
                1 => b"I",
                _ => b"-",
            });
        }
        for (i, (label, value)) in labels.iter().zip(&rows).enumerate() {
            if !app.dirty(i + 1, Mix::new().b(label).b(value.as_bytes()).get()) {
                continue;
            }
            let y = |k: usize| w::SBAR_H + k as i32 * (w::HINT_Y - w::SBAR_H) / 9;
            let (top, bottom) = (y(i), y(i + 1));
            let base = (top + bottom + w::digit_h(&BODY_B)) / 2;
            let split = if i == 0 { W * 3 / 5 } else { W * 5 / 12 };
            w::field(
                lcd,
                8,
                split - 8,
                top,
                bottom,
                base,
                label,
                if i == 0 { const { &w::st(&BODY_B, BLUE, BG, Align::Left) } } else { const { &w::st(&BODY, SUB, BG, Align::Left) } },
            );
            w::field(lcd, split, W - split - 8, top, bottom, base, value.as_bytes(), const { &w::st(&BODY_B, TEXT, BG, Align::Right) });
        }
    }

    fn hints(self, app: &App) -> Hints {
        if self.digits != 0 {
            return hints!("0-9" "MHz", "BACK" "Cancel");
        }
        match (app.rs41.scanning(), self.ptu) {
            (false, false) => hints!("SIDE2" "Scan", "OK" "PTU", "BACK" "Back"),
            (false, true) => hints!("SIDE2" "Scan", "BACK" "GPS"),
            (true, false) => hints!("SIDE2" "Stop", "*" "Next", "OK" "PTU"),
            (true, true) => hints!("SIDE2" "Stop", "*" "Next", "BACK" "GPS"),
        }
    }
}

#[cfg(test)]
#[test]
fn rs41_scan_covers_the_grid_and_handles_tick_wrap() {
    let mut t = Tracker::default();
    t.reset(*BAND.start());
    let mut points = [false; 1167];
    for _ in 0..points.len() {
        let i = ((t.freq - BAND.start()) / 500) as usize;
        assert!(!points[i]);
        points[i] = true;
        t.advance();
    }
    assert_eq!(t.freq, *BAND.start());
    t.step(u32::MAX - 100, -127);
    t.step(10, -127);
    assert_eq!(t.freq, *BAND.start());
    t.step(2000, -127);
    assert_eq!(t.freq, *BAND.start() + 2500);
}
