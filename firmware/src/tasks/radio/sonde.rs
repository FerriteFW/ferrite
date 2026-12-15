//! SONDE-1 (local build): RS41 radiosondes through the BK4829's own FSK modem, on the active slot's chip while the
//! Decode screen's Sondes page is up and that slot is tuned in 400-406 MHz. The modem demodulates on the chip, ahead
//! of its 3 kHz audio filter, so the 4800 baud reach it whole. Each frame's 312 bytes go to the UI task ([`SONDES`]),
//! which reads them; the modem listens again at once.

use super::*;
use crate::chan::SONDES;
use ferrite_core::sonde::{Raw, BAND, LEN};

/// The modem's state.
pub(super) struct SondeRx {
    /// The chip listening, and the slot and frequency it was set up for (a retune sets it up again).
    pub(super) chip: Option<u8>,
    at: Option<(u8, Freq10)>,
    armed: bool,
    variant: u8,
    /// A frame coming in: its bytes so far, and whether the sync was found inverted.
    buf: [u8; LEN],
    n: usize,
    inv: bool,
    taking: bool,
}

impl SondeRx {
    pub(super) const fn new() -> Self {
        SondeRx { chip: None, at: None, armed: false, variant: 0, buf: [0; LEN], n: 0, inv: false, taking: false }
    }

    fn push(&mut self, w: u16) {
        for b in w.to_be_bytes() {
            if self.n < LEN {
                self.buf[self.n] = b;
                self.n += 1;
            }
        }
    }
}

impl Radio {
    /// Each tick: the modem set up on the chip with the active slot when it is in the band (and the page wants it),
    /// off where it was; then its flags: a sync starts a frame, FIFO almost full gives 4 words (read again while it
    /// stays so: 4800 baud fill 4 words in 13 ms), done the rest, and the frame goes up.
    pub(super) fn sonde_tick(&mut self) {
        #[cfg(feature = "bench")]
        if self.fsk.is_some() {
            return; // TERM-43's test has the modem
        }
        let active = self.active;
        let on = self.sonde_on && self.path.keyed().is_none();
        // 0.9.8: the chip's modem is the pager's on its slot (DEC-23, slot C in Pager mode): never both on one chip
        let pager = if self.pager.baud != 0 { self.aprs_slots } else { 0 };
        let chip = if on { (0..2u8).find(|&n| self.has(n) && self.tuned[n as usize].is_some_and(|(s, f)| s == active && BAND.contains(&f) && pager & 1 << s == 0)) } else { None };
        let at = chip.and_then(|n| self.tuned[n as usize]);
        if chip != self.sonde.chip || at != self.sonde.at || self.sonde.variant != self.sonde_variant {
            self.sonde.variant = self.sonde_variant;
            if let Some(old) = self.sonde.chip {
                self.own.again(old, Use::Sonde);
            }
            (self.sonde.chip, self.sonde.at) = (chip, at);
            (self.sonde.armed, self.sonde.taking) = (false, false);
        }
        let acts = self.own_step(
            Use::Sonde,
            [chip == Some(0), chip == Some(1)],
        );

        let (Some(n), Some((_, freq))) = (chip, at) else {
            self.sonde.armed = false;
            return;
        };

        let variant = self.sonde.variant;

        match acts[n as usize] {
            Act::SetUp(_) => {
                radio_chip::sonde_arm(&mut self.chip(n), variant);
                (self.sonde.armed, self.sonde.taking, self.sonde.n) =
                    (true, false, 0);
                return;
            }
            Act::Keep => {}
            _ => {
                self.sonde.armed = false;
                return;
            }
        }
        for _ in 0..4 {
            // the chip's reads first (it borrows the Radio), then the state
            let mut words = [0u16; 8];
            let got = self.sonde.n;
            let (flags, inv, k) = {
                let mut bk = self.chip(n);
                let flags = bk.interrupts();
                let inv = (flags & int::FSK_SYNC != 0).then(|| bk.read(bk4829::reg::DTMF_CODE) & 0x80 != 0); // REG_0B bit 7
                let k = if flags & int::FSK_RX_DONE != 0 {
                    // almost full's 4 if it is also set, then the rest (at most the FIFO's 8 in all)
                    let have = got + if flags & int::FSK_FIFO_FULL != 0 { 8 } else { 0 };
                    let rest = (LEN.saturating_sub(have)).div_ceil(2).min(8);
                    (if flags & int::FSK_FIFO_FULL != 0 { 4 } else { 0 }) + rest
                } else if flags & int::FSK_FIFO_FULL != 0 {
                    4
                } else {
                    0
                };
                for w in words.iter_mut().take(k.min(8)) {
                    *w = bk.fsk_read();
                }
                (flags, inv, k.min(8))
            };
            if let Some(i) = inv {
                (self.sonde.inv, self.sonde.taking, self.sonde.n) = (i, true, 0);
                crate::chan::SONDE_SYNCS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
            for &w in &words[..k] {
                self.sonde.push(w);
            }
            if flags & int::FSK_RX_DONE != 0 {
                crate::chan::SONDE_DONES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                if self.sonde.taking && self.sonde.n == LEN {
                    let _ = SONDES.try_send(Raw { bytes: self.sonde.buf, inv: self.sonde.inv, freq, variant });
                }
                (self.sonde.taking, self.sonde.n) = (false, 0);
                radio_chip::sonde_arm(&mut self.chip(n), variant);
                return;
            }
            if flags & int::FSK_FIFO_FULL == 0 {
                return;
            }
        }
    }
}
