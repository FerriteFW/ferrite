//! The text screen's drawing in Ferrite XL (`ui-rt950xl`): the RM-08's, in its 16 px text (the screen's own size from
//! `ferrite_ui::panel`), adjusted where the portrait screen needs it.

use crate::screens::text::*;
use crate::screens::forms::{field_box, keypad, para};
use crate::App;
use ferrite_ui::fonts::*;
use ferrite_ui::panel::{Panel, H, W};
use ferrite_ui::text::Buf;
use ferrite_ui::widgets as w;
use ufmt::uwrite;

/// [`Text`]'s drawing.
pub(super) fn render(this: Text, app: &mut App, lcd: &mut impl Panel) {
    let t = app.text;
    if app.dirty(R_TOP, Mix::new().h(&this.to).h(&t).h(&this.mode).h(&this.tail).get()) {
        w::field(lcd, 8, W - 16, 24, 44, 40, this.to.label().as_bytes(), const { &w::st(&BODY_B, TEXT, BG, Align::Left) });
        field_box(lcd, 8, 44, W - 16, 30, b"", t.as_bytes(), true, this.tail == 0);
        if this.tail > 0 {
            // TEXT-12: the cursor inside the text, where field_box draws it (8 px in, baseline 64)
            let k = t.len() - (this.tail as usize).min(t.len());
            let x = 16 + text4_width(&t.as_bytes()[..k], &BODY_B);
            lcd.fill(x, 64 - 12, 2, 15, TEXT);
        }
        let mut c = Buf::<16>::new();
        let _ = uwrite!(c, "{}/{}", t.len(), this.to.max());
        w::field(lcd, 8, 100, 76, 98, 94, c.as_bytes(), const { &w::st(&BODY, SUB, BG, Align::Left) });
        ferrite_ui::canvas::banded(lcd, W - 132, 78, 132, 17, BG, |lcd| {
            w::tag(lcd, W - 8, 78, MODES[this.mode as usize % 4].as_bytes(), BLUE, BG);
        });
    }
    if app.dirty(R_HELP, Mix::new().h(&this.mode).h(&this.to).get()) {
        let m = this.keys();
        let (star, hash_): (&[u8], &[u8]) = if this.to.kind() == Kind::Digits {
            (b"", b"")
        } else if this.to.callsign() {
            // KEY-12: * (marked _) the space or a path's comma, # (marked ^) the letters' mode.
            (
                match this.to.kind() {
                    Kind::Path => b"comma",
                    Kind::Pattern => b"any",
                    _ => b"",
                },
                if this.mode == 0 { b"digits" } else { b"letters" },
            )
        } else {
            (b"space", MODES[this.next_mode() as usize].as_bytes())
        };
        keypad(lcd, if const { W > H } { 100 } else { 104 }, |d| legend(m, d), star, hash_);
        let tip = if this.to == TextFor::Clock {
            txt!("Year, month, day, hour, minute: 202610081430. Local time.")
        } else if this.to == TextFor::Capcode {
            txt!("The capcode's digits. Empty keeps every capcode.")
        } else if this.to == TextFor::ReplyTo {
            txt!("* alone: everyone. VE7*: every call starting VE7. Else one callsign-SSID.")
        } else if this.to == TextFor::AprsPath {
            txt!("Like WIDE1-1,WIDE2-1: up to 2 entries, * between.")
        } else if this.to.callsign() {
            txt!("Tap a key again for its next letter. Capitals only.")
        } else {
            txt!("Tap a key again for its next letter; # changes case, * is a space.")
        };
        // under the pad: its three rows on a landscape screen, four on the RT-950
        const TIP_Y: i32 = if const { W > H } { 178 } else { 206 };
        para(lcd, 8, TIP_Y, W - 16, ((w::HINT_Y - TIP_Y) / BODY_STEP).clamp(0, 4), BODY_STEP, crate::text::load(tip).as_bytes(), &BODY, SUB, BG);
    }
}

/// The FTX grid editor, drawn with panel primitives only (no `canvas::banded`).
/// Same stack-safe drawing as the RT-950 page; the body fonts follow this UI.
pub(super) fn draw_ftx_grid(s: Text, app: &mut App, lcd: &mut impl Panel) {
    let t = app.text;
    if app.dirty(R_TOP, Mix::new().h(&s.to).h(&t).h(&s.mode).h(&s.tail).get()) {
        w::field(lcd, 8, 224, 24, 41, 37, s.to.label().as_bytes(), const { &w::st(&BODY_B, TEXT, BG, Align::Left) });
        let (x, y, w_, h) = (8, 44, 224, 30);
        let cursor = s.tail == 0;
        lcd.fill(x, y, w_, h, BG);
        lcd.fill_r(x, y, w_, h, 2, FOCUS);
        let (vx, vb) = (x + 8, y + h / 2 + 5);
        let v = w::fit(t.as_bytes(), &BODY_B, x + w_ - vx - if cursor { 14 } else { 4 });
        let vw = lcd.text4_rows(vx, vb, v, &BODY_B, TEXT, FOCUS, vb - 15, vb + 4);
        if cursor {
            lcd.fill(vx + vw + 1, vb - 12, 7, 15, TEXT);
        }
        lcd.frame_r(x, y, w_, h, 2, BLUE);
        if s.tail > 0 {
            let k = t.len() - (s.tail as usize).min(t.len());
            let cx = 16 + text4_width(&t.as_bytes()[..k], &BODY_B);
            lcd.fill(cx, 64 - 12, 2, 15, TEXT);
        }
        let mut c = Buf::<16>::new();
        let _ = uwrite!(c, "{}/{}", t.len(), s.to.max());
        w::field(lcd, 8, 100, 78, 95, 91, c.as_bytes(), const { &w::st(&BODY, SUB, BG, Align::Left) });
        let mode = MODES[s.mode as usize % 4].as_bytes();
        lcd.fill(108, 78, 132, 17, BG);
        let tw = text4_width(mode, &BODY_B) + 10;
        let tx = 232 - tw;
        let back = if ferrite_ui::theme::get() == ferrite_ui::theme::NIGHT_RED { BLUE } else { BG };
        w::field(lcd, tx, tw, 78, 93, 90, mode, &w::st(&BODY_B, BLUE, back, Align::Center));
        lcd.frame_r(tx, 78, tw, 15, 1, BLUE);
    }
    if app.dirty(R_HELP, Mix::new().h(&s.mode).h(&s.to).get()) {
        let hash_: &[u8] = if s.mode == 0 { b"digits" } else { b"letters" };
        const ORDER: [u8; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 0, 11];
        const DIGITS: [u8; 10] = *b"0123456789";
        let m = s.keys();
        for (i, &k) in ORDER.iter().enumerate() {
            let (cx, cy) = (8 + (i as i32 % 3) * 76, 104 + (i as i32 / 3) * 24);
            lcd.fill(cx, cy, 72, 22, BG);
            lcd.frame_r(cx, cy, 72, 22, 1, LINE);
            let (key, text): (&[u8], &[u8]) = match k {
                10 => (b"*", b""),
                11 => (b"#", hash_),
                d => (core::slice::from_ref(&DIGITS[d as usize]), legend(m, d)),
            };
            let kw = lcd.text4_rows(cx + 6, cy + 16, key, &BODY_B, TEXT, BG, cy + 1, cy + 21);
            let shown = w::fit(text, &BODY, 72 - 18 - kw);
            lcd.text4_rows(cx + 12 + kw, cy + 16, shown, &BODY, SUB, BG, cy + 1, cy + 21);
        }
        let tip = ftx_grid_tip();
        let (px, py, pw, lines, lh) = (8, 206, 224, 2, 17);
        lcd.fill(px, py, pw, lines * lh, BG);
        let (mut line, mut rest) = (0, tip.as_bytes());
        while !rest.is_empty() && line < lines {
            let mut cut = rest.len();
            if let Some(nl) = rest.iter().position(|&c| c == b'\n') {
                cut = nl;
            }
            if text4_width(&rest[..cut], &BODY) > pw {
                let fits = |i: usize| text4_width(&rest[..i], &BODY) <= pw;
                cut = (1..cut).rev().find(|&i| rest[i] == b' ' && fits(i)).unwrap_or_else(|| w::fit(rest, &BODY, pw).len());
            }
            let base = py + line * lh + BODY.ascent as i32 + (lh - BODY.line_h as i32) / 2;
            lcd.text4_rows(px, base, &rest[..cut], &BODY, SUB, BG, py + line * lh, py + (line + 1) * lh);
            rest = &rest[cut..];
            rest = rest.strip_prefix(b" ").or_else(|| rest.strip_prefix(b"\n")).unwrap_or(rest);
            line += 1;
        }
    }
}
