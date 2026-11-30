//! The screen's backlight (PC6) and the keypad light (PB3), each dimmed by PWM (manual DISP-16, DISP-22, DISP-23):
//! both at about 31.7 kHz with the period dithered (DISP-23.1, DISP-23.2, decisions 472 and 505), the keypad's timer reset by
//! the screen's every period so it runs at the same dithered period, its pulse at the end of each period where the
//! screen's is at the start. The UI task gives both the same level, 0 7 4 2's, so one brightness level dims both.
//!
//! PC6's timer functions are TMR8 channel 1 and, on TMR3's full remap, TMR3 channel 1. Ferrite's TMR3 is the Embassy
//! time driver (its channel 1 is the alarm), so the screen's PWM comes from TMR8 channel 1 instead, PC6's own
//! (unremapped) timer function on the AT32F403A (datasheet pin table: PC6 = TMR8_CH1; TMR3_CH1 only with the remap).
//! PB3's only timer function is TMR2 channel 2 on TMR2's partial remap (RM_AT32F403A_407 V2.07, 7.4.2 IOMUX_REMAP
//! bits 9-8 TMR2_MUX = 01: CH1/EXT PA15, CH2 PB3, CH3 PA2, CH4 PA3). Of those only CH2's output is enabled; PA15
//! (`board::REPEAT_AUDIO`) stays a GPIO output and PA2 (audio capture) analog, so the remap moves nothing else.
//! PB3 is JTDO after reset: `board::init` has turned JTAG off (SWJTAG_MUX = 010) before this runs, and the remap
//! write sets that field to 010 again rather than trusting its read-back. The audio capture's ADC trigger, TMR2 CH2
//! in stock, moved to TMR4 CH4 for this (`super::audio`).
//!
//! The keypad's period (decision 505): at 2 kHz of its own, its ripple put a 2 kHz line into the transmitted audio
//! (about 70 Hz deviation at brightness 10 on black, Nov 29, 2026). TMR8 sends its overflow as TRGOUT (CTRL2 PTOS =
//! 010, RM 14.4.4.2); TMR2's slave controller takes it on IS1 (Table 14-3: TMR2's IS1 is TMR8, with IOMUX_REMAP
//! bit 29 TMR2ITR1_MUX and IOMUX_REMAP4 bits 7-6 TMR2ITR1_GMUX at their reset 0, both left alone) in reset mode
//! (STCTRL STIS = 001, SMSEL = 100, RM 14.2.4.3): every TMR8 overflow sets TMR2's count to 0 and, OVFS being 0,
//! loads its buffered compare. TMR2's own period is 0xFFFF (its reset value), never reached. Channel 2 is PWM mode B
//! (high from C2DT to the period's end), C2DT the nominal period less the keypad's duty, so its pulse ends where
//! the screen's period does and the screen's (mode A, from 0) begins: the two overlap only when the duties add to
//! more than the period (`screenpwm::keys_compare`), and for the few timer clocks TMR2's reset trails TMR8's
//! overflow. The keypad's pulse ends with each dithered period, so its width moves with it (+/-1 % of the period,
//! the mean the level's). Nothing else listens to TMR8's TRGOUT (the DAC takes TMR6's, ADC1 TMR4 CH4 or software).
//!
//! The dither (DISP-23.1): DMA2 channel 1 writes TMR8's period register from [`PERIODS`] at every TMR8
//! overflow, circular, no CPU. TMR8_UP is DMA2 channel 1's request in the fixed mapping Ferrite uses
//! (RM_AT32F403A_407 V2.07, 9.3.7 Table 9-4; DMA_FLEX_EN stays 0 for both controllers, 9.3.8), asked for by TMR8
//! IDEN's OVFDEN (14.4.4.4). PR is buffered (PRBEN), so each write is the next period's. One plain transfer, not the
//! timer's DMA burst: a burst cut short by a stop could leave the timer and the table out of step. The compare
//! (C1DT) stays fixed, so each period's duty moves with its length (+/-1 %, unseen; the mean is the level's).
//! DMA2 channel 1's interrupt line is the Radio executor's (`main::IRQ_RADIO`): its interrupts stay off, so the
//! hardware never raises it. With both lights dark or full on (or dither 0) the PWM is plain: no dither, DMA2
//! channel 1 off and, with the playback off too, DMA2 unclocked (`super::audio::dma2_use`); a lit keypad keeps the
//! dither running with the screen dark or full on. Everything that knows this is in this file, to check on the
//! radio with `mem32`:
//!
//! - TMR8 at 0x4001_3400: CTRL1 +0x00 = 0x81 (counting, period buffered), CTRL2 +0x04 = 0x20 (TRGOUT on overflow),
//!   IDEN +0x0C = 0x100 while dithering, CM1 +0x18 = 0x68 (PWM mode A, C1DT buffered), CCTRL +0x20 = 0x01
//!   (channel 1 out, active high), DIV +0x28 = 0, PR +0x2C = 3786 (31.7 kHz from the 120 MHz timer clock) or,
//!   dithering, 3748 to 3824; 756 (748 to 764) at Low Power Mode's 24 MHz (PWR-24.9), C1DT +0x34 = the duty in
//!   counts (0 dark; 0xFFFF full on, past every period: high all the time, no edges; 170 at brightness 1, 1344 at
//!   7), BRK +0x44 bit 15 (outputs on: an advanced timer's).
//! - DMA2 at 0x4002_0400, channel 1 at +0x08: CTRL = 0xA31 while dithering (on, memory to peripheral, circular,
//!   memory increments, 32-bit both sides, low priority), DTCNT +0x0C counting down from 32, PADDR +0x10 =
//!   0x4001_342C (TMR8 PR), MADDR +0x14 = [`PERIODS`]. CRM AHBEN 0x4002_1014 bit 1 (DMA2's clock).
//! - TMR2 at 0x4000_0000: CTRL1 = 0x81, STCTRL +0x08 = 0x14 (reset mode on IS1, TMR8), CM1 +0x18 = 0x7800
//!   (channel 2 PWM mode B, C2DT buffered), CCTRL +0x20 = 0x10 (channel 2 only), DIV = 0, PR = 0xFFFF, C2DT +0x38 =
//!   the nominal period less the keypad's duty (0xFFFF off, 0 full on; at 120 MHz 3704 at brightness 1, 3117 at 7,
//!   1894 at 10, the keypad at half the screen's level: DISP-22.1; at 24 MHz 624 at 7), CVAL +0x24 always below the
//!   longest dithered period (TMR8 resets it).
//! - IOMUX_REMAP 0x4001_0004: bits 9-8 = 01, bits 26-24 = 010, bit 29 = 0. IOMUX_REMAP4 0x4001_0024: bits 7-6 = 00.
//! - PC6 and PB3 as peripheral outputs: GPIOC CFGLR (0x4001_1000) bits 24-27 = 0xB, GPIOB CFGLR (0x4001_0C00)
//!   bits 12-15 = 0xB.
use super::audio::{ch, dma2_use, CH_CTRL, CH_DTCNT, CH_MADDR, CH_PADDR, DMA2, DMA2_BACKLIGHT, DMA_DTD_M2P, DMA_EN};
use super::audio::{DMA_LM, DMA_MINCM, DMA_MWIDTH_32, DMA_PWIDTH_32};
use super::gpio::{pin, Mode, GPIOB, GPIOC};
use super::regs::*;
use super::{clock, modify, rd, wr};
use core::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering::Relaxed};
use ferrite_core::clocktree::Tree;
use ferrite_core::screenpwm::{self as pwm, DITHER, STEPS};

/// The duties last set, thousandths, for a re-time at a speed switch.
static SCREEN: AtomicU16 = AtomicU16::new(0);
static KEYS: AtomicU16 = AtomicU16::new(0);
/// Both lights' nominal frequency and dither depth (tenths of a percent): DISP-23.1's, or a bench build's
/// `lcd hz` / `lcd dither` (TERM-40).
static HZ: AtomicU32 = AtomicU32::new(pwm::SCREEN_HZ);
static DEPTH: AtomicU16 = AtomicU16::new(pwm::DITHER_TENTHS);
/// The dither runs (DMA2 channel 1 on).
static DITHERING: AtomicBool = AtomicBool::new(false);
/// The screen's periods less one (PR values), one per TMR8 overflow, read by DMA2 channel 1 in turn (DISP-23.1).
static PERIODS: [AtomicU32; STEPS] = [const { AtomicU32::new(0) }; STEPS];

const CTRL1_CNTEN: u32 = 1 << 0;
const CTRL1_PRBEN: u32 = 1 << 7;
/// IDEN: the overflow's DMA request (OVFDEN, RM 14.4.4.4).
const IDEN_OVFDEN: u32 = 1 << 8;
/// CM1: channel 1 output, PWM mode A (C1OCTRL = 110), its data register buffered (C1OBEN).
const CM1_C1_PWM_A: u32 = 6 << 4 | 1 << 3;
/// CM1: channel 2 PWM mode B (C2OCTRL bits 12-14 = 111: high while the count is at or past C2DT), its data
/// register buffered (C2OBEN bit 11); channel 1 left frozen and off.
const CM1_C2_PWM_B: u32 = 7 << 12 | 1 << 11;
/// TMR2's STCTRL (decision 505): STIS = 001, IS1, TMR8's TRGOUT (Table 14-3); SMSEL = 100, reset mode.
const STCTRL_RESET_BY_TMR8: u32 = 1 << 4 | 4;
const CCTRL_C1EN: u32 = 1 << 0;
const CCTRL_C2EN: u32 = 1 << 4;
/// DMA2 channel 1 (TMR8_UP, RM 9.3.7 Table 9-4).
const DMA_CH: u32 = 1;

/// TMR2 then TMR8 on, both dark, TMR2 reset by TMR8's every overflow, then PC6 and PB3 handed to them. Called
/// once by the UI task before the panel lights, after `board::init` (JTAG off, both pins low outputs).
pub fn init() {
    let t = clock::tree();
    modify(CRM_APB1EN, 0, CRM_APB1_TMR2);
    modify(IOMUX_REMAP, IOMUX_TMR2_MUX_MASK | IOMUX_SWJTAG_MASK, IOMUX_TMR2_MUX_PB3 | IOMUX_SWJTAG_SWD_ONLY);
    wr(TMR2 + TMR_CTRL1, 0);
    wr(TMR2 + TMR_DIV, 0);
    wr(TMR2 + TMR_PR, pwm::NEVER);
    wr(TMR2 + TMR_C2DT, pwm::NEVER);
    wr(TMR2 + TMR_CM1, CM1_C2_PWM_B);
    wr(TMR2 + TMR_CCTRL, CCTRL_C2EN);
    wr(TMR2 + TMR_STCTRL, STCTRL_RESET_BY_TMR8);
    wr(TMR2 + TMR_SWEVT, 1);
    wr(TMR2 + TMR_CTRL1, CTRL1_PRBEN | CTRL1_CNTEN);

    modify(CRM_APB2EN, 0, CRM_APB2_TMR8);
    wr(TMR8 + TMR_CTRL1, 0);
    wr(TMR8 + TMR_CTRL2, TMR_CTRL2_PTOS_OVF);
    wr(TMR8 + TMR_DIV, 0);
    wr(TMR8 + TMR_PR, nominal(t) - 1);
    wr(TMR8 + TMR_C1DT, 0);
    wr(TMR8 + TMR_CM1, CM1_C1_PWM_A);
    wr(TMR8 + TMR_CCTRL, CCTRL_C1EN);
    wr(TMR8 + TMR_SWEVT, 1); // load PR and C1DT now
    wr(TMR8 + TMR_BRK, TMR_BRK_OEN);
    wr(TMR8 + TMR_CTRL1, CTRL1_PRBEN | CTRL1_CNTEN);
    pin(GPIOC, 6).config(Mode::AfPp);
    pin(GPIOB, 3).config(Mode::AfPp);
}

/// Both lights' nominal period in counts at a speed (DISP-23.1): 3787 at 120 MHz, 757 at 24.
fn nominal(t: Tree) -> u32 {
    pwm::counts(t.tmr_hz(), HZ.load(Relaxed))
}

/// The screen's duty in thousandths.
pub fn set(permille: u16) {
    SCREEN.store(permille, Relaxed);
    lights();
}

/// The keypad light's duty in thousandths (0 off).
pub fn keypad(permille: u16) {
    KEYS.store(permille, Relaxed);
    lights();
}

/// Both lights from [`SCREEN`] and [`KEYS`], once `init` has run (TMR8 clocked).
fn lights() {
    if rd(CRM_APB2EN) & CRM_APB2_TMR8 != 0 {
        critical_section::with(|_| apply(clock::tree()));
    }
}

/// Bench builds (TERM-40): both lights' nominal frequency (clamped to the bench's range) and dither depth in
/// tenths of a percent, on the fly; [`pwm::SCREEN_HZ`] and [`pwm::DITHER_TENTHS`] give DISP-23.1's back.
#[cfg(feature = "bench")]
pub fn tune(hz: u32, tenths: u16) {
    HZ.store(hz.clamp(pwm::HZ_MIN, pwm::HZ_MAX), Relaxed);
    DEPTH.store(tenths.min(pwm::DITHER_MAX), Relaxed);
    if rd(CRM_APB2EN) & CRM_APB2_TMR8 != 0 {
        critical_section::with(|_| {
            stop(); // a new table and period from the start
            apply(clock::tree());
        });
    }
}

/// Both lights' PWM for the levels in [`SCREEN`] and [`KEYS`] at speed `t` (interrupts off: a speed switch can't
/// come between). Plain (DISP-23.1: each light dark or full on, or no dither): the dither stopped, the nominal
/// period. Otherwise the dither's periods. The compares (`screenpwm::screen_compare`, `keys_compare`): dark and
/// full on past every period (no edges), else the screen's pulse at each period's start and the keypad's at its
/// end (decision 505).
fn apply(t: Tree) {
    let (screen, keys) = (SCREEN.load(Relaxed), KEYS.load(Relaxed));
    let depth = DEPTH.load(Relaxed);
    let n = nominal(t);
    match pwm::act(DITHERING.load(Relaxed), screen, keys, depth) {
        pwm::Act::Plain => {
            stop();
            wr(TMR8 + TMR_PR, n - 1);
        }
        pwm::Act::Start => {
            wr(TMR8 + TMR_PR, n - 1); // until the first overflow's transfer
            for (p, &v) in PERIODS.iter().zip(DITHER.iter()) {
                p.store(pwm::step(n, depth, v) - 1, Relaxed);
            }
            start();
        }
        pwm::Act::Keep => {}
    }
    wr(TMR8 + TMR_C1DT, pwm::screen_compare(n, screen));
    wr(TMR2 + TMR_C2DT, pwm::keys_compare(n, keys));
}

/// The dither on: DMA2 channel 1 from the top of [`PERIODS`], then TMR8's overflow asking for it.
fn start() {
    dma2_use(DMA2_BACKLIGHT, true);
    let c = ch(DMA2, DMA_CH);
    wr(c + CH_CTRL, 0);
    wr(c + CH_PADDR, TMR8 + TMR_PR);
    wr(c + CH_MADDR, PERIODS.as_ptr() as u32);
    wr(c + CH_DTCNT, STEPS as u32);
    // Low priority (CHPL 00): the playback's channel 3 goes first.
    wr(c + CH_CTRL, DMA_DTD_M2P | DMA_MINCM | DMA_LM | DMA_PWIDTH_32 | DMA_MWIDTH_32);
    modify(c + CH_CTRL, 0, DMA_EN);
    modify(TMR8 + TMR_IDEN, 0, IDEN_OVFDEN);
    DITHERING.store(true, Relaxed);
}

/// The dither off (nothing if it wasn't on): no more requests, channel 1 off, DMA2's clock given back.
fn stop() {
    if !DITHERING.swap(false, Relaxed) {
        return;
    }
    modify(TMR8 + TMR_IDEN, IDEN_OVFDEN, 0);
    modify(ch(DMA2, DMA_CH) + CH_CTRL, DMA_EN, 0);
    dma2_use(DMA2_BACKLIGHT, false);
}

/// PWR-24.9: both PWMs from the new tree, at the same duties (interrupts are off). Before `init` (TMR8 unclocked)
/// nothing to do. The dither restarts with the new tree's periods; period and compares are loaded together by
/// software events, TMR8's then TMR2's (the counters restart together: one short period, unseen; TMR8's next
/// overflow resets TMR2 as usual).
pub(super) fn retime(t: Tree) {
    if rd(CRM_APB2EN) & CRM_APB2_TMR8 == 0 {
        return;
    }
    stop();
    apply(t);
    wr(TMR8 + TMR_SWEVT, 1);
    wr(TMR2 + TMR_SWEVT, 1);
}

/// Bench builds (TERM-40): the dither runs now as this file believes it (not while both lights are dark or full
/// on, DISP-23.1), and as the hardware says: DMA2 clocked, its channel 1 on and TMR8's OVFDEN set. The `lcd`
/// readback shows both, so a light gone dark by its timeout (plain) isn't taken for a dither that failed.
#[cfg(feature = "bench")]
pub fn dithering() -> (bool, bool) {
    let hw = rd(super::audio::CRM_AHBEN) & super::audio::CRM_AHB_DMA2 != 0
        && rd(ch(DMA2, DMA_CH) + CH_CTRL) & DMA_EN != 0
        && rd(TMR8 + TMR_IDEN) & IDEN_OVFDEN != 0;
    (DITHERING.load(Relaxed), hw)
}

/// Bench builds (TERM-40): the screen light's duty now, thousandths (0 while dark).
#[cfg(feature = "bench")]
pub fn level() -> u16 {
    SCREEN.load(Relaxed)
}
