//! LAY-1 (local build, the owner, Nov 25, 2026): home's Single + meter layout (MENU 0 7 2): one slot, the active
//! one, under a big S-meter, the way a single-band receiver shows it; its settings under the frequency, and the
//! last message any decoder logged at the foot. The keys are home's, as in every layout (HOME-3).
//!
//! The meter is an instrument fitted to the radio, in its own colours whatever the theme (the owner's pictures,
//! Nov 25, 2026), 0 7 3 5 choosing its face: **Cream**, **Black** and **Yellow**, a printed scale (S1 to S9 in units,
//! +20 to +60 in red) with a red pointer on a shaded face; **Blue bars**, thin bars lit to the level on a pale blue
//! face; **VU white**, **VU blue**, **VU black** (VU-1, Nov 27, 2026), studio meters, the scale on an arc and a fine
//! needle (red on white, white on black). The pointer stays red at rest. Drawn with fills only (no pictures stored). Only the pointer's or the bars' strip is drawn again when the
//! level moves.

use super::shared::*;
use super::Cx;
use crate::chan::ChannelStore;
use crate::slot::{card_tone, mode_chip, shift_text, Item, STEPS};
use crate::App;
use ferrite_ui::assets::*;
use ferrite_ui::canvas;
use ferrite_ui::gfx::*;
use ferrite_ui::panel::Panel;
use ferrite_ui::text::Buf;
use ferrite_ui::widgets as w;

/// The meter's panel.
const MY: i32 = 23;
const MH: i32 = 76;
/// The scale's ends and its baseline.
const X0: i32 = 20;
const X1: i32 = 220;
const BASE: i32 = MY + 50;
/// S9's place on the scale: the units take 55 % of it, +60 dB the rest (room for "+20 +40 +60").
const S9X: i32 = X0 + (X1 - X0) * 55 / 100;
/// Bars in the Bars style.
const BARS: i32 = 40;

/// Where `dbm` sits on the scale, x: S0 (-127 dBm) at [`X0`], S9 (-73) at [`S9X`], S9 + 60 at [`X1`].
pub fn scale_x(dbm: i16) -> i32 {
    let d = dbm as i32;
    if d <= -127 {
        X0
    } else if d <= -73 {
        X0 + (d + 127) * (S9X - X0) / 54
    } else {
        (S9X + (d + 73) * (X1 - S9X) / 60).min(X1)
    }
}

/// x of S unit `s` (1-9), or of S9 + `s` dB for 20, 40, 60.
fn mark_x(s: i32) -> i32 {
    if s <= 9 { X0 + s * (S9X - X0) / 9 } else { S9X + s * (X1 - S9X) / 60 }
}

const MARKS: [(i32, &str); 8] = [(1, "1"), (3, "3"), (5, "5"), (7, "7"), (9, "9"), (20, "+20"), (40, "+40"), (60, "+60")];

/// A meter face: its own colours, whatever the theme (an instrument fitted to the radio, the owner's pictures):
/// the face's gradient top to bottom, its rim, the graduations and figures, the red of S9 and over, the pointer or
/// the lit bars, and the unlit bars.
#[derive(Clone, Copy)]
struct Face {
    top: (u8, u8, u8),
    bottom: (u8, u8, u8),
    rim: u16,
    ink: u16,
    red: u16,
    pointer: u16,
    lit: u16,
    unlit: u16,
    bars: bool,
    /// VU-1 (local build, the owner, Nov 27, 2026): a studio meter, the scale on an arc round a pivot under the
    /// face and a fine red needle; `num` the figures 1 to 9, `band` the arc's colour and `band_w` its width.
    arc: bool,
    num: u16,
    band: u16,
    band_w: i32,
    /// VU-2 (local build, the owner, Nov 27, 2026): a straight bar meter of fine segments (1), or a CB set's LED
    /// row with its SWR and CAL legend (2); `num` the figures 1 to 9 under it.
    seg: u8,
    /// The theme's colours instead (a flat face, SURFACE).
    themed: bool,
}

/// 0 7 3 5's faces: Cream (a pointer on a cream face), Black (a pointer on a dark face), Blue bars (bars on a
/// pale blue face), Yellow (a pointer on a yellow face, black graduations); then Theme and Theme bars, the same two
/// kinds in the theme's colours.
const FACES: [Face; 12] = [
    Face { top: (0xF6, 0xEC, 0xCE), bottom: (0xE2, 0xD2, 0xA8), rim: rgb565(0x4A, 0x46, 0x3E), ink: rgb565(0x12, 0x10, 0x0C), red: rgb565(0xC8, 0x1E, 0x1E), pointer: rgb565(0xD0, 0x14, 0x14), lit: 0, unlit: 0, bars: false, arc: false, num: 0, band: 0, band_w: 0, seg: 0, themed: false },
    Face { top: (0x48, 0x42, 0x3A), bottom: (0x16, 0x14, 0x10), rim: rgb565(0x8A, 0x84, 0x78), ink: rgb565(0xF2, 0xEA, 0xD4), red: rgb565(0xF0, 0x40, 0x30), pointer: rgb565(0xFF, 0x3A, 0x2A), lit: 0, unlit: 0, bars: false, arc: false, num: 0, band: 0, band_w: 0, seg: 0, themed: false },
    Face { top: (0xE4, 0xEE, 0xF6), bottom: (0xB0, 0xC6, 0xDA), rim: rgb565(0x46, 0x5A, 0x72), ink: rgb565(0x10, 0x24, 0x3E), red: rgb565(0xC0, 0x1C, 0x24), pointer: 0, lit: rgb565(0x1C, 0x4C, 0x8C), unlit: rgb565(0x9C, 0xB0, 0xC4), bars: true, arc: false, num: 0, band: 0, band_w: 0, seg: 0, themed: false },
    Face { top: (0xFC, 0xE0, 0x4C), bottom: (0xE8, 0xB4, 0x1C), rim: rgb565(0x3A, 0x30, 0x10), ink: rgb565(0x0C, 0x0A, 0x04), red: rgb565(0xB0, 0x10, 0x10), pointer: rgb565(0xC0, 0x08, 0x08), lit: 0, unlit: 0, bars: false, arc: false, num: 0, band: 0, band_w: 0, seg: 0, themed: false },
    Face { top: (0, 0, 0), bottom: (0, 0, 0), rim: LINE, ink: SUB, red: RED, pointer: RED, lit: 0, unlit: 0, bars: false, arc: false, num: 0, band: 0, band_w: 0, seg: 0, themed: true },
    Face { top: (0, 0, 0), bottom: (0, 0, 0), rim: LINE, ink: SUB, red: RED, pointer: 0, lit: GREEN, unlit: LINE, bars: true, arc: false, num: 0, band: 0, band_w: 0, seg: 0, themed: true },
    // VU-1: the owner's pictures (Nov 27, 2026): a white studio meter (a pale blue arc, blue figures, red from S9),
    // a black one with a broad blue arc and yellow figures, and a black one with a fine white arc; the needle white
    // on the black ones (the owner, Nov 27, 2026), red on the white one
    Face { top: (0xF4, 0xF4, 0xF0), bottom: (0xF4, 0xF4, 0xF0), rim: rgb565(0x5C, 0x64, 0x6C), ink: rgb565(0x1C, 0x2A, 0x44), red: rgb565(0xD8, 0x20, 0x20), pointer: rgb565(0xD8, 0x10, 0x10), lit: 0, unlit: 0, bars: false, arc: true, num: rgb565(0x1E, 0x4E, 0xA0), band: rgb565(0x8C, 0xB4, 0xE0), band_w: 3, seg: 0, themed: false },
    Face { top: (0x10, 0x12, 0x18), bottom: (0x10, 0x12, 0x18), rim: rgb565(0x6A, 0x70, 0x7C), ink: rgb565(0xD8, 0xDC, 0xE4), red: rgb565(0xF0, 0x34, 0x2C), pointer: rgb565(0xF8, 0xF8, 0xF8), lit: 0, unlit: 0, bars: false, arc: true, num: rgb565(0xF4, 0xC4, 0x20), band: rgb565(0x2C, 0x6C, 0xD4), band_w: 5, seg: 0, themed: false },
    Face { top: (0x06, 0x06, 0x06), bottom: (0x06, 0x06, 0x06), rim: rgb565(0x58, 0x58, 0x58), ink: rgb565(0xE8, 0xE8, 0xE8), red: rgb565(0xF0, 0x38, 0x30), pointer: rgb565(0xF8, 0xF8, 0xF8), lit: 0, unlit: 0, bars: false, arc: true, num: rgb565(0xF0, 0xC8, 0x30), band: rgb565(0xC8, 0xC8, 0xC8), band_w: 1, seg: 0, themed: false },
    // VU-2: the owner's pictures (Nov 27, 2026): the straight S-METRE bar, light grey and black (fine segments,
    // black or white to S9, red over it, pink when not lit), and a CB set's LED row (green to S9, red over it)
    Face { top: (0xF2, 0xF2, 0xEE), bottom: (0xDC, 0xDE, 0xDC), rim: rgb565(0x6A, 0x70, 0x74), ink: rgb565(0x18, 0x1C, 0x22), red: rgb565(0xD0, 0x24, 0x2C), pointer: rgb565(0xD0, 0x24, 0x2C), lit: rgb565(0x14, 0x16, 0x1A), unlit: rgb565(0xC2, 0xC4, 0xC4), bars: false, arc: false, num: rgb565(0x18, 0x1C, 0x22), band: rgb565(0xEC, 0xB4, 0xB8), band_w: 0, seg: 1, themed: false },
    Face { top: (0x0A, 0x0A, 0x0C), bottom: (0x0A, 0x0A, 0x0C), rim: rgb565(0x5C, 0x60, 0x66), ink: rgb565(0xE8, 0xEA, 0xEE), red: rgb565(0xF0, 0x3C, 0x3C), pointer: rgb565(0xF0, 0x3C, 0x3C), lit: rgb565(0xF4, 0xF6, 0xF8), unlit: rgb565(0x34, 0x36, 0x3A), bars: false, arc: false, num: rgb565(0xE8, 0xEA, 0xEE), band: rgb565(0x5A, 0x1E, 0x22), band_w: 0, seg: 1, themed: false },
    Face { top: (0x04, 0x04, 0x04), bottom: (0x04, 0x04, 0x04), rim: rgb565(0x50, 0x50, 0x50), ink: rgb565(0xF0, 0xC0, 0x18), red: rgb565(0xF0, 0x30, 0x20), pointer: rgb565(0xF0, 0x30, 0x20), lit: rgb565(0x3C, 0xE8, 0x3C), unlit: rgb565(0x0E, 0x3A, 0x10), bars: false, arc: false, num: rgb565(0xF0, 0xC0, 0x18), band: rgb565(0x48, 0x0C, 0x08), band_w: 0, seg: 2, themed: false },
];

impl Face {
    /// Its own colours kept out of the themes' tokens ([`ferrite_ui::theme::raw`]); a themed face as it is.
    fn own(self) -> Face {
        if self.themed {
            return self;
        }
        let r = ferrite_ui::theme::raw;
        Face { rim: r(self.rim), ink: r(self.ink), red: r(self.red), pointer: r(self.pointer), lit: r(self.lit), unlit: r(self.unlit), num: r(self.num), band: r(self.band), ..self }
    }

    /// The face's colour at row `y`: the top's flat behind the title row, the bottom's behind the figures, shaded
    /// between (so text sits on one colour, no band showing round it). Never a theme's token: the face is its own.
    fn at(&self, y: i32) -> u16 {
        if self.themed {
            return SURFACE;
        }
        let (a, b) = (MY + 24, BASE + 6);
        let t = (y.clamp(a, b) - a) as u32;
        let n = (b - a) as u32;
        let m = |p: u8, q: u8| ((p as u32 * (n - t) + q as u32 * t) / n) as u8;
        ferrite_ui::theme::raw(rgb565(m(self.top.0, self.bottom.0), m(self.top.1, self.bottom.1), m(self.top.2, self.bottom.2)))
    }

    /// The face's rows from `y0` to `y1`, inside the rim.
    fn ground(&self, lcd: &mut impl Panel, y0: i32, y1: i32) {
        for y in y0.max(MY + 2)..y1.min(MY + MH - 2) {
            lcd.fill(8, y, 224, 1, self.at(y));
        }
    }
}

/// VU-1: the arc's pivot (under the face, out of sight), its radius, and its half angle (radians) at the scale's ends.
const PX: f32 = 120.0;
const PY: f32 = (MY + 44 + 330) as f32;
const R: f32 = 330.0;
/// asin(100 / R): the scale's ends at [`X0`] and [`X1`].
const HALF: f32 = 0.3078;
/// The studio face's region: under the title row, down to the rim.
const VU_Y0: i32 = MY + 23;
const VU_Y1: i32 = MY + MH - 2;

/// `fg` over `bg` by `a`/255 (a smoothed edge), never one of the themes' tokens: the face is its own.
fn over(bg: u16, fg: u16, a: u8) -> u16 {
    let ch = |c: u16, sh: u16, bits: u32| ((c >> sh) & ((1 << bits) - 1)) as u32;
    let m = |p: u32, q: u32| (p * (255 - a as u32) + q * a as u32 + 127) / 255;
    let r = m(ch(bg, 11, 5), ch(fg, 11, 5));
    let g = m(ch(bg, 5, 6), ch(fg, 5, 6));
    let b = m(ch(bg, 0, 5), ch(fg, 0, 5));
    ferrite_ui::theme::raw((r << 11 | g << 5 | b) as u16)
}

/// floor, without std (the values here are on the screen: well inside i32).
fn floor(v: f32) -> i32 {
    let i = v as i32;
    if (i as f32) > v { i - 1 } else { i }
}

/// sin and cos for the small angles of the arc (|t| < 0.6: the series' error under 1e-5).
fn sin_cos(t: f32) -> (f32, f32) {
    let t2 = t * t;
    (t * (1.0 - t2 / 6.0 * (1.0 - t2 / 20.0 * (1.0 - t2 / 42.0))), 1.0 - t2 / 2.0 * (1.0 - t2 / 12.0 * (1.0 - t2 / 30.0)))
}

/// A scale x ([`X0`] to [`X1`]) as the needle's angle (0 straight up, negative to the left).
fn angle(x: i32) -> f32 {
    (x - (X0 + X1) / 2) as f32 / ((X1 - X0) / 2) as f32 * HALF
}

/// The point at `r` from the pivot, at angle `t`.
fn at(t: f32, r: f32) -> (f32, f32) {
    let (s, c) = sin_cos(t);
    (PX + r * s, PY - r * c)
}

/// A ray from the pivot at angle `t`, between radii `r0` (inner) and `r1`, `w` px wide, its edges smoothed into the
/// face (row by row: the rays are near upright), cut to the face.
fn ray(lcd: &mut impl Panel, face: &Face, t: f32, r0: f32, r1: f32, w: f32, c: u16) {
    let (x0, y0) = at(t, r1);
    let (x1, y1) = at(t, r0);
    let (top, bot) = (y0.max(VU_Y0 as f32), y1.min(VU_Y1 as f32));
    let slope = (x1 - x0) / (y1 - y0);
    let mut y = top as i32;
    while (y as f32) < bot {
        let xc = x0 + (y as f32 + 0.5 - y0) * slope;
        let (l, r) = (xc - w / 2.0, xc + w / 2.0);
        let (li, ri) = (floor(l), floor(r));
        let bg = face.at(y);
        for px in li..=ri {
            // the share of pixel px inside [l, r]
            let cov = ((px + 1) as f32).min(r) - (px as f32).max(l);
            if cov > 0.0 {
                let a = (cov.min(1.0) * 255.0) as u8;
                lcd.fill(px, y, 1, 1, if a > 245 { c } else { over(bg, c, a) });
            }
        }
        y += 1;
    }
}

/// The arc at radius `r`, `w` px thick (downward), from angle `t0` to `t1`, its top edge smoothed.
fn arc(lcd: &mut impl Panel, face: &Face, t0: f32, t1: f32, r: f32, w: i32, c: u16, cols: (i32, i32)) {
    let (xa, _) = at(t0, r);
    let (xb, _) = at(t1, r);
    for x in floor(xa + 0.5).max(cols.0)..=floor(xb + 0.5).min(cols.1) {
        let dx = x as f32 + 0.5 - PX;
        // y on the circle: PY - sqrt(r² - dx²), Newton's root from the parabola's guess
        let q = r * r - dx * dx;
        let mut g = r - dx * dx / (2.0 * r);
        for _ in 0..2 {
            g = 0.5 * (g + q / g);
        }
        let y = PY - g;
        let yi = floor(y);
        let frac = y - yi as f32;
        if (VU_Y0..VU_Y1).contains(&yi) {
            lcd.fill(x, yi, 1, 1, over(face.at(yi), c, ((1.0 - frac) * 255.0) as u8));
        }
        let (a, b) = ((yi + 1).max(VU_Y0), (yi + w).min(VU_Y1));
        if b > a {
            lcd.fill(x, a, 1, b - a, c);
        }
        if (VU_Y0..VU_Y1).contains(&(yi + w)) {
            lcd.fill(x, yi + w, 1, 1, over(face.at(yi + w), c, (frac * 255.0) as u8));
        }
    }
}

/// VU-1: the studio meter's face, scale and needle at scale x `x`: drawn whole when the needle moves (one band).
fn vu(lcd: &mut impl Panel, face: &Face, x: i32, c0: i32, c1: i32) {
    canvas::banded(lcd, c0, VU_Y0, c1 - c0, VU_Y1 - VU_Y0, face.at(VU_Y0), |lcd| {
        face.ground(lcd, VU_Y0, VU_Y1);
        let (t0, t9, t60) = (angle(X0), angle(S9X), angle(X1));
        // the figures over the arc, upright: 1 to 9 in the face's own colour, +20 to +60 in red
        for &(s, t) in &MARKS {
            let (fx, fy) = at(angle(mark_x(s)), R + 12.0);
            let tw = text4_width(t.as_bytes(), &UI_12);
            let (bx, by) = (fx as i32 - tw / 2, fy as i32);
            lcd.text4(bx.clamp(10, 230 - tw), by, t.as_bytes(), &UI_12, if s > 9 { face.red } else { face.num }, face.at(by - 5));
        }
        // the arc: the face's band to S9, red over it; a fine rule along its top
        arc(lcd, face, t0, t9, R, face.band_w, face.band, (c0, c1));
        arc(lcd, face, t9, t60, R, face.band_w, face.red, (c0, c1));
        // the ticks over the arc: a unit apart, longer at the printed ones, a half unit between; every 10 dB
        // over S9, and 5 between
        for s in 0..=18 {
            let h = if s % 4 == 2 { 6.0 } else if s % 2 == 0 { 4.0 } else { 2.5 };
            let x = X0 + s * (S9X - X0) / 18;
            ray(lcd, face, angle(x), R - 1.0, R + h, 1.2, face.ink);
        }
        for k in 1..=12 {
            let h = if k % 4 == 0 { 6.0 } else if k % 2 == 0 { 4.0 } else { 2.5 };
            ray(lcd, face, angle(S9X + k * 5 * (X1 - S9X) / 60), R - 1.0, R + h, 1.2, face.red);
        }
        // the needle: fine and red, from below the face to over the scale, a faint shadow beside it
        let t = angle(x);
        let sh = ferrite_ui::theme::raw(blend(face.at(VU_Y1 - 1), rgb565(0, 0, 0), 4));
        ray(lcd, face, t + 0.006, R - 60.0, R + 7.0, 1.6, sh);
        ray(lcd, face, t, R - 60.0, R + 9.0, 1.8, face.pointer);
    });
}

/// VU-2: the straight meters, drawn whole when the level moves (one band): fine segments in a sunk track, lit to
/// scale x `x` (S9 and over red), the unlit ones over S9 pink; or the CB set's LEDs under their SWR and CAL legend.
fn strip(lcd: &mut impl Panel, face: &Face, x: i32, c0: i32, c1: i32) {
    let (y0, y1) = (MY + 24, BASE + 6);
    canvas::banded(lcd, c0, y0, c1 - c0, y1 - y0, face.at(y0), |lcd| {
        face.ground(lcd, y0, y1);
        if face.seg == 1 {
            // the track, sunk: a shade line over it, a light one under
            let (ty, th) = (BASE - 17, 15);
            let dark = over(face.at(ty), rgb565(0, 0, 0), 60);
            let light = over(face.at(ty), rgb565(0xFF, 0xFF, 0xFF), 70);
            lcd.fill(X0 - 3, ty - 2, X1 - X0 + 7, 1, dark);
            lcd.fill(X0 - 3, ty + th + 1, X1 - X0 + 7, 1, light);
            let mut bx = X0;
            while bx <= X1 - 1 {
                let hi = bx >= S9X;
                let c = match (bx < x, hi) {
                    (true, false) => face.lit,
                    (true, true) => face.red,
                    (false, false) => face.unlit,
                    (false, true) => face.band,
                };
                lcd.fill(bx, ty, 2, th, c);
                bx += 4;
            }
            // the ticks over the figures: one a unit, every 10 dB over S9
            for s in 1..=9 {
                lcd.fill(mark_x(s), BASE + 1, 1, if s % 2 == 1 { 4 } else { 2 }, face.ink);
            }
            for k in 1..=6 {
                lcd.fill(mark_x(k * 10), BASE + 1, 1, if k % 2 == 0 { 4 } else { 2 }, face.red);
            }
        } else {
            // the CB set's legend: SWR at the left, 1 2 3 over the scale, CAL at the right, in the figures' yellow
            let ly = y0 + 10;
            let bg = face.at(ly - 5);
            lcd.text4(X0, ly, b"SWR", &UI_12, face.num, bg);
            for (t, at) in [(b"2".as_slice(), mark_x(4)), (b"3".as_slice(), mark_x(7))] {
                lcd.text4(at - text4_width(t, &UI_12) / 2, ly, t, &UI_12, face.num, bg);
            }
            lcd.text4(X1 - text4_width(b"CAL", &UI_12), ly, b"CAL", &UI_12, face.num, bg);
            // the LEDs: green to S9, red over it, lit to the level; dark ones when not
            let (ty, th) = (BASE - 15, 14);
            let mut bx = X0;
            while bx <= X1 - 4 {
                let hi = bx >= S9X;
                let c = match (bx < x, hi) {
                    (true, false) => face.lit,
                    (true, true) => face.red,
                    (false, false) => face.unlit,
                    (false, true) => face.band,
                };
                lcd.fill(bx, ty, 4, th, c);
                // a lit LED's glint, a shade lighter along its top
                if bx < x {
                    lcd.fill(bx, ty, 4, 2, over(c, rgb565(0xFF, 0xFF, 0xFF), 80));
                }
                bx += 6;
            }
        }
    });
}

/// VU-3: the face's strip (under the title row, over the figures) between columns `c0` and `c1`: the whole drawing
/// runs, cut to those columns.
#[allow(clippy::too_many_arguments)]
fn region3(lcd: &mut impl Panel, face: &Face, x: i32, lit: u8, open: bool, mix: bool, c0: i32, c1: i32) {
    let (c0, c1) = (c0.max(8), c1.min(232));
    if c1 <= c0 {
        return;
    }
    if face.arc {
        return vu(lcd, face, x, c0, c1);
    }
    if face.seg != 0 {
        return strip(lcd, face, x, c0, c1);
    }
    let (y0, y1) = (MY + 24, BASE + 6);
    canvas::banded(lcd, c0, y0, c1 - c0, y1 - y0, face.at(y0), |lcd| {
            face.ground(lcd, y0, y1);
            if !face.bars {
                // the scale: the baseline, a tick a unit (taller at the printed ones), every 10 dB above S9,
                // the red band from S9 up
                lcd.fill(X0, BASE, X1 - X0 + 1, 1, face.ink);
                for s in 0..=9 {
                    let h = if s % 2 == 1 { 9 } else { 5 };
                    lcd.fill(mark_x(s), BASE - h, 1, h, face.ink);
                }
                for k in 1..=6 {
                    let h = if k % 2 == 0 { 9 } else { 5 };
                    lcd.fill(mark_x(k * 10), BASE - h, 1, h, face.red);
                }
                lcd.fill(S9X, BASE + 1, X1 - S9X + 1, 3, face.red);
                // the pointer: a line with a head, always the face's red (the owner, Nov 25, 2026: a paler one at rest
                // read as another colour)
                let c = face.pointer;
                lcd.fill(x - 1, y0 + 6, 3, BASE + 4 - y0 - 6, c);
                lcd.fill(x - 4, y0 + 1, 9, 3, c);
                lcd.fill(x - 3, y0 + 4, 7, 2, c);
                lcd.fill(x - 2, y0 + 6, 5, 2, c);
            } else {
                // the bars: lit to the level (the Mix colours with 0 7 3 4), red from S9 up; shut, paler (the
                // owner reads a signal under the squelch, QRM, in it: Nov 25, 2026, kept)
                let pitch = (X1 - X0) / BARS;
                for i in 0..BARS {
                    let bx = X0 + i * pitch;
                    let over = bx >= S9X;
                    let c = if (i as u8) >= lit {
                        face.unlit
                    } else if mix {
                        ferrite_ui::theme::tricolour((i * w::METER_SEGS as i32 / BARS) as u8).unwrap_or(face.lit)
                    } else if over {
                        face.red
                    } else {
                        face.lit
                    };
                    let c = if (i as u8) < lit && !open && !face.themed { ferrite_ui::theme::raw(blend(face.unlit, c, 140)) } else { c };
                    let h = if over { 18 } else { 16 }; // over S9 a little taller (the owner: 22 was too tall)
                    lcd.fill(bx, BASE - h, pitch - 2, h, c);
                }
                lcd.fill(X0, BASE + 2, X1 - X0, 1, face.ink);
            }
    });
}

/// Single + meter.
pub fn render(app: &mut App, lcd: &mut impl Panel, cx: &Cx<impl ChannelStore>) {
    draw(app, lcd, cx, None);
}

/// LAY-1 (the owner, Nov 25, 2026): keyed from Single + meter, the Transmit screen keeps this look: the same
/// page, "TRANSMIT" and the time in red on the meter's face, the pointer at full scale (the radio cannot measure
/// its output: full means on the air), the frequency the one sent on. The Transmit screen's own keys, timeout and refusals stay its own (TX-22, TX-30, TX-50).
/// `mic`: 0 7 3 6 on Mic, the pointer follows the mic's level (a voice meter, full scale at 100 %).
pub fn render_tx(app: &mut App, lcd: &mut impl Panel, cx: &Cx<impl ChannelStore>, secs: u32, mic: Option<u8>) {
    draw(app, lcd, cx, Some((secs, mic)));
}

fn draw(app: &mut App, lcd: &mut impl Panel, cx: &Cx<impl ChannelStore>, tx: Option<(u32, Option<u8>)>) {
    let live = cx.live;
    let a = app.active;
    let lv = live.slots[a as usize];
    let style = app.set.meter_style % crate::settings::METER_STYLES.len() as u8;
    let face = FACES[style as usize % FACES.len()].own();
    let open = lv.squelch_open || tx.is_some();
    // the face, its rim, its title and the printed figures
    if app.dirty(1, Mix::new().h(&style).h(&ferrite_ui::theme::get()).h(&tx.is_some()).get()) {
        canvas::banded(lcd, 6, MY, 228, MH, BG, |lcd| {
            lcd.fill_r(6, MY, 228, MH, 5, face.rim);
            face.ground(lcd, MY, MY + MH);
            if tx.is_some() {
                // keyed: a red tag where the title was
                let tw = text4_width(b"TRANSMIT", &UI_12B) + 10;
                lcd.fill_r(12, MY + 4, tw, 16, 3, face.red);
                lcd.text4_rows(17, MY + 16, b"TRANSMIT", &UI_12B, ferrite_ui::theme::raw(rgb565(0xFF, 0xFA, 0xF0)), face.red, MY + 5, MY + 19);
            } else {
                lcd.text4_rows(14, MY + 17, b"S-METER", &UI_12B, face.ink, face.at(MY + 12), MY + 4, MY + 21);
            }
            for &(s, t) in MARKS.iter().filter(|_| !face.arc) {
                let x = mark_x(s);
                let tw = text4_width(t.as_bytes(), &UI_12);
                let c = if s > 9 { face.red } else if face.seg != 0 { face.num } else { face.ink };
                lcd.text4_rows((x - tw / 2).clamp(X0 - 6, X1 + 6 - tw), MY + MH - 6, t.as_bytes(), &UI_12, c, face.at(MY + MH - 10), MY + MH - 20, MY + MH - 2);
            }
        });
        app.drawn.hash[2] = 0;
        app.drawn.hash[3] = 0;
    }
    // the level as a word, top right; keyed, the time on the air in red
    let mut s = Buf::<8>::new();
    match tx {
        Some((secs, _)) => super::activity::mmss(secs, &mut s),
        None => s.set(w::s_text(lv.rssi).as_bytes()),
    }
    if app.dirty(2, Mix::new().h(&s).h(&open).h(&tx.is_some()).get()) {
        let bg = face.at(MY + 12);
        canvas::banded(lcd, 120, MY + 3, 106, 19, bg, |lcd| {
            face.ground(lcd, MY + 3, MY + 22);
            w::field(lcd, 120, 106, MY + 3, MY + 22, MY + 18, s.as_bytes(), &w::st(&UI_15B, if tx.is_some() { face.red } else { face.ink }, bg, Align::Right));
        });
    }
    // the moving part: the pointer over the scale, or the bars (keyed: full scale, the owner's ask)
    let x = match tx {
        Some((_, Some(mic))) => X0 + (X1 - X0) * mic.min(100) as i32 / 100,
        // the owner's user (f1loo-philippe571, Nov 27, 2026: "petite puissance ... le S-mètre est toujours au
        // maximum"): keyed, the pointer by the power set, Low a third of the scale, Mid two thirds, High full
        Some((_, None)) => X0 + (X1 - X0) * [35, 68, 100][app.tuned_cfg(a).power.min(2) as usize] / 100,
        None => scale_x(lv.rssi),
    };
    let lit = ((x - X0) * BARS / (X1 - X0)) as u8;
    let mix = ferrite_ui::theme::mix();
    // VU-3 (the owner, Nov 27, 2026: the meter slower than the Watch home's): the face's strip drawn whole only
    // when its look changes; when the level alone moves, only the columns where the pointer, the needle or the bars
    // were and now are (a full strip, 224 px by 32 and more, took tens of ms at the panel's clock)
    let look = Mix::new().h(&style).h(&open).h(&mix).h(&face.arc).get();
    let prev = app.drawn.meter[0].map(|(v, _, _)| v as i32);
    if app.dirty(3, look) || prev.is_none() {
        region3(lcd, &face, x, lit, open, mix, X0 - 12, X1 + 12);
    } else if let Some(p) = prev.filter(|&p| p != x) {
        // the columns a level at scale x takes: the pointer's head, the needle's slant, or the bars to it
        let span = |v: i32| -> (i32, i32) {
            if face.arc {
                let (a, _) = at(angle(v), R + 10.0);
                let (b, _) = at(angle(v), R - 61.0); // the needle runs from R - 60 (under the face) to R + 9
                (a.min(b) as i32 - 3, a.max(b) as i32 + 4)
            } else {
                (v - 6, v + 7)
            }
        };
        if face.arc || (!face.bars && face.seg == 0) {
            let (a, b) = (span(p), span(x));
            if a.1 < b.0 || b.1 < a.0 {
                region3(lcd, &face, x, lit, open, mix, a.0, a.1);
                region3(lcd, &face, x, lit, open, mix, b.0, b.1);
            } else {
                region3(lcd, &face, x, lit, open, mix, a.0.min(b.0), a.1.max(b.1));
            }
        } else {
            // the bars and segments between the old level and the new
            region3(lcd, &face, x, lit, open, mix, p.min(x) - 7, p.max(x) + 7);
        }
    }
    app.drawn.meter[0] = Some((x as u8, open, 0));
    // the slot's head: its letter, what it is, its state
    let (state, sc) = if tx.is_some() { ("TX", RED) } else { app.state(a, live) };
    let mut h = Buf::<32>::new();
    app.head_text(a, live, cx.store, &mut h);
    let hy = MY + MH + 4;
    if app.dirty(4, Mix::new().h(&a).h(&h).h(&state).get()) {
        canvas::banded(lcd, 0, hy, 240, 20, BG, |lcd| {
            w::badge(lcd, 8, hy + 3, a, true, BG);
            w::field(lcd, 26, 150, hy, hy + 18, hy + 14, w::fit(h.as_bytes(), &UI_12, 150), const { &w::st(&UI_12, SUB, BG, Align::Left) });
            if matches!(state, "RX" | "TX" | "MON" | "FM") {
                w::tag(lcd, 232, hy + 2, state.as_bytes(), sc, BG);
            } else if state != "idle" {
                w::field(lcd, 176, 56, hy, hy + 18, hy + 14, state.as_bytes(), &w::st(&UI_12, sc, BG, Align::Right));
            }
        });
    }
    // the frequency, big; a channel's name over it small (keyed: the frequency sent on, a repeater's input)
    let f = if tx.is_some() { super::transmit::tx_freq(app, a) } else { app.shown_freq(a, live) };
    let name = app.card_name(a, live, cx.store);
    let fy = hy + 22;
    if app.dirty(5, Mix::new().h(&f).h(&name).get()) {
        canvas::banded(lcd, 0, fy, 240, 56, BG, |lcd| {
            if name.is_empty() {
                w::freq_centred(lcd, 8, 232, fy + 48, f, &DIG_46, &DIG_28, FREQ, SUB, BG);
            } else {
                let nb = name.as_bytes();
                w::field(lcd, 8, 224, fy, fy + 30, fy + 26, w::fit(nb, &NAME_26, 224), &w::st(&NAME_26, TEXT, BG, Align::Left));
                w::freq(lcd, 8, 232, fy + 50, f, &DIG_17, &DIG_17, SUB, SUB, BG);
            }
        });
    }
    // the settings, label over value: mode, tone, power; step, offset, squelch
    let cfg = app.tuned_cfg(a);
    let mut v = [Buf::<16>::new(), Buf::<16>::new(), Buf::<16>::new(), Buf::<16>::new(), Buf::<16>::new(), Buf::<16>::new()];
    mode_chip(&cfg, &mut v[0]);
    card_tone(&cfg, &mut v[1]);
    if v[1].is_empty() {
        v[1].set(b"None");
    }
    v[2].set(super::transmit::power_name(app, a).as_bytes());
    let st = STEPS[cfg.step as usize % STEPS.len()].1;
    match st.strip_suffix(" kHz") {
        Some(k) => {
            v[3].set(k.as_bytes());
            v[3].push(b"k");
        }
        None => v[3].set(st.as_bytes()),
    }
    shift_text(&cfg, false, &mut v[4]);
    if v[4].is_empty() {
        v[4].set(b"Simplex");
    }
    let mut sq = Buf::<16>::new();
    app.item_text(Item::Squelch, false, &mut sq);
    v[5] = sq;
    // TONE-ID: the CTCSS or DCS code heard on the slot, whatever tone it is set to (the owner, Nov 25, 2026): in
    // the Tone cell, green while heard, labelled Heard
    let mut vc = [TEXT; 6];
    let mut labels = ["Mode", "Tone", "Power", "Step", "Offset", "Squelch"];
    if let Some((hd, c)) = super::shared::heard_chip(&lv).filter(|_| tx.is_none()) {
        (v[1], vc[1], labels[1]) = (hd, c, "Heard");
    }
    let sy = fy + 58;
    for (i, l) in labels.iter().enumerate() {
        let (x, y) = (8 + (i as i32 % 3) * 76, sy + (i as i32 / 3) * 32);
        if app.dirty(6 + i, Mix::new().h(&v[i]).h(&vc[i]).h(l).get()) {
            w::field(lcd, x, 74, y, y + 14, y + 11, l.as_bytes(), const { &w::st(&UI_12, SUB, BG, Align::Left) });
            w::field(lcd, x, 74, y + 14, y + 31, y + 27, v[i].as_bytes(), &w::st(&UI_12B, vc[i], BG, Align::Left));
        }
    }
    // the last message a decoder logged (POCSAG, ACARS, APRS, a sonde...): its source, who, how long ago, the text
    let data = cx.store.data();
    let ly = sy + 66;
    // read from the log only when it changed or a minute passed (its age): not each time the meter moves
    if !app.dirty(13, Mix::new().h(&data.version()).h(&(app.now / 60_000)).get()) {
        return;
    }
    let n = data.events().min(64);
    let last = (0..n).find_map(|i| data.event(i));
    let mut top = Buf::<40>::new();
    let mut sub = Buf::<64>::new();
    let mut age = Buf::<12>::new();
    if let Some(e) = &last {
        match e.src {
            crate::data::Src::Pocsag => {
                let _ = ufmt::uwrite!(top, "{}", e.id);
            }
            _ => top.push(e.name.as_bytes()),
        }
        sub.push(e.text.as_bytes());
        if e.ago_s != crate::data::AGO_UNKNOWN {
            super::lists::age_text(e.ago_s, &mut age);
        }
    }
    let tag = last.map(|e| e.src.name());
    if app.dirty(12, Mix::new().h(&tag).h(&top).h(&sub).h(&age).h(&last.map(|e| e.unread)).get()) {
        canvas::banded(lcd, 0, ly, 240, w::HINT_Y - ly, BG, |lcd| {
            lcd.fill(8, ly, 224, 1, LINE);
            match tag {
                Some(t) => {
                    let tw = text4_width(t.as_bytes(), &UI_12B) + 10;
                    w::tag(lcd, 8 + tw, ly + 4, t.as_bytes(), BLUE, BG);
                    let x = 8 + tw + 6;
                    w::field(lcd, x, 170 - x, ly + 2, ly + 20, ly + 16, w::fit(top.as_bytes(), &UI_12B, 170 - x), const { &w::st(&UI_12B, TEXT, BG, Align::Left) });
                    w::field(lcd, 170, 62, ly + 2, ly + 20, ly + 16, age.as_bytes(), const { &w::st(&UI_12, SUB, BG, Align::Right) });
                    w::wrap(lcd, 8, 224, ly + 20, w::HINT_Y - 1, ly + 34, 15, sub.as_bytes(), &UI_12, TEXT, BG);
                }
                None => {
                    w::field(lcd, 8, 224, ly + 2, ly + 20, ly + 16, b"Nothing decoded yet", const { &w::st(&UI_12, DIM, BG, Align::Left) });
                }
            }
        });
    }
}

#[cfg(test)]
pub(crate) fn test_pointer_colour(style: u8) -> u16 {
    FACES[style as usize % FACES.len()].pointer
}
