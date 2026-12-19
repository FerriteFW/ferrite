//! The FTX records screen's drawing on the RT-950 Pro (`ui-rt950`, the default UI).

use super::*;
use crate::screens::lists::{mhz_text, Txt};
use crate::chan::ChannelStore;
use crate::App;
use ferrite_core::ftx_qso::{FtxQso, LogMode};
use ferrite_ui::assets::*;
use ferrite_ui::gfx::*;
use ferrite_ui::panel::Panel;
use ferrite_ui::text::Buf;
use ufmt::uwrite;

const ROW_H: i32 = 38;
const LIST_Y: i32 = 46;

pub(super) fn draw(s: FtxRecords, app: &mut App, lcd: &mut impl Panel, st: &impl ChannelStore) {
    app.page(lcd, s.detail);
    let data = st.data();
    let n = data.ftx_qsos();
    let ver = data.version();
    if s.detail {
        let rec = data.ftx_qso(s.cur.sel);
        if app.dirty(R_ROW, Mix::new().h(&true).h(&s.cur.sel).h(&n).h(&ver).get()) {
            draw_detail(lcd, rec);
        }
        return;
    }
    if app.dirty(R_TOP, Mix::new().h(&false).h(&n).get()) {
        lcd.fill(0, 20, 240, 26, BG);
        let mut h = Buf::<24>::new();
        let _ = uwrite!(h, "FTX Records ({})", n);
        lcd.text4(8, 38, h.as_bytes(), &UI_14, TEXT, BG);
        lcd.fill(0, 45, 240, 1, LINE);
    }
    if app.dirty(R_ROW, Mix::new().h(&false).h(&s.cur.sel).h(&s.cur.top).h(&n).h(&ver).get()) {
        draw_list(lcd, s, data, n);
    }
}

pub(super) fn draw_list(lcd: &mut dyn Panel, s: FtxRecords, data: &dyn crate::data::Data, n: u16) {
    if n == 0 {
        lcd.fill(0, LIST_Y, 240, ROW_H * ROWS as i32, BG);
        let t = b"No QSO records";
        let x = (240 - text4_width(t, &UI_12)) / 2;
        lcd.text4(x, LIST_Y + 24, t, &UI_12, SUB, BG);
        return;
    }
    for row in 0..ROWS {
        let y = LIST_Y + row as i32 * ROW_H;
        let i = s.cur.top.saturating_add(row);
        if i >= n {
            lcd.fill(0, y, 240, ROW_H, BG);
            continue;
        }
        let Some(rec) = data.ftx_qso(i) else {
            lcd.fill(0, y, 240, ROW_H, BG);
            continue;
        };
        let sel = i == s.cur.sel;
        let bg = if sel { BLUE } else { BG };
        let fg = if sel { BLUE_FG } else { TEXT };
        let sub = if sel { BLUE_FG } else { SUB };
        lcd.fill(0, y, 240, ROW_H - 1, bg);
        lcd.fill(0, y + ROW_H - 1, 240, 1, LINE);

        // Top line: peer_call + band on left, TXn stage on right.
        let mut l1 = Buf::<24>::new();
        l1.push(rec.peer_call.as_bytes());
        let bn = band_name(rec.freq);
        if !bn.is_empty() {
            l1.push(b" ");
            l1.push(bn.as_bytes());
        }
        lcd.text4(8, y + 15, l1.as_bytes(), &UI_14, fg, bg);

        let mut st = Buf::<8>::new();
        let _ = uwrite!(st, "TX{}", rec.stage);
        if rec.doubtful {
            st.push(b"*");
        }
        let sc = if sel {
            BLUE_FG
        } else if rec.doubtful {
            AMBER
        } else {
            GREEN
        };
        let sw = text4_width(st.as_bytes(), &UI_12);
        lcd.text4(232 - sw, y + 15, st.as_bytes(), &UI_12, sc, bg);

        // Second line: S:.. R:.. on left, start MM-DD HH:MM on right.
        let mut rs = Buf::<12>::new();
        let mut rr = Buf::<12>::new();
        fmt_rst(rec.rst_sent, &mut rs);
        fmt_rst(rec.rst_rcvd, &mut rr);
        let mut l2 = Buf::<28>::new();
        let _ = uwrite!(l2, "S:{} R:{}", Txt(rs.as_bytes()), Txt(rr.as_bytes()));
        lcd.text4(8, y + 32, l2.as_bytes(), &UI_12, sub, bg);

        let mut tm = Buf::<16>::new();
        fmt_short_utc(rec.start_time, &mut tm);
        let tw = text4_width(tm.as_bytes(), &UI_12);
        lcd.text4(232 - tw, y + 32, tm.as_bytes(), &UI_12, sub, bg);
    }
}

/// `FT8`, `FT4`, a reserved nibble `2..=14`, or nothing for an old record (`15`).
pub(super) fn push_mode(mode: LogMode, out: &mut Buf<4>) {
    out.clear();
    match mode.nibble() {
        0 => out.set(b"FT8"),
        1 => out.set(b"FT4"),
        15 => {}
        n => {
            let _ = uwrite!(out, "{}", n);
        }
    }
}

pub(super) fn draw_detail(lcd: &mut dyn Panel, rec: Option<FtxQso>) {
    lcd.fill(0, 20, 240, 260, BG);
    let Some(r) = rec else {
        lcd.text4(8, 48, b"Record missing", &UI_12, SUB, BG);
        return;
    };
    let mut head = Buf::<28>::new();
    head.push(r.peer_call.as_bytes());
    head.push(if r.doubtful { b" (Unfinished)" } else { b" (Confirmed)" });
    lcd.text4(8, 36, head.as_bytes(), &UI_14, if r.doubtful { AMBER } else { GREEN }, BG);

    let mut f = Buf::<16>::new();
    mhz_text(r.freq, &mut f);
    let mut mode = Buf::<4>::new();
    push_mode(r.mode, &mut mode);
    let mut sub = Buf::<40>::new();
    if mode.as_bytes().is_empty() {
        let _ = uwrite!(sub, "{} MHz  TX {} Hz", Txt(f.as_bytes()), r.tx_hz);
    } else {
        let _ = uwrite!(sub, "{}  {} MHz  TX {} Hz", Txt(mode.as_bytes()), Txt(f.as_bytes()), r.tx_hz);
    }
    lcd.text4(8, 52, sub.as_bytes(), &UI_12, SUB, BG);
    lcd.fill(0, 58, 240, 1, LINE);

    let mut start = Buf::<24>::new();
    let mut end = Buf::<24>::new();
    fmt_utc(r.start_time, &mut start);
    fmt_utc(r.end_time, &mut end);
    let mut rs = Buf::<12>::new();
    let mut rr = Buf::<12>::new();
    fmt_rst(r.rst_sent, &mut rs);
    fmt_rst(r.rst_rcvd, &mut rr);
    let mut mg = Buf::<8>::new();
    let mut pg = Buf::<8>::new();
    fmt_grid(r.my_grid, &mut mg);
    fmt_grid(r.peer_grid, &mut pg);

    let rows: [(&[u8], &[u8]); 9] = [
        (b"Start", start.as_bytes()),
        (b"End", end.as_bytes()),
        (b"My call", r.my_call.as_bytes()),
        (b"Peer", r.peer_call.as_bytes()),
        (b"Stage", stage_label(r.stage).as_bytes()),
        (b"RST sent", rs.as_bytes()),
        (b"RST rcvd", rr.as_bytes()),
        (b"My grid", mg.as_bytes()),
        (b"Peer grid", pg.as_bytes()),
    ];
    for (i, (k, v)) in rows.iter().enumerate() {
        let y = 76 + i as i32 * 22;
        lcd.text4(8, y, k, &UI_12, SUB, BG);
        let vw = text4_width(v, &UI_12);
        lcd.text4(232 - vw, y, v, &UI_12, TEXT, BG);
        lcd.fill(8, y + 5, 224, 1, LINE);
    }
}
