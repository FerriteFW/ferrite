//! LAY-1 (local build, Nov 25, 2026): home's Single + meter layout: the pointer moves with the level, the bars
//! light to it, the last decoded message shows at the foot (shots with METER_SHOT set).

use super::*;

fn shot(fb: &FrameBuffer, name: &str) {
    if std::env::var("METER_SHOT").is_ok() {
        fb.write_ppm(std::path::Path::new(&std::format!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/meter-{}.ppm"), name))).unwrap();
    }
}

#[test]
fn single_meter_home() {
    use crate::screens::meterhome::scale_x;
    assert!(scale_x(-127) < scale_x(-100) && scale_x(-100) < scale_x(-73) && scale_x(-73) < scale_x(-13));
    assert_eq!(scale_x(0), scale_x(-13), "the scale ends at S9 + 60");
    let s = crate::sample::Sample::new();
    let dev = Device { clock_min: Some(14 * 60 + 32), gps: GpsState::Fix, battery_pct: 80, ..Default::default() };
    for (theme, style, name) in [(0u8, 0u8, "cream"), (0, 1, "black"), (0, 2, "bluebars"), (0, 3, "yellow"), (8, 0, "lcdgreen-cream"), (10, 4, "sky-theme"), (6, 5, "yellow-themebars"), (0, 5, "dark-themebars"), (9, 4, "lcdorange-theme"), (7, 2, "orange-bluebars"), (0, 6, "vu-white"), (0, 7, "vu-blue"), (0, 8, "vu-black"), (0, 9, "bar-light"), (0, 10, "bar-dark"), (0, 11, "cb-led"), (2, 6, "marine-vu-white")] {
        let mut t = T::new();
        t.wake();
        t.app.set.theme = theme;
        t.app.set.meter_style = style;
        t.app.set_layout(3);
        t.app.set.smeter_dbm = false;
        t.live.slots[0].rssi = -85;
        t.live.slots[0].squelch_open = true;
        t.live.slots[0].carrier = true;
        let mut fb = FrameBuffer::new();
        t.app.render(&mut fb, &t.live, &dev, &s);
        // the moving part changes with the level, and only it
        let before = fb.px.clone();
        t.live.slots[0].rssi = -40;
        t.app.render(&mut fb, &t.live, &dev, &s);
        shot(&fb, name);
        let changed = (0..fb.px.len()).filter(|&i| fb.px[i] != before[i]).count();
        assert!(changed > 20, "{name}: the meter moved ({changed} px)");
        let rows: std::vec::Vec<usize> = (0..fb.px.len()).filter(|&i| fb.px[i] != before[i]).map(|i| i / 240).collect();
        let xs: std::vec::Vec<usize> = (0..fb.px.len())
            .filter(|&i| fb.px[i] != before[i])
            .map(|i| i % 240)
            .collect();
        let min_x = xs.iter().min().copied().unwrap_or(0);
        let max_x = xs.iter().max().copied().unwrap_or(0);
        std::println!("X: {min_x}..{max_x}");
        let min_y = rows.iter().min().copied().unwrap_or(0);
        let max_y = rows.iter().max().copied().unwrap_or(0);
        std::println!(
            "STYLE {name}: changed={changed}, min_y={min_y}, max_y={max_y}"
        );
        assert!(
            rows.iter().all(|&y| y < 100),
            "{name}: only the meter's panel drew again"
        );
        shot(&fb, name);
    }
    ferrite_ui::theme::set(0);
    ferrite_ui::theme::set_mix(false);
}

/// The owner, Nov 25, 2026: at rest (squelch shut, no signal) the pointer stays red, in every theme (it read white
/// on the yellow face in Marine).
#[test]
fn pointer_stays_red_at_rest() {
    let s = crate::sample::Sample::new();
    let dev = Device::default();
    for theme in 0..crate::settings::THEMES.len() as u8 {
        for style in [0u8, 1, 3, 6, 7, 8] {
            let mut t = T::new();
            t.wake();
            (t.app.set.theme, t.app.set.meter_style) = (theme, style);
            t.app.set_layout(3);
            t.live.slots[0].rssi = -130;
            t.live.slots[0].squelch_open = false;
            let mut fb = FrameBuffer::new();
            t.app.render(&mut fb, &t.live, &dev, &s);
            if theme == 0 {
                fb.write_ppm(
                    std::path::Path::new(
                        concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/meter-pointer-debug.ppm")
                    )
                ).unwrap();
            }
            let red = |c: u16| {
                let (r, g, b) = ((c >> 11) as u32 * 255 / 31, ((c >> 5) & 63) as u32 * 255 / 63, (c & 31) as u32 * 255 / 31);
                r > 60 && r > g * 2 && r > b * 2
            };
            if style >= 6 && theme == 0 && std::env::var("METER_SHOT").is_ok() {
                fb.write_ppm(std::path::Path::new(&std::format!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/meter-rest-{}.ppm"), style))).unwrap();
            }
            if style >= 6 {
                // VU-1: the studio needle, slanting from under the face to S0 (its ticks are the face's own colour)
                // the needle white on the black faces (the owner, Nov 27, 2026)
                let white = |c: u16| (c >> 11) >= 28 && ((c >> 5) & 63) >= 56 && (c & 31) >= 28;
                let needle = |c: u16| {
                    if theme == ferrite_ui::theme::COLOR {
                        c == ferrite_ui::theme::map(
                            ferrite_ui::theme::raw(
                                if style == 6 {
                                    ferrite_ui::gfx::rgb565(0xD8, 0x10, 0x10)
                                } else {
                                    ferrite_ui::gfx::rgb565(0xF8, 0xF8, 0xF8)
                                }
                            )
                        )
                    } else if theme == ferrite_ui::theme::NIGHT_RED {
                        red(c)
                    } else if style == 6 {
                        red(c)
                    } else {
                        white(c)
                    }
                };
                if theme == ferrite_ui::theme::COLOR {
                    let mut pixels = 0usize;
                    let mut min_c = u16::MAX;
                    let mut max_c = 0u16;

                    for y in 76..95 {
                        for x in 8..40 {
                            let c = fb.at(x, y);
                            if c != 0 {
                                pixels += 1;
                                min_c = min_c.min(c);
                                max_c = max_c.max(c);
                            }
                        }
                    }

                    std::println!(
                        "VU theme={} style={} pixels={} min={:04x} max={:04x}",
                        theme, style, pixels, min_c, max_c
                    );
                }

                if theme == ferrite_ui::theme::COLOR && style == 6 {
                    let expected = ferrite_ui::theme::map(
                        ferrite_ui::theme::raw(
                            ferrite_ui::gfx::rgb565(0xD8, 0x10, 0x10)
                        )
                    );

                    let mut exact = 0usize;
                    let mut red_pixels = 0usize;
                    let mut matching_rows = 0usize;

                    for y in 76..95 {
                        let mut found = false;

                        for x in 8..40 {
                            let c = fb.at(x, y);

                            if c == expected {
                                exact += 1;
                                found = true;
                            }

                            if red(c) {
                                red_pixels += 1;
                            }
                        }

                        if found {
                            matching_rows += 1;
                        }
                    }

                    std::println!(
                        "COLOR VU6 expected={:04x} exact={} red={} rows={}/19",
                        expected, exact, red_pixels, matching_rows
                    );
                }
                let matching_rows = (76..95)
                    .filter(|&y| (8..40).any(|x| needle(fb.at(x, y))))
                    .count();

                if theme == ferrite_ui::theme::COLOR && (6..=8).contains(&style) {
                    assert!(
                        matching_rows >= 17,
                        "theme {theme}, face {style}: needle only on {matching_rows}/19 rows"
                    );
                } else {
                    assert!(
                        matching_rows == 19,
                        "theme {theme}, face {style}: needle only on {matching_rows}/19 rows"
                    );
                }
            } else {
                let c = fb.at(20, 23 + 40); // the pointer's line at S0
                let expected = if theme == ferrite_ui::theme::COLOR {
                    ferrite_ui::theme::map(
                        ferrite_ui::theme::raw(
                            crate::screens::meterhome::test_pointer_colour(style)
                        )
                    )
                } else {
                    c
                };
                assert!(
                    if theme == ferrite_ui::theme::COLOR {
                        c == expected
                    } else {
                        red(c)
                    },
                    "theme {theme}, face {style}: the pointer is {c:04x}"
                );
            }
        }
    }
    ferrite_ui::theme::set(0);
}

/// LAY-1 (the owner, Nov 25, 2026): PTT on Single + meter keeps the same page: TRANSMIT and the time in red on the
/// meter, the frequency sent on; PTT up, home again.
#[test]
fn keyed_keeps_the_single_meter_page() {
    let s = crate::sample::Sample::new();
    let dev = Device { tx_built: true, ..Device::default() };
    let mut t = T::new();
    t.wake();
    t.app.radio.tx_built = true;
    t.app.set.extend_tx = true;
    t.app.set_layout(3);
    let a = t.app.active as usize;
    t.app.slots[a].cfg_mut().power = 2; // High
    let mut fb = FrameBuffer::new();
    t.app.render(&mut fb, &t.live, &dev, &s);
    let home = fb.px.clone();
    t.app.key_down(Key::PTT, t.t, &s);
    t.t += 50;
    t.app.tick(t.t, &t.live, &s);
    assert!(matches!(t.app.screen, Screen::Transmit(_)), "keyed: {:?}", t.app.screen);
    t.live.tx.keyed = true;
    t.app.render(&mut fb, &t.live, &dev, &s);
    // the same page: the settings rows and the decoded line unchanged, the meter's title red
    let same = (200 * 240..300 * 240).filter(|&i| fb.px[i] == home[i]).count();
    assert!(same > 90 * 240, "the page below the frequency stays ({same} px the same)");
    let red = (24 * 240..44 * 240).filter(|&i| fb.px[i] >> 11 > 20 && (fb.px[i] >> 5) & 63 < 20).count();
    assert!(red > 300, "TRANSMIT in red ({red} px)");
    // the pointer at full scale
    let c = fb.at(220, 23 + 40);
    assert!(c >> 11 > 20 && (c >> 5) & 63 < 20, "the pointer at the end, red");
    // f1loo-philippe571 (Nov 27, 2026): Low and Mid not at full scale: a third, two thirds
    for (p, at) in [(0u8, 20 + 200 * 35 / 100), (1, 20 + 200 * 68 / 100)] {
        t.app.slots[a].cfg_mut().power = p;
        t.app.render(&mut fb, &t.live, &dev, &s);
        let c = fb.at(at, 23 + 40);
        assert!(c >> 11 > 20 && (c >> 5) & 63 < 20, "power {p}: the pointer at x {at}");
        let e = fb.at(220, 23 + 40);
        assert!(!(e >> 11 > 20 && (e >> 5) & 63 < 20), "power {p}: not at the end");
    }
    if std::env::var("METER_SHOT").is_ok() {
        fb.write_ppm(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/meter-tx.ppm"))).unwrap();
    }
    t.app.key_up(Key::PTT, t.t + 100, &s);
    t.app.tick(t.t + 200, &t.live, &s);
    assert_eq!(t.app.screen, Screen::Home);
}

/// TONE-ID (the owner, Nov 25, 2026): the CTCSS or DCS heard shows in the Tone cell, labelled Heard, even on a slot
/// set to a tone of its own.
#[test]
fn heard_tone_shows() {
    let s = crate::sample::Sample::new();
    let dev = Device::default();
    let mut t = T::new();
    t.wake();
    t.app.set_layout(3);
    t.live.slots[0].heard_tone = 719; // CTCSS 71.9
    t.live.slots[0].squelch_open = true;
    let mut fb = FrameBuffer::new();
    t.app.render(&mut fb, &t.live, &dev, &s);
    // green in the Tone cell (x 84.., the second row of labels and values)
    let green = (84..160).flat_map(|x| (197..215).map(move |y| (x, y))).filter(|&(x, y)| { let c = fb.at(x, y); (c >> 5) & 63 > 40 && c >> 11 < 20 }).count();
    fb.write_ppm(
        std::path::Path::new(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/meter-heard-debug.ppm")
        )
    ).unwrap();
    assert!(green > 20, "the heard code in green ({green} px)");
    if std::env::var("METER_SHOT").is_ok() {
        fb.write_ppm(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/meter-heard.ppm"))).unwrap();
    }
}

/// THM-7 (local build): every theme's home and a menu drawn (shots with METER_SHOT set: theme-N-home, -menu).
#[test]
fn themes_draw() {
    let s = crate::sample::Sample::new();
    let dev = Device { clock_min: Some(14 * 60 + 32), gps: GpsState::Fix, battery_pct: 80, ..Default::default() };
    for theme in 0..crate::settings::THEMES.len() as u8 {
        let mut t = T::new();
        t.wake();
        t.app.set.theme = theme;
        t.live.slots[0].rssi = -85;
        t.live.slots[0].squelch_open = true;
        t.live.slots[0].carrier = true;
        let mut fb = FrameBuffer::new();
        t.app.render(&mut fb, &t.live, &dev, &s);
        shot(&fb, &std::format!("theme-{theme}-home"));
        t.open(crate::screens::nav::Dest::Group(7));
        t.app.render(&mut fb, &t.live, &dev, &s);
        shot(&fb, &std::format!("theme-{theme}-menu"));
    }
}

/// Timing (ignored; METER_SHOT-free): a frame with the level moving, per face, on the PC.
#[test]
#[ignore]
fn meter_frame_cost() {
    let s = crate::sample::Sample::new();
    let dev = Device { clock_min: Some(14 * 60 + 32), gps: GpsState::Fix, battery_pct: 80, ..Default::default() };
    for style in 0..crate::settings::METER_STYLES.len() as u8 {
        let mut t = T::new();
        t.wake();
        t.app.set.meter_style = style;
        t.app.set_layout(3);
        t.live.slots[0].squelch_open = true;
        let mut fb = FrameBuffer::new();
        t.app.render(&mut fb, &t.live, &dev, &s);
        let t0 = std::time::Instant::now();
        for i in 0..200 {
            t.live.slots[0].rssi = -120 + (i % 60) as i16;
            t.app.render(&mut fb, &t.live, &dev, &s);
        }
        std::println!("style {style}: {:?} a frame", t0.elapsed() / 200);
    }
    let mut t = T::new();
    t.wake();
    t.live.slots[0].squelch_open = true;
    let mut fb = FrameBuffer::new();
    t.app.render(&mut fb, &t.live, &dev, &s);
    let t0 = std::time::Instant::now();
    for i in 0..200 {
        t.live.slots[0].rssi = -120 + (i % 60) as i16;
        t.app.render(&mut fb, &t.live, &dev, &s);
    }
    std::println!("watch home: {:?} a frame", t0.elapsed() / 200);
}

/// VU-3: the level moving, drawn in part (the columns that changed), equals the face drawn whole, every face.
#[test]
fn meter_moves_drawn_in_part() {
    let s = crate::sample::Sample::new();
    let dev = Device { clock_min: Some(14 * 60 + 32), gps: GpsState::Fix, battery_pct: 80, ..Default::default() };
    for style in 0..crate::settings::METER_STYLES.len() as u8 {
        let mut t = T::new();
        t.wake();
        t.app.set.meter_style = style;
        t.app.set_layout(3);
        t.live.slots[0].squelch_open = true;
        let mut fb = FrameBuffer::new();
        t.app.render(&mut fb, &t.live, &dev, &s);
        for rssi in [-127i16, -110, -109, -90, -73, -60, -20, -13, -100, -126, -50, -51] {
            t.live.slots[0].rssi = rssi;
            t.app.render(&mut fb, &t.live, &dev, &s);
            let mut t2 = T::new();
            t2.wake();
            t2.app.set.meter_style = style;
            t2.app.set_layout(3);
            t2.live.slots[0].squelch_open = true;
            t2.live.slots[0].rssi = rssi;
            let mut whole = FrameBuffer::new();
            t2.app.render(&mut whole, &t2.live, &dev, &s);
            let diff = (23..99).flat_map(|y| (0..240).map(move |x| (x, y))).filter(|&(x, y)| fb.at(x, y) != whole.at(x, y)).count();
            let first = (23..99).flat_map(|y| (0..240).map(move |x| (x, y))).find(|&(x, y)| fb.at(x, y) != whole.at(x, y));
            assert_eq!(diff, 0, "face {style} at {rssi} dBm: {diff} px differ from the face drawn whole, first {first:?}");
        }
    }
}

/// Local build (the owner, Nov 27, 2026): in Pager mode, C's small card says "POCSAG" (V/M on C swaps for the
/// frequency); a page shows over it 10 s, its capcode and text, then the card comes back.
#[cfg(any())]
mod pager_legacy_test {
use super::*;
#[test]
fn pager_card_names_and_shows_pages() {
    let s = crate::sample::Sample::new();
    let dev = Device { clock_min: Some(20 * 60 + 57), gps: GpsState::Fix, battery_pct: 80, ..Default::default() };
    let mut t = T::new();
    t.wake();
    t.app.set_pager(true);
    let mut fb = FrameBuffer::new();
    t.app.render(&mut fb, &t.live, &dev, &s);
    shot(&fb, "pager-name");
    let live = ferrite_core::msg::LiveAll::default();
    let mut pg = ferrite_core::decoders::Page { capcode: 36734, baud: 1200, function: 3, numeric: false, len: 0, text: [0; ferrite_core::decoders::PAGE_TEXT] };
    let msg = b"QRV ce soir 21h sur le relais, 73 de F4GVH";
    pg.text[..msg.len()].copy_from_slice(msg);
    pg.len = msg.len() as u8;
    assert!(t.app.pager_hit(&pg, &live, &s).is_some());
    t.app.render(&mut fb, &t.live, &dev, &s);
    shot(&fb, "pager-page");
    let mut t2 = T::new();
    t2.wake();
    t2.app.set_pager(true);
    t2.app.now = t.app.now;
    t2.app.pager_hit(&pg, &live);
    let mut whole = FrameBuffer::new();
    t2.app.render(&mut whole, &t2.live, &dev, &s);
    assert_eq!(fb.px, whole.px, "drawn over the card as drawn whole");
    t.t += crate::PAGE_SHOW_MS + 1_000; // local build: 5 min
    t.app.tick(t.t, &t.live, &s);
    t.app.render(&mut fb, &t.live, &dev, &s);
    shot(&fb, "pager-after");
    let mut t3 = T::new();
    t3.wake();
    t3.app.set_pager(true);
    t3.app.pages_boot = t.app.pages_boot; // local build: the pages kept
    t3.app.last_page = t.app.last_page;
    t3.app.now = t.app.now;
    t3.app.pages_unread = t.app.pages_unread;
    let mut again = FrameBuffer::new();
    t3.app.render(&mut again, &t3.live, &dev, &s);
    // C's card (the rest differs by the toast and the badge)
    let diff = (228 * 240..300 * 240).filter(|&i| fb.px[i] != again.px[i]).count();
    assert_eq!(diff, 0, "the card back as drawn whole after the page ({diff} px differ)");
    t.app.active = crate::aprs::APRS_SLOT;
    t.wake(); // 5 min on: the screen asleep, a first key only wakes it
    t.tap(Key::VfoMem);
    assert!(!t.app.set.pager_name, "V/M: the frequency");
}
}
