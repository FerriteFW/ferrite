//! GRP-1 (local build, from nicFW's group monitor): SIDE2 + 4 on home watches two groups at once. Slot A scans
//! its channel's zone and slot B its own, both with the carrier-drop resume, and watch A+B hops between the two
//! chips: whichever group has someone talking is heard first, held while they talk, then the watching goes on.
//! SIDE2 + 4 again stops both scans and puts watch back as it was. Nothing is stored: it is the scans and the
//! watch Ferrite already has, started together (no new radio command, no settings field).

use crate::chan::ChannelStore;
use crate::App;
use ferrite_core::msg::RadioCmd;

/// The two slots watched (A and B).
const SLOTS_AB: [u8; 2] = [0, 1];
/// SCAN-5's carrier drop (0 1 2's code 11): stop on the talker, go on 2 s after they stop.
const RESUME_DROP: u8 = 11;

/// The group watch running: watch as it was before, and the slots whose channel scan is still to start (one
/// channel scan's list goes out at a time, [`crate::chanscan::feed`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupWatch {
    pub prev_watch: u8,
    /// Bit per slot: its scan still to start.
    pub pending: u8,
    /// Bit per slot: its scan started and its resume still to set to carrier drop.
    pub resume: u8,
    /// GRP-2: the slot heard first (A or B), which keeps the speaker while it is open (as the Radio task's
    /// keep-first) and which home follows.
    pub owner: Option<u8>,
}

/// SIDE2 + 4 on home: start or stop the group watch.
pub fn toggle(app: &mut App, _store: &impl ChannelStore) {
    if let Some(g) = app.group_watch.take() {
        for s in SLOTS_AB {
            if app.scan_mask & 1 << s != 0 || g.pending & 1 << s == 0 {
                app.out.push(RadioCmd::Scan { slot: s, on: false });
                app.scan_mask &= !(1 << s);
            }
        }
        app.set_watch(g.prev_watch);
        app.out.push(RadioCmd::KeepFirst(false));
        return app.show_toast(b"Group watch", b"off", false);
    }
    if app.low_power() {
        return app.lpm_refuse(); // PWR-24.4
    }
    if !SLOTS_AB.iter().all(|&s| app.slot(s).on_channel()) {
        return app.show_toast(b"Group watch", b"A and B on channels", false);
    }
    if SLOTS_AB.iter().any(|&s| app.off_refuse(s)) {
        return; // HOME-15.4: an off slot doesn't scan
    }
    let mut pending = 0;
    for s in SLOTS_AB {
        if app.scan_mask & 1 << s != 0 {
            app.out.push(RadioCmd::ScanResume { slot: s, code: RESUME_DROP }); // already scanning: carrier drop
        } else {
            pending |= 1 << s;
        }
    }
    app.group_watch = Some(GroupWatch { prev_watch: app.watch, pending, resume: 0, owner: None });
    app.set_watch(1); // A+B
    app.out.push(RadioCmd::KeepFirst(true)); // the first heard keeps the speaker, A or B
    app.show_toast(b"Group watch", b"A + B", false);
    tick(app);
}

/// Each UI tick, after [`crate::chanscan::feed`]: the next pending slot's scan starts once the last one's list
/// has gone out, and a started scan gets the carrier-drop resume after its own (the zone's or 0 1 2's).
pub fn tick(app: &mut App) {
    let Some(mut g) = app.group_watch else { return };
    if app.radio.feed.is_some() {
        return; // a list still going out
    }
    if g.resume != 0 {
        for s in SLOTS_AB.into_iter().filter(|&s| g.resume & 1 << s != 0) {
            app.out.push(RadioCmd::ScanResume { slot: s, code: RESUME_DROP });
        }
        g.resume = 0;
    }
    if let Some(s) = SLOTS_AB.into_iter().find(|&s| g.pending & 1 << s != 0) {
        g.pending &= !(1 << s);
        g.resume |= 1 << s;
        crate::chanscan::start(app, s);
    }
    app.group_watch = Some(g);
}

/// GRP-2: home follows the slot heard: the one heard first (A or B) becomes the active slot, so its card, its
/// S-meter and its keys are the ones in front. `rx` has a bit per slot whose squelch is open. Only on home and
/// with nothing transmitting or held to transmit; the active slot stays as it is once the signal goes.
pub fn follow(app: &mut App, rx: u8) {
    let Some(mut g) = app.group_watch else { return };
    let open = |s: u8| rx & 1 << s != 0;
    let first = if open(app.active) && app.active < 2 { Some(app.active) } else { SLOTS_AB.into_iter().find(|&s| open(s)) };
    g.owner = g.owner.filter(|&s| open(s)).or(first);
    app.group_watch = Some(g);
    let Some(s) = g.owner else { return };
    if s != app.active && matches!(app.screen, crate::screens::Screen::Home) && app.radio.keyed.is_none() && !(0..2).any(|p| app.keys.is_held(crate::Key::Ptt(p))) {
        app.active = s;
        app.out.push(RadioCmd::Active(s));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::Sample;
    use std::vec::Vec;

    fn app() -> App {
        let set: &'static mut crate::settings::Settings = std::boxed::Box::leak(std::boxed::Box::new(crate::settings::Settings::DEFAULT));
        let alert = std::boxed::Box::leak(std::boxed::Box::new(crate::screens::alert::AlertInfo::NONE));
        App::new(set, alert)
    }

    /// One UI tick's part: the channel scans' lists, then the group watch's next step; the commands sent.
    fn step(app: &mut App, store: &Sample) -> Vec<RadioCmd> {
        crate::chanscan::feed(app, store);
        tick(app);
        core::iter::from_fn(|| app.pop_cmd()).collect()
    }

    /// GRP-1: A and B on channels of two zones: watch A+B, A's zone scan, then B's, each with the carrier-drop
    /// resume after its own start; off again stops both and puts watch back.
    #[test]
    fn starts_both_groups_then_stops() {
        let store = Sample::new();
        let mut app = app();
        let other = (0..10).find(|&z| z != 1 && store.zone_len(z) > 0).unwrap();
        app.set_channel(0, 1, 0, &store);
        app.set_channel(1, other, 0, &store);
        app.set_watch(0);
        while app.pop_cmd().is_some() {}
        toggle(&mut app, &store);
        let mut cmds: Vec<RadioCmd> = core::iter::from_fn(|| app.pop_cmd()).collect();
        assert!(cmds.contains(&RadioCmd::Watch(app.watch_mask())) && app.watch == 1, "watch A+B: {cmds:?}");
        assert!(cmds.contains(&RadioCmd::KeepFirst(true)), "the first heard keeps the speaker: {cmds:?}");
        for _ in 0..4 {
            cmds.extend(step(&mut app, &store));
        }
        for s in [0u8, 1] {
            let start = cmds.iter().position(|c| matches!(c, RadioCmd::ScanChans { slot, .. } if *slot == s)).unwrap_or_else(|| panic!("slot {s} starts: {cmds:?}"));
            let drop = cmds.iter().rposition(|c| *c == RadioCmd::ScanResume { slot: s, code: RESUME_DROP }).expect("carrier drop");
            assert!(drop > start, "slot {s}: carrier drop after its own resume and start");
        }
        let a = cmds.iter().position(|c| matches!(c, RadioCmd::ScanChans { slot: 0, .. })).unwrap();
        let b = cmds.iter().position(|c| matches!(c, RadioCmd::ScanChans { slot: 1, .. })).unwrap();
        assert!(a < b, "one list at a time: A then B");
        assert!(!cmds.iter().any(|c| matches!(c, RadioCmd::Scan { on: true, .. } | RadioCmd::ScanChans { slot: 2, .. })), "C untouched");
        app.scan_mask = 0b011; // as the Radio task reports
        toggle(&mut app, &store);
        let off: Vec<RadioCmd> = core::iter::from_fn(|| app.pop_cmd()).collect();
        assert!(off.contains(&RadioCmd::Scan { slot: 0, on: false }) && off.contains(&RadioCmd::Scan { slot: 1, on: false }), "{off:?}");
        assert!(off.contains(&RadioCmd::KeepFirst(false)), "WATCH-3 again: {off:?}");
        assert_eq!((app.watch, app.group_watch), (0, None), "watch back off");
    }

    /// GRP-1: B on a VFO: refused, nothing started.
    #[test]
    fn needs_channels_on_a_and_b() {
        let store = Sample::new();
        let mut app = app();
        app.set_channel(0, 1, 0, &store);
        app.set_vfo(1, ferrite_core::freq::mhz(145));
        while app.pop_cmd().is_some() {}
        toggle(&mut app, &store);
        let cmds: Vec<RadioCmd> = core::iter::from_fn(|| app.pop_cmd()).collect();
        assert!(app.group_watch.is_none() && !cmds.iter().any(|c| matches!(c, RadioCmd::Watch(_) | RadioCmd::ScanChans { .. })), "{cmds:?}");
    }

    /// GRP-2: home follows the first heard: B opens, B is active; A opening too keeps B; B closed, A; nothing
    /// heard, the active slot stays; never while PTT is held.
    #[test]
    fn home_follows_the_first_heard() {
        let store = Sample::new();
        let mut app = app();
        let other = (0..10).find(|&z| z != 1 && store.zone_len(z) > 0).unwrap();
        app.set_channel(0, 1, 0, &store);
        app.set_channel(1, other, 0, &store);
        app.active = 0;
        toggle(&mut app, &store);
        while app.pop_cmd().is_some() {}
        follow(&mut app, 0b10);
        assert_eq!(app.active, 1, "B heard: B in front");
        assert!(core::iter::from_fn(|| app.pop_cmd()).any(|c| c == RadioCmd::Active(1)));
        follow(&mut app, 0b11);
        assert_eq!(app.active, 1, "A opens while B talks: B stays");
        follow(&mut app, 0b01);
        assert_eq!(app.active, 0, "B done, A talks: A");
        follow(&mut app, 0);
        assert_eq!(app.active, 0, "silence: stays");
        app.keys.down(crate::Key::Ptt(0), 0);
        follow(&mut app, 0b10);
        assert_eq!(app.active, 0, "PTT held: no switch");
    }
}
