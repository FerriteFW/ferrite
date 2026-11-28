//! 0 8 8 6 and 0 8 8 7 (TX bass, RX bass): Normal by default; a change tells the Radio task; stored at the
//! record's end, where an older record reads Normal. The CTCSS/DCS rule is the chip's (`ferrite_radio::chip`).

use super::*;
use crate::persist::{Persist, SliceSource, Sink};

struct V(Vec<u8>);
impl Sink for V {
    fn put(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
}

/// Normal by default, Full a step away; each change sends both sides to the Radio task, and the menu shows it.
#[test]
fn a_change_tells_the_radio() {
    let mut t = T::new();
    t.app.radio.tx_built = true;
    assert!(!t.app.set.tx_full && !t.app.set.rx_full, "Normal by default");
    t.cmds();
    assert!(crate::screens::groups::change(&mut t.app, &[8, 8, 6], 1));
    assert!(t.app.set.tx_full);
    assert!(t.cmds().contains(&RadioCmd::VoiceAudio { tx_full: true, rx_full: false }));
    assert!(crate::screens::groups::change(&mut t.app, &[8, 8, 7], 1));
    assert!(t.app.set.rx_full);
    assert!(t.cmds().contains(&RadioCmd::VoiceAudio { tx_full: true, rx_full: true }));
    assert!(crate::screens::groups::change(&mut t.app, &[8, 8, 6], 1), "a flip: back to Normal");
    assert!(t.cmds().contains(&RadioCmd::VoiceAudio { tx_full: false, rx_full: true }));
    let mut b = ferrite_ui::text::Buf::<24>::new();
    crate::screens::groups::wired(&t.app, &Device::default(), &[8, 8, 7], &mut b);
    assert_eq!(b.as_bytes(), b"Full");
}

/// Stored and read back; a record from before it (two bytes shorter) reads Normal on both sides.
#[test]
fn stored_at_the_records_end() {
    let mut s = crate::settings::Settings::DEFAULT;
    (s.tx_full, s.rx_full) = (true, true);
    let mut v = V(Vec::new());
    s.save(&mut v);
    let mut back = crate::settings::Settings::DEFAULT;
    back.load(&mut SliceSource(&v.0));
    assert!(back.tx_full && back.rx_full);
    let mut old = crate::settings::Settings::DEFAULT;
    old.load(&mut SliceSource(&v.0[..v.0.len() - 2]));
    assert!(!old.tx_full && !old.rx_full, "an older record: Normal");
}
