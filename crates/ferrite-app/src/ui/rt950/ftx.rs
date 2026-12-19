//! The FTX monitor's drawing on the RT-950 Pro (`ui-rt950`, the default UI).

use super::*;
use crate::screens::opts::OPTS_ROW_H;
use crate::App;
use ferrite_ui::assets::*;
use ferrite_ui::gfx::*;
use ferrite_ui::panel::Panel;
use ferrite_ui::text::Buf;
use ufmt::uwrite;

/// Waterfall strip between the 15 s bar (`y = 44..48`) and the decoded list.
const WF_Y: i32 = 48;
const WF_H: i32 = 32;
/// Rows of the decoded list (`12 × 18 = 216 px`, `y = 80..296`, above `HINT_Y = 300`).
const ROW_H: i32 = 18;
const LIST_Y: i32 = 80;

/// `ft8d`-aligned row colours (`ft8.html` / `MainScreen.kt`).
const BG_TX: u16 = rgb565(0x3B, 0x30, 0x10);
const BG_TO_ME: u16 = rgb565(0x16, 0x4A, 0x22);
const BG_WK_CALL: u16 = rgb565(0x1E, 0x88, 0xE5);
const BG_WK_GRID: u16 = rgb565(0x2E, 0x7D, 0x32);
const BG_WK_NEW: u16 = rgb565(0x7B, 0x1F, 0xA2);
const BG_SLOT_ODD: u16 = rgb565(0x16, 0x1B, 0x26);
const WHITE: u16 = rgb565(0xFF, 0xFF, 0xFF);

pub(super) fn draw(s: Ftx, app: &mut App, lcd: &mut impl Panel, cx_live: &ferrite_core::msg::LiveAll, data: &dyn crate::data::Data) {
    // Monitor (false) and settings (true) are the two pages; moving `s.opt` within 1..=8 must NOT clear the page.
    let cleared = app.page(lcd, s.opt != 0);
    if s.opt != 0 {
        draw_opts(s, app, lcd, data);
        return;
    }
    let freq = ftx::rx_freq(&s);
    let name = ftx::band_label(&s);
    let clock = app.sat_now().is_some();
    let (sec, ms) = ftx::utc_clock(app, data);
    // The bar is 15 whole units in both protocols: FT8's 15 s slots, FT4's 7.5 s slots in half seconds.
    let slot_s = if !clock {
        0
    } else if s.ft4 {
        let p = ferrite_core::ftx_ft4::slot_phase(u64::from(sec) * 1000 + u64::from(ms));
        (u32::from(p.elapsed_ms) / 500) as u8
    } else {
        (sec % 15) as u8
    };
    let tx_on = s.tx || ftx::tx_live(cx_live);
    let live = data.ftx();
    let n = live.map_or(0, |l| l.len());
    let ver = live.map_or(0, |l| l.version());
    let mode = s.mode as u8;
    let ft4 = s.ft4 as u8;
    let patch = ftx::patch_pct(cx_live);
    let rssi = ftx::rssi(cx_live);
    let auto_lvl = live.map_or(0u8, |l| l.auto_level() as u8);
    let sat = sat_head(app, &s);
    if app.dirty(
        R_TOP,
        Mix::new()
            .h(&s.band)
            .h(&s.sub)
            .h(&mode)
            .h(&s.lsb)
            .h(&s.win)
            .h(&s.pending)
            .h(&ft4)
            .h(&patch)
            .h(&rssi)
            .h(&tx_on)
            .h(&auto_lvl)
            .h(&ver)
            .h(&sat.map(|h| h.left))
            .h(&sat.and_then(|h| h.right))
            .get(),
    ) {
        draw_head(lcd, s, freq, name, cx_live, live, tx_on, sat);
    }
    if app.dirty(R_NOTE, Mix::new().h(&slot_s).h(&tx_on).get()) {
        paint_bar(lcd, slot_s, tx_on);
    }
    if s.view != 0 {
        crate::screens::ftx_map::draw(s, app, lcd, data, cleared);
        return;
    }
    // Back from a map view (or a new page): the list owns 48..300 again, and its rows must be redrawn even if
    // their hashes match what they were before the map.
    let list_mark = (Mix::new().h(&s.view).get() & 0x7FFF_FFFF) | 1;
    if app.dirty(R_MAP, list_mark) {
        lcd.fill(0, WF_Y, 240, 300 - WF_Y, BG);
        app.forget(R_LINE, 1);
        app.forget(R_ROW, 1);
        // The map's pixels went with the strap: its next draw must be whole, not a patch (FT8MAP-13).
        if let Some(m) = data.map_marks() {
            m.invalidate();
        }
    }
    if app.dirty(R_LINE, 1) {
        lcd.fill(0, WF_Y, 240, WF_H, BLACK);
    }
    let gate = sat.and_then(|h| h.right);
    if app.dirty(R_ROW, Mix::new().h(&s.cur.sel).h(&s.cur.top).h(&n).h(&ver).h(&clock).h(&gate).get()) {
        draw_rows(lcd, s, app, live, n, clock, gate);
    }
}

#[inline(never)]
pub(super) fn draw_opts(s: Ftx, app: &mut App, lcd: &mut dyn Panel, data: &dyn crate::data::Data) {
    let qso_n = data.ftx_qsos();
    let mut vals = [Buf::<16>::new(); OPT_ROWS.len()];
    // Row 1: Grid
    if !app.set.ftx_grid.is_empty() {
        vals[0].set(app.set.ftx_grid.as_bytes());
    } else if let Some(g) = ftx::effective_grid4(app, data) {
        vals[0].push(b"Auto ");
        vals[0].push(&g);
    } else {
        vals[0].set(b"None");
    }
    // Row 2: TX offset
    let _ = uwrite!(vals[1], "{} Hz", app.set.ftx_tx_hz);
    // Row 3: Hold offset
    vals[2].set(if app.set.ftx_hold_tx { b"On" } else { b"Off" });
    // Row 4: Power
    vals[3].set(POWER_NAMES[app.set.ftx_power as usize % POWER_NAMES.len()].as_bytes());
    // Row 5: Records count
    let _ = uwrite!(vals[4], "{}", qso_n);
    // Row 6: Protocol (the value shown is the one the next slot will use)
    vals[5].set(if s.effective_proto() == FtxProto::Ft4 { b"FT4" } else { b"FT8" });
    if s.pending_proto().is_some() {
        vals[5].push(b" next");
    }
    // Row 7: QSO mode (T3-01: the setting is the mode at once). Stateless is experimental.
    vals[6].set(QsoMode::from_byte(app.set.ftx_qso_mode).name().as_bytes());
    if QsoMode::from_byte(app.set.ftx_qso_mode) == QsoMode::Stateless {
        vals[6].push(b" (Exp)");
    }
    // Row 8: RS44 XIT, 0.1 kHz steps. Positive raises the uplink.
    let xit = app.set.ftx_rs44_xit;
    if xit == 0 {
        vals[7].set(b"0.0");
    } else {
        let neg = xit < 0;
        let a = xit.unsigned_abs();
        let _ = uwrite!(vals[7], "{}{}.{}", if neg { "-" } else { "+" }, a / 10, a % 10);
    }

    // Draw rows directly (zero off-screen band buffer on the main stack while FT8 DSP runs every 8 ms).
    let sel = s.opt.saturating_sub(1);
    for i in 0..OPT_ROWS.len() {
        let selected = i as u8 == sel;
        let label = OPT_ROWS[i].0.as_bytes();
        let val = vals[i].as_bytes();
        if app.dirty(R_ROW + i, Mix::new().h(&selected).h(&label).h(&val).get()) {
            draw_opt_row(lcd, 23 + OPTS_ROW_H * i as i32, i as u8 + 1, label, val, selected);
        }
    }
    let help = OPT_ROWS[sel as usize % OPT_ROWS.len()].1;
    // No "0 Full menu" row: the full menu would put a drawn screen over a running FT8 decoder.
    let y = (23 + OPTS_ROW_H * OPT_ROWS.len() as i32 + 6).max(crate::screens::opts::OPTS_HELP_Y);
    if app.dirty(R_HELP, Mix::new().h(&s.opt).get()) {
        lcd.fill(0, y, 240, 56, BG);
        lcd.fill(8, y, 224, 1, LINE);
        lcd.text4(8, y + 18, b"FTX SETTINGS", &UI_12, BLUE, BG);
        lcd.text4(8, y + 36, help.as_bytes(), &UI_12, SUB, BG);
    }
}

pub(super) fn draw_opt_row(lcd: &mut dyn Panel, y: i32, num: u8, name: &[u8], val: &[u8], sel: bool) {
    let bg = if sel { BLUE } else { BG };
    let fg = if sel { BLUE_FG } else { TEXT };
    let sub = if sel { BLUE_FG } else { SUB };
    let base = y + OPTS_ROW_H / 2 + 6;
    lcd.fill(0, y, 240, OPTS_ROW_H - 1, bg);
    lcd.fill(0, y + OPTS_ROW_H - 1, 240, 1, LINE);
    let digit = [b'0' + (num % 10)];
    lcd.text4(9, base, &digit, &UI_14, sub, bg);
    lcd.text4(26, base, name, &UI_14, fg, bg);
    let vw = text4_width(val, &UI_14);
    lcd.text4(232 - vw, base, val, &UI_14, sub, bg);
}

pub(super) fn bar_w(slot_s: u8) -> i32 {
    i32::from(slot_s) * 240 / 15
}

/// The 15 s bar, green (or red while transmitting) then the rest of the track.
pub(super) fn paint_bar(lcd: &mut dyn Panel, slot_s: u8, tx: bool) {
    let w = bar_w(slot_s);
    if w > 0 {
        lcd.fill(0, 44, w, 4, if tx { RED } else { GREEN });
    }
    if w < 240 {
        lcd.fill(w, 44, 240 - w, 4, LINE);
    }
}

/// The satellite item's status-line texts: left `RS-44 435.610` (frequency only once all gates pass) and
/// right the gate text, if any.
#[derive(Clone, Copy)]
struct SatHead {
    left: Buf<24>,
    right: Option<&'static str>,
}

fn sat_head(app: &App, s: &Ftx) -> Option<SatHead> {
    let profile = ftx::sat_profile(s)?;
    let gate = ftx::sat_gate(app, s);
    let mut left = Buf::<24>::new();
    left.push(profile.name.as_bytes());
    if gate.is_none() {
        if let Some(freq) = ftx::sat_dial(app, s) {
            left.push(b" ");
            left.push(crate::slot::mhz3(freq).as_bytes());
        }
    }
    Some(SatHead { left, right: gate })
}

fn draw_head(
    lcd: &mut dyn Panel,
    s: Ftx,
    freq: u32,
    name: &str,
    live_all: &ferrite_core::msg::LiveAll,
    live: Option<&ftx::FtxLive>,
    tx: bool,
    sat: Option<SatHead>,
) {
    lcd.fill(0, 20, 240, 24, BG);
    if let Some(h) = sat {
        let badge = badge(s, live);
        let (right, rcolor): (&[u8], u16) = match h.right {
            Some(g) => (g.as_bytes(), SUB),
            None => (badge.as_bytes(), BLUE),
        };
        let bw = text4_width(right, &UI_12);
        let lc = if tx { RED } else { TEXT };
        lcd.text4(8, 36, ferrite_ui::widgets::fit(h.left.as_bytes(), &UI_12, 220 - bw), &UI_12, lc, BG);
        lcd.text4(232 - bw, 36, right, &UI_12, rcolor, BG);
        return;
    }
    let mut left = Buf::<28>::new();
    let mut armed = false;
    if let Some(pct) = ftx::patch_pct(live_all) {
        let _ = uwrite!(left, "Patch {}%", pct);
    } else {
        let mut f = Buf::<16>::new();
        mhz_text(freq, &mut f);
        left.push(f.as_bytes());
        left.push(b" ");
        left.push(name.as_bytes());
        if tx {
            left.push(b" TX");
        } else {
            let mut arm = Buf::<16>::new();
            if live.is_some_and(|l| l.arm_badge(&mut arm)) {
                left.push(b" ");
                left.push(arm.as_bytes());
                armed = true;
            } else if let Some(rssi) = ftx::rssi(live_all) {
                let _ = uwrite!(left, " {}", rssi as i32);
            }
        }
    }
    let badge = badge(s, live);
    let bw = text4_width(badge.as_bytes(), &UI_12);
    let lc = if tx { RED } else if armed { AMBER } else { TEXT };
    lcd.text4(8, 36, ferrite_ui::widgets::fit(left.as_bytes(), &UI_12, 220 - bw), &UI_12, lc, BG);
    lcd.text4(232 - bw, 36, badge.as_bytes(), &UI_12, BLUE, BG);
}

pub(super) fn mode_badge(b: &mut Buf<24>, mode: FtxMode, win: u8) {
    match mode {
        FtxMode::Stream => b.push(b"STRM"),
        FtxMode::Narrow => {
            let _ = uwrite!(b, "N{}", ftx::center_hz(mode, win) / 100);
        }
    }
}

pub(super) fn badge(s: Ftx, live: Option<&ftx::FtxLive>) -> Buf<24> {
    let mut b = Buf::new();
    if s.ft4 {
        b.push(b"FT4");
    } else {
        mode_badge(&mut b, s.mode, s.win);
    }
    if let Some(proto) = s.pending_proto() {
        b.push(b">");
        if proto == FtxProto::Ft4 {
            b.push(b"FT4");
        } else {
            mode_badge(&mut b, s.effective_mode(), s.effective_win());
        }
    } else if !s.ft4 {
        if let Some((mode, win)) = s.pending_mode_win() {
            b.push(b">");
            mode_badge(&mut b, mode, win);
        }
    }
    if let Some(l) = live {
        b.push(b" ");
        b.push(l.mode().name().as_bytes());
        let lvl = l.auto_level();
        if lvl != ferrite_core::ftx_qso::AutoLevel::Off {
            b.push(b" ");
            b.push(lvl.short().as_bytes());
        }
    }
    b
}

pub(super) fn draw_rows(
    lcd: &mut dyn Panel,
    s: Ftx,
    app: &App,
    live: Option<&ftx::FtxLive>,
    n: u16,
    clock: bool,
    gate: Option<&'static str>,
) {
    if n == 0 {
        lcd.fill(0, LIST_Y, 240, ROW_H * ROWS as i32, BG);
        // A satellite gate means the receiver is not running. Say that, not "Listening...".
        let t: &[u8] = if let Some(g) = gate {
            g.as_bytes()
        } else if clock {
            b"Listening..."
        } else {
            b"Waiting for clock"
        };
        let x = (240 - text4_width(t, &UI_12)) / 2;
        lcd.text4(x, LIST_Y + 16, t, &UI_12, SUB, BG);
        return;
    }
    let my_call = app.set.callsign.as_bytes();
    for row in 0..ROWS {
        let y = LIST_Y + row as i32 * ROW_H;
        let i = s.cur.top.saturating_add(row);
        if i >= n {
            lcd.fill(0, y, 240, ROW_H, BG);
            continue;
        }
        match live.and_then(|l| l.at(i)) {
            Some(Item::Title(text, len)) => paint_title(lcd, y, &text[..len as usize], i == s.cur.sel),
            Some(Item::Heard(h)) => {
                let unknown = live.is_some_and(|l| l.row_sat(i) && l.row_sub(i) == crate::ftx_sat::SUB_UNKNOWN);
                paint_row(lcd, y, &h, my_call, i == s.cur.sel, unknown);
            }
            Some(Item::Tx { hz, text, len }) => paint_tx(lcd, y, hz, &text[..len as usize], i == s.cur.sel),
            None => lcd.fill(0, y, 240, ROW_H, BG),
        }
    }
}

pub(super) fn paint_title(lcd: &mut dyn Panel, y: i32, text: &[u8], sel: bool) {
    let bg = if sel { BLUE } else { BG };
    let fg = if sel { BLUE_FG } else { SUB };
    lcd.fill(0, y, 240, ROW_H - 1, bg);
    lcd.fill(0, y + ROW_H - 1, 240, 1, LINE);
    lcd.text4(8, y + 13, ferrite_ui::widgets::fit(text, &UI_12, 224), &UI_12, fg, bg);
}

pub(super) fn paint_tx(lcd: &mut dyn Panel, y: i32, hz: u16, text: &[u8], sel: bool) {
    let bg = if sel { BLUE } else { BG_TX };
    let fg = if sel { BLUE_FG } else { AMBER };
    lcd.fill(0, y, 240, ROW_H - 1, bg);
    if sel {
        lcd.fill(0, y, 3, ROW_H - 1, AMBER);
    }
    lcd.fill(0, y + ROW_H - 1, 240, 1, LINE);
    let mut line = Buf::<48>::new();
    let _ = uwrite!(line, "TX {} ", hz);
    line.push(text);
    lcd.text4(8, y + 13, ferrite_ui::widgets::fit(line.as_bytes(), &UI_12, 224), &UI_12, fg, bg);
}

/// `ft8d`-aligned row colours (`listTone()`) + odd/even slot stripe + call/grid/text strikethrough.
pub(super) fn paint_row(lcd: &mut dyn Panel, y: i32, h: &Heard, my_call: &[u8], sel: bool, unknown: bool) {
    let (tone_bg, tone_fg) = if unknown {
        (if h.odd { BG_SLOT_ODD } else { BG }, DIM)
    } else if h.to_me {
        (BG_TO_ME, WHITE)
    } else if h.call_worked && !h.grid_worked && h.has_grid {
        (BG_WK_CALL, WHITE)
    } else if !h.call_worked && h.grid_worked {
        (BG_WK_GRID, WHITE)
    } else if !h.call_worked && !h.grid_worked {
        (BG_WK_NEW, WHITE)
    } else {
        (if h.odd { BG_SLOT_ODD } else { BG }, SUB)
    };
    let bg = if sel { BLUE } else { tone_bg };
    let fg = if sel { BLUE_FG } else { tone_fg };
    lcd.fill(0, y, 240, ROW_H - 1, bg);
    if sel {
        // Keep a 3 px semantic colour bar on the left so the worked/to-me tone stays visible under selection.
        lcd.fill(0, y, 3, ROW_H - 1, tone_bg);
    }
    lcd.fill(0, y + ROW_H - 1, 240, 1, LINE);

    let mut prefix = Buf::<24>::new();
    let mut dt = [0u8; 4];
    ftx::dt_text(h.dt, &mut dt);
    prefix.push(&dt);
    prefix.push(b" ");
    let sn = h.snr.clamp(-99, 99);
    prefix.push(if sn < 0 { b"-" } else { b"+" });
    let a = sn.unsigned_abs();
    if a < 10 {
        prefix.push(b"0");
    }
    let _ = uwrite!(prefix, "{} {} ", a, h.hz);

    let mut line = Buf::<48>::new();
    line.push(prefix.as_bytes());
    let text_off = line.len();
    line.push(h.text());
    let fitted = ferrite_ui::widgets::fit(line.as_bytes(), &UI_12, 224);
    lcd.text4(8, y + 13, fitted, &UI_12, fg, bg);

    // Draw horizontal strikethroughs matching `ft8.html` (`both` = whole text, `call_worked` = call, `grid_worked` = grid).
    let both = h.call_worked && h.grid_worked;
    let y_mid = y + 9;
    if fitted.len() > text_off {
        let text_x = 8 + text4_width(&fitted[..text_off], &UI_12);
        let vis_text = &fitted[text_off..];
        if both {
            let w = text4_width(vis_text, &UI_12);
            if w > 0 {
                lcd.fill(text_x, y_mid, w, 1, fg);
            }
        } else if h.call_worked || h.grid_worked {
            let meta = parse_rx_text(my_call, h.text(), h.snr, h.hz);
            if h.call_worked && !meta.call_de.is_empty() {
                strike_token(lcd, text_x, y_mid, vis_text, meta.call_de.as_bytes(), fg);
            }
            if h.grid_worked && meta.has_grid {
                strike_token(lcd, text_x, y_mid, vis_text, &meta.grid, fg);
            }
        }
    }
}

pub(super) fn strike_token(lcd: &mut dyn Panel, base_x: i32, y_mid: i32, vis_text: &[u8], tok: &[u8], fg: u16) {
    if tok.is_empty() || vis_text.len() < tok.len() {
        return;
    }
    let mut i = 0usize;
    while i < vis_text.len() {
        while i < vis_text.len() && vis_text[i] == b' ' {
            i += 1;
        }
        let start = i;
        while i < vis_text.len() && vis_text[i] != b' ' {
            i += 1;
        }
        let word = &vis_text[start..i];
        let bare = if word.len() >= 2 && word[0] == b'<' && word[word.len() - 1] == b'>' {
            &word[1..word.len() - 1]
        } else {
            word
        };
        if ferrite_core::ftx_qso::ieq(bare, tok) {
            let x0 = base_x + text4_width(&vis_text[..start], &UI_12);
            let w = text4_width(word, &UI_12);
            if w > 0 {
                lcd.fill(x0, y_mid, w, 1, fg);
            }
            return;
        }
    }
}
