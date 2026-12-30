//! SAFE-8 (decision 364): the independent watchdog (WDT, RM 16), from LICK (30-60 kHz). Started once the tasks
//! are about to run and fed by the thread executor's loop; a reset of any kind stops it again (RM 4.2.1: every
//! system reset sets the WDT's registers back), so the stock bootloader and the updater never meet it. Only the
//! option bytes' hardware watchdog would survive one, and Ferrite never writes them.
//!
//! The RM-08's ([`timer`], `board::WATCHDOG` = `Dog::Timer`): a reset switches that radio off, and its way into the
//! stock bootloader is a jump with no reset (`board/rm08_boot.rs`), where a WDT left running would cut the update
//! short. So there the watchdog is a plain timer that can be stopped, at the top interrupt priority, above every task:
//! it runs out after the same time and ends where a fault does, off the air and stopped with the red LED.
use super::{rd, wr};

/// Which watchdog a board runs (`board::WATCHDOG`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dog {
    /// The independent watchdog: a hang ends in a reset.
    Wdt,
    /// TMR2 ([`timer`]): a hang ends in the fault path.
    Timer,
}
const TIMER: bool = matches!(crate::board::WATCHDOG, Dog::Timer);

const WDT_CMD: u32 = 0x4000_3000;
const WDT_DIV: u32 = 0x4000_3004;
const WDT_RLD: u32 = 0x4000_3008;
const WDT_STS: u32 = 0x4000_300C;
const CMD_RELOAD: u32 = 0xAAAA;
const CMD_UNLOCK: u32 = 0x5555;
const CMD_ENABLE: u32 = 0xCCCC;
/// LICK / 64 and the full 12-bit count: 6.5 s at LICK's nominal 40 kHz, 4.4-8.7 s across its range. The thread
/// executor turns at least every 10 ms (the Link task's loop), so only a hang or a fault ever lets it run out.
const DIV_64: u32 = 4;
const RLD_MAX: u32 = 0xFFF;

/// On, from the full count.
pub fn start() {
    if TIMER {
        return timer::start();
    }
    wr(WDT_CMD, CMD_UNLOCK);
    wr(WDT_DIV, DIV_64);
    wr(WDT_RLD, RLD_MAX);
    while rd(WDT_STS) & 3 != 0 {} // DIVF, RLDF: the values crossed into the LICK domain
    wr(WDT_CMD, CMD_RELOAD);
    wr(WDT_CMD, CMD_ENABLE);
}

/// Back to the full count.
#[inline(always)]
pub fn feed() {
    if TIMER {
        return timer::feed();
    }
    wr(WDT_CMD, CMD_RELOAD);
}

/// The watchdog on TMR2, free where there is no keypad light ([`super::backlight`]). Fed, its count goes back to 0;
/// not fed for [`timer::RUNS_OUT_MS`], it overflows and its interrupt runs `board::fault_at`. A hang in a task or an
/// interrupt is caught; one with interrupts masked isn't (the WDT's reset would be).
pub mod timer {
    use super::super::regs::*;
    use super::super::{irq, modify_shared, wr};
    /// TMR2's line.
    pub const IRQ: u16 = 28;
    /// Above every other interrupt (`main.rs`, `hal::uart`: 3 and up).
    const PRIO: u8 = 0;
    pub const RUNS_OUT_MS: u32 = 6_500;
    /// 2 kHz from the timers' 120 MHz (at Low Power Mode's 24 MHz it would only run out later; the RM-08 has none).
    const COUNT_HZ: u32 = 2_000;
    const DIV: u32 = 120_000_000 / COUNT_HZ - 1;
    const PR: u32 = RUNS_OUT_MS * COUNT_HZ / 1_000 - 1;
    const _: () = assert!(DIV <= 0xFFFF && PR <= 0xFFFF && !crate::board::HAS_KEYPAD_LIGHT || !super::TIMER);

    pub fn start() {
        modify_shared(CRM_APB1EN, 0, CRM_APB1_TMR2);
        // From its reset state, whatever ran before this image left in it (the stock bootloader doesn't use it).
        modify_shared(CRM_APB1RST, 0, CRM_APB1_TMR2);
        modify_shared(CRM_APB1RST, CRM_APB1_TMR2, 0);
        wr(TMR2 + TMR_DIV, DIV);
        wr(TMR2 + TMR_PR, PR);
        wr(TMR2 + TMR_SWEVT, 1); // load DIV and PR now
        wr(TMR2 + TMR_ISTS, 0); // the load set the overflow flag
        // An interrupt it asked for before the reset stays pending in the NVIC, and would be a hang at once.
        irq::clear(IRQ);
        wr(TMR2 + TMR_IDEN, 1); // overflow
        irq::enable(IRQ, PRIO);
        wr(TMR2 + TMR_CTRL1, 1);
    }

    #[inline(always)]
    pub fn feed() {
        wr(TMR2 + TMR_CVAL, 0);
    }
}
