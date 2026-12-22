//! FT8 monitor, `ft8d`-aligned QSO control, and settings page (MENU 0 4 9).
//!
//! - `PTT1` (`PTT_A`): toggle CQ Even/Odd matching the current slot's parity (Auto → RES, 12 repeats).
//! - `PTT2` (`PTT_B`): cycle Auto level (`OFF → RES → FULL → PRE → OFF`).
//! - Short `OK`: select highlighted decoded row to start a manual sticky QSO (`on_user_message`).
//! - Long `OK`: open FT8 settings (`Grid`, `TX offset`, `Hold offset`, `Power`, `Records`, `Protocol`, `QSO mode`, `RS44 XIT`).
//! - Long `A/B/C` on RS-44's decoded list: hear our own free-text echo and correct RS44 XIT. Ignored on the ground and on the map.

use super::lists::{mhz_text, Cursor};
use super::shared::*;
use super::text::TextFor;
use super::{Cx, Hints, View};
use crate::chan::ChannelStore;
use crate::ftx::{self, Heard, Item};
use crate::hints;
use crate::keys::{KeyEvent, Press};
use crate::settings::QsoMode;
use crate::{App, Screen};
use ferrite_core::ftx_qso::{parse_rx_text, TX_DELTA_MAX_HZ, TX_DELTA_MIN_HZ};
use ferrite_core::keys::{Key, PTT_A, PTT_B};
use ferrite_core::msg::{FtxMode, FtxProto, RadioCmd};
use ferrite_ui::panel::Panel;
use ferrite_ui::text::Buf;

/// Rows of the decoded list.
const ROWS: u16 = 12;


const OPT_ROWS: [(&str, &str); 8] = [
    ("Grid", "4-char locator, or blank for GPS"),
    ("TX offset", "Base audio tone (100-2600 Hz)"),
    ("Hold offset", "Off follows reply; On holds TX Hz"),
    ("Power", "Low, Mid or High on 18 MHz and up"),
    ("Records", "Saved FTX QSO log"),
    ("Protocol", "FT8 or FT4 at the next slot"),
    ("QSO mode", "Stateless per reply; State keeps QSO"),
    ("RS44 XIT", "Uplink trim, step 0.1 kHz"),
];

/// TX-9 names for [`crate::settings::Settings::ftx_power`].
const POWER_NAMES: [&str; 3] = ["Low", "Mid", "High"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ftx {
    /// Index into [`ftx::bands`] for the active protocol. 20 m until ◀▶ moves it.
    pub band: u8,
    pub mode: FtxMode,
    pub lsb: bool,
    /// Index into [`ftx::windows`] for the current mode.
    pub win: u8,
    pub seq: u8,
    /// Last UTC slot (`unix / 15`, or `slot_phase`'s 7.5 s slot for FT4) the screen has seen.
    pub slot: u32,
    /// `slot` has been recorded, so the next change is a boundary.
    pub primed: bool,
    /// An FT8 frame was launched in `slot` and has not yet finished or been cancelled.
    pub tx: bool,
    /// `0` = live monitor; `1..=8` = FT8 settings page row (the struct is 20 B: 19 B of fields and 1 B of
    /// padding, which is a phase 4 `sub: u8`'s whole budget).
    pub opt: u8,
    /// The monitor page's view (FT8MAP-1): `0` decoded list, `1` Mercator, `2` great circle. Not persisted.
    pub view: u8,
    /// Pending decoder change applied only at a slot boundary. `0` = none; bits 0..3 window, 4..5 mode,
    /// 6 = valid, 7 = FT4 (the protocol). The active `mode` / `win` / `ft4` stay untouched until `slot_tick()`.
    pub pending: u8,
    /// FT4 selected (active). The setting `app.set.ftx_proto` is the target; this byte follows it at a slot
    /// boundary or a band change, and [`Ftx::new`] starts it on the setting, so a queued switch survives leaving
    /// the screen.
    pub ft4: bool,
    pub cur: Cursor,
    /// FT4 satellite sub-dial index (`0..profile.sub_count`, RS-44: 58). `0` is the low end (`435.610 MHz`);
    /// entering a satellite band item resets it to `0`. Only meaningful on an [`ftx::FtxBand::Sat`] item.
    pub sub: u8,
}

impl Ftx {
    const PENDING_VALID: u8 = 1 << 6;
    const PENDING_PROTO: u8 = 1 << 7;

    pub const fn new(proto: FtxProto) -> Self {
        Self {
            band: match proto {
                FtxProto::Ft8 => ftx::BAND_DEFAULT,
                FtxProto::Ft4 => ftx::FT4_BAND_DEFAULT,
            },
            mode: FtxMode::Stream,
            lsb: false,
            win: ftx::WIDE_DEFAULT,
            seq: 1,
            slot: 0,
            primed: false,
            tx: false,
            opt: 0,
            view: 0,
            pending: 0,
            ft4: matches!(proto, FtxProto::Ft4),
            cur: Cursor { sel: 0, top: 0 },
            sub: 0,
        }
    }

    /// The hardware waterfall is drawn for the decoded list only (FT8MAP-10): a map view would be covered by it.
    pub fn shows_waterfall(self) -> bool {
        self.opt == 0 && self.view == 0
    }

    /// The pending mode and window, if a change is waiting for the next slot boundary. A protocol-only change
    /// is not reported here (the badge shows it separately).
    pub fn pending_mode_win(self) -> Option<(FtxMode, u8)> {
        if self.pending & Self::PENDING_VALID == 0 {
            return None;
        }
        let win = self.pending & 0x0F;
        let mode = mode_from_bits((self.pending >> 4) & 0x03);
        if mode == self.mode && (mode == FtxMode::Stream || win == self.win) {
            None
        } else {
            Some((mode, win))
        }
    }

    /// The pending protocol, if it differs from the active one.
    pub fn pending_proto(self) -> Option<FtxProto> {
        if self.pending & Self::PENDING_VALID == 0 {
            return None;
        }
        let proto = if self.pending & Self::PENDING_PROTO != 0 { FtxProto::Ft4 } else { FtxProto::Ft8 };
        if proto == self.proto() {
            None
        } else {
            Some(proto)
        }
    }

    /// The active protocol.
    pub fn proto(self) -> FtxProto {
        if self.ft4 {
            FtxProto::Ft4
        } else {
            FtxProto::Ft8
        }
    }

    /// Protocol used while a change is still pending.
    pub fn effective_proto(self) -> FtxProto {
        self.pending_proto().unwrap_or(self.proto())
    }

    /// Mode used by `◀▶` and `#` before a pending change is committed.
    pub fn effective_mode(self) -> FtxMode {
        self.pending_mode_win().map_or(self.mode, |(m, _)| m)
    }

    /// Window used by `◀▶` before a pending change is committed.
    pub fn effective_win(self) -> u8 {
        self.pending_mode_win().map_or(self.win, |(_, w)| w)
    }

    /// Set a pending change, or clear it when it would equal the active state.
    pub fn set_pending(&mut self, mode: FtxMode, win: u8) {
        let proto = self.effective_proto();
        self.set_pending_full(mode, win, proto);
    }

    /// Set a pending mode, window and protocol together.
    pub fn set_pending_full(&mut self, mode: FtxMode, win: u8, proto: FtxProto) {
        if mode == self.mode && (mode == FtxMode::Stream || win == self.win) && proto == self.proto() {
            self.pending = 0;
        } else {
            let proto_bit = if proto == FtxProto::Ft4 { Self::PENDING_PROTO } else { 0 };
            self.pending = (win & 0x0F) | (((mode as u8) & 0x03) << 4) | Self::PENDING_VALID | proto_bit;
        }
    }
}

/// Refused while transmitting or repeating. A running scan stops so it cannot walk the receiver off the dial.
pub fn open(app: &mut App) -> Screen {
    if app.radio.keyed.is_some() || app.radio.mode == super::activity::Mode::Xb {
        app.show_toast(b"FTX", if app.radio.keyed.is_some() { b"not keyed" } else { b"stop repeater first" }, false);
        return app.screen;
    }
    stop_scans(app);
    // The Protocol setting is the target: the screen opens on it, so a switch queued before the screen was
    // left (or a saved FT4) starts on FT4 even though the byte `s.ft4` was not kept.
    let s = Ftx::new(FtxProto::from_byte(app.set.ftx_proto));
    // Reopening while FTX already runs does not restart the mode (`reconcile_mode` sends the start commands only
    // on a change), so retune to the new screen's dial here. A first open from another mode retunes in
    // `start_cmds`; sending a second time then would be an extra command.
    if app.radio.mode == super::activity::Mode::Ftx {
        send_rx_screen(app, &s);
    }
    Screen::Ftx(s)
}

fn stop_scans(app: &mut App) {
    for s in 0..crate::SLOTS as u8 {
        if app.scan_mask & 1 << s != 0 {
            app.out.push(RadioCmd::Scan { slot: s, on: false });
            app.scan_mask &= !(1 << s);
        }
    }
}

/// Retune FT8 receive to the screen's dial and sideband when FT8 mode is running.
pub(crate) fn send_rx(app: &mut App) {
    let Some(s) = ftx::view(app) else { return };
    send_rx_screen(app, &s);
}

/// Retune FT8 receive to `s`'s dial and sideband when FT8 mode is running.
fn send_rx_screen(app: &mut App, s: &Ftx) {
    if app.radio.mode != super::activity::Mode::Ftx || ftx::is_sat(s) {
        return; // the satellite item is Mode::Off: SatZif + SatRx drive the receiver, never FtxRx
    }
    let freq = ftx::rx_freq(s);
    app.out.push(RadioCmd::FtxRx { freq, lsb: false });
    app.radio.lease_at = app.now;
}

fn put(app: &mut App, s: Ftx) {
    app.screen = Screen::Ftx(s);
}

/// `PTT1` (`PTT_A`) toggles CQ Even/Odd for the current slot parity; `PTT2` (`PTT_B`) cycles Auto `OFF/RES/FULL/PRE`
/// on the ground/Stateless, or holds the pulsed carrier on RS-44 in State.
/// `held_before`: the key was already held before this down (a bounce or PC auto-repeat of the same press).
pub(crate) fn on_ptt(s: Ftx, app: &mut App, ptt: u8, down: bool, held_before: bool, data: &dyn crate::data::Data) {
    if !down {
        if ptt == PTT_B {
            ftx::carrier_ptt_up(app, data);
        }
        return;
    }
    if s.opt != 0 || app.qmenu.is_some() || app.remote_tx_refused() {
        return;
    }
    match ptt {
        PTT_A => ftx::on_ptt_a(s, app, data),
        PTT_B => {
            if data.ftx().is_some_and(|l| l.carrier_active()) {
                return;
            }
            if ftx::carrier_eligible(&s, data) {
                // A repeated down while PTT2 is still held is the same press: never re-arm a Hold (including
                // after a cancelled session whose record is gone), cancel it, or restart the session.
                if held_before {
                    return;
                }
                ftx::carrier_ptt_down(app, data);
            } else {
                ftx::on_ptt_b(app, data);
            }
        }
        _ => {}
    }
}

fn on_key(s: Ftx, app: &mut App, e: KeyEvent, st: &impl ChannelStore) {
    use Press::*;
    let data = st.data();
    if s.opt != 0 {
        on_opt_key(s, app, e, st);
        return;
    }
    match (e.key, e.press) {
        (Key::Slot, Short) => put(app, Ftx { view: (s.view + 1) % 3, ..s }),
        (Key::Slot, Long) if s.opt == 0 && s.view == 0 && ftx::is_sat(&s) => ftx::start_xit_scan(s, app, data),
        (Key::Up | Key::Down, Short | Repeat) if s.view != 0 => {}
        (Key::Up | Key::Down, Short | Repeat) => move_cursor(s, app, if e.key == Key::Up { -1 } else { 1 }, data),
        (Key::Left | Key::Right, Short | Repeat) => step_window(s, app, if e.key == Key::Left { -1 } else { 1 }, data),
        (Key::Menu, Short) if s.view != 0 => put(app, Ftx { view: 0, ..s }),
        (Key::Menu, Short) => {
            ftx::on_click_row(s, app, data);
        }
        (Key::Hash, Short) => step_mode(s, app),
        // RS-44's arrows walk the 1 kHz sub-dial. `*` walks the NRRW window instead.
        (Key::Star, Short) if ftx::is_sat(&s) && s.effective_mode() == FtxMode::Narrow => step_listen_window(s, app, 1),
        (Key::Digit(0), Short) => {
            if s.tx {
                app.show_toast(b"FTX", b"In progress", false);
                return;
            }
            if let Some(live) = data.ftx() {
                live.clear();
                ftx::restore_xit(app, live.cancel_all());
            }
            if let Some(r) = data.ftx_recent() {
                r.clear();
            }
            put(app, Ftx { cur: Cursor::default(), ..s });
            ftx::bump_seq(app);
        }
        (Key::Exit, Short) => {
            if s.tx {
                if ftx::is_sat(&s) {
                    app.out.push(RadioCmd::SatFtxTx { elapsed_ms: 0, audio_hz: 0, power: 0 });
                } else {
                    app.out.push(RadioCmd::FtxTx { elapsed_ms: 0, audio_hz: 0, power: 0 });
                }
                if let Some(live) = data.ftx() {
                    ftx::restore_xit(app, live.cancel_all());
                }
                put(app, Ftx { tx: false, ..s });
                ftx::bump_seq(app);
            } else if data.ftx().is_some_and(|l| l.scan_on() || l.has_pending_or_target()) {
                if let Some(live) = data.ftx() {
                    if live.in_flight() && ftx::is_sat(&s) {
                        app.out.push(RadioCmd::SatFtxTx { elapsed_ms: 0, audio_hz: 0, power: 0 });
                    }
                    ftx::restore_xit(app, live.cancel_all());
                }
                put(app, Ftx { tx: false, ..s });
                app.show_toast(b"FTX", b"Stopped", false);
            } else {
                ftx::sat_release(app, data);
                app.back();
            }
        }
        _ => {}
    }
}

/// Apply a pending mode, window and protocol. Called at a slot boundary.
/// A protocol switch resets the selected item to the new protocol's default (20 m for both).
pub(crate) fn apply_pending(s: &mut Ftx) {
    if s.pending & Ftx::PENDING_VALID == 0 {
        return;
    }
    let was_ft4 = s.ft4;
    s.mode = mode_from_bits((s.pending >> 4) & 0x03);
    s.win = s.pending & 0x0F;
    s.ft4 = s.pending & Ftx::PENDING_PROTO != 0;
    s.pending = 0;
    if s.ft4 != was_ft4 {
        s.band = ftx::default_index(s.proto());
    }
}

/// Commit a pending decoder mode and window now. A pending protocol stays queued for the next slot, so a knob
/// turn keeps walking the protocol that is on the air.
fn apply_listen_pending(s: &mut Ftx) {
    if s.pending & Ftx::PENDING_VALID == 0 {
        return;
    }
    let proto = if s.pending & Ftx::PENDING_PROTO != 0 { FtxProto::Ft4 } else { FtxProto::Ft8 };
    let keep_proto = proto != s.proto();
    s.mode = mode_from_bits((s.pending >> 4) & 0x03);
    s.win = s.pending & 0x0F;
    if keep_proto {
        s.set_pending_full(s.mode, s.win, proto);
    } else {
        s.pending = 0;
    }
}

/// Toggle the pending protocol. The settings page's Protocol row and `#` use it; the change waits for the
/// next slot boundary, like the decoder mode and window. The setting, `app.set.ftx_proto`, is the target and is
/// written at once, so a screen left and reopened before the boundary starts on it; `s.ft4` is the active
/// protocol until that boundary.
fn toggle_proto_pending(s: Ftx, app: &mut App) {
    let proto = match s.effective_proto() {
        FtxProto::Ft8 => FtxProto::Ft4,
        FtxProto::Ft4 => FtxProto::Ft8,
    };
    let mut next = s;
    next.set_pending_full(s.effective_mode(), s.effective_win(), proto);
    app.set.ftx_proto = proto as u8;
    put(app, next);
}

/// The `QSO mode` row (7): `◀▶` and OK flip State ↔ Stateless at once, through the one entry
/// [`ftx::set_qso_mode`]. `#` resets it to State, the default.
fn toggle_qso_mode(app: &mut App, data: &dyn crate::data::Data) {
    let mode = match QsoMode::from_byte(app.set.ftx_qso_mode) {
        QsoMode::State => QsoMode::Stateless,
        QsoMode::Stateless => QsoMode::State,
    };
    ftx::set_qso_mode(app, data, mode);
}

/// `▲▼`: move the decoded-list cursor (the knob no longer does this on FT8).
fn move_cursor(s: Ftx, app: &mut App, d: i32, data: &dyn crate::data::Data) {
    let n = data.ftx().map_or(0, |l| l.len());
    if n == 0 {
        return;
    }
    let cur = s.cur.step(d, n, ROWS, &|_| true);
    put(app, Ftx { cur, ..s });
}

/// The knob on the monitor page: next/previous preset FT8 dial frequency.
fn step_band(mut s: Ftx, app: &mut App, d: i32, data: &dyn crate::data::Data) {
    if ftx::carrier_cancel(app, data) {
        if let Screen::Ftx(cur) = app.screen {
            s = cur;
        }
    }
    if s.tx {
        app.show_toast(b"FTX", b"In progress", false);
        return;
    }
    let was_sat = ftx::is_sat(&s);
    // A band change restarts decoding, so a pending window lands now. The protocol change still waits for the
    // slot: this turn walks the bands of the protocol that is on the air.
    apply_listen_pending(&mut s);
    if let Some(live) = data.ftx() {
        ftx::restore_xit(app, live.cancel_all());
        live.reset_tx_feedback();
    }
    let n = ftx::bands(s.proto()).len() as i32;
    s.band = (s.band as i32 + d).rem_euclid(n) as u8;
    let now_sat = ftx::is_sat(&s);
    if now_sat {
        s.sub = 0; // entering RS-44 lands on 435.610 MHz
    }
    put(app, Ftx { lsb: false, tx: false, ..s });
    if !was_sat && now_sat {
        if let Some(l) = data.ftx() {
            l.sat_clear_ring();
            l.set_sat_owner(crate::ftx::SAT_OWNER_NEW); // a leave before the first tick still tears down
        }
    }
    if was_sat && !now_sat {
        ftx::sat_release(app, data); // SatZif(false) + SatRx(0) before any ground receive command
    }
    ftx::bump_seq(app);
    ftx::retitle(app, data);
    send_rx(app);
}

/// `◀▶`: on the FT4 satellite item step its 1 kHz sub-dial (`0..sub_count`, wrapping both ends and following
/// key repeat). On the ground, NRRW steps its 800 Hz window; STRM is the whole passband.
fn step_window(mut s: Ftx, app: &mut App, d: i32, data: &dyn crate::data::Data) {
    if ftx::carrier_cancel(app, data) {
        if let Screen::Ftx(cur) = app.screen {
            s = cur;
        }
    }
    if let Some(profile) = ftx::sat_profile(&s) {
        let n = i32::from(profile.sub_count);
        if n > 0 {
            let sub = (i32::from(s.sub) + d).rem_euclid(n) as u8;
            put(app, Ftx { sub, ..s });
            ftx::retitle(app, data);
        }
        return;
    }
    step_listen_window(s, app, d);
}

/// Move the pending NRRW window. STRM has no window, on the ground or on RS-44.
fn step_listen_window(s: Ftx, app: &mut App, d: i32) {
    let mode = s.effective_mode();
    if mode != FtxMode::Narrow {
        app.show_toast(b"FTX", b"Full band", false);
        return;
    }
    let n = ftx::windows(mode).len() as i32;
    let win = (i32::from(s.effective_win()) + d).rem_euclid(n) as u8;
    let mut next = s;
    next.set_pending(mode, win);
    put(app, next);
}

/// `#`: STRM and NRRW, for FT8, FT4 and RS-44. It takes effect at the next slot boundary.
fn step_mode(s: Ftx, app: &mut App) {
    let mode = match s.effective_mode() {
        FtxMode::Stream => FtxMode::Narrow,
        FtxMode::Narrow => FtxMode::Stream,
    };
    let mut next = s;
    next.set_pending(mode, s.effective_win());
    put(app, next);
}

fn mode_from_bits(bits: u8) -> FtxMode {
    if bits == FtxMode::Narrow as u8 {
        FtxMode::Narrow
    } else {
        FtxMode::Stream
    }
}

fn on_opt_key(s: Ftx, app: &mut App, e: KeyEvent, st: &impl ChannelStore) {
    use Press::*;
    let n = OPT_ROWS.len() as u8;
    match (e.key, e.press) {
        (Key::Up, Short | Repeat) => put(app, Ftx { opt: if s.opt > 1 { s.opt - 1 } else { n }, ..s }),
        (Key::Down, Short | Repeat) => put(app, Ftx { opt: if s.opt < n { s.opt + 1 } else { 1 }, ..s }),
        (Key::Left | Key::Right, Short) if s.opt == 6 => toggle_proto_pending(s, app),
        (Key::Left | Key::Right, Short) if s.opt == 7 => toggle_qso_mode(app, st.data()),
        (Key::Left | Key::Right, Short | Repeat) => opt_step(app, s.opt, if e.key == Key::Right { 1 } else { -1 }),
        (Key::Digit(d), Short) if d >= 1 && d <= n => put(app, Ftx { opt: d, ..s }),
        (Key::Hash, Short) => match s.opt {
            1 => {
                app.set.ftx_grid = crate::settings::Text::EMPTY;
                app.show_toast(b"FTX grid", b"Auto (GPS)", false);
            }
            2 => app.set.ftx_tx_hz = 1500,
            3 => app.set.ftx_hold_tx = false,
            4 => app.set.ftx_power = 0,
            6 => {
                let mut next = s;
                next.set_pending_full(s.effective_mode(), s.effective_win(), FtxProto::Ft8);
                app.set.ftx_proto = 0; // the target too: # resets the saved protocol to FT8
                put(app, next);
            }
            7 => ftx::set_qso_mode(app, st.data(), QsoMode::State), // # resets the QSO mode to State (T3-01)
            8 => app.set.ftx_rs44_xit = 0,
            _ => {}
        },
        (Key::Menu, Short) => match s.opt {
            1 => {
                app.text = TextFor::GridFtx.current(app, st);
                app.open_screen(Screen::Text(super::text::Text::new(TextFor::GridFtx)));
            }
            2 => opt_step(app, 2, 1),
            3 => app.set.ftx_hold_tx = !app.set.ftx_hold_tx,
            4 => opt_step(app, 4, 1),
            5 => {
                let next = super::ftx_rec::open(app);
                app.open_screen(next);
            }
            6 => toggle_proto_pending(s, app),
            7 => toggle_qso_mode(app, st.data()),
            8 => opt_step(app, 8, 1),
            _ => {}
        },
        (Key::Exit, Short) => put(app, Ftx { opt: 0, ..s }),
        _ => {}
    }
}

fn opt_step(app: &mut App, row: u8, d: i32) {
    match row {
        2 => {
            let v = (i32::from(app.set.ftx_tx_hz) + d * 50).clamp(i32::from(TX_DELTA_MIN_HZ), i32::from(TX_DELTA_MAX_HZ));
            app.set.ftx_tx_hz = v as u16;
        }
        3 => app.set.ftx_hold_tx = !app.set.ftx_hold_tx,
        4 => {
            let n = POWER_NAMES.len() as i32;
            app.set.ftx_power = (i32::from(app.set.ftx_power.min(2)) + d).rem_euclid(n) as u8;
        }
        8 => {
            let v = i32::from(app.set.ftx_rs44_xit) + d;
            app.set.ftx_rs44_xit = v.clamp(-100, 100) as i16;
        }
        _ => {}
    }
}

fn on_knob(s: Ftx, app: &mut App, d: i32, data: &dyn crate::data::Data) {
    if s.opt != 0 {
        let n = OPT_ROWS.len() as i32;
        let next = ((s.opt as i32 - 1 + d).rem_euclid(n) + 1) as u8;
        put(app, Ftx { opt: next, ..s });
        return;
    }
    step_band(s, app, d, data);
}

// The drawing, one file per UI (ui/UI-LAYERS.md). Its contract: `render`.
super::layout!("ftx");


impl View for Ftx {
    fn name(self) -> &'static str {
        "FTX"
    }

    fn title(self, _: &App, b: &mut Buf<10>) {
        b.set(b"FTX");
    }

    fn own_arrows(self) -> bool {
        true
    }

    /// SIDE1 has no job on the FTX monitor for now: swallow the key (no `Monitor` command, no toast).
    fn own_side1(self) -> bool {
        true
    }

    /// MENU-25: hold OK opens FT8 settings (`opt = 1`) unless transmitting.
    fn options(self, app: &mut App) -> bool {
        if self.opt != 0 {
            return true;
        }
        if self.tx {
            app.show_toast(b"FTX", b"In progress", false);
            return true;
        }
        put(app, Ftx { opt: 1, ..self });
        true
    }

    fn key(self, app: &mut App, e: KeyEvent, st: &impl ChannelStore) {
        on_key(self, app, e, st);
    }

    fn knob(self, app: &mut App, d: i32, st: &impl ChannelStore) {
        on_knob(self, app, d, st.data());
    }

    fn ptt(self, _app: &mut App, _down: bool) {}

    fn render(self, app: &mut App, lcd: &mut impl Panel, cx: &Cx<impl ChannelStore>) {
        layout::draw(self, app, lcd, cx.live, cx.store.data());
    }

    fn hints(self, _: &App) -> Hints {
        if self.opt != 0 {
            hints!("OK" "Edit", "#" "Reset", "BACK" "Close")
        } else {
            match self.view {
                1 => hints!("ABC" "GC", "Knob" "Band", "Hold MENU" "More"),
                2 => hints!("ABC" "List", "Knob" "Band", "Hold MENU" "More"),
                _ => hints!("ABC" "Map", "Knob" "Band", "OK" "Reply/Set"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_shows_active_then_pending() {
        let mut s = Ftx::new(FtxProto::Ft8);
        assert_eq!(layout::badge(s, None).as_bytes(), b"STRM");
        s.set_pending(FtxMode::Narrow, ftx::WIDE_DEFAULT);
        assert_eq!(layout::badge(s, None).as_bytes(), b"STRM>N12");
        s.mode = FtxMode::Narrow;
        s.win = ftx::WIDE_DEFAULT;
        s.set_pending(FtxMode::Stream, s.win);
        assert_eq!(layout::badge(s, None).as_bytes(), b"N12>STRM");
        s.set_pending(FtxMode::Narrow, ftx::WIDE_DEFAULT);
        assert_eq!(layout::badge(s, None).as_bytes(), b"N12");
    }
}
