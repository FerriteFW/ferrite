//! 0 7 7 4 Battery % (SBAR-9.2, ferrite#571): the status bar's battery as its percentage (On, the default) or as
//! a fill in the same outline (Off). Stored at the record's end; greyed "RT-950 only" on a fixed supply.

use super::*;
use crate::persist::{Persist, SliceSource, Sink};

struct V(Vec<u8>);
impl Sink for V {
    fn put(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
}

/// On by default (the number, as since 0.9.14); the knob turns it off and the status bar then asks for the fill,
/// carrying the percentage it's drawn from; # puts it back.
#[test]
fn battery_pct_setting_turns_the_fill_on() {
    let mut t = T::new();
    assert!(t.app.set.batt_pct, "On by default");
    let dev = Device { battery_pct: 57, ..Default::default() };
    let sb = t.app.status_bar(&t.live, &dev);
    assert!(!sb.battery_bars && sb.battery_pct == 57, "the number");
    let mut b = ferrite_ui::text::Buf::<24>::new();
    assert_eq!(crate::screens::groups::wired(&t.app, &dev, &[7, 7, 4], &mut b), Some(false));
    assert_eq!(b.as_bytes(), b"On");
    assert!(crate::screens::groups::change(&mut t.app, &[7, 7, 4], 1));
    assert!(!t.app.set.batt_pct);
    assert_eq!(crate::screens::groups::wired(&t.app, &dev, &[7, 7, 4], &mut b), Some(true), "not the default");
    assert_eq!(b.as_bytes(), b"Off");
    let sb = t.app.status_bar(&t.live, &dev);
    assert_eq!(sb.battery_bars, !ferrite_core::model::FIXED_SUPPLY, "the fill (a fixed supply has none: its volts)");
    if !ferrite_core::model::FIXED_SUPPLY {
        assert_eq!(sb.battery_pct, 57, "the fill's length comes from the percentage");
        let other = t.app.status_bar(&t.live, &Device { battery_pct: 56, ..dev });
        assert!(other.battery_bars && other.battery_pct == 56 && other != sb, "a new percentage reaches the bar");
        // SBAR-9.3: settling reaches the fill too (none drawn until it ends), and its end is a change
        let settling = t.app.status_bar(&t.live, &Device { battery_settling: true, ..dev });
        assert!(settling.battery_bars && settling.battery_settling && settling != sb, "settling: a redraw when it ends");
    }
    crate::screens::groups::reset(&mut t.app, &[7, 7, 4]);
    assert!(t.app.set.batt_pct, "# resets to On");
}

/// Kept across a save and load at the record's end; a record from before it reads On (the number, the behaviour
/// before).
#[test]
fn battery_pct_is_stored_and_an_older_record_reads_on() {
    let s = crate::settings::Settings { batt_pct: false, ..crate::settings::Settings::DEFAULT };
    let mut v = V(Vec::new());
    s.save(&mut v);
    let mut back = crate::settings::Settings::DEFAULT;
    back.load(&mut SliceSource(&v.0));
    assert!(!back.batt_pct, "kept");
    assert_eq!(back, s);
    let mut old = crate::settings::Settings::DEFAULT;
    old.load(&mut SliceSource(&v.0[..v.0.len() - crate::persist::BYTES_AFTER_0918]));
    assert!(old.batt_pct, "an older record: On");
    let mut d = V(Vec::new());
    crate::settings::Settings::DEFAULT.save(&mut d);
    assert_eq!(d.0.len(), v.0.len());
    assert_eq!(v.0[..v.0.len() - 1], d.0[..d.0.len() - 1], "one byte, at the end");
}

/// UI rule 13: a fixed supply (the RM-08) has no battery icon: 0 7 7 4 keeps its number, greyed "RT-950 only"; the
/// RT-950 Pro's is open.
#[test]
fn battery_pct_is_rt950_only() {
    let t = T::new();
    let grey = crate::screens::groups::greyed(&t.app, &[7, 7, 4]);
    assert_eq!(grey, ferrite_core::model::FIXED_SUPPLY.then_some("RT-950 only"));
    let e = crate::screens::groups::entry_of(&[7, 7, 4]).expect("0 7 7 4");
    assert!(e.0.starts_with("Battery %|On|"), "{}", e.0);
}
