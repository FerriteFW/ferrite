//! Fox hunt (MENU 0 4 6): the active slot's signal level, for finding a transmitter. The level now in home's frequency
//! digits at twice their size, its peak, a bar scaled to the last few seconds (turning a directional antenna, a dB or two shows), and a
//! history graph scrolling to the left (the newest on the right, scaled to the levels it shows).
//!
//! The level is the slot's RSSI as read (`rssi_raw`, dBm), which the Radio task polls every 50 ms while one slot
//! listens; the screen shows it at the UI's tick, as home's meter. While this screen is up the display stays lit
//! and Battery Save is held off, from its own tick. The receiver is left as everywhere, its AGC on: close in, the reading follows the
//! signal up past 0 dBm.
//!
//! Keys: ▲▼ the history's length (5 to 60 s), 1 starts the graph (its scale with it), the bar and the peak again, 2
//! clears the peak. Each UI's numbers are in `ui/<ui>/geometry.rs` (`fox`); the drawing is here.

use super::shared::*;
use super::{Cx, Hints, View};
use crate::chan::ChannelStore;
use crate::hints;
use crate::keys::{KeyEvent, Press};
use crate::screens::geometry::fox::*;
use crate::{App, Screen};
use ferrite_core::keys::Key;
use ferrite_core::msg::{LiveAll, RadioCmd};
use ferrite_ui::fonts::{BODY, BODY_ADV, BODY_B, TITLE};
use ferrite_ui::gfx::*;
use ferrite_ui::panel::{Panel, W};
use ferrite_ui::text::Buf;
use ferrite_ui::widgets as w;
use ufmt::uwrite;

/// The history lengths ▲▼ step through, seconds.
pub const SPANS: [u8; 5] = [5, 10, 20, 30, 60];
/// The history's columns, one a pixel, centred on the screen.
pub const GW: usize = 224;
/// Columns in one of the graph's redraw regions (7 of them).
const GROUP: usize = 32;
/// The graph's scale: the levels it shows, this much room above and below, at least this many dB top to bottom.
const PAD: i32 = 2;
const MIN_SPAN: i32 = 20;
/// The bar's window: [`WIN_N`] slices of [`WIN_MS`] (4 s), each the weakest and strongest reading in it. Its scale is
/// what they span, [`BAR_PAD`] dB of room, at least [`BAR_MIN`] dB: a short window, so turning an antenna shows a dB or
/// two, where the history's scale moves too slowly to.
const WIN_N: usize = 16;
const WIN_MS: u32 = 250;
const BAR_PAD: i32 = 1;
const BAR_MIN: i32 = 6;
/// Battery Save is held off by an activity this often (it holds the receiver on for 10 s after one).
const AWAKE_MS: u32 = 4000;
/// The level's font: home's active frequency font, drawn at twice its size.
use ferrite_ui::assets::DIG_46 as LEVEL;
const END_W: i32 = 5 * BODY_ADV;

/// The screen's own state (the readings are in [`FoxState`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fox {
    /// Index into [`SPANS`].
    pub span: u8,
}

/// The readings, as dBm + 160 (1-255: -159 to +95 dBm, the chip's whole range; 0 none). The history is one byte a
/// graph column (the App's RAM is counted: `ram_is_small`), each the strongest reading in its time (the length /
/// [`GW`]), the newest last, the oldest overwritten.
#[derive(Clone, Debug)]
pub struct FoxState {
    buf: [u8; GW],
    /// The next column's place, and how many there are.
    head: u8,
    n: u8,
    /// The strongest reading in the column being filled, and when it started (app ms).
    acc: u8,
    at: u32,
    /// The strongest reading since the peak was cleared.
    pub peak: u8,
    /// The reading now: the big number.
    pub cur: u8,
    /// The bar's window: each slice's weakest and strongest (255 and 0: none), the slice being filled and when it
    /// started (app ms).
    win_lo: [u8; WIN_N],
    win_hi: [u8; WIN_N],
    win_i: u8,
    win_at: u32,
    /// The last Battery Save hold (app ms).
    awake_at: u32,
}

impl Default for FoxState {
    fn default() -> Self {
        FoxState {
            buf: [0; GW],
            head: 0,
            n: 0,
            acc: 0,
            at: 0,
            peak: 0,
            cur: 0,
            win_lo: [255; WIN_N],
            win_hi: [0; WIN_N],
            win_i: 0,
            win_at: 0,
            awake_at: 0,
        }
    }
}

/// A column's time for a history of `span_s` seconds, ms.
pub fn col_ms(span_s: u8) -> u32 {
    (span_s as u32 * 1000 / GW as u32).max(1)
}

impl FoxState {
    /// The history empty from `now` (a new length starts its graph again).
    pub fn clear(&mut self, now: u32) {
        (self.head, self.n, self.acc, self.at) = (0, 0, 0, now);
    }

    /// Everything from `now`: the history, the bar's window and the peak (key 1, and opening the screen).
    pub fn reset(&mut self, now: u32) {
        self.clear(now);
        (self.win_lo, self.win_hi, self.win_at, self.peak) = ([255; WIN_N], [0; WIN_N], now, 0);
    }

    fn push(&mut self, v: u8) {
        self.buf[self.head as usize] = v;
        self.head = ((self.head as usize + 1) % GW) as u8;
        self.n = (self.n as usize + 1).min(GW) as u8;
    }

    /// The column `age` steps back (0 the newest finished one); 0 for none.
    pub fn sample(&self, age: usize) -> u8 {
        if age >= self.n as usize {
            0
        } else {
            self.buf[(self.head as usize + GW - 1 - age) % GW]
        }
    }

    /// A reading at `now`: the peak; into the column being filled (its strongest), the column finished when its time
    /// is up, and columns at the reading now for any time a slow pass skipped (the time line kept); and the bar's
    /// window likewise, a slice each [`WIN_MS`].
    pub fn feed(&mut self, now: u32, v: u8, col_ms: u32) {
        self.cur = v;
        if v != 0 {
            self.peak = self.peak.max(v);
        }
        let k = now.wrapping_sub(self.win_at) / WIN_MS;
        for _ in 0..(k as usize).min(WIN_N) {
            self.win_i = ((self.win_i as usize + 1) % WIN_N) as u8;
            (self.win_lo[self.win_i as usize], self.win_hi[self.win_i as usize]) = (255, 0);
        }
        if k != 0 {
            self.win_at = if k as usize >= WIN_N { now } else { self.win_at.wrapping_add(k * WIN_MS) };
        }
        if v != 0 {
            let i = self.win_i as usize;
            (self.win_lo[i], self.win_hi[i]) = (self.win_lo[i].min(v), self.win_hi[i].max(v));
        }
        self.acc = self.acc.max(v);
        let k = now.wrapping_sub(self.at) / col_ms;
        if k == 0 {
            return;
        }
        let acc = core::mem::take(&mut self.acc);
        self.push(acc);
        for _ in 1..(k as usize).min(GW) {
            self.push(v);
        }
        self.at = if k as usize >= GW { now } else { self.at.wrapping_add(k * col_ms) };
    }

    /// The graph's scale over the columns shown: (bottom, top) as levels; None with nothing to show.
    pub fn scale(&self) -> Option<(u8, u8)> {
        let (mut lo, mut hi) = (255u8, 0u8);
        for age in 0..self.n as usize {
            let v = self.sample(age);
            if v != 0 {
                (lo, hi) = (lo.min(v), hi.max(v));
            }
        }
        (hi != 0).then(|| scale_around(lo, hi, PAD, MIN_SPAN))
    }

    /// The bar's scale over the last few seconds: (bottom, top) as levels; None with nothing read in them.
    pub fn bar_scale(&self) -> Option<(u8, u8)> {
        let lo = self.win_lo.iter().copied().min().unwrap_or(255);
        let hi = self.win_hi.iter().copied().max().unwrap_or(0);
        (hi != 0).then(|| scale_around(lo, hi, BAR_PAD, BAR_MIN))
    }

    /// The graph's columns, the newest on the right, 0 for none.
    pub fn columns(&self) -> [u8; GW] {
        core::array::from_fn(|i| self.sample(GW - 1 - i))
    }
}

/// A scale around the levels `lo`..`hi`: `pad` dB of room each side, at least `min` dB, within 1..255.
pub fn scale_around(lo: u8, hi: u8, pad: i32, min: i32) -> (u8, u8) {
    let (mut l, mut h) = (lo as i32 - pad, hi as i32 + pad);
    if h - l < min {
        let mid = (l + h) / 2;
        (l, h) = (mid - min / 2, mid + min - min / 2);
    }
    if l < 1 {
        (l, h) = (1, h + 1 - l);
    }
    if h > 255 {
        (l, h) = (l - (h - 255), 255);
    }
    (l as u8, h as u8)
}

/// `v`'s length on a scale, of `len` px: 0 for none, at least a pixel.
pub fn on_scale(v: u8, (lo, hi): (u8, u8), len: i32) -> i32 {
    if v == 0 { 0 } else { (v.saturating_sub(lo) as i32 * len / (hi as i32 - lo as i32).max(1)).clamp(1, len) }
}

/// A level as "-87" (with `unit`, "-87 dBm"); "-" for none.
pub fn dbm(v: u8, unit: bool) -> Buf<12> {
    let mut b = Buf::<12>::new();
    if v == 0 {
        b.push(b"-");
    } else {
        let _ = uwrite!(b, "{}", v as i16 - 160);
    }
    if unit {
        b.push(b" dBm");
    }
    b
}

/// The active slot's reading now, as dBm + 160 (1-255), 0 before one: 0 dBm with no carrier is a snapshot's
/// default; a real 0 dBm is close in, a carrier there.
pub fn level(app: &App, live: &LiveAll) -> u8 {
    let s = &live.slots[app.active as usize];
    if s.rssi_raw == 0 && !s.carrier { 0 } else { (s.rssi_raw + 160).clamp(1, 255) as u8 }
}

/// Every tick of the screen: the display held lit, as a key would (the level is read off it), and Battery Save held
/// off (a sleeping receiver reads nothing).
fn keep_awake(app: &mut App) {
    app.seen = app.now;
    if app.now.wrapping_sub(app.fox.awake_at) >= AWAKE_MS {
        app.fox.awake_at = app.now;
        app.out.push(RadioCmd::Activity);
    }
}

/// MENU 0 4 6: everything from now, 10 s of history.
pub fn open(app: &mut App) -> Screen {
    let now = app.now;
    app.fox.reset(now);
    app.fox.cur = 0;
    Screen::Fox(Fox { span: 1 })
}

impl Fox {
    /// The history's length, seconds.
    pub fn secs(self) -> u8 {
        SPANS[self.span as usize % SPANS.len()]
    }
}

impl View for Fox {
    fn name(self) -> &'static str {
        "Fox hunt"
    }

    fn key(self, app: &mut App, e: KeyEvent, _: &impl ChannelStore) {
        use Press::*;
        let now = app.now;
        match (e.key, e.press) {
            (Key::Up | Key::Down, Short | Repeat) => {
                let d: i32 = if e.key == Key::Up { 1 } else { -1 };
                let span = (self.span as i32 + d).clamp(0, SPANS.len() as i32 - 1) as u8;
                if span != self.span {
                    app.fox.clear(now); // the columns' time changes: the graph starts again
                }
                app.screen = Screen::Fox(Fox { span });
            }
            (Key::Digit(1), Short) => app.fox.reset(now),
            (Key::Digit(2), Short) => app.fox.peak = 0,
            (Key::Exit, Short) => app.back(),
            _ => {}
        }
    }

    fn tick(self, app: &mut App, live: &LiveAll) {
        let (now, v) = (app.now, level(app, live));
        app.fox.feed(now, v, col_ms(self.secs()));
        keep_awake(app);
    }

    fn render(self, app: &mut App, lcd: &mut impl Panel, cx: &Cx<impl ChannelStore>) {
        let a = app.active;
        let f = app.slot(a).freq();
        let open = cx.live.slots[a as usize].squelch_open;
        let (v, pk) = (app.fox.cur, app.fox.peak);
        // The header: the slot and its frequency, the peak.
        let (y0, y1, base) = HEAD;
        if app.dirty(1, Mix::new().h(&a).h(&f).h(&pk).get()) {
            w::badge(lcd, 8, y0 + (y1 - y0 - w::BADGE) / 2, a, true, BG);
            let fx = 8 + w::BADGE + 6;
            w::field(lcd, fx, W / 2 - fx, y0, y1, base, w::freq3(f).as_bytes(), const { &w::st(&BODY_B, TEXT, BG, Align::Left) });
            let mut p = Buf::<16>::new();
            p.push(b"Peak ");
            p.push(dbm(pk, false).as_bytes());
            w::field(lcd, W / 2, W / 2 - 8, y0, y1, base, p.as_bytes(), const { &w::st(&BODY_B, AMBER, BG, Align::Right) });
            lcd.fill(0, y1 + 1, W, 1, LINE);
        }
        // The level, in home's frequency font at twice its size, green while the squelch is open.
        let (ny, nh) = NUM;
        if app.dirty(2, Mix::new().h(&v).h(&open).get()) {
            let num = if v == 0 { Buf::<12>::from(&b"---"[..]) } else { dbm(v, false) };
            let dh = 2 * LEVEL.glyph(b'0' as u32).map_or(34, |g| g.h as i32);
            let nw = 2 * text4_width(num.as_bytes(), &LEVEL);
            let x = (W - nw - UNIT_GAP - text4_width(b"dBm", &TITLE)) / 2;
            let base = ny + (nh + dh) / 2;
            let c = if open { GREEN } else { TEXT };
            ferrite_ui::canvas::banded(lcd, 0, ny, W, nh, BG, |lcd| {
                lcd.text4_x2_rows(x, base, num.as_bytes(), &LEVEL, c, BG, ny, ny + nh);
                lcd.text4_rows(x + nw + UNIT_GAP, base, b"dBm", &TITLE, SUB, BG, ny, ny + nh);
            });
        }
        // The bar on the last few seconds' scale, its ends' levels beside it.
        let (by0, by1, bbase) = BAR;
        let bx = 8 + END_W + 6;
        let bw = W - 2 * bx;
        let bs = app.fox.bar_scale();
        let fill = bs.map_or(0, |s| on_scale(v, s, bw - 2));
        if app.dirty(3, Mix::new().h(&bs).h(&fill).get()) {
            let (lo, hi) = bs.map_or((Buf::new(), Buf::new()), |(l, h)| (dbm(l, false), dbm(h, false)));
            w::field(lcd, 8, END_W, by0, by1, bbase, lo.as_bytes(), const { &w::st(&BODY, SUB, BG, Align::Right) });
            w::field(lcd, W - 8 - END_W, END_W, by0, by1, bbase, hi.as_bytes(), const { &w::st(&BODY, SUB, BG, Align::Left) });
            let y = (by0 + by1 + 1 - BAR_H) / 2;
            ferrite_ui::canvas::banded(lcd, bx, y, bw, BAR_H, BG, |lcd| {
                lcd.fill(bx, y, bw, BAR_H, LINE);
                lcd.fill(bx + 1, y + 1, bw - 2, BAR_H - 2, SURFACE);
                if fill > 0 {
                    lcd.fill(bx + 1, y + 1, fill, BAR_H - 2, BLUE);
                }
            });
        }
        // The history graph, a region of [`GROUP`] columns redrawn when its columns or the scale change.
        let (top, gbase) = GRAPH;
        let gh = gbase - top;
        let x0 = (W - GW as i32) / 2;
        let sc = app.fox.scale();
        let cols = app.fox.columns();
        for g in 0..GW / GROUP {
            if lcd.input_pending() {
                return; // the rest stays dirty: the key first
            }
            let part = &cols[g * GROUP..(g + 1) * GROUP];
            if !app.dirty(4 + g, Mix::new().h(&part).h(&sc).get()) {
                continue;
            }
            let gx = x0 + (g * GROUP) as i32;
            ferrite_ui::canvas::banded(lcd, gx, top, GROUP as i32, gh + 1, BG, |lcd| {
                if let Some(sc) = sc {
                    for (k, &cv) in part.iter().enumerate() {
                        let h = on_scale(cv, sc, gh);
                        if h > 0 {
                            lcd.fill(gx + k as i32, gbase - h, 1, h, BLUE);
                        }
                    }
                }
                lcd.fill(gx, gbase, GROUP as i32, 1, LINE);
            });
        }
        // Under the graph: its scale and its length.
        let mut t = Buf::<32>::new();
        match sc {
            Some((lo, hi)) => {
                t.push(dbm(lo, false).as_bytes());
                t.push(b" to ");
                t.push(dbm(hi, true).as_bytes());
            }
            None => t.push(b"No reading yet"),
        }
        let mut s = Buf::<8>::new();
        let _ = uwrite!(s, "{} s", self.secs());
        let (fy0, fy1, fbase) = FOOT;
        let sw = 5 * BODY_ADV;
        if app.dirty(4 + GW / GROUP, Mix::new().h(&t).h(&s).get()) {
            w::field(lcd, 8, W - 16 - sw, fy0, fy1, fbase, t.as_bytes(), const { &w::st(&BODY, SUB, BG, Align::Left) });
            w::field(lcd, W - 8 - sw, sw, fy0, fy1, fbase, s.as_bytes(), const { &w::st(&BODY_B, TEXT, BG, Align::Right) });
        }
    }

    fn hints(self, _: &App) -> Hints {
        hints!(UD "Length", "1" "Reset", "2" "Peak")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The history: a column each col_ms, holding the strongest reading in its time; a late tick fills the gap
    /// with the reading now; never more than the graph's columns.
    #[test]
    fn feed_and_sample() {
        let mut s = FoxState::default();
        s.reset(1000);
        s.feed(1040, 50, 100);
        s.feed(1080, 55, 100);
        assert_eq!(s.n, 0, "the column still filling");
        s.feed(1100, 52, 100);
        assert_eq!((s.n, s.sample(0)), (1, 55), "its strongest");
        s.feed(1400, 70, 100);
        assert_eq!((s.n, s.sample(0), s.sample(2), s.sample(3)), (4, 70, 70, 55));
        assert_eq!((s.peak, s.cur), (70, 70));
        s.feed(1400 + 100_000, 40, 100);
        assert_eq!(s.n as usize, GW, "a long gap: the whole graph, never more");
        assert_eq!(s.sample(GW), 0);
        assert_eq!(col_ms(5), 22);
        assert_eq!(col_ms(60), 267);
    }

    /// The scales: the levels shown with room around them, at least a span, within 1..255.
    #[test]
    fn scales() {
        let mut s = FoxState::default();
        s.reset(0);
        assert_eq!(s.scale(), None);
        for (t, v) in [(100, 40), (200, 80), (300, 60)] {
            s.feed(t, v, 100);
        }
        assert_eq!(s.scale(), Some((38, 82)));
        assert_eq!(scale_around(60, 60, PAD, MIN_SPAN), (50, 70), "one level: 20 dB around it");
        assert_eq!(scale_around(1, 3, PAD, MIN_SPAN), (1, 21));
        assert_eq!(scale_around(250, 254, PAD, MIN_SPAN), (235, 255));
        assert_eq!(scale_around(60, 61, BAR_PAD, BAR_MIN), (57, 63), "the bar's: 6 dB at least");
        assert_eq!((on_scale(0, (40, 80), 100), on_scale(40, (40, 80), 100), on_scale(60, (40, 80), 100), on_scale(90, (40, 80), 100)), (0, 1, 50, 100));
    }

    /// The bar's window: the last 4 s only; older readings drop out of its scale.
    #[test]
    fn bar_window() {
        let mut s = FoxState::default();
        s.reset(0);
        assert_eq!(s.bar_scale(), None);
        s.feed(100, 40, 100);
        for t in (200..3000).step_by(50) {
            s.feed(t, 70 + (t / 50 % 3) as u8, 100);
        }
        assert_eq!(s.bar_scale(), Some((39, 73)), "the weak reading 3 s ago still in");
        for t in (3000..4500).step_by(50) {
            s.feed(t, 70 + (t / 50 % 3) as u8, 100);
        }
        assert_eq!(s.bar_scale(), Some((68, 74)), "4 s on: only the last readings (70-72), 6 dB at least");
        s.feed(60_000, 0, 100);
        assert_eq!(s.bar_scale(), None, "nothing read for a long while");
    }

    /// Columns: the newest on the right, nothing left of the oldest.
    #[test]
    fn columns_newest_right() {
        let mut s = FoxState::default();
        s.reset(0);
        for i in 1..=50u32 {
            s.feed(i * 100, i as u8 + 10, 100);
        }
        let c = s.columns();
        assert_eq!(c[GW - 1], 60, "newest at the right edge");
        assert_eq!(c[GW - 50], 11, "the oldest 50 columns in");
        assert_eq!(c[0], 0, "before the history: nothing");
    }
}
