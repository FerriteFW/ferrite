//! Drain candidates outside the audio interrupt. Never display a packet from a previous tune.
use super::dsp::RS41_RX;
use crate::chan::DSP;
use ferrite_app::App;
use ferrite_core::msg::{DspCmd, LiveAll};
use ferrite_core::rs41::{Receiver, CANDIDATES};

#[derive(Default)]
pub struct Rs41 {
    on: u32,
    rx: Receiver,
}

impl Rs41 {
    pub fn poll(&mut self, app: &mut App, live: &LiveAll) {
        let want = app.rs41_session(live);
        if self.on != want && DSP.try_send(DspCmd::Rs41(want)).is_ok() {
            self.rx.reset();
            self.on = want;
        }
        if !RS41_RX.is_empty() {
            self.drain(app, want);
        }
    }

    #[inline(never)]
    fn drain(&mut self, app: &mut App, want: u32) {
        for _ in 0..CANDIDATES {
            let Ok((session, mut packet)) = RS41_RX.try_receive() else { break };
            if session != 0 && session == want && self.on == want {
                if let Some(frame) = self.rx.decode(&mut packet) {
                    app.rs41_heard(session, frame);
                }
            }
        }
    }
}
