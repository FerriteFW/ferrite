//! The decoders' side of the UI task (manual chapters 23 and 27; roadmap 6b), beside the APRS task:
//!
//! - **SAME:** tells the Radio task whether weather alerts are on (0 4 5 1, US and Canada only: WX-3); its BK4829
//!   receiver then listens on any slot tuned to a weather channel (DEC-19). A header it decodes comes back on
//!   `ALERTS`: the alert screen (WX-4) and an event log record (INBOX-6).
//! - **DTMF:** tells the Radio task whether the BK4829's DTMF detector runs (0 4 3, DEC-6); the digits come back
//!   in the live snapshot, for the slot's card.
//! - **POCSAG:** asks the Radio task for the pager on slot C's chip modem in Pager mode (DEC-23)
//!   (DEC-18: APRS's AFSK keeps the slot first); each page it decodes goes through the capcode filter into the
//!   event log, the inbox and, with popups on, a toast (DEC-4, DEC-7).

use super::dsp::{PAGES, FLEX_RX};
use crate::chan::{DSP, RADIO};
use crate::store::Store;
use ferrite_app::data::{Event, Src};
use ferrite_app::App;
use ferrite_core::msg::{DspCmd, LiveAll, RadioCmd, SameDecoded};
use ferrite_ui::text::Buf;

pub struct Decode {
    /// What the Radio task and the DSP task were last told (None: not yet).
    same: Option<bool>,
    pager: Option<u16>,
    dtmf: Option<bool>,
    tone_id: Option<bool>,
    sonde: Option<u8>,
    sonde_dsp: Option<bool>,
    flex_dsp: Option<bool>,
    /// SONDE-7: what the Radio task was told of the Sondes page (its squelch held open).
    sonde_page: Option<bool>,
    /// SAT-SEED: the built-in satellites added (or nothing left to add), and the last step's time.
    seeded: bool,
    seed_at: u32,
}

impl Decode {
    pub const fn new() -> Self {
        Decode { same: None, pager: None, dtmf: None, tone_id: None, sonde: None, sonde_dsp: None,flex_dsp: None,sonde_page: None,seeded: false,seed_at: 0,}
    }

    /// One turn of the UI task's loop.
    pub fn poll(&mut self, app: &mut App, store: &Store, live: &LiveAll) {
        // SAT-SEED (local build): the satellites this build adds (UMKA-1), a step every 2 s until done
        let now = embassy_time::Instant::now().as_millis() as u32;
        if !self.seeded && now.wrapping_sub(self.seed_at) >= 2000 {
            self.seed_at = now;
            self.seeded = ferrite_app::sat::seed_sats(store);
        }
        let same = app.same_wanted(); // PWR-24: off in Low Power Mode
        if self.same != Some(same) && RADIO.try_send(RadioCmd::Same(same)).is_ok() {
            self.same = Some(same);
        }
        let dtmf = app.dtmf_wanted(); // DEC-6
        if self.dtmf != Some(dtmf) && RADIO.try_send(RadioCmd::DtmfRx(dtmf)).is_ok() {
            self.dtmf = Some(dtmf);
        }
        // DEC-23: the pager is the Radio task's now, on slot C's chip modem, at 0 4 2 5's speed
        let pager = if app.pager_wanted(live) { app.pager_baud() } else { 0 };
        if self.pager != Some(pager) && RADIO.try_send(RadioCmd::Pager(pager)).is_ok() {
            self.pager = Some(pager);
        }
        let tone_id = app.tone_id_wanted(); // TONE-ID (local build)
        if self.tone_id != Some(tone_id) && RADIO.try_send(RadioCmd::ToneId(tone_id)).is_ok() {
            self.tone_id = Some(tone_id);
        }
        // SONDE-1 (local build): the RS41 modem while the Sondes page is up, and its frames
        let sonde = app.sonde_cmd();
        // SONDE-7: the squelch open while the page is up, whatever sonde type is chosen (the owner, Nov 25, 2026: on
        // M10 the beeps stopped, the squelch shut as RS41's decoder let it go)
        let page = app.page_monitor_wanted(); // the Sondes page, and the POCSAG page (POCSAG-SQL)
        if self.sonde_page != Some(page) && RADIO.try_send(app.sonde_monitor(page)).is_ok() {
            self.sonde_page = Some(page);
        }
        if self.sonde != Some(sonde) && RADIO.free_capacity() >= 3 {
            // SONDE-5: the counts from zero with each set-up
            crate::chan::SONDE_SYNCS.store(0, core::sync::atomic::Ordering::Relaxed);
            crate::chan::SONDE_DONES.store(0, core::sync::atomic::Ordering::Relaxed);
            crate::chan::SONDE_AUDIO.store(0, core::sync::atomic::Ordering::Relaxed);
            let _ = RADIO.try_send(RadioCmd::Sonde(sonde));
            let _ = RADIO.try_send(RadioCmd::Watch(app.watch_mask())); // paused on the page, back after it
            self.sonde = Some(sonde);
        }
        // SONDE-7: the audio decoder on the page too (its own record of what the DSP task was told)
        if self.sonde_dsp != Some(sonde != 0) && DSP.try_send(DspCmd::Sonde(sonde != 0)).is_ok() {
            self.sonde_dsp = Some(sonde != 0);
         let flex = app.flex_wanted();

if self.flex_dsp != Some(flex)
    && DSP.try_send(
        DspCmd::Decoder(
            if flex {
                ferrite_core::msg::DecoderKind::Flex
            } else {
                ferrite_core::msg::DecoderKind::Off
            }
        )
    ).is_ok()
{
    self.flex_dsp = Some(flex);
}
        }
        if sonde != 0 {
            use core::sync::atomic::Ordering::Relaxed;
            app.sonde_counts(crate::chan::SONDE_SYNCS.load(Relaxed), crate::chan::SONDE_DONES.load(Relaxed));
            app.sonde_audio(crate::chan::SONDE_AUDIO.load(Relaxed));
        }
               while let Ok(r) = crate::chan::SONDES.try_receive() {
            if let Some(e) = app.sonde_raw(&r) {
                store.log(&e);
            }
        }

        while let Ok(p) = PAGES.try_receive() {
            if let Some(e) = app.pager_hit(&p, live) {
                store.log(&e);
            }
        }

        while let Ok(f) = FLEX_RX.try_receive() {
            let e = ferrite_app::flex::flex_hit(
                f.capcode,
                f.baud,
                &f.text[..f.len as usize],
            );

            store.log(&e);
        }
    }

    /// The waiting SAME header (ALERTS), handled in this frame, not the UI task's (SBAR-23).
    #[inline(never)]
    pub fn take_alert(app: &mut App, store: &Store) {
        if let Ok(a) = crate::chan::ALERTS.try_receive() {
            Self::alert(app, store, &a);
        }
    }

    /// A SAME header from the Radio task (ALERTS): the alert, and its record in the event log.
    pub fn alert(app: &mut App, store: &Store, a: &SameDecoded) {
        app.same_alert(&a.header, a.slot, a.freq);
        if app.settings().same_on() {
            let name = ferrite_core::same::event_name(&a.header.event).unwrap_or("Alert");
            store.log(&Event { src: Src::Same, ago_s: 0, freq: a.freq, slot: a.slot, unread: true, id: 0, x: 0, y: 0, pos: None, name: Buf::from(name.as_bytes()), text: Buf::from(&a.header.event[..]) });
        }
    }
}
