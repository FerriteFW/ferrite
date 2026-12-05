//! The AX.25 frames a link session sends and hears (LINK-76).
//!
//! KISS-8: packets go only through KISS, so an app that owns an APRS stack cannot see the radio. This is the
//! link's own frame path instead: the app sends frames with `FRAME` and hears them as `FRAME` events, and while it
//! does the radio's own engine stays silent (KISS-10's rule).
//!
//! The frames cross from the link session to the APRS task, and back, here: in the App both of them share. One
//! frame each way, held whole: 1200 Bd means a frame takes near a second on the air while a session drains its
//! events every poll, so a second slot would only ever hold a frame nobody was reading.
//!
//! shortcut: one frame buffered each way, so a second heard frame before the session collects the first is dropped
//! and a `FRAME` while one waits is `busy`; a deeper ring if a session is ever seen falling behind. A frame heard
//! while the last is still going out cuts that one short: the session is sent the rest of one frame and then the
//! next from offset 0, so the app drops a half-joined frame when a part starts at 0. A queued frame can also be
//! dropped without an event (5 s of busy channel, Low Power Mode), as KISS's are: the app times out and resends.

use crate::aprs_live::FRAME_MAX;

#[derive(Clone, Copy)]
struct Slot {
    /// Which frame this is, counting from the first: a session sends the ones after the last it sent.
    id: u32,
    len: u16,
    b: [u8; FRAME_MAX],
}

impl Slot {
    const EMPTY: Slot = Slot { id: 0, len: 0, b: [0; FRAME_MAX] };
}

/// The frames either way (LINK-76), and whether the app is doing APRS now.
pub struct Frames {
    /// The app subscribed: it sends, so the radio's own APRS engine is suspended (KISS-10).
    on: bool,
    /// Which session is that app, as `Session::by` has it ([`crate::remote::BY_CABLE`], [`crate::remote::BY_BT`]):
    /// one engine, as KISS-10 has it, so a second session's `SUBSCRIBE` is refused while it holds
    /// ([`Frames::claim`]).
    owner: Option<u8>,
    /// A frame the app asked the radio to send, waiting for the APRS task: one at a time, `busy` while it waits.
    tx: Slot,
    tx_full: bool,
    /// The frame heard last, and which one it was.
    rx: Slot,
    /// How many have ever been held.
    pushed: u32,
}

impl Default for Frames {
    fn default() -> Self {
        Frames::new()
    }
}

impl Frames {
    pub const fn new() -> Self {
        Frames { on: false, owner: None, tx: Slot::EMPTY, tx_full: false, rx: Slot::EMPTY, pushed: 0 }
    }

    /// The app is the APRS engine (LINK-76): the radio sends nothing of its own while it is.
    pub fn on(&self) -> bool {
        self.on
    }

    /// The session `by` sends the radio's frames, if no other one is (KISS-10: one engine at a time). The same
    /// session asking again (a keepalive's `SUBSCRIBE`) is fine.
    pub fn claim(&mut self, by: u8) -> bool {
        if self.owner.is_none() || self.owner == Some(by) {
            self.owner = Some(by);
            true
        } else {
            false
        }
    }

    /// The session `by` dropped the frames from its subscription: the other one may have them now.
    pub fn release(&mut self, by: u8) {
        if self.owner == Some(by) {
            self.owner = None;
        }
    }

    /// Turning it off drops what the app left behind, as KISS-13 has a client's frames dropped when KISS goes off.
    pub fn set_on(&mut self, on: bool) {
        self.on = on;
        if !on {
            // Nothing heard outlives the subscription: a frame buffered for no session is not news to the next.
            // `pushed` goes on counting, so an id is never handed out twice: a session that subscribes later is
            // behind the next frame, and picks it up by the skip in `frame_event`.
            self.tx_full = false;
            self.rx = Slot::EMPTY;
            // Nobody is the engine now (a session that went quiet included): the next one may subscribe.
            self.owner = None;
        }
    }

    /// The frame waiting to go, dropped: Low Power Mode sends nothing, as it drops KISS's (PWR-24, KISS-13).
    pub fn drop_tx(&mut self) {
        self.tx_full = false;
    }

    /// A frame the app asked for (`FRAME`). False when one is still waiting: the radio answers `busy`.
    pub fn push_tx(&mut self, frame: &[u8]) -> bool {
        if self.tx_full || frame.len() > FRAME_MAX {
            return false;
        }
        self.tx.len = frame.len() as u16;
        self.tx.b[..frame.len()].copy_from_slice(frame);
        self.tx_full = true;
        true
    }

    /// The frame the APRS task is to send, copied into `out`: its length.
    pub fn take_tx(&mut self, out: &mut [u8; FRAME_MAX]) -> Option<usize> {
        if !self.tx_full {
            return None;
        }
        let n = self.tx.len as usize;
        out[..n].copy_from_slice(&self.tx.b[..n]);
        self.tx_full = false;
        Some(n)
    }

    /// A frame the radio heard, for the session subscribed (KISS-4's rule: the app hears what the radio hears).
    /// False, and dropped, for one longer than a frame.
    pub fn push_rx(&mut self, frame: &[u8]) -> bool {
        if frame.len() > FRAME_MAX {
            return false;
        }
        self.pushed = self.pushed.wrapping_add(1);
        self.rx.id = self.pushed;
        self.rx.len = frame.len() as u16;
        self.rx.b[..frame.len()].copy_from_slice(frame);
        true
    }

    /// The frame `id`, while the slot still holds it.
    pub fn heard(&self, id: u32) -> Option<&[u8]> {
        (id != 0 && self.rx.id == id).then(|| &self.rx.b[..self.rx.len as usize])
    }

    /// The id of the frame held, or 0 if none: where a session that fell behind picks up.
    pub fn latest(&self) -> u32 {
        self.rx.id
    }
}
