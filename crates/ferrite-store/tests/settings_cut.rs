//! Decision 377: the settings record is added after the last one in its sector, and starts the other sector
//! (erased first) when there is no room. The simulated chip loses power at every step of a save, at every
//! fill of the sector (the appends and the change of sector both ways): the next power-on reads the settings
//! before the save or after it, never anything else, and a save after that works.

use ferrite_app::data::NoData;
use ferrite_app::screens::alert::AlertInfo;
use ferrite_app::settings::Settings;
use ferrite_app::App;
use ferrite_core::layout::SETTINGS;
use ferrite_store::sim::SimFlash;
use ferrite_store::{Crc32, FlashStore};

type Store = FlashStore<SimFlash, NoData>;

/// An App whose settings carry `v` (0-99) in the two brightness levels (1-10 each).
fn app(v: u8) -> App {
    let set: &'static mut Settings = Box::leak(Box::new(Settings::DEFAULT));
    (set.brightness, set.brightness_night) = (1 + v % 10, 1 + v / 10);
    let alert: &'static mut AlertInfo = Box::leak(Box::new(AlertInfo::NONE));
    App::new(set, alert)
}

/// The value the stored settings carry, as the next power-on reads them.
fn stored(f: SimFlash) -> (Store, Option<u8>) {
    let s: Store = FlashStore::mount(f, NoData);
    let mut set = Settings::DEFAULT;
    let v = s.load_settings(&mut set).then(|| (set.brightness - 1) + (set.brightness_night - 1) * 10);
    (s, v)
}

fn erases(f: &SimFlash) -> u32 {
    (SETTINGS.start / 4096..SETTINGS.end / 4096).map(|s| f.erases[s as usize]).sum()
}

#[test]
fn settings_saves_share_a_sector_until_it_is_full() {
    let s: Store = FlashStore::mount(SimFlash::new(), NoData);
    assert!(s.save(&app(0)));
    let first = erases(&s.nor());
    for v in 1..71u8 {
        assert!(s.save(&app(v)));
    }
    let f = s.into_parts().0;
    // 70 more saves: an erase each time a sector fills (5 records of up to 677 bytes in its 4 KB; 6 before the
    // FTX settings pushed the record past 670 bytes), against 70 before decision 377.
    let e = erases(&f) - first;
    assert_eq!(e, 14, "{e} erases for 70 saves");
    assert_eq!(stored(f).1, Some(70));
}

#[test]
fn settings_save_with_the_power_cut_at_every_step() {
    for pre in 1..=16u8 {
        // A chip with `pre` saves on it (0..pre), then save `pre` with the power cut at each step.
        let base = {
            let s: Store = FlashStore::mount(SimFlash::new(), NoData);
            for v in 0..pre {
                assert!(s.save(&app(v)));
            }
            s.into_parts().0
        };
        let steps = {
            let s: Store = FlashStore::mount(base.clone(), NoData);
            let at = s.nor().ops;
            assert!(s.save(&app(pre)));
            let n = s.nor().ops - at;
            n
        };
        for k in 0..steps {
            // Every step near the start and the end of a write, and every 5th between (the record is ~550 bytes).
            if k > 24 && k + 24 < steps && k % 5 != 0 {
                continue;
            }
            let s: Store = FlashStore::mount(base.clone(), NoData);
            let at = s.nor().ops;
            s.nor().cut_at = Some(at + k + 1);
            let _ = s.save(&app(pre));
            let mut f = s.into_parts().0;
            f.power_on();
            let (s, v) = stored(f);
            assert!(v == Some(pre - 1) || v == Some(pre), "{pre} saved before, cut at step {k} of {steps}: read {v:?}");
            // and the store goes on saving from there
            assert!(s.save(&app(pre + 1)), "{pre}, cut at {k}: the next save");
            assert_eq!(stored(s.into_parts().0).1, Some(pre + 1), "{pre}, cut at {k}: the next save read back");
        }
    }
}

/// A save's record, as written at the start of copy A.
fn first_record(f: &SimFlash) -> Vec<u8> {
    const HEAD: usize = 8;
    const CRC: usize = 4;
    let at = SimFlash::at(SETTINGS.start);
    let len = u16::from_le_bytes([f.mem[at + 2], f.mem[at + 3]]) as usize;
    f.mem[at..at + HEAD + len + CRC].to_vec()
}

fn seal(rec: &mut [u8]) {
    const HEAD: usize = 8;
    const CRC: usize = 4;
    let len = u16::from_le_bytes([rec[2], rec[3]]) as usize;
    let mut crc = Crc32::new();
    crc.update(&rec[2..HEAD + len]);
    rec[HEAD + len..HEAD + len + CRC].copy_from_slice(&crc.get().to_le_bytes());
}

fn settings_of(f: SimFlash) -> Option<Settings> {
    let s: Store = FlashStore::mount(f, NoData);
    let mut set = Settings::DEFAULT;
    s.load_settings(&mut set).then_some(set)
}

fn with_record(f: &SimFlash, rec: &[u8]) -> SimFlash {
    let mut g = f.clone();
    let at = SimFlash::at(SETTINGS.start);
    g.mem[at..at + rec.len()].copy_from_slice(rec);
    g
}

fn saved_flash() -> (SimFlash, Vec<u8>) {
    let set: &'static mut Settings = Box::leak(Box::new(Settings::DEFAULT));
    set.ftx_proto = 1;
    let alert: &'static mut AlertInfo = Box::leak(Box::new(AlertInfo::NONE));
    let s: Store = FlashStore::mount(SimFlash::new(), NoData);
    assert!(s.save(&App::new(set, alert)));
    let (f, _) = s.into_parts();
    let rec = first_record(&f);
    (f, rec)
}

#[test]
fn ftx_proto_reads_through_the_real_settings_record() {
    let (flash, full) = saved_flash();
    let inner = u16::from_le_bytes([full[8], full[9]]) as usize;
    let proto_at = 8 + 2 + inner - 4;
    assert_eq!(full[proto_at], 1, "the saved protocol byte is where its length says");
    assert_eq!(settings_of(flash.clone()).map(|s| s.ftx_proto), Some(1), "a saved FT4 loads");

    let mut older = full.clone();
    older.remove(proto_at);
    older.remove(proto_at);
    older.remove(proto_at);
    older.remove(proto_at);
    let outer = u16::from_le_bytes([older[2], older[3]]) as usize - 4;
    older[2..4].copy_from_slice(&(outer as u16).to_le_bytes());
    older[8..10].copy_from_slice(&(inner as u16 - 4).to_le_bytes());
    seal(&mut older);
    assert_eq!(settings_of(with_record(&flash, &older)).map(|s| s.ftx_proto), Some(0), "a record from before the byte opens on FT8");
    assert_eq!(Settings::DEFAULT.ftx_proto, 0, "FT8 is the default");

    let mut damaged = full;
    damaged[proto_at] = 2;
    seal(&mut damaged);
    assert_eq!(settings_of(with_record(&flash, &damaged)).map(|s| s.ftx_proto), Some(0), "a damaged byte is sanitized to FT8");
}

#[test]
fn ftx_qso_mode_reads_through_the_real_settings_record() {
    const HEAD: usize = 8;
    const TAIL: usize = 6 + 2 + 1 + 1 + 1 + 1 + 2;
    let set: &'static mut Settings = Box::leak(Box::new(Settings::DEFAULT));
    set.ftx_qso_mode = 0;
    let alert: &'static mut AlertInfo = Box::leak(Box::new(AlertInfo::NONE));
    let s: Store = FlashStore::mount(SimFlash::new(), NoData);
    assert!(s.save(&App::new(set, alert)));
    let (flash, _) = s.into_parts();
    let full = first_record(&flash);
    let inner = u16::from_le_bytes([full[8], full[9]]) as usize;
    assert_eq!(full[HEAD + 2 + inner - 3], 0, "the QSO mode byte is before the 2-byte RS44 XIT tail");
    assert_eq!(settings_of(flash.clone()).map(|s| s.ftx_qso_mode), Some(0), "a saved Stateless loads");
    assert_eq!(Settings::DEFAULT.ftx_qso_mode, 1, "State is the default");

    for cut in 0..=TAIL {
        let mut older = full[..HEAD].to_vec();
        older.extend_from_slice(&full[HEAD..HEAD + 2 + inner - cut]);
        older.extend_from_slice(&full[HEAD + 2 + inner..]);
        let outer = u16::from_le_bytes([full[2], full[3]]) as usize - cut;
        older[2..4].copy_from_slice(&(outer as u16).to_le_bytes());
        older[8..10].copy_from_slice(&((inner as u16) - (cut as u16)).to_le_bytes());
        seal(&mut older);
        let got = settings_of(with_record(&flash, &older));
        let qso = if cut <= 2 { 0 } else { 1 };
        assert_eq!(got.map(|s| s.ftx_qso_mode), Some(qso), "cut {cut}: Stateless while the QSO mode byte is kept, else State");
        assert_eq!(got.map(|s| s.ftx_proto), Some(0), "cut {cut}: the protocol stays FT8");
    }

    let mut damaged = full;
    damaged[HEAD + 2 + inner - 3] = 2;
    seal(&mut damaged);
    assert_eq!(settings_of(with_record(&flash, &damaged)).map(|s| s.ftx_qso_mode), Some(1), "a damaged byte is sanitized to State");
}
