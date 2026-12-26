//! MDC1200 RX: the audio from the open slot goes to the DSP task, and decoded IDs come back tagged with its session.

use super::*;
use core::sync::atomic::Ordering::Relaxed;
use ferrite_core::msg::DspCmd;

impl Radio {
    pub(super) fn mdc_tick(&mut self, now: u32) {
        let audio = self.mdc_audio.filter(|route| {
            self.mdc_on && self.aprs_slots == 0 && self.path.keyed().is_none() && !self.live.tx.keyed
                && self.tuned.contains(&Some(*route))
        });
        let previous = (self.mdc_session, self.mdc_live);
        let changed = audio != self.mdc_live;
        if changed {
            self.mdc_live = audio;
            self.mdc_session = ((self.mdc_session & !3).wrapping_add(4)) | audio.map_or(0, |(slot, _)| u32::from(slot) + 1);
            crate::chan::MDC_AUDIO.store(self.mdc_session, Relaxed);
        }
        // Publish the new session before draining: the higher-priority DSP can post an old-session
        // CRC-valid packet right up to this store. Keep the old route for this drain.
        while let Ok((session, packet)) = crate::tasks::dsp::MDC_RX.try_receive() {
            let route = if session == previous.0 { previous.1 }
                else if session == self.mdc_session { audio }
                else { None };
            if let Some((slot, frequency)) = route.filter(|_| self.mdc_on) {
                self.mdc[slot as usize].packet(packet, now, frequency);
                log(b"mdc rx id ", packet.id as u32);
            }
        }
        if changed {
            if let Some((slot, _)) = audio {
                log(b"mdc rx squelch open slot ", u32::from(slot));
            } else {
                log(b"mdc rx squelch closed session ", self.mdc_session);
            }
        }
        if self.mdc_sent != self.mdc_session && crate::chan::DSP.try_send(DspCmd::Mdc).is_ok() {
            self.mdc_sent = self.mdc_session;
        }
        for s in 0..SLOTS {
            self.mdc[s].tick(now, self.live.slots[s].carrier, self.slots[s].rx_freq());
            self.live.slots[s].signal = if self.mdc_on {
                self.mdc[s].heard.into()
            } else {
                self.dtmf[s].heard.into()
            };
        }
    }
}
