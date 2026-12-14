//! DEC-20 (local build, Nov 23, 2026): the Sondes screen (MENU 0 3 9): one slot on top (the active one: its letter,
//! frequency and S-meter), the page under it for what the decoder chosen with ◀▶ hears: RS41 radiosondes (SONDE-1
//! to SONDE-13), or SSTV pictures. 0.9.8 (the owner, Nov 27, 2026): ACARS and POCSAG are Ferrite's own now (MENU 0
//! 3 8, and 0 4 2's Pager mode on slot C's chip modem); this build's pages for them are gone.
//!
//! SSTV: Ferrite's own SSTV screen (MENU 0 3 7, chapter 27a: Robot 36, Martin, Scottie, PD, receive and send) does
//! the pictures; this page opens it, and hold OK tunes the active slot to the ISS's SSTV downlink first.

use super::lists::*;
use super::shared::{Mix, R_ROW};
use ferrite_ui::gfx::Gfx;
use super::{Cx, Hints, View};
use crate::chan::ChannelStore;
use crate::data::Src;
use crate::keys::{KeyEvent, Press};
use crate::{App, Screen};
use crate::hints;
use ferrite_core::freq::Freq10;
use ferrite_core::keys::Key;
use ferrite_ui::panel::Panel;
use ferrite_ui::text::Buf;
use ufmt::uwrite;

/// The decoders, in ◀▶'s order.
pub const MODES: [&str; 2] = ["Sondes", "SSTV"];
/// SSTV: Ferrite's own SSTV screen, opened from here.
pub const SSTV: u8 = 1;
/// SONDE-1 (local build): RS41 radiosondes, through the chip's own FSK modem.
pub const SONDE: u8 = 0;
/// SONDE-1: where hold OK goes in 400-406 MHz (FM): the last sonde heard first, then these.
/// The owner's (Nov 25, 2026): Trappes' M10/M20 near 401.000 MHz and 404.000 at the end (heard there, not read).
pub const SONDE_GROUP: [Freq10; 9] = [40_270_000, 40_300_000, 40_370_000, 40_410_000, 40_450_000, 40_510_000, 40_530_000, 40_100_000, 40_400_000];

/// SONDE-1: what the Sondes page shows: the last frame read (and when, the app's ms), its frequency, the frames
/// read since the page opened, and the modem's frames that didn't read.
/// RS41: donnees conservees pour l'affichage apres decodage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CompactFix {
    pub serial: [u8; 8],
    pub frame: u16,
    pub pos: bool,
    pub lat_e7: i32,
    pub lon_e7: i32,
    pub alt_m: i32,
    pub climb_cms: i16,
    pub speed_cms: u16,
    pub course: u16,
    pub sats: u8,
}

impl From<ferrite_core::sonde::Fix> for CompactFix {
    fn from(f: ferrite_core::sonde::Fix) -> Self {
        Self {
            serial: f.serial,
            frame: f.frame,
            pos: f.pos,
            lat_e7: f.lat_e7,
            lon_e7: f.lon_e7,
            alt_m: f.alt_m,
            climb_cms: f.climb_cms,
            speed_cms: f.speed_cms,
            course: f.course,
            sats: f.sats,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SondeView {
    pub fix: Option<CompactFix>,
    pub at: u32,
    pub freq: Freq10,
    pub count: u16,
    pub bad: u16,
    /// SONDE-2: the sonde's calibration pieces gathered, and the last temperature (tenths of a degree C).
    pub cal: ferrite_core::sonde::Calib,
    pub temp: Option<i16>,
    /// SONDE-4: the highest point this sonde reached, whether its burst was seen, and when it was last logged.
    pub top: i32,
    pub burst: bool,
    pub logged: u32,
    /// SONDE-5: the modem set-up tried (\* walks them), and what the modem did since the page opened.
    pub variant: u8,
    pub syncs: u16,
    pub dones: u16,
    /// SONDE-7: frames the audio decoder found since the page opened.
    pub audio: u16,
    /// SONDE-6: the sonde type chosen with ▲▼ (an index into [`SONDE_TYPES`]): only the RS41 is read.
    pub kind: u8,
}

/// SONDE-6: the types ▲▼ walk, and why the others aren't read here: listen only (the owner, Nov 25, 2026: the
/// squelch held open on the page, nothing decoded; M10 and M20 never can be, 9600 baud past the chip's audio and
/// modem).
pub const SONDE_TYPES: [(&str, &[u8]); 4] = [
    ("RS41", b""),
    ("M10", b"Listen only: not decodable"),
    ("M20", b"Listen only: not decodable"),
    ("DFM", b"Listen only: not decoded yet"),
];
/// An ACARS message's label, as the log keeps it (two characters in `x`).
pub fn acars_label(x: u16) -> [u8; 2] {
    x.to_be_bytes()
}

/// SSTV-1: SSTV's group: the ISS's SSTV downlink (FM; ARISS events).
pub const SSTV_GROUP: [Freq10; 1] = [14_580_000];

impl App {
    /// SONDE-1: the RS41 modem wanted: the Decode screen up on Sondes (and not in Low Power Mode).
    pub fn sonde_wanted(&self) -> bool {
        matches!(self.screen, Screen::Decode(d) if d.mode == SONDE) && !self.low_power()
    }

    /// SONDE-5: what the Radio task is told: 0 off, else 1 + the set-up tried.
    pub fn sonde_cmd(&self) -> u8 {
        if self.sonde_wanted() && self.sonde.kind == 0 { 1 + self.sonde.variant } else { 0 }
    }

    /// SONDE-5: the modem's counts since the page opened (the firmware's, for the page).
    pub fn sonde_counts(&mut self, syncs: u16, dones: u16) {
        (self.sonde.syncs, self.sonde.dones) = (syncs, dones);
    }

    /// SONDE-7: the page holding the active slot's squelch open (the Sondes page: the audio decoder needs the audio
    /// whatever the squelch says).
    pub fn page_monitor_wanted(&self) -> bool {
        self.sonde_wanted()
    }

    /// SONDE-7: the active slot's squelch held open while the page is up (the audio decoder needs the audio whatever
    /// the squelch says), back as the user had it after.
    pub fn sonde_monitor(&self, on: bool) -> ferrite_core::msg::RadioCmd {
        ferrite_core::msg::RadioCmd::Monitor { slot: self.active, on: on || self.monitor & 1 << self.active != 0 }
    }

    /// SONDE-7: the audio decoder's frames since the page opened.
    pub fn sonde_audio(&mut self, n: u16) {
        self.sonde.audio = n;
    }

    /// SONDE-1: a frame from the modem: read, and shown; the first of a sonde (a new serial) with a toast. Off the
    /// page, dropped. SONDE-4: what goes in the event log: the sonde's first frame with a position, one every 30 s
    /// after, and its burst (it was rising, it now falls fast, a hundred metres under its highest), with a popup.
    pub fn sonde_raw(&mut self, r: &ferrite_core::sonde::Raw) -> Option<crate::data::Event> {
        if !self.sonde_wanted() {
            return None;
        }
        // SONDE-7: the audio decoder's frames come in the modem's order, without the frequency
        let lsb = r.variant != ferrite_core::sonde::AUDIO && ferrite_core::sonde::VARIANTS[r.variant as usize % ferrite_core::sonde::VARIANTS.len()].2;
        let mut r = *r;
        if r.freq == 0 {
            r.freq = self.slots[self.active as usize].freq();
        }
        let r = &r;
        let Some(f) = ferrite_core::sonde::frame_as(&r.bytes, r.inv, lsb) else {
            self.sonde.bad = self.sonde.bad.wrapping_add(1);
            return None;
        };
        let new = self.sonde.fix.is_none_or(|o| o.serial != f.serial);
        let mut cal = self.sonde.cal;
        cal.take(&f);
        let temp = match f.meas.and_then(|m| cal.temperature(m)) {
            Some(t) => Some((t * 10.0) as i16),
            None if new => None,
            None => self.sonde.temp,
        };
        let (mut top, mut burst, mut logged) = if new { (i32::MIN, false, 0) } else { (self.sonde.top, self.sonde.burst, self.sonde.logged) };
        let mut log = None;
        if f.pos {
            let fell = !burst && top != i32::MIN && f.climb_cms < -300 && f.alt_m < top - 100 && top > 3000;
            top = top.max(f.alt_m);
            let due = logged == 0 || self.now.wrapping_sub(logged) >= 30_000;
            if fell || due {
                logged = self.now.max(1);
                let mut text = Buf::<40>::new();
                let c = f.climb_cms as i32;
                if fell {
                    burst = true;
                    let _ = uwrite!(text, "Burst at {} m", top);
                    let mut body = Buf::<28>::new();
                    let _ = uwrite!(body, "{} m, falling", top);
                    self.show_popup(b"Sonde burst", body.as_bytes());
                } else {
                    let _ = uwrite!(text, "{} {}.{} m/s", if c < 0 { "Down" } else { "Up" }, c.abs() / 100, c.abs() % 100 / 10);
                }
                log = Some(crate::data::Event {
                    src: Src::Sonde,
                    ago_s: 0,
                    freq: r.freq,
                    slot: self.active,
                    unread: true,
                    id: f.frame as u32,
                    x: f.alt_m.clamp(0, 65_535) as u16,
                    y: f.climb_cms as u16,
                    pos: Some(crate::data::Pos { lat: f.lat_e7, lon: f.lon_e7 }),
                    part: 0,
                    name: Buf::from(&f.serial[..]),
                    text: Buf::from(text.as_bytes()),
                });
            }
        }
        self.sonde = SondeView { fix: Some(CompactFix::from(f)), at: self.now, freq: r.freq, count: self.sonde.count.wrapping_add(1), cal, temp, top, burst, logged, ..self.sonde };
        if new {
            self.show_toast(b"RS41", &f.serial, false);
        }
        log
    }

}

/// The first list row under the slot's block (two rows tall).
const FIRST: usize = 2;
/// The meter's redraw region (past the list's rows).
const METER_ROW: usize = ROWS2 as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Decode {
    pub mode: u8,
}

super::shared::mix_fields!(Decode { mode });

impl View for Decode {
    fn name(self) -> &'static str {
        "Sondes"
    }

    fn timeout(self) -> Option<u32> {
        None // it watches: no timeout back to home
    }

    fn own_arrows(self) -> bool {
        true // ◀▶ pick the decoder
    }

    fn own_hold_menu(self) -> bool {
        true // hold OK: the mode's group
    }

    fn key(self, app: &mut App, e: KeyEvent, store: &impl ChannelStore) {
        use Press::*;
        let _ = store;
        match (e.key, e.press) {
            (Key::Left | Key::Right, Short | Repeat) => {
                let d = if e.key == Key::Right { 1 } else { MODES.len() as u8 - 1 };
                app.screen = Screen::Decode(Decode { mode: (self.mode + d) % MODES.len() as u8 });
            }
            // SSTV: Ferrite's own SSTV screen (0 3 7, chapter 27a) receives and sends; OK opens it, hold OK tunes the
            // active slot to the ISS's SSTV downlink first
            (Key::Menu, Short) if self.mode == SSTV => app.open(super::nav::Dest::Sstv),
            (Key::Menu, Long) if self.mode == SSTV => {
                super::entry::tune_vfo(app, app.active, SSTV_GROUP[0]);
                app.open(super::nav::Dest::Sstv);
                app.show_toast(b"SSTV", b"ISS 145.800", false);
            }
            // SONDE-6: ▲▼ the sonde type
            (Key::Up | Key::Down, Short) if self.mode == SONDE => {
                let n = SONDE_TYPES.len() as u8;
                let k = if e.key == Key::Up { (app.sonde.kind + n - 1) % n } else { (app.sonde.kind + 1) % n };
                app.sonde.kind = k;
                let (name, why) = SONDE_TYPES[k as usize];
                app.show_toast(name.as_bytes(), if why.is_empty() { b"read here" } else { why }, false);
            }
            // SONDE-5: * the modem's next set-up (bit order, bandwidth), the counts from zero
            (Key::Star, Short) if self.mode == SONDE => {
                let v = (app.sonde.variant + 1) % ferrite_core::sonde::VARIANTS.len() as u8;
                (app.sonde.variant, app.sonde.syncs, app.sonde.dones) = (v, 0, 0);
                let mut t = Buf::<24>::new();
                let _ = uwrite!(t, "{}", (b'A' + v) as char);
                app.show_toast(b"Sonde modem", t.as_bytes(), false);
            }
            // SONDE-1: hold OK: the next of the band's frequencies (the last sonde heard first), in FM
            (Key::Menu, Long) if self.mode == SONDE => {
                let a = app.active as usize;
                let last = app.sonde.fix.map(|_| app.sonde.freq).filter(|&f| f != 0);
                let mut list = [0 as Freq10; SONDE_GROUP.len() + 1];
                let n = match last {
                    Some(f) => {
                        list[0] = f;
                        let mut k = 1;
                        for &g in SONDE_GROUP.iter().filter(|&&g| g != f) {
                            list[k] = g;
                            k += 1;
                        }
                        k
                    }
                    None => {
                        list[..SONDE_GROUP.len()].copy_from_slice(&SONDE_GROUP);
                        SONDE_GROUP.len()
                    }
                };
                let at = list[..n].iter().position(|&f| app.slots[a].vfo_mode && app.slots[a].vfo == f);
                let f = list[at.map_or(0, |i| (i + 1) % n)];
                super::entry::tune_vfo(app, app.active, f);
                let s = &mut app.slots[a];
                if s.cfg.mode != 0 || s.cfg.narrow {
                    (s.cfg.mode, s.cfg.narrow) = (0, false); // FM, wide (slot::MODES)
                    app.send_slot(a as u8);
                }
                let mut t = Buf::<16>::new();
                let _ = uwrite!(t, "{}.{}", f / 100_000, ferrite_ui::text::Zero(f % 100_000 / 100, 3));
                app.show_toast(b"Sondes", t.as_bytes(), false);
            }
            (Key::Exit, Short) => app.back(),
            _ => {}
        }
    }

    fn render(self, app: &mut App, lcd: &mut impl Panel, cx: &Cx<impl ChannelStore>) {
        let data = cx.store.data();
        let a = app.active as usize;
        let lv = &cx.live.slots[a];
        let freq = app.shown_freq(a as u8, cx.live);
        let lit = ferrite_ui::widgets::meter_level(lv.rssi);
        app.page(lcd, self.mode);
        if !app.gate((self, data.version(), freq, lit, lv.squelch_open, app.slots[a].vfo_mode, (self.mode == SONDE).then_some((app.sonde, app.now / 1000)))) {
            return;
        }
        // the head: the slot and the decoder (and whether it is on)
        let mut l = Buf::<24>::new();
        let vm = if app.slots[a].vfo_mode { "VFO" } else { "CH" };
        let _ = uwrite!(l, "{} \u{b7} {}", (b'A' + a as u8) as char, vm);
        let mut r = Buf::<24>::new();
        let _ = uwrite!(r, "{}", MODES[self.mode as usize % MODES.len()]);
        if self.mode == SONDE {
            let _ = uwrite!(r, " {}", SONDE_TYPES[app.sonde.kind as usize % SONDE_TYPES.len()].0);
        }
        app.list_head(lcd, l.as_bytes(), r.as_bytes());
        // the one slot, big: its frequency, and the S-meter under it (DEC-20)
        let open = lv.squelch_open;
        {
            use ferrite_ui::gfx::{BG, DIM, GREEN, SUB, SURFACE, TEXT};
            let (y, h) = (LIST_Y, 2 * ROW2_H);
            // the block's ground once, the frequency when it changes, the meter's segments when they do: each
            // pixel written once per change (DISP-25)
            if app.dirty(R_ROW, 1) {
                lcd.fill(0, y, 240, h - 1, SURFACE);
                lcd.fill(0, y + h - 1, 240, 1, BG);
            }
            if app.dirty(R_ROW + 1, Mix::new().h(&freq).get()) {
                ferrite_ui::widgets::freq_centred(lcd, 8, 232, y + 34, freq, &ferrite_ui::assets::DIG_28, &ferrite_ui::assets::UI_15B, TEXT, SUB, SURFACE);
            }
            if app.dirty(R_ROW + METER_ROW, Mix::new().h(&lit).h(&open).get()) {
                ferrite_ui::widgets::meter(lcd, 20, y + 46, None, lit, if open { GREEN } else { DIM }, SURFACE);
            }
        }
        if self.mode == SSTV {
            app.empty(lcd, b"SSTV: Ferrite's own screen", b"OK: open; hold OK: ISS 145.800");
            return;
        }
        sonde_page(app, lcd, data, freq);
    }

    fn hints(self, _app: &App) -> Hints {
        if self.mode == SONDE {
            hints!("UP/DOWN" "Type", "*" "Modem", "Hold OK" "Next")
        } else {
            hints!("LEFT/RIGHT" "Mode", "Hold OK" "ISS", "BACK" "Back")
        }
    }
}

fn sonde_page(app: &mut App, lcd: &mut impl Panel, data: &dyn crate::data::Data, freq: Freq10) {
    use super::lists::{compass_name, dist_bearing, dist_text};
    let v = app.sonde;
    let mut row = FIRST;
    if let Some(f) = v.fix {
        let age = app.now.wrapping_sub(v.at) / 1000;
        let (mut t, mut r, mut sub) = (Buf::<20>::new(), Buf::<12>::new(), Buf::<40>::new());
        t.set(&f.serial);
        let _ = uwrite!(r, "{} s", age.min(999));
        match v.temp {
            Some(t) => {
                let _ = uwrite!(sub, "{}{}.{}\u{b0}C \u{b7} frame {}", if t < 0 { "-" } else { "" }, t.abs() / 10, t.abs() % 10, f.frame);
            }
            None => {
                let _ = uwrite!(sub, "T soon \u{b7} frame {}", f.frame);
            }
        }
        app.row2(lcd, row, &Row2 { tag: b"RS41", title: t.as_bytes(), right: r.as_bytes(), sub: sub.as_bytes(), ..Default::default() });
        row += 1;
        if f.pos {
            let (mut t, mut r, mut sub) = (Buf::<20>::new(), Buf::<12>::new(), Buf::<40>::new());
            let _ = uwrite!(t, "{} m", f.alt_m);
            // SONDE-2: rising or falling, and how fast
            let c = f.climb_cms as i32;
            let word = match c {
                ..=-50 => "Down",
                50.. => "Up",
                _ => "Level",
            };
            let _ = uwrite!(r, "{} {}.{} m/s", word, c.abs() / 100, c.abs() % 100 / 10);
            let lat = f.lat_e7;
            let lon = f.lon_e7;
            let _ = uwrite!(
                sub,
                "{}.{} {} {}.{} {}",
                lat.abs() / 10_000_000,
                ferrite_ui::text::Zero((lat.abs() % 10_000_000 / 100) as u32, 5),
                if lat < 0 { "S" } else { "N" },
                lon.abs() / 10_000_000,
                ferrite_ui::text::Zero((lon.abs() % 10_000_000 / 100) as u32, 5),
                if lon < 0 { "W" } else { "E" }
            );
            app.row2(lcd, row, &Row2 { tag: b"Pos", title: t.as_bytes(), right: r.as_bytes(), sub: sub.as_bytes(), ..Default::default() });
            row += 1;
            let here = data.fix().map(|x| x.pos).or_else(|| app.set.fixed_on.then_some(app.set.fixed));
            let (mut t, mut r, mut sub) = (Buf::<20>::new(), Buf::<12>::new(), Buf::<40>::new());
            match here {
                Some(h) => {
                    let (m, deg) = dist_bearing(h, crate::data::Pos { lat, lon });
                    let mut d = Buf::<12>::new();
                    dist_text(m, app.set.units, &mut d);
                    t.set(d.as_bytes());
                    let _ = uwrite!(r, "{}\u{b0} {}", deg, compass_name(deg));
                }
                None => t.set(b"No position here"),
            }
            let sp = f.speed_cms as u32 * 36 / 1000; // km/h
            let _ = uwrite!(sub, "{} km/h to {}\u{b0} \u{b7} {} sats", sp, f.course, f.sats);
            app.row2(lcd, row, &Row2 { tag: b"Dist", title: t.as_bytes(), right: r.as_bytes(), sub: sub.as_bytes(), ..Default::default() });
            row += 1;
        }
    }
    app.rows_end(lcd, row, ROWS2, ROW2_H);
    if row == FIRST {
        let (name, why) = SONDE_TYPES[v.kind as usize % SONDE_TYPES.len()];
        if !why.is_empty() {
            let mut t = Buf::<32>::new();
            let _ = uwrite!(t, "{}: listen only", name);
            app.empty(lcd, t.as_bytes(), why);
        } else if ferrite_core::sonde::BAND.contains(&freq) {
            // SONDE-5: the modem's set-up and what it did (the field test: syncs found, frames done, read)
            let mut l = Buf::<40>::new();
            let _ = uwrite!(l, "Audio {} \u{b7} modem {} {}/{}", v.audio, (b'A' + v.variant) as char, v.syncs, v.dones);
            app.empty(lcd, b"Listening for RS41 sondes", l.as_bytes());
        } else {
            app.empty(lcd, b"Not in 400-406 MHz", b"Hold OK: 402.700, then the next");
        }
    }
}


impl super::shared::MixIn for SondeView {
    fn mix(&self, m: super::shared::Mix) -> super::shared::Mix {
        m.h(&self.at)
            .h(&self.freq)
            .h(&self.count)
            .h(&self.bad)
            .h(&self.temp)
            .h(&self.top)
            .h(&self.burst)
            .h(&self.variant)
            .h(&self.syncs)
            .h(&self.dones)
            .h(&self.audio)
            .h(&self.kind)
    }
}
