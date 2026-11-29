//! The chip owner simulator (TX-49.2 to TX-49.5, decision 492): the Radio task's use of its two BK4829s, step for
//! step as `firmware/src/tasks/radio/` does it (the receive path's tunes and sleeps, SAME, the pager, DTMF
//! detection, the key-ups of PTT, a beacon, a crossband pass and a satellite uplink, the keyed tones, the unkeys,
//! local beeps, Battery Save, the exclusive modes, the bench's FSK test), with the same owner table
//! ([`ferrite_core::chipown`]) and the real chip recipes ([`crate::chip`]) writing into the register model
//! ([`ferrite_core::chipown::Regs`]). After every event [`Sim::check`] says whether the invariants hold.
//!
//! What it leaves out: the frames' contents (a decoder's reads), the path plan's pins and waits (`run`'s own tests
//! cover them), timing. Each step here names the firmware function it stands for; keep the two in step.

use crate::chip::{self, RxSetup, TxExpect, TxSetup};
use bk4829::{Bk4829, Bus, Fsk};
use ferrite_core::chipown::{self, Act, Broken, Owners, Regs, Use, Writer};

/// The register model as a BK4829 bus.
#[derive(Clone, Debug, Default)]
pub struct ModelBus(pub Regs);

impl Bus for ModelBus {
    fn write(&mut self, reg: u8, value: u16) {
        self.0.write(reg, value);
    }
    fn read(&mut self, reg: u8) -> u16 {
        self.0.read(reg)
    }
}

/// Home slots; slot C (2) is the one APRS mode and Pager mode hold.
pub const SLOTS: u8 = 3;
pub const C: u8 = 2;
/// The slot an exclusive mode's or a key-up's tune stands for (not a home slot).
const AWAY: u8 = 9;

/// A key-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Ptt,
    Beacon,
    Crossband,
    Satellite,
}

/// An exclusive mode (MODE-*): its own tick instead of home's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Excl {
    Hf,
    Satellite,
    Crossband,
    Scope,
}

/// A keyed tone (TONE-*, DTMF-*, TERM-43, TERM-45).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Burst,
    Dtmf,
    Mic,
    EndTone,
    SynthFsk,
    FskFrame,
}

/// What happens to the radio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ev {
    /// The Radio task's tick.
    Tick,
    /// The watch hop or the user moves chip `chip` to a home slot (a new frequency, a weather channel or not, set
    /// up as `kind` says: bit 0 narrow, bit 1 AM, bit 2 a CTCSS tone), or sleeps it.
    Tune { chip: u8, slot: Option<u8>, wx: bool, kind: u8 },
    /// The audio decision: chip `chip`'s route open (heard) or muted (SQL-18.10's "audio open").
    Audio { chip: u8, open: bool },
    /// The speaker amp on (`SPEAKER_ON`: something plays) or off.
    Speaker(bool),
    /// The FM broadcast beside the chips (BCR-23.1) or not.
    Bcast(bool),
    Dtmf(bool),
    Same(bool),
    /// Pager mode's speed (0: off).
    Pager(u16),
    /// APRS mode (holds slot C).
    Aprs(bool),
    KeyUp(Key, u8),
    Tone(Tone),
    Unkey,
    /// A local beep (SND-11).
    Beep,
    Sleep,
    Wake,
    Mode(Option<Excl>),
    /// TERM-43 `fsk rx` on the active slot, or `fsk off`.
    FskRx(bool),
    /// TERM-43 `fsk tx`: armed for the next PTT.
    FskTx,
    /// SAME's burst ended (listening again).
    SameBurst,
    /// The pager's transmission ended inside a frame (the modem off and on again).
    PagerOver,
    /// The active slot.
    Active(u8),
}

/// A broken invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimBroken {
    Check(Broken),
    /// TX-49.4: a decoder wanted on a tuned chip nobody else held wasn't set up by the end of the tick.
    Deaf { who: Use, chip: u8 },
    /// SQL-18.10 (decision 494): the model's click: see `chipown::Broken::Click` (reported through `Check`).
    /// SND-11.1: a beep changed a chip's register other than REG_47.
    BeepWrote { chip: u8, reg: u8 },
    /// DEC-6: DTMF detection kept the chip SAME wants past the tick (its interrupt flags are SAME's).
    DtmfOnSame { chip: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FskRun {
    tx: bool,
    spent: bool,
    sent: bool,
    chip: Option<u8>,
}

/// What a chip is tuned to: a slot and a frequency (a counter: each tune a new one), a weather channel or not.
type Tuned = Option<(u8, u16, bool)>;

/// The radio.
#[derive(Clone, Debug)]
pub struct Sim {
    pub own: Owners,
    pub chips: [ModelBus; 2],
    /// What the hop wants on each chip at home, and what each is tuned to.
    target: [Tuned; 2],
    tuned: [Tuned; 2],
    /// Each target's set-up kind (`Ev::Tune`), and each chip's last receive set-up (`rx_set`; None after a sleep or
    /// a key-up).
    kind: [u8; 2],
    rx_set: [Option<RxSetup>; 2],
    pub speaker: bool,
    pub bcast: bool,
    freq: u16,
    pub dtmf_on: bool,
    pub same_on: bool,
    pub pager_baud: u16,
    pager_set: u16,
    pub aprs: bool,
    pub keyed: Option<(u8, Key)>,
    pub excl: Option<Excl>,
    pub asleep: bool,
    pub active: u8,
    fsk: Option<FskRun>,
    /// SAME's chip as its last tick found it (DTMF detection stands aside there).
    same_chip: Option<u8>,
    /// Counts of what the runs reached, for the tests' coverage checks ([`Reach`]).
    pub reached: [u32; REACH],
}

/// What [`Sim::reached`] counts.
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub enum Reach {
    DtmfSetUp,
    PagerSetUp,
    SameSetUp,
    FskSetUp,
    TxTookDtmf,
    TxTookPager,
    TxTookSame,
    TxTookFsk,
    BenchTookDecoder,
    DecoderWaited,
    ReleasedAsleep,
    BeepPlayed,
    KeyedTone,
    DeafChecked,
    /// A receive retune of a chip whose audio was open, to a slot set up otherwise (SQL-18.10).
    OpenChanged,
}
pub const REACH: usize = 15;

impl Default for Sim {
    fn default() -> Self {
        Self::new()
    }
}

impl Sim {
    pub fn new() -> Self {
        let mut s = Sim {
            own: Owners::new(),
            chips: [ModelBus::default(), ModelBus::default()],
            target: [None; 2],
            tuned: [None; 2],
            kind: [0; 2],
            rx_set: [None; 2],
            speaker: false,
            bcast: false,
            freq: 0,
            dtmf_on: true, // 0 4 3's default
            same_on: true,
            pager_baud: 0,
            pager_set: 0,
            aprs: false,
            keyed: None,
            excl: None,
            asleep: false,
            active: 0,
            fsk: None,
            same_chip: None,
            reached: [0; REACH],
        };
        // power-on: both chips off (`Radio::new` sleeps them until the engines give them a slot)
        for n in 0..2u8 {
            chip::sleep_begin(&mut s.bk(n, Writer::Rx));
        }
        s
    }

    fn reach(&mut self, r: Reach) {
        self.reached[r as usize] += 1;
    }

    /// Chip `n` as `w` writes it, the table's owner now noted for the model's write rule.
    fn bk(&mut self, n: u8, w: Writer) -> Bk4829<&mut ModelBus> {
        let owner = self.own.owner(n);
        let b = &mut self.chips[n as usize];
        (b.0.writer, b.0.owner) = (w, owner);
        Bk4829::new(b)
    }

    /// Chip `n` as `me` writes its own off while letting go: the model takes `me` as the holder for those writes
    /// (the table says nobody by then; `Owners::release` gave the off only because `me` held it).
    fn bk_releasing(&mut self, n: u8, me: Use) -> Bk4829<&mut ModelBus> {
        let b = &mut self.chips[n as usize];
        (b.0.writer, b.0.owner) = (Writer::Of(me), me);
        Bk4829::new(b)
    }

    fn of(u: Use) -> Writer {
        Writer::Of(u)
    }

    fn awake(&self) -> [bool; 2] {
        [self.tuned[0].is_some(), self.tuned[1].is_some()]
    }

    /// The slot APRS mode or Pager mode holds (`aprs_slots`).
    fn held(&self) -> bool {
        self.aprs || self.pager_baud != 0
    }

    fn home(&self, n: u8) -> bool {
        self.tuned[n as usize].is_some_and(|(s, _, _)| s < SLOTS)
    }

    /// The firmware's `turn_off`: what a step's acts say to turn off, written as `me`.
    fn offs(&mut self, me: Use, acts: [Act; 2]) {
        for n in 0..2u8 {
            match acts[n as usize] {
                Act::Off(o) => chip::own_off(&mut self.bk_releasing(n, me), o),
                Act::SetUp(Some(o)) => chip::own_off(&mut self.bk(n, Self::of(me)), o),
                _ => {}
            }
        }
    }

    // ----- the decoders: `same_tick`, `pager_tick`, `dtmf_tick` -----

    /// SAME's chip: the first tuned to a weather channel for a home slot, alerts on.
    fn same_want(&self) -> Option<u8> {
        if !self.same_on {
            return None;
        }
        (0..2u8).find(|&n| self.tuned[n as usize].is_some_and(|(s, _, wx)| s < SLOTS && wx))
    }

    fn pager_want(&self) -> Option<u8> {
        if self.pager_baud == 0 {
            return None;
        }
        (0..2u8).find(|&n| self.tuned[n as usize].is_some_and(|(s, _, _)| s == C))
    }

    fn dtmf_want(&self) -> [bool; 2] {
        chipown::dtmf_want(self.dtmf_on, self.held(), [self.home(0), self.home(1)], self.same_chip)
    }

    fn same_tick(&mut self) {
        if self.fsk.is_some() {
            return self.fsk_tick();
        }
        let want = self.same_want();
        self.same_chip = want;
        let awake = self.awake();
        let acts = chipown::step(&mut self.own, Use::Same, mask(want), awake);
        self.offs(Use::Same, acts);
        let Some(n) = want else { return };
        match acts[n as usize] {
            Act::SetUp(_) => {
                chip::same_arm(&mut self.bk(n, Self::of(Use::Same)));
                self.reach(Reach::SameSetUp);
            }
            Act::Wait => self.reach(Reach::DecoderWaited),
            _ => {}
        }
    }

    fn pager_tick(&mut self) {
        if self.fsk.is_some() {
            return;
        }
        let want = self.pager_want();
        if let Some(n) = want.filter(|_| self.pager_baud != self.pager_set) {
            self.own.again(n, Use::Pager); // a new speed: set up again
        }
        let awake = self.awake();
        let acts = chipown::step(&mut self.own, Use::Pager, mask(want), awake);
        self.offs(Use::Pager, acts);
        let Some(n) = want else { return };
        match acts[n as usize] {
            Act::SetUp(_) => {
                self.pager_set = self.pager_baud;
                let baud = self.pager_baud;
                chip::pager_arm(&mut self.bk(n, Self::of(Use::Pager)), baud);
                self.reach(Reach::PagerSetUp);
            }
            Act::Keep => {
                let baud = self.pager_baud;
                chip::pager_clear(&mut self.bk(n, Self::of(Use::Pager)), baud);
            }
            Act::Wait => self.reach(Reach::DecoderWaited),
            _ => {}
        }
    }

    fn dtmf_tick(&mut self) {
        let want = self.dtmf_want();
        let awake = self.awake();
        let acts = chipown::step(&mut self.own, Use::Dtmf, want, awake);
        self.offs(Use::Dtmf, acts);
        for n in 0..2u8 {
            match acts[n as usize] {
                Act::SetUp(_) => {
                    self.bk(n, Self::of(Use::Dtmf)).dtmf_rx(true);
                    self.reach(Reach::DtmfSetUp);
                }
                Act::Keep => {
                    let _ = self.bk(n, Self::of(Use::Dtmf)).interrupts();
                }
                Act::Wait => self.reach(Reach::DecoderWaited),
                _ => {}
            }
        }
    }

    /// DEC-23.1: `pager_park`, each tick of an exclusive mode.
    fn pager_park(&mut self) {
        if let Some(n) = self.own.chip_of(Use::Pager) {
            let awake = self.tuned[n as usize].is_some();
            if let Some(o) = self.own.release(n, Use::Pager, awake) {
                chip::own_off(&mut self.bk_releasing(n, Use::Pager), o);
            } else {
                self.reach(Reach::ReleasedAsleep);
            }
        }
        self.own.park();
    }

    // ----- the bench's FSK test (`fskbench.rs`) -----

    fn bench_fsk() -> Fsk {
        Fsk { mode: Fsk::FSK2400, tone_word: 0x3065, tone_gain: 0x30, preamble: 4, sync: [0x30, 0xD4, 0, 0], sync4: false, crc: 0, scramble: false, rx_invert: false, len: 16 }
    }

    fn fsk_stop(&mut self) {
        let Some(run) = self.fsk.take() else { return };
        if let Some(n) = run.chip {
            if !run.tx {
                if let Some(o) = self.own.release(n, Use::FskBench, true) {
                    chip::own_off(&mut self.bk_releasing(n, Use::FskBench), o);
                }
                self.retune(n);
            } else if self.keyed.is_some_and(|k| k.0 == n) && !run.sent {
                self.fsk_tx_end(n);
            }
        }
        // SAME and the pager stood aside meanwhile, unread: set up again (`same` reset, `pager_after_fsk`)
        self.same_chip = None;
        for u in [Use::Same, Use::Pager] {
            if let Some(n) = self.own.chip_of(u) {
                self.own.again(n, u);
            }
        }
    }

    fn fsk_tick(&mut self) {
        let Some(mut run) = self.fsk.take() else { return };
        if !run.tx {
            let active = self.active;
            let want = (0..2u8).find(|&n| self.tuned[n as usize].is_some_and(|(s, _, _)| s == active));
            let awake = self.awake();
        let acts = chipown::step(&mut self.own, Use::FskBench, mask(want), awake);
            if acts.iter().any(|a| matches!(a, Act::SetUp(Some(_)))) {
                self.reach(Reach::BenchTookDecoder);
            }
            self.offs(Use::FskBench, acts);
            run.chip = want;
            if let Some(n) = want {
                if let Act::SetUp(_) = acts[n as usize] {
                    let f = Self::bench_fsk();
                    let mut bk = self.bk(n, Self::of(Use::FskBench));
                    bk.fsk_setup(&f);
                    bk.fsk_rx(&f);
                    self.reach(Reach::FskSetUp);
                }
            }
        }
        self.fsk = Some(run);
    }

    fn fsk_tx_end(&mut self, n: u8) {
        let f = Self::bench_fsk();
        let mut bk = self.bk(n, Self::of(Use::Tx));
        bk.fsk_tx_end(&f);
        bk.fsk_off();
    }

    // ----- the receive path (`tune_start`, `retune`, `apply`) -----

    fn retune(&mut self, n: u8) {
        if let Some(t) = self.tuned[n as usize].as_mut() {
            t.1 = u16::MAX; // a frequency no slot has: the next tick tunes again
        }
    }

    /// The receive set-up for chip `n` on `t` (`tune_finish`'s `RxSetup`).
    fn setup_for(&self, n: u8, t: (u8, u16, bool)) -> RxSetup {
        let kind = if t.0 < SLOTS { self.kind[n as usize] } else { t.1 as u8 };
        let am = kind & 2 != 0;
        let data = t.0 == C && self.held() && !am;
        RxSetup { freq: 14_600_000 + t.1 as u32 * 1250, narrow: kind & 1 != 0, am, rx_tone: if kind & 4 != 0 { 885 } else { 0 }, rx_tail: false, data }
    }

    /// `tune_start` and `tune_finish`: chip `n` to `want`, when it changes; the owner sets up again
    /// (`Owners::retuned`). Receive in the order `chip::rx_order` chooses (SQL-18.10, decision 494): the model
    /// guards the chip's REG_30 bit 9 for the retune when its audio was open at the start.
    fn tune(&mut self, n: u8, want: Tuned) {
        if self.tuned[n as usize] == want {
            return;
        }
        let old = self.tuned[n as usize];
        self.tuned[n as usize] = want;
        self.own.retuned(n);
        let Some(t) = want else {
            // a sleep, not a retune (PWR-21, BCR-23.1 beside a broadcast): unguarded
            self.rx_set[n as usize] = None;
            chip::sleep_begin(&mut self.bk(n, Writer::Rx));
            return;
        };
        let light = (old.is_some() && self.rx_set[n as usize].is_some()).then(|| old.map(|o| o.0) == Some(t.0));
        let setup = self.setup_for(n, t);
        let was = self.rx_set[n as usize];
        let (speaker, bcast) = (self.speaker, self.bcast);
        let open = chip::audio_open(self.chips[n as usize].0.route_open(), speaker, bcast);
        let receiving = self.rx_set[n as usize].is_some();
        let order = chip::rx_order(light, receiving, was.as_ref(), &setup, open);
        if order == chip::RxOrder::Changed {
            self.reach(Reach::OpenChanged);
        }
        self.chips[n as usize].0.guard = self.chips[n as usize].0.audio_open(speaker || bcast);
        let mut bk = self.bk(n, Writer::Rx);
        if old.is_none() {
            bk.wake();
        }
        chip::rx_retune(&mut bk, order, was.as_ref(), &setup, None);
        chip::rx_data(&mut bk, setup.data);
        self.chips[n as usize].0.guard = false;
        self.rx_set[n as usize] = Some(setup);
    }

    /// The APRS slot's chip (C held) stays awake through Battery Save and a key-up on the other chip (PWR-4).
    fn kept(&self, n: u8) -> bool {
        self.held() && self.tuned[n as usize].is_some_and(|(s, _, _)| s == C)
    }

    // ----- transmit (`transmit`, `xb_key`, `sat_key`, the unkeys) -----

    fn key_up(&mut self, how: Key, n: u8) {
        if self.keyed.is_some() {
            return; // TX-24.2: refused, the one under way carries on
        }
        match (how, self.excl) {
            (Key::Crossband, Some(Excl::Crossband)) | (Key::Satellite, Some(Excl::Satellite)) => {}
            (Key::Ptt | Key::Beacon, None | Some(Excl::Hf | Excl::Crossband)) => {}
            _ => return,
        }
        if matches!(how, Key::Ptt | Key::Beacon) && !self.kept(n ^ 1) {
            self.tune(n ^ 1, None); // decision 111: the other chip sleeps while keyed
        }
        self.bk(n, Writer::Rx).wake(); // `ldo_on`
        self.tuned[n as usize] = Some((AWAY, 0, false));
        self.rx_set[n as usize] = None; // SQL-18.10: the next receive tune is the full one
        // TX-49.2: the key-up takes the chip; what was there is turned off first
        let off = self.own.take_tx(n);
        if let Some(o) = off {
            let r = match self.chips[n as usize].0.by(match o {
                chipown::Off::Dtmf => chipown::Group::Dtmf,
                chipown::Off::Fsk => chipown::Group::Modem,
            }) {
                Writer::Of(Use::Dtmf) => Some(Reach::TxTookDtmf),
                Writer::Of(Use::Pager) => Some(Reach::TxTookPager),
                Writer::Of(Use::Same) => Some(Reach::TxTookSame),
                Writer::Of(Use::FskBench) => Some(Reach::TxTookFsk),
                _ => None,
            };
            if let Some(r) = r {
                self.reach(r);
            }
            chip::own_off(&mut self.bk(n, Writer::Of(Use::Tx)), o);
        }
        let setup = TxSetup { freq: 14_652_000, narrow: false, tone: 0x8000 | 0o23, tone_dev: 0x50, mic: 0x2C, pre: ferrite_core::vox::PRE_STOCK };
        let mut bk = self.bk(n, Writer::Of(Use::Tx));
        chip::tx_setup(&mut bk, &setup);
        let reg3b = bk.read(0x3B);
        let ok = chip::key_mic(&mut bk, true, &TxExpect { freq: setup.freq, reg3b, narrow: false }).is_ok();
        self.keyed = Some((n, how));
        if !ok {
            return self.unkey();
        }
        // TERM-43: `fsk tx`'s frames go out on a PTT key-up
        if how == Key::Ptt {
            if let Some(run) = self.fsk.as_mut().filter(|r| r.tx && !r.spent) {
                (run.spent, run.chip, run.sent) = (true, Some(n), false);
                let f = Self::bench_fsk();
                let mut bk = self.bk(n, Writer::Of(Use::Tx));
                bk.tx_on(bk4829::tx::Source::Tones, true);
                bk.fsk_setup(&f);
                bk.fsk_send(&f, &[0x1234, 0x5678]);
            }
        }
    }

    fn tone(&mut self, t: Tone) {
        let Some((n, _)) = self.keyed else { return };
        self.reach(Reach::KeyedTone);
        if t == Tone::FskFrame {
            if let Some(run) = self.fsk.as_mut().filter(|r| r.tx && r.chip == Some(n) && !r.sent) {
                run.sent = true;
                self.fsk_tx_end(n);
            }
            return;
        }
        // TERM-45 (`synth_fsk`): only on transmit's own chip
        if t == Tone::SynthFsk && self.own.owner(n) != Use::Tx {
            return;
        }
        let mut bk = self.bk(n, Writer::Of(Use::Tx));
        match t {
            Tone::Burst => {
                chip::keyed_tone(&mut bk, Some(1750), None, true, false);
            }
            Tone::Dtmf => {
                chip::keyed_tone(&mut bk, None, Some('5'), true, false);
            }
            Tone::Mic => {
                chip::keyed_tone(&mut bk, None, None, true, false);
            }
            Tone::EndTone => {
                chip::tones_begin(&mut bk, false);
                bk.tone_tx(1000);
                bk.tone_tx(0);
                bk.tone_tx(1300);
                chip::tones_end(&mut bk);
            }
            Tone::SynthFsk => {
                // REG_70 written directly, then put back
                let saved = bk.read(0x70);
                bk.tx_on(bk4829::tx::Source::Tones, true);
                for g in [10u16, 60, 120, 30] {
                    bk.write(0x70, 1 << 15 | g << 8);
                }
                bk.write(0x70, saved);
                bk.tx_on(bk4829::tx::Source::Mic, true);
            }
            Tone::FskFrame => {}
        }
    }

    /// Any unkey: the chip out of transmit (`unkey_chip`), the bench's frames stopped (`fsk_tx_stop`), then
    /// `unkeyed` (or `xb_after_unkey`): transmit lets go and the chips retune on the next tick.
    fn unkey(&mut self) {
        let Some((n, how)) = self.keyed else { return };
        if let Some(run) = self.fsk.as_mut().filter(|r| r.tx && r.chip == Some(n)) {
            let sent = run.sent;
            run.chip = None;
            if !sent {
                self.fsk_tx_end(n);
            }
        }
        self.bk(n, Writer::Of(Use::Tx)).tx_off();
        self.keyed = None;
        if let Some((m, o)) = self.own.release_tx() {
            chip::own_off(&mut self.bk_releasing(m, Use::Tx), o);
        }
        if how == Key::Crossband {
            self.tuned[n as usize] = None;
        } else {
            self.tuned = [None; 2];
        }
    }

    // ----- SND-11: a beep (`beep`) -----

    fn beep(&mut self) -> Result<(), SimBroken> {
        if self.keyed.is_some() {
            return Ok(());
        }
        self.reach(Reach::BeepPlayed);
        let before = [self.chips[0].0.r, self.chips[1].0.r];
        for n in 0..2u8 {
            if self.tuned[n as usize].is_some() {
                chip::beep_mute(&mut self.bk(n, Writer::Rx));
            }
        }
        for n in 0..2u8 {
            for reg in 0..128u8 {
                if reg != bk4829::reg::AF_OUT && before[n as usize][reg as usize] != self.chips[n as usize].0.r[reg as usize] {
                    return Err(SimBroken::BeepWrote { chip: n, reg });
                }
            }
        }
        Ok(())
    }

    // ----- the tick -----

    /// The home tick's part here: the receive path, then SAME, the pager, DTMF detection (`tick`).
    fn tick(&mut self) -> Result<(), SimBroken> {
        if self.keyed.is_some() {
            return Ok(()); // `tx_tick`: the chips are the transmission's
        }
        if let Some(m) = self.excl {
            self.pager_park();
            // the mode's own tune (sat downlink, HF, the repeater's sides, the scope), through `tune_chip` too
            for n in 0..2u8 {
                // the repeater listens on its sides' slots, as home does (`xb_tick`): back home, nothing retunes
                let want = if m == Excl::Crossband && self.target[n as usize].is_some() { self.target[n as usize] } else { Some((AWAY, m as u16, false)) };
                self.tune(n, want);
            }
            return Ok(());
        }
        let target = if self.asleep { [0, 1].map(|n| self.target[n].filter(|_| self.kept(n as u8))) } else { self.target };
        if self.asleep && target == [None; 2] {
            for n in 0..2u8 {
                self.tune(n, None);
            }
            return Ok(());
        }
        // TX-49.4: who is free and wanted now, to see they are set up by the end of this tick
        let before = self.wanted();
        let owners = [self.own.owner(0), self.own.owner(1)];
        for n in 0..2u8 {
            self.tune(n, target[n as usize]);
        }
        self.same_tick();
        self.pager_tick();
        self.dtmf_tick();
        if let Some(n) = self.same_want().filter(|_| self.fsk.is_none()) {
            if self.own.owner(n) == Use::Dtmf {
                return Err(SimBroken::DtmfOnSame { chip: n });
            }
        }
        let after = self.wanted();
        for (who, want) in after {
            for n in 0..2u8 {
                let free = |o: Use| o == Use::None || o == who;
                let was = before.iter().any(|&(w, m)| w == who && m[n as usize]);
                if want[n as usize] && was && free(owners[n as usize]) && free(self.own.owner(n)) {
                    self.reach(Reach::DeafChecked);
                    if !(self.own.owner(n) == who && self.own.ready(n) && self.set_up(n, who)) {
                        return Err(SimBroken::Deaf { who, chip: n });
                    }
                }
            }
        }
        Ok(())
    }

    /// The decoders (and the bench test) that want each chip now and may run (the bench test stands SAME and the
    /// pager aside meanwhile).
    fn wanted(&self) -> [(Use, [bool; 2]); 4] {
        let bench = self.fsk.is_some();
        let fsk = self.fsk.filter(|r| !r.tx).and_then(|_| (0..2u8).find(|&n| self.tuned[n as usize].is_some_and(|(s, _, _)| s == self.active)));
        [
            (Use::Same, if bench { [false; 2] } else { mask(self.same_want()) }),
            (Use::Pager, if bench { [false; 2] } else { mask(self.pager_want()) }),
            (Use::Dtmf, chipown::dtmf_want(self.dtmf_on, self.held(), [self.home(0), self.home(1)], if bench { self.same_chip } else { self.same_want() })),
            (Use::FskBench, mask(fsk)),
        ]
    }

    /// The model shows `who`'s set-up on chip `n`.
    fn set_up(&self, n: u8, who: Use) -> bool {
        let r = &self.chips[n as usize].0;
        // the modem on in receive with this user's mode, and tone 2 as its set-up wrote it (REG_70 bit 7)
        let modem = |mode: u16| {
            r.modem() && r.read(0x58) == mode | 1 && r.read(0x59) & 1 << 12 != 0 && r.read(0x70) & 0x80 != 0 && r.by(chipown::Group::Modem) == Writer::Of(who) && r.by(chipown::Group::Tone) == Writer::Of(who) && r.fresh(chipown::Group::Tone)
        };
        match who {
            Use::Dtmf => r.dtmf() && r.read(0x70) == chipown::R70_DTMF && r.by(chipown::Group::Tone) == Writer::Of(who) && r.fresh(chipown::Group::Dtmf),
            Use::Pager => modem(chip::pager_fsk(self.pager_baud).mode),
            Use::Same => modem(chip::SAME_FSK.mode),
            Use::FskBench => modem(Self::bench_fsk().mode),
            Use::None | Use::Tx => false,
        }
    }

    /// One event, then the invariants.
    pub fn step(&mut self, ev: Ev) -> Result<(), SimBroken> {
        match ev {
            Ev::Tick => self.tick()?,
            Ev::Tune { chip, slot, wx, kind } => {
                self.freq = self.freq.wrapping_add(1) % 1000;
                let n = chip & 1;
                self.target[n as usize] = slot.map(|s| (s % SLOTS, self.freq, wx));
                self.kind[n as usize] = kind & 7;
            }
            Ev::Audio { chip, open } => {
                let n = chip & 1;
                if self.keyed.is_none() && self.tuned[n as usize].is_some() {
                    self.bk(n, Writer::Rx).af_out(if open { bk4829::AfOut::Normal } else { bk4829::AfOut::Mute });
                }
            }
            Ev::Speaker(on) => self.speaker = on,
            Ev::Bcast(on) => self.bcast = on,
            Ev::Dtmf(on) => self.dtmf_on = on,
            Ev::Same(on) => self.same_on = on,
            Ev::Pager(b) => self.pager_baud = b,
            Ev::Aprs(on) => self.aprs = on,
            Ev::KeyUp(how, n) => self.key_up(how, n & 1),
            Ev::Tone(t) => self.tone(t),
            Ev::Unkey => self.unkey(),
            Ev::Beep => self.beep()?,
            Ev::Sleep => self.asleep = self.keyed.is_none() && self.excl.is_none(), // TX-29: never while keyed
            Ev::Wake => self.asleep = false,
            Ev::Mode(m) => {
                if self.keyed.is_none() {
                    self.excl = m;
                    if m.is_some() {
                        self.fsk_stop();
                    }
                }
            }
            Ev::FskRx(on) => {
                if self.keyed.is_none() {
                    self.fsk_stop();
                    if on && self.excl.is_none() {
                        self.fsk = Some(FskRun { tx: false, spent: false, sent: false, chip: None });
                    }
                }
            }
            Ev::FskTx => {
                if self.keyed.is_none() && self.excl.is_none() {
                    self.fsk_stop();
                    self.fsk = Some(FskRun { tx: true, spent: false, sent: false, chip: None });
                }
            }
            Ev::SameBurst => {
                if let Some(n) = self.own.chip_of(Use::Same).filter(|&n| self.own.ready(n)) {
                    self.own.again(n, Use::Same);
                }
            }
            Ev::PagerOver => {
                if let Some(n) = self.own.chip_of(Use::Pager).filter(|&n| self.own.ready(n) && self.excl.is_none() && self.fsk.is_none()) {
                    let baud = self.pager_set;
                    let mut bk = self.bk(n, Writer::Of(Use::Pager));
                    bk.fsk_off();
                    chip::pager_arm(&mut bk, baud);
                }
            }
            Ev::Active(s) => {
                if self.keyed.is_none() {
                    self.active = s % SLOTS;
                }
            }
        }
        self.check()
    }

    /// TX-49.2, TX-49.3, TX-49.5 on the state now.
    pub fn check(&self) -> Result<(), SimBroken> {
        let regs = [self.chips[0].0.clone(), self.chips[1].0.clone()];
        chipown::check(&self.own, &regs, self.keyed.map(|k| k.0)).map_err(SimBroken::Check)
    }

    /// Ticks until nothing changes (a few): the decoders settled.
    pub fn settle(&mut self) -> Result<(), SimBroken> {
        for _ in 0..4 {
            self.step(Ev::Tick)?;
        }
        Ok(())
    }

    /// The model of chip `n`.
    pub fn regs(&self, n: u8) -> &Regs {
        &self.chips[n as usize & 1].0
    }

    /// The decoder set up on chip `n` now (as the model shows it), if any.
    pub fn decoder_on(&self, n: u8) -> Option<Use> {
        [Use::Dtmf, Use::Pager, Use::Same, Use::FskBench].into_iter().find(|&u| self.own.owner(n) == u && self.own.ready(n) && self.set_up(n, u))
    }
}

fn mask(n: Option<u8>) -> [bool; 2] {
    [n == Some(0), n == Some(1)]
}

/// An event from a byte or two (the fuzz target's and the property tests' alphabet): every event reachable, the
/// common ones (ticks, tunes) more often.
pub fn event(b: u8, arg: u8) -> Ev {
    let chip = arg & 1;
    match b % 32 {
        0..=7 => Ev::Tick,
        8..=10 => Ev::Tune { chip, slot: if arg & 6 == 6 { None } else { Some((arg >> 1) % SLOTS) }, wx: arg & 8 != 0, kind: arg >> 4 },
        11 => Ev::Dtmf(arg & 1 != 0),
        12 => Ev::Same(arg & 1 != 0),
        13 => Ev::Pager([0, 1200, 2400, 0][(arg & 3) as usize]),
        14 => Ev::Aprs(arg & 2 != 0),
        15 | 16 => Ev::KeyUp([Key::Ptt, Key::Beacon, Key::Crossband, Key::Satellite][(arg >> 1 & 3) as usize], chip),
        17 | 18 => Ev::Tone([Tone::Burst, Tone::Dtmf, Tone::Mic, Tone::EndTone, Tone::SynthFsk, Tone::FskFrame][(arg as usize >> 1) % 6]),
        19 | 20 => Ev::Unkey,
        21 => Ev::Beep,
        22 => Ev::Sleep,
        23 => Ev::Wake,
        24 => Ev::Mode([None, Some(Excl::Hf), Some(Excl::Satellite), Some(Excl::Crossband), Some(Excl::Scope), None, None, None][(arg & 7) as usize]),
        25 => Ev::FskRx(arg & 1 != 0),
        26 => Ev::FskTx,
        27 => Ev::SameBurst,
        28 => Ev::PagerOver,
        29 => Ev::Active(arg),
        30 => Ev::Audio { chip, open: arg & 2 != 0 },
        _ => [Ev::Speaker(false), Ev::Speaker(true), Ev::Bcast(false), Ev::Bcast(true)][(arg & 3) as usize],
    }
}

/// The fuzz target's body (`fuzz/fuzz_targets/chip_owner.rs`, and the host tests): two bytes an event, every
/// invariant after each. Panics on a broken one, naming the step.
pub fn run_bytes(data: &[u8]) {
    let mut s = Sim::new();
    for (i, p) in data.chunks(2).enumerate() {
        let ev = event(p[0], p.get(1).copied().unwrap_or(0));
        if let Err(e) = s.step(ev) {
            panic!("step {i}: {ev:?} broke {e:?}");
        }
    }
}
