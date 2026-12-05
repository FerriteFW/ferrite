//! HF radioteletype reception, tone-pair tuning guide and scrolling transcript.
use super::hf::{tune_vfo, Hf, LSB, USB};
use super::shared::*;
use crate::{App, Screen};
use ferrite_core::msg::{LiveAll, ModeLive};
use ferrite_core::rtty::{Config, Profile, Station};
use ferrite_ui::{
    assets::*,
    gfx::{Align, Gfx, AMBER, BG, DIM, GREEN, SUB, TEXT},
    panel::Panel,
    text::Buf,
    widgets as w,
};
use ufmt::uwrite;

const ROWS: usize = 8;
const COLS: usize = 22;

pub(crate) struct Transcript {
    rows: [[u8; COLS]; ROWS],
    row: u8,
    col: u8,
    cr: bool,
    session: u8,
    guide_hz: i16,
    guide_at: u32,
}

impl Transcript {
    pub const fn new() -> Self {
        Self { rows: [[0; COLS]; ROWS], row: 0, col: 0, cr: false, session: 0, guide_hz: 0, guide_at: 0 }
    }

    pub(crate) fn lines(&self) -> impl Iterator<Item = &[u8]> {
        self.rows.iter().map(|r| &r[..r.iter().position(|&x| x == 0).unwrap_or(COLS)])
    }

    fn next_line(&mut self) {
        if usize::from(self.row) == ROWS - 1 {
            self.rows.copy_within(1.., 0);
            self.rows[usize::from(self.row)].fill(0);
        } else {
            self.row += 1;
        }
        self.col = 0;
    }

    fn push(&mut self, ch: u8) {
        // Broadcasts commonly use CR CR LF. Treat the group as one newline.
        match ch {
            b'\r' => {
                if !self.cr {
                    self.next_line();
                }
                self.cr = true;
            }
            b'\n' => {
                if !self.cr {
                    self.next_line();
                }
                self.cr = false;
            }
            b' '..=b'~' => {
                self.cr = false;
                if usize::from(self.col) == COLS {
                    self.next_line();
                }
                self.rows[usize::from(self.row)][usize::from(self.col)] = ch;
                self.col += 1;
            }
            _ => {}
        }
    }
}

impl App {
    pub fn rtty_wanted(&self, live: &LiveAll) -> Option<Config> {
        let Screen::Hf(h) = self.screen else { return None };
        let cfg = h.rtty?;
        matches!(live.mode, ModeLive::Hf { freq, mode, si4732: true, loading: 255, .. } if freq == self.set.hf.freq && mode == self.set.hf.mode).then_some(cfg)
    }

    pub fn rtty_guide(&mut self, hz: Option<i16>) {
        if let Some(hz) = hz {
            self.rtty_text.guide_hz = hz;
            self.rtty_text.guide_at = self.now;
        } else {
            self.rtty_text.guide_hz = 0;
        }
    }

    pub(crate) fn rtty_target(&self) -> Option<i16> {
        let t = &self.rtty_text;
        (t.guide_hz != 0 && self.now.wrapping_sub(t.guide_at) <= 600).then_some(t.guide_hz)
    }

    pub fn rtty_char(&mut self, ch: u8) {
        self.rtty_text.push(ch);
    }
}

impl Hf {
    pub(super) fn open_rtty(self, app: &mut App) {
        if !app.radio.ssb_patch {
            app.show_toast(b"RTTY", b"SSB patch required", false);
            return;
        }
        let station = Station::ALL.into_iter().find(|s| s.dial().abs_diff(app.set.hf.freq) <= 200).unwrap_or(Station::Ddk2);
        self.rtty_station(app, station);
    }

    pub(super) fn rtty_station(self, app: &mut App, station: Station) {
        let mode = if station.longwave() { LSB } else { USB };
        tune_vfo(app, station.dial(), Some(mode), Some((2, 1, 0)));
        app.send_si_opts();
        self.start_rtty(app, Profile::Dwd(station));
    }

    pub(super) fn open_ham_rtty(self, app: &mut App) {
        let h = app.set.hf;
        if h.freq >= super::hf::SSB_TOP {
            app.show_toast(b"Ham RTTY", b"SSB below 30 MHz only", false);
            return;
        }
        if !app.radio.ssb_patch {
            app.show_toast(b"Ham RTTY", b"SSB patch required", false);
            return;
        }
        let mode = if h.mode == USB { USB } else { LSB };
        // Keep the dial and BFO. The wider filters pass the full AF trim range.
        let bw = if h.bw <= 1 { h.bw } else { 1 };
        tune_vfo(app, h.freq, Some(mode), Some((h.step, bw, h.bfo)));
        app.send_si_opts();
        self.start_rtty(app, if mode == USB { Profile::HamUsb } else { Profile::HamLsb });
    }

    fn start_rtty(self, app: &mut App, profile: Profile) {
        let session = app.rtty_text.session.wrapping_add(1);
        app.rtty_text = Transcript { session, ..Transcript::new() };
        let cfg = Config { profile, trim: 0, reverse: false, session };
        app.radio.hf_seeking = false;
        Hf { rtty: Some(cfg), menu: false, n: 0, ..self }.put(app);
    }

    pub(super) fn rtty_step(self, app: &mut App, mut cfg: Config, up: bool) {
        // The HF VFO uses 10 Hz units. Keep fine tuning on the SI4732 SSB receiver.
        let dial = app.set.hf.freq;
        let next = if up { dial + 10 } else { dial - 10 };
        if !(crate::chan::CH_LO..super::hf::SSB_TOP).contains(&next) {
            return;
        }
        tune_vfo(app, next, None, None);
        // Discard guide and decoder events from the old dial, keeping the printed text.
        app.rtty_text.session = app.rtty_text.session.wrapping_add(1);
        app.rtty_text.guide_hz = 0;
        cfg.session = app.rtty_text.session;
        Hf { rtty: Some(cfg), ..self }.put(app);
    }

    pub(super) fn rtty_render(self, cfg: Config, app: &mut App, lcd: &mut impl Panel, live: &LiveAll) {
        app.page(lcd, ("RTTY", cfg.profile));
        let dial = app.set.hf.freq;
        if app.dirty(R_HEAD, Mix::new().any(&cfg).h(&dial).get()) {
            let label = match cfg.profile {
                Profile::Dwd(station) => station.callsign(),
                _ => b"Ham RTTY",
            };
            w::field(lcd, 8, 72, 24, 45, 41, label, const { &w::st(&UI_15B, TEXT, BG, Align::Left) });
            let mut rf = Buf::<32>::new();
            let _ = uwrite!(rf, "{}.{}", dial / 100, dial / 10 % 10);
            if !dial.is_multiple_of(10) { let _ = uwrite!(rf, "{}", dial % 10); }
            let _ = uwrite!(rf, " kHz {}", super::hf::mode_name(app.set.hf.mode));
            w::field(lcd, 82, 150, 24, 45, 41, rf.as_bytes(), const { &w::st(&UI_15B, TEXT, BG, Align::Right) });
            let mut line = Buf::<48>::new();
            let profile = if matches!(cfg.profile, Profile::Dwd(_)) { "DWD  50 Bd" } else { "Ham  45.45 Bd" };
            let _ = uwrite!(line, "{}  {} Hz shift", profile, cfg.profile.shift());
            if cfg.reverse { line.push(b"  REV"); }
            w::field(lcd, 8, 224, 47, 65, 60, line.as_bytes(), const { &w::st(&UI_12, SUB, BG, Align::Left) });
        }
        let mut guide = Buf::<40>::new();
        let failed =
            matches!(live.mode, ModeLive::Hf { freq, mode, loading: ferrite_core::msg::HF_SSB_FAILED, .. } if freq == dial && mode == app.set.hf.mode);
        let target = app.rtty_wanted(live).and_then(|_| app.rtty_target());
        let error = target.map(|hz| hz - cfg.centre());
        let msg: &[u8] = if failed {
            b"SSB tune failed"
        } else if app.rtty_wanted(live).is_none() {
            b"Tuning..."
        } else if let Some(target) = target {
            let delta = target - cfg.centre();
            let (action, hz) = match delta {
                d if d > 10 => ("Turn right", d),
                d if d < -10 => ("Turn left", -d),
                _ => ("Centred at", target),
            };
            let _ = uwrite!(guide, "{} {} Hz", action, hz);
            guide.as_bytes()
        } else {
            b"Waiting for tone pair"
        };
        if app.dirty(R_NOTE, Mix::new().b(msg).h(&error).h(&cfg.centre()).get()) {
            let color = match error { Some(e) if e.abs() <= 10 => GREEN, Some(_) => AMBER, None => SUB };
            w::field(lcd, 8, 224, 67, 87, 83, msg, &w::st(&UI_15B, color, BG, Align::Left));
            draw_tuning_scale(lcd, cfg, target, color);
        }
        for i in 0..ROWS {
            let row = app.rtty_text.rows[i];
            let len = row.iter().position(|&x| x == 0).unwrap_or(COLS);
            if app.dirty(R_FREQ + i, Mix::new().b(&row[..len]).get()) {
                let y = 133 + i as i32 * 20;
                w::field(lcd, 8, 224, y, y + 19, y + 16, &row[..len], const { &w::st(&UI_15B, TEXT, BG, Align::Left) });
            }
        }
    }
}

fn draw_tuning_scale(lcd: &mut impl Panel, cfg: Config, signal: Option<i16>, color: u16) {
    // Both rows cover the same +/-300 Hz trim range for this profile.
    let knob = cfg.centre();
    let low = cfg.profile.nominal_centre() - 300;
    let pos = |hz: i16| 76 + i32::from((hz - low).clamp(0, 600)) * 100 / 600;
    let mut af = Buf::<16>::new();
    let _ = uwrite!(af, "{} Hz", knob);
    let mut signal_label = Buf::<16>::new();
    if let Some(hz) = signal {
        let _ = uwrite!(signal_label, "{} Hz", hz);
    }
    ferrite_ui::canvas::banded(lcd, 8, 88, 224, 41, BG, |b| {
        let knob_x = pos(knob);
        b.text4(8, 101, b"Knob AF", &UI_12, TEXT, BG);
        b.text4(8, 123, b"Signal", &UI_12, color, BG);
        b.text4(182, 101, af.as_bytes(), &UI_12, TEXT, BG);
        for y in [97, 119] {
            b.fill(76, y, 101, 1, DIM);
            for tick in 0..=4 { b.fill(76 + tick * 25, y - 2, 1, 5, DIM); }
        }
        b.fill(knob_x - 3, 94, 7, 7, TEXT);
        if let Some(hz) = signal {
            let signal_x = pos(hz);
            b.text4(182, 123, signal_label.as_bytes(), &UI_12, color, BG);
            b.fill(signal_x - 3, 116, 7, 7, color);
            b.fill(knob_x, 101, 1, 8, color);
            b.fill(knob_x.min(signal_x), 108, (knob_x - signal_x).abs() + 1, 1, color);
            b.fill(signal_x, 108, 1, 8, color);
            if (signal_x - knob_x).abs() >= 8 {
                let direction = (signal_x - knob_x).signum();
                let mid = (signal_x + knob_x) / 2;
                for i in 1..=3 {
                    b.fill(mid - i * direction, 108 - i, 1, 1, color);
                    b.fill(mid - i * direction, 108 + i, 1, 1, color);
                }
            }
        } else {
            b.text4(182, 123, b"--", &UI_12, SUB, BG);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transcript_wraps_and_scrolls() {
        let mut t = Transcript::new();
        for &b in &[b'X'; COLS] {
            t.push(b);
        }
        for &b in b"Y\r\r\nZ" {
            t.push(b);
        }
        assert_eq!(t.lines().nth(1), Some(b"Y".as_slice()));
        assert_eq!(t.lines().nth(2), Some(b"Z".as_slice()));
        for _ in 0..ROWS {
            t.push(b'\n');
            t.push(b'A');
        }
        assert!(t.lines().all(|line| line == b"A"));
    }
}
