//! The tone hint (chapter 22, TSRCH-13 and TSRCH-16): the card's "Heard 88.5" in each home layout, and quick
//! settings' Tones row using it, with tone search's TX question and its # save on a channel.

use super::{store, T};
use crate::chan::ChannelStore;
use crate::screens::confirm::{Ask, Confirm};
use crate::screens::quick::Quick;
use crate::screens::shared::heard_text;
use crate::slot::{CTCSS, DCS, DCS_FLAG, DCS_INV};
use crate::Screen;
use ferrite_core::keys::Key;
use ferrite_core::msg::{Param, RadioCmd};
use ferrite_ui::assets::UI_12;
use ferrite_ui::fb::FrameBuffer;
use ferrite_ui::gfx::{text4_width, AMBER};
use ferrite_ui::text::Buf;
use ferrite_ui::theme::map;

/// TSRCH-13: "Heard 88.5" and "Heard D023I"; every standard tone and code, both polarities, fits the card's
/// state field on one line with the head text still readable (the widest, "Heard D023I/D047N", leaves "VFO · VHF").
#[test]
fn heard_text_fits() {
    let mut b = Buf::<24>::new();
    heard_text(885, 1000, &mut b);
    assert_eq!(b.as_bytes(), b"Heard 88.5");
    let all = CTCSS.iter().copied().chain(DCS.iter().flat_map(|&c| [DCS_FLAG | c, DCS_FLAG | DCS_INV | c]));
    let mut widest = 0;
    for t in all.chain([2541, 1300]) {
        heard_text(t, 0, &mut b);
        widest = widest.max(text4_width(b.as_bytes(), &UI_12));
    }
    let head = text4_width("VFO \u{b7} VHF".as_bytes(), &UI_12);
    assert!(widest + 2 + head <= 226 - 34, "the widest hint ({widest} px) leaves the head ({head} px) room");
}

/// TONE-20.5: a DCS code heard is also the other polarity's code sending the same bits: both show, the one with
/// the slot's own code number first (the receiving session, Oct 15, 2026: D023I sent to a D023N slot read
/// "Heard D047N").
#[test]
fn heard_dcs_names_both_polarities() {
    let mut b = Buf::<24>::new();
    let (d023n, d047n) = (DCS_FLAG | 0o023, DCS_FLAG | 0o047);
    heard_text(d047n, d023n, &mut b);
    assert_eq!(b.as_bytes(), b"Heard D023I/D047N", "on a D023N slot: its own code first");
    heard_text(d047n, 1000, &mut b);
    assert_eq!(b.as_bytes(), b"Heard D047N/D023I", "on a CTCSS slot: the normal code first");
    heard_text(DCS_FLAG | DCS_INV | 0o023, d047n, &mut b);
    assert_eq!(b.as_bytes(), b"Heard D047N/D023I", "on a D047N slot");
}

/// TSRCH-13: a hint replaces the slot's state on its card, in amber, in all three home layouts; it changes no
/// slot and opens no screen.
#[test]
fn hint_shows_on_the_card() {
    // Amber pixels in the state's corner of slot A's header (the widened field at the right, top of the card).
    let amber = |t: &mut T| {
        let mut fb = FrameBuffer::new();
        t.render(&mut fb);
        (20..80).flat_map(|y| (146..232).map(move |x| (x, y))).filter(|&(x, y)| fb.at(x, y) == map(AMBER)).count()
    };
    for layout in 0..3 {
        let mut t = T::new();
        t.app.set_layout(layout);
        t.app.slots[0].cfg.rx_tone = 1000; // a tone slot: its tone squelch keeps the carrier out
        t.live.slots[0].squelch_open = true;
        t.wait(200);
        let without = amber(&mut t);
        t.live.slots[0].heard_tone = 885;
        t.wait(200);
        let (state, colour) = t.app.state(0, &t.live);
        assert_eq!((state, colour), ("heard", AMBER));
        assert_eq!((t.app.screen(), t.app.active()), (Screen::Home, 0), "nothing moves (decision 81)");
        let with = amber(&mut t);
        assert!(with > without + 20, "layout {layout}: the hint in amber ({without} -> {with} px)");
    }
}

/// TONE-ID: on an open slot the code heard is in a box beside the mode, green while the carrier lasts, grey after,
/// on the big card and the small ones, in every layout; the state stays RX; nothing heard, no box. Always asked of
/// the Radio task (no menu).
#[test]
fn open_slot_shows_its_tone() {
    use crate::screens::shared::heard_chip;
    use ferrite_ui::gfx::{GREEN, SUB};
    let mut t = T::new();
    assert!(t.app.tone_id_wanted());
    assert_eq!(t.app.slots[0].cfg.rx_tone, 0);
    assert!(heard_chip(&t.live.slots[0]).is_none(), "nothing heard: no box");
    t.live.slots[0].squelch_open = true;
    t.live.slots[0].heard_tone = 885;
    t.wait(200);
    assert_eq!(t.app.state(0, &t.live).0, "RX");
    let (b, c) = heard_chip(&t.live.slots[0]).unwrap();
    assert_eq!((b.as_bytes(), c), (&b"88.5"[..], GREEN));
    t.live.slots[0].heard_tone = crate::slot::DCS_FLAG | 0o023;
    assert_eq!(heard_chip(&t.live.slots[0]).unwrap().0.as_bytes(), b"D023N");
    t.live.slots[0].squelch_open = false;
    assert_eq!(heard_chip(&t.live.slots[0]).unwrap().1, SUB);
    // drawn: more green pixels with the code than without (the boxes), every layout, slots A (big) and B (small)
    let green = map(GREEN);
    for layout in 0..3 {
        let count = |heard: u16| {
            let mut t = T::new();
            t.app.set_layout(layout);
            for sl in &mut t.live.slots[..2] {
                (sl.squelch_open, sl.heard_tone) = (true, heard);
            }
            t.wait(200);
            let mut fb = FrameBuffer::new();
            t.render(&mut fb);
            if heard != 0 && std::env::var("TONE_SHOT").is_ok() {
                fb.write_ppm(std::path::Path::new(&std::format!("{}/../../target/tone-id-{layout}.ppm", env!("CARGO_MANIFEST_DIR")))).unwrap();
            }
            (0..320).flat_map(|y| (0..240).map(move |x| (x, y))).filter(|&(x, y)| fb.at(x, y) == green).count()
        };
        let (with, without) = (count(885), count(0));
        assert!(with > without + 30, "layout {layout}: the boxes drawn ({without} -> {with} px)");
    }
}

/// Quick settings with the active slot's Tones row highlighted (MENU 4).
fn tones_row(t: &mut T) {
    t.tap(Key::Menu);
    t.tap(Key::Digit(4));
    assert_eq!(t.app.screen(), Screen::Quick(Quick { row: 3 }));
}

/// TSRCH-16: with a hint, OK on Tones sets the heard tone as RX and asks about TX (tone search's question); OK
/// sets TX too. Without one, OK opens the tone editor as before.
#[test]
fn quick_tones_uses_the_hint() {
    let mut t = T::new();
    tones_row(&mut t);
    t.tap(Key::Menu);
    assert!(!matches!(t.app.screen(), Screen::Confirm(_)), "no hint: the editor");
    let mut t = T::new();
    t.live.slots[0].squelch_open = true;
    t.live.slots[0].heard_tone = 885;
    t.wait(100);
    tones_row(&mut t);
    t.cmds();
    t.tap(Key::Menu);
    assert_eq!(t.app.slot(0).cfg().rx_tone, 885);
    assert!(t.cmds().contains(&RadioCmd::SlotParam { slot: 0, param: Param::RxTone, value: 885 }));
    assert!(matches!(t.app.screen(), Screen::Confirm(Confirm { ask: Ask::ToneTx(885), .. })));
    assert_eq!(t.app.slot(0).cfg().tx_tone, 0, "TX only after the question");
    t.tap(Key::Menu);
    assert_eq!(t.app.slot(0).cfg().tx_tone, 885);
    assert_eq!(t.app.screen(), Screen::Quick(Quick { row: 3 }), "back where it was asked");
    assert!(t.app.toast.is_some_and(|x| x.head.as_bytes() == b"RX and TX tone set"));
    // BACK at the question: RX only.
    let mut t = T::new();
    t.live.slots[0].heard_tone = 1000;
    t.wait(100);
    tones_row(&mut t);
    t.tap(Key::Menu);
    t.tap(Key::Exit);
    assert_eq!((t.app.slot(0).cfg().rx_tone, t.app.slot(0).cfg().tx_tone), (1000, 0));
    assert!(t.app.toast.is_some_and(|x| x.head.as_bytes() == b"RX tone set"));
}

/// TSRCH-16, TSRCH-9: on a channel the heard tone loads into the slot without touching the record; # in the
/// question saves it there.
#[test]
fn quick_tones_on_a_channel() {
    let mut t = T::new();
    t.tap(Key::VfoMem);
    assert!(t.app.slot(0).on_channel());
    t.live.slots[0].heard_tone = 1000;
    t.wait(100);
    tones_row(&mut t);
    t.tap(Key::Menu);
    t.tap(Key::Exit);
    assert_eq!(t.app.slot(0).cfg().rx_tone, 1000, "loaded");
    assert_eq!(store().zone_at(0, 0).unwrap().cfg.rx_tone, 0, "the record unchanged");
    assert!(t.app.toast.is_some_and(|x| x.body.as_bytes() == b"loaded, not saved"));
    let mut t = T::new();
    t.tap(Key::VfoMem);
    t.live.slots[0].heard_tone = 1000;
    t.wait(100);
    tones_row(&mut t);
    t.tap(Key::Menu);
    t.cmds();
    t.tap(Key::Hash);
    assert!(t.app.toast.is_some_and(|x| x.head.as_bytes() == b"Tone saved"));
    assert_eq!(t.app.screen(), Screen::Quick(Quick { row: 3 }));
}
