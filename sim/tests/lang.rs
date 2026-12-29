//! The UI in another language, by swapping text as it is drawn (`ferrite_ui::lang`): the packs are built here from
//! lang/*.po by `tools/lang.py` (Python's standard library alone).
//!
//! `pseudo_language` writes target/lang/pseudo-<UI>.txt: the texts that stay English in the stand-in language and the ones
//! that don't fit a quarter longer. `redraw_cost` prints what a redraw reads from the SPI flash.
mod common;
use common::Radio;
use ferrite_core::keys::Key;
use ferrite_core::link::{self as wire, msg};
use ferrite_sim::simcore::jump_names;
use ferrite_ui::{clipcheck, lang};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// A language's pack for this build's text size.
fn pack(name: &str) -> &'static [u8] {
    let ui = if ferrite_ui::fonts::LARGE { "large" } else { "rt950" };
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lang-{name}-{}-{:?}.bin", std::process::id(), std::thread::current().id()));
    let r = std::process::Command::new("python3").arg("-B").arg(root().join("tools/lang.py")).args(["pack", name]).arg(&out).args(["--ui", ui]).output().expect("python3 runs");
    assert!(r.status.success(), "tools/lang.py pack {name}: {}", String::from_utf8_lossy(&r.stderr));
    let b = std::fs::read(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    b.leak()
}

/// A radio with the pack in.
fn radio(name: &str) -> Radio {
    let mut r = Radio::new();
    assert!(lang::insert(Some(pack(name))), "the pack is good");
    r.sim.app_mut().redraw_all();
    r.wait(100);
    if !standard() {
        clipcheck::stop(); // (the drafts' words are for the RT-950 Pro's text size)
    }
    r
}

/// Whether this build's screens are the RT-950 Pro's own, whose texts these tests name (the other two have shorter ones).
fn standard() -> bool {
    ferrite_ui::fonts::UI == "rt950"
}

/// With no pack nothing is looked up or read once the empty region was looked at, at power-on.
#[test]
fn english_reads_nothing() {
    let mut r = Radio::new();
    assert!(!lang::insert(None) && !lang::on());
    lang::counted();
    for p in ["0", "0 7", "0 9 7 2"] {
        r.menu(p).wait(300);
        r.knob(2).wait(300);
    }
    let c = lang::counted();
    assert_eq!((c.lookups, c.reads, c.bytes), (0, 0, 0), "{c:?}");
}

/// The menus in French and Polish, their notes and accented letters too; the readback and a remote tool's
/// texts stay English.
#[test]
fn the_screen_is_translated_and_what_tools_read_is_not() {
    for (name, want) in [("fr", "Veille et balayage"), ("pl", "Nas\u{142}uch i skan")] {
        let mut r = radio(name);
        r.menu("0").wait(300);
        let (seen, told) = (r.text(), r.sim.readback_texts() + &r.sim.readback());
        if standard() {
            assert!(seen.contains(want), "{want}: {seen}");
            assert!(!seen.contains("Watch and scan"), "{seen}");
        }
        assert!(told.contains("Watch and scan"), "{told}");
        assert!(told.is_ascii() || !told.contains('\u{e9}') && !told.contains('\u{142}'), "{told}");
        assert!(lang::on(), "the readback put the language back");
    }
}

/// Every screen's readback, and a toast's, is the same text whatever language the screen is in.
#[test]
fn the_readback_is_the_same_in_any_language() {
    let read = |pseudo: bool| {
        let mut r = if pseudo { radio("pseudo") } else { Radio::new() };
        if !pseudo {
            r.sim.app_mut().redraw_all();
            r.wait(100);
        }
        let mut out = Vec::new();
        for (i, n) in jump_names().enumerate() {
            r.sim.jump(i);
            r.wait(400);
            out.push((n, r.sim.readback()));
        }
        clipcheck::take(); // (the stand-in language's words are too long on purpose)
        out
    };
    for ((n, a), (_, b)) in read(false).into_iter().zip(read(true)) {
        assert_eq!(a, b, "{n}");
    }
}

/// What the user wrote stays as written beside the same word translated: a channel called "Channels" and a message
/// saying "Transmit" are in RAM, the firmware's own words in its flash.
#[test]
fn the_users_words_stay() {
    use ferrite_app::chan::ChannelStore as _;
    let mut r = radio("fr");
    let mut c = r.sim.store().get(11).expect("Club repeater");
    c.set_name(b"Channels");
    assert!(r.sim.store().put_with_position(c, None));
    r.run("press SLOT; press UP; wait 300ms; press DOWN; wait 500ms");
    r.sim.app_mut().redraw_all();
    r.wait(1000);
    r.expect_text("Channels");
    r.expect_no_text("Canaux");
}

/// Not settled yet, so English in every language: the quick messages (they go on the air as they are shown) and the
/// ACARS labels.
#[test]
fn quick_messages_and_acars_labels_stay_english() {
    let mut r = radio("pseudo");
    r.sim.jump(jump_names().position(|n| n.contains("Quick messages")).expect("Quick messages"));
    r.wait(500);
    r.expect_text("QSL, thanks");
    let l = ferrite_core::acars::label(*b"Q2");
    assert_eq!(lang::Tr::new().of(l.meaning.as_bytes(), &ferrite_ui::fonts::BODY), l.meaning.as_bytes());
    clipcheck::take();
}

/// A cut, damaged, empty or other-sized pack is refused and the UI is English; a good one goes on after it.
#[test]
fn a_bad_pack_is_english() {
    let p = pack("fr");
    let mut flip = p.to_vec();
    flip[p.len() / 2] ^= 0x10;
    // the other text size's letters: whole, its CRC right
    let other = edited(p, |b| b[1] ^= 1);
    let format = edited(p, |b| b[0] = 2);
    for (what, b) in [("a flipped bit", &*flip.leak()), ("cut", &p[..p.len() - 1]), ("a header alone", &p[..40]), ("nothing", &[]), ("the other size", other), ("another format", format)] {
        assert!(!lang::insert(Some(b)) && !lang::on(), "{what}");
        let mut r = Radio::new();
        r.menu("0").wait(300);
        assert!(!r.has("balayage"), "{what}");
    }
    assert!(lang::insert(Some(p)) && lang::on());
    // (the installer's packs name a build: this one's or another's, both good)
    let mut named = p.to_vec();
    named[8..15].copy_from_slice(b"1234567");
    assert!(lang::insert(Some(named.leak())) && lang::on());
}

/// A pack with its body changed and its CRC right again.
fn edited(p: &[u8], f: impl FnOnce(&mut [u8])) -> &'static [u8] {
    let mut b = p.to_vec();
    f(&mut b[32..]);
    let crc = ferrite_core::part::crc32(0, &b[32..]);
    b[28..32].copy_from_slice(&crc.to_le_bytes());
    b.leak()
}

/// The place in the pack's body of the table entry whose text is `t`.
fn entry(p: &[u8], t: &str) -> usize {
    let b = &p[32..];
    let n = u16::from_le_bytes([b[2], b[3]]) as usize + 1;
    (0..4 * n).map(|i| 100 + 8 * i).find(|&i| {
        let (at, len) = (u16::from_le_bytes([b[i + 4], b[i + 5]]) as usize * 4, b[i + 7] as usize);
        len == t.len() && &b[at..at + len] == t.as_bytes()
    }).unwrap_or_else(|| panic!("no {t:?} in the pack"))
}

/// A translation too long for a drawn text stays English, measured and drawn alike; the others are translated.
#[test]
fn a_text_too_long_is_english() {
    let p = pack("fr");
    let i = entry(p, "Veille et balayage");
    let long = edited(p, |b| (b[i + 6], b[i + 7]) = (96, 96));
    let mut r = Radio::new();
    assert!(lang::insert(Some(long)));
    r.menu("0").wait(300);
    clipcheck::take(); // (the other sizes' hints, too long there)
    if standard() {
        r.expect_no_text("Veille et balayage");
        r.expect_text("Watch and scan");
        r.expect_text("Canaux");
    }
}

/// A toast or a page's name with no room for its translation is said in English, whole.
#[test]
fn a_toast_or_title_too_wide_is_english() {
    if !standard() {
        return; // (the other two screens' places are other widths)
    }
    let mut r = radio("fr");
    r.menu("0 7 4").wait(300);
    // "Éclairage" has no room beside the envelope: the bar says what it says in English, not nothing
    let bar = r.text().lines().next().unwrap().to_owned();
    let mut en = Radio::new();
    lang::insert(None);
    en.menu("0 7 4").wait(300);
    assert_eq!(bar, en.text().lines().next().unwrap());
    assert!(lang::insert(Some(pack("fr"))));
    r.home();
    r.run("hold HASH; press 5; wait 300ms");
    let t = r.text();
    assert!(t.contains("Verrou: tenir # pour ouvrir") || t.contains("Locked: hold # to unlock"), "{t}");
}

/// The same English word in the hint bar and elsewhere, each with its own translation.
#[test]
fn one_word_two_meanings() {
    if !standard() {
        return;
    }
    let mut r = radio("pl");
    r.home();
    r.wait(500);
    let home = r.text();
    assert!(home.contains("Edyc.") && !home.contains("Szybkie"), "the hint bar's: {home}");
    r.run("press OK; wait 300ms");
    assert!(r.text().contains("Szybkie"), "the title's: {}", r.text());
}

/// A text with a number in it is found by its words, the number put back in its place.
#[test]
fn numbers_are_put_back() {
    use ferrite_ui::fonts::BODY;
    let _r = radio("fr");
    let mut t = lang::Tr::new();
    let s = String::from("12 channels");
    assert_eq!(std::str::from_utf8(t.of(s.as_bytes(), &BODY)), Ok("12 canaux"));
    let s = String::from("146.520");
    assert_eq!(t.of(s.as_bytes(), &BODY), s.as_bytes(), "a frequency has no words");
}

/// While the chip is in use the screen is drawn in English, and again in the language with the next frame after it is
/// free, no key needed. A chip that never answers has the screen drawn whole a few times, not for ever.
#[test]
fn a_busy_chip_is_english_until_it_isnt() {
    let mut r = radio("fr");
    r.menu("0").wait(300);
    lang::busy(true);
    r.sim.app_mut().redraw_all();
    r.wait(20);
    r.expect_no_text("Veille et balayage");
    lang::busy(false);
    r.wait(200);
    if standard() {
        r.expect_text("Veille et balayage");
    }
    lang::busy(true);
    r.sim.app_mut().redraw_all();
    r.wait(1000);
    lang::busy(false);
    lang::counted();
    r.wait(500);
    // (Ferrite XL's help line turns its pages by itself: that text alone)
    assert!(lang::counted().glyphs < 20, "it gave up: the next change on the screen looks again");
    r.knob(1).wait(300);
    assert!(lang::counted().reads > 0);
    clipcheck::take(); // (what was measured before the refused read, for that one frame)
}

/// Nothing is read while the screen doesn't change.
#[test]
fn an_idle_screen_reads_nothing() {
    let mut r = radio("pl");
    r.menu("0 7").wait(2000);
    lang::counted();
    r.wait(500);
    assert_eq!(lang::counted().reads, 0);
}

/// Another pack going in over the link: nothing is read from the region meanwhile, the UI is English.
#[test]
fn a_pack_being_replaced_is_not_read() {
    let mut r = radio("fr");
    lang::gone();
    r.sim.app_mut().redraw_all();
    lang::counted();
    r.menu("0").wait(300);
    r.expect_no_text("balayage");
    assert_eq!(lang::counted().reads, 0);
}

/// The answer to a link request over the cable.
fn ask(r: &mut Radio, ty: u8, seq: u8, payload: &[u8]) -> Vec<u8> {
    let mut w = [0u8; wire::MAX_WIRE];
    let n = wire::build(ty, seq, payload, &mut w).unwrap();
    r.sim.term_feed(&[&[0], &w[..n]].concat());
    let mut out = Vec::new();
    for _ in 0..50 {
        r.wait(common::FRAME);
        out.extend(r.sim.term_take());
        if out.contains(&0) {
            break;
        }
    }
    let end = out.iter().position(|&b| b == 0).expect("an answer");
    wire::parse(&mut out[..end]).expect("a good frame").payload.to_vec()
}

const HELLO: [u8; 9] = [wire::PROTOCOL, 0, 0, 0, 0, 0, 0, 0, 0];

/// A tool that erases a sector of the language region (LINK-60) turns the language off until the radio starts again; one
/// that erases another sector doesn't.
#[test]
fn erasing_the_region_turns_the_language_off() {
    use ferrite_core::{layout::LANGUAGES, link::data::ERASE};
    let mut r = radio("fr");
    ask(&mut r, msg::HELLO, 1, &HELLO);
    ask(&mut r, msg::DATA_WRITE, 2, &[&[ERASE], &0x1_0000u32.to_le_bytes()[..]].concat());
    assert!(lang::on(), "another region");
    ask(&mut r, msg::DATA_WRITE, 3, &[&[ERASE], &LANGUAGES.start.to_le_bytes()[..]].concat());
    assert!(!lang::on());
}

/// A terminal command's answer over the link (LINK-34) is English with a pack in.
#[test]
fn the_terminal_stays_english() {
    let mut r = radio("pseudo");
    ask(&mut r, msg::HELLO, 1, &HELLO);
    for (i, c) in ["help", "slot", "get", "nothing"].into_iter().enumerate() {
        let a = ask(&mut r, msg::CMD, 2 + i as u8, c.as_bytes());
        assert!(a.len() > 2 && a[1..].is_ascii(), "{c}: {}", String::from_utf8_lossy(&a));
    }
    clipcheck::take();
}

/// Bench builds: `lang off` and `lang on` draw the screen again in English and in the pack's language, with the lookups
/// kept forgotten (what tools/bench-lang.py times); with no pack `on` says so.
#[test]
#[cfg(feature = "bench")]
fn the_bench_command_switches_the_language() {
    let mut r = radio("fr");
    ask(&mut r, msg::HELLO, 1, &HELLO);
    r.menu("0").wait(300);
    let mut seq = 2;
    let mut say = |r: &mut Radio, c: &str| {
        seq += 1;
        lang::counted();
        let a = ask(r, msg::CMD, seq, c.as_bytes());
        r.wait(200);
        (a[0], String::from_utf8_lossy(&a[1..]).into_owned(), lang::counted().reads)
    };
    let (ok, _, reads) = say(&mut r, "lang off");
    assert_eq!((ok, reads), (0, 0));
    r.expect_text("Channels");
    let first = say(&mut r, "lang on");
    assert_eq!(first.0, 0);
    assert!(first.2 > 20, "{first:?}");
    r.expect_text("Canaux");
    assert_eq!(say(&mut r, "lang on").2, first.2, "the same again: nothing kept from the last time");
    assert_ne!(say(&mut r, "lang").0, 0);
    lang::insert(None);
    let none = say(&mut r, "lang on");
    assert!(none.0 != 0 && none.1.contains("no language pack"), "{none:?}");
}

/// A letter under U+00C0 comes from the pack too, as Spanish and French need: the same picture as the letter alone in
/// the pack's own drawing, not a question mark's.
#[test]
fn marks_under_c0_are_drawn() {
    let inked = |msgstr: &str| {
        let py = format!("import sys; sys.path.insert(0, 'tools'); import langpack; d, _, bad = langpack.pack([dict(id='Recent', str='{msgstr}', ctx=None, long=False, number=False)], '\u{a1}\u{ab}\u{bb}\u{bf}', '{}'); assert not bad, bad; sys.stdout.buffer.write(d)", if ferrite_ui::fonts::LARGE { "large" } else { "rt950" });
        let o = std::process::Command::new("python3").args(["-B", "-c", &py]).current_dir(root()).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let mut r = Radio::new();
        assert!(lang::insert(Some(o.stdout.leak())));
        r.menu("0").wait(300);
        lang::counted();
        r.sim.app_mut().redraw_all();
        r.wait(100);
        (lang::counted().glyphs, r.sim.screen_rgb())
    };
    let (none, plain) = inked("??Vu");
    assert_eq!(none, 0);
    let (some, marked) = inked("\u{bf}\u{ab}Vu");
    assert!(some >= 2, "read from the pack");
    assert!(plain != marked);
}

/// Every screen of the jump list with a pack in: the texts drawn, and what was cut or ran into something.
fn walk(name: &str) -> (Vec<lang::Drawn>, Vec<clipcheck::Clip>) {
    let mut r = radio(name);
    lang::surveyed();
    clipcheck::take();
    let mut clips = Vec::new();
    for i in 0..jump_names().count() {
        r.sim.jump(i);
        r.wait(500);
        clips.extend(clipcheck::take());
    }
    for a in 1..=9 {
        for b in 0..=9 {
            r.menu(&if b == 0 { format!("0 {a}") } else { format!("0 {a} {b}") }).wait(100);
            for _ in 0..9 {
                r.knob(1); // each row's note
            }
            clips.extend(clipcheck::take());
        }
    }
    (lang::surveyed(), clips)
}

/// The drafts fit every screen of the walk: nothing cut, dropped or run together.
#[test]
fn the_drafts_fit() {
    if !standard() {
        return; // the drafts are for the 12 px text; Ferrite XL's want shorter words (msgctxt "xl")
    }
    for name in ["fr", "pl"] {
        let (_, clips) = walk(name);
        assert!(clips.is_empty(), "{name}:\n{}", clipcheck::report(&clips));
    }
}

/// The stand-in language on every screen: most texts are found; the ones that aren't, and the ones with no room for a
/// longer word, are listed in target/lang/pseudo.txt.
#[test]
fn pseudo_language() {
    use std::fmt::Write as _;
    let (seen, clips) = walk("pseudo");
    let ours: Vec<_> = seen.iter().filter(|d| matches!(d.kind, "literal" | "said" | "long")).map(|d| (d.kind, &d.text, d.done)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    // (a name, a unit or a mark in capitals isn't a word; what is translated has accents)
    let word = |t: &str| t.is_ascii() && t.bytes().filter(u8::is_ascii_lowercase).count() > 1;
    let ours: Vec<_> = ours.into_iter().filter(|&(_, t, done)| done || word(t)).collect();
    let mut plain: Vec<_> = seen.iter().filter(|d| !d.done && word(&d.text)).collect();
    plain.sort_by(|a, b| (a.kind, &a.text).cmp(&(b.kind, &b.text)));
    plain.dedup_by(|a, b| a.kind == b.kind && a.text == b.text);
    let done = ours.iter().filter(|d| d.2).count();
    let mut out = String::new();
    let _ = writeln!(out, "{}: {done} of {} texts of the firmware's own translated\n\nIn English: not in the pack, or no room for it (ram and numbers: names and joined texts are here too):", ferrite_ui::fonts::UI, ours.len());
    for d in &plain {
        let _ = writeln!(out, "  {:8} {:?} on {}", d.kind, d.text, d.place);
    }
    let _ = writeln!(out, "\nNo room for a word a quarter longer:");
    for c in &clips {
        let _ = writeln!(out, "  {c}");
    }
    let dir = root().join("target/lang");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("pseudo-{}.txt", ferrite_ui::fonts::UI)), &out).unwrap();
    println!("{} texts found, {} English, {} clips", done, plain.len(), clips.len());
    assert!(done > 400 && done * 10 > ours.len() * 8, "{done} of {} translated", ours.len());
}

/// What a whole redraw and one line down cost, in reads of the SPI flash: nothing in English, bounded with a pack.
/// (`cargo test -p ferrite-sim --test lang redraw_cost -- --nocapture` prints the table.)
#[test]
fn redraw_cost() {
    let screens = [("home", ""), ("MENU 0", "0"), ("MENU 0 7", "0 7"), ("a long note", "0 9 6")];
    println!("{:12} {:8} {:>8} {:>6} {:>6} {:>7}   one line down", "screen", "language", "look-ups", "kept", "reads", "bytes");
    for name in ["English", "fr", "pl", "pseudo"] {
        for (what, path) in screens {
            let mut r = if name == "English" { Radio::new() } else { radio(name) };
            r.sim.left = None; // (the tests' own checks draw the screen again)
            r.sim.check_repaint(false);
            clipcheck::stop();
            if path.is_empty() { r.home() } else { r.menu(path) }.wait(500);
            lang::bench(name != "English");
            lang::counted();
            r.sim.app_mut().redraw_all();
            r.wait(20);
            let c = lang::counted();
            r.wait(1000);
            lang::counted();
            r.press(Key::Down); // (on a page of settings the knob would change one)
            let d = lang::counted();
            println!("{what:12} {name:8} {:8} {:6} {:6} {:7}   {:3} reads, {} bytes", c.lookups, c.kept, c.reads, c.bytes, d.reads, d.bytes);
            clipcheck::take();
            if name == "English" {
                assert_eq!((c.reads, c.lookups, d.reads), (0, 0, 0), "{what}");
            } else {
                assert!(c.reads > 0, "{what} in {name}");
            }
            if name != "English" && standard() {
                assert!(c.reads <= if name == "pseudo" { 400 } else { 130 } && c.bytes < 20_000, "{what} in {name}: {c:?}");
                assert!(d.reads <= if name == "pseudo" { 350 } else { 90 }, "{what} in {name}, one line down: {d:?}");
            }
        }
    }
}
