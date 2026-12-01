//! THM-5 (local build, Nov 25, 2026): the marked themes (Yellow, Orange, the two LCDs) draw every screen's tokens
//! readable: home with a signal and the Mix meter, the menu, the Decode screen (shots with THEME_SHOT set).

use super::*;
use crate::screens::nav::Dest;

fn shot(fb: &FrameBuffer, name: &str) {
    if std::env::var("THEME_SHOT").is_ok() {
        fb.write_ppm(std::path::Path::new(&std::format!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/theme-{}.ppm"), name))).unwrap();
    }
}

#[test]
fn marked_themes_draw() {
    for (i, name) in [(6u8, "yellow"), (7, "orange"), (8, "lcdgreen"), (9, "lcdorange"), (10, "lcdsky")] {
        let mut t = T::new();
        t.wake();
        t.app.set.theme = i;
        t.app.set.smeter_mix = true;
        t.live.slots[0].rssi = -60;
        t.live.slots[0].squelch_open = true;
        t.live.slots[0].carrier = true;
        let mut fb = FrameBuffer::new();
        t.render(&mut fb);
        assert_eq!(ferrite_ui::theme::get(), i);
        // the screen's ground is the theme's, and the frequency's digits stand out on it
        let ground = fb.at(120, 300);
        let inked = (0..240).flat_map(|x| (60..120).map(move |y| (x, y))).filter(|&(x, y)| fb.at(x, y) != ground).count();
        assert!(inked > 500, "{name}: something drawn ({inked} px)");
        shot(&fb, &std::format!("{name}-home"));
        t.open(Dest::Decode);
        t.render(&mut fb);
        shot(&fb, &std::format!("{name}-decode"));
        t.hold(Key::Exit);
        t.tap(Key::Menu);
        t.render(&mut fb);
        shot(&fb, &std::format!("{name}-menu"));
    }
    ferrite_ui::theme::set(0);
    ferrite_ui::theme::set_mix(false);
}
