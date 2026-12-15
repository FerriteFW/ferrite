//! HANG-WHERE (local build, the owner, Nov 25, 2026): where a hang is. SAFE-8's watchdog restarts a radio whose
//! thread executor stopped turning, but a watchdog reset keeps no address ("restart after=hang"). SysTick (free:
//! the time driver is TMR3) at the top priority looks every 0.28-1.4 s (AHB/8 at 120 or 24 MHz) whether the
//! thread loop fed since; stuck [`LIMIT_MS`], before the watchdog's 4.4 s at the earliest, it notes the stacked PC
//! of whatever it interrupted (the code spinning, thread mode or a lower interrupt) in the restart record, the low
//! bit set; the loop turning again takes the note back. It never restarts anything itself: the watchdog still does,
//! and the next start reports the noted PC with it. A hang with interrupts off ends in the watchdog without a note.
use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

const SYST_CSR: u32 = 0xE000_E010;
const SYST_RVR: u32 = 0xE000_E014;
const SYST_CVR: u32 = 0xE000_E018;
/// SHPR3: SysTick's priority in bits 31:24.
const SCB_SHPR3: u32 = 0xE000_ED20;
/// ENABLE and TICKINT; CLKSOURCE 0 (AHB/8).
const CSR_ON: u32 = 0b011;
/// 4.2 M counts: 0.28 s at 120 MHz (15 MHz), 1.4 s at 24 MHz (3 MHz).
const RELOAD: u32 = 0x3F_FFFF;
/// Stuck this long: caught (the watchdog's own is 4.4-8.7 s).
pub const LIMIT_MS: u32 = 4_000;

static FEEDS: AtomicU32 = AtomicU32::new(0);
static SEEN: AtomicU32 = AtomicU32::new(0);
static SINCE_MS: AtomicU32 = AtomicU32::new(0);
static NOTED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

fn now_ms() -> u32 {
    embassy_time::Instant::now().as_millis() as u32
}

/// On, with the watchdog (the thread loop about to turn).
pub fn start() {
    SEEN.store(FEEDS.load(Relaxed), Relaxed);
    SINCE_MS.store(now_ms(), Relaxed);
    // SAFETY: the core's own SysTick and SHPR3 registers, written once at start-up from thread mode; SysTick isn't
    // used by anything else (the bootloader's was stopped at reset).
    unsafe {
        write_volatile(SYST_CSR as *mut u32, 0);
        write_volatile(SYST_RVR as *mut u32, RELOAD);
        write_volatile(SYST_CVR as *mut u32, 0);
        let p = read_volatile(SCB_SHPR3 as *const u32);
        write_volatile(SCB_SHPR3 as *mut u32, p & 0x00FF_FFFF); // priority 0: above every executor
        write_volatile(SYST_CSR as *mut u32, CSR_ON);
    }
}

/// The thread loop turned (next to the watchdog's feed).
#[inline(always)]
pub fn fed() {
    FEEDS.fetch_add(1, Relaxed);
}

/// SysTick's body: `frame` is the interrupted context's exception frame (r0-r3, r12, lr, pc, xpsr).
extern "C" fn check(frame: *const u32) {
    let f = FEEDS.load(Relaxed);
    let now = now_ms();
    if f != SEEN.load(Relaxed) {
        SEEN.store(f, Relaxed);
        SINCE_MS.store(now, Relaxed);
        if NOTED.swap(false, Relaxed) {
            crate::restart::hang_note(None); // it turned again: a slow moment, not a hang
        }
        return;
    }
    if now.wrapping_sub(SINCE_MS.load(Relaxed)) >= LIMIT_MS {
        // SAFETY: the frame the core stacked on entry to this exception, 8 words at least.
        let pc = unsafe { read_volatile(frame.add(6)) };
        crate::restart::hang_note(Some(pc)); // the latest stuck PC; the watchdog still decides the restart
        NOTED.store(true, Relaxed);
    }
}

// SysTick: the stack the interrupted context used (EXC_RETURN bit 2), then `check` with its frame.
core::arch::global_asm!(
    ".section .text.SysTick,\"ax\",%progbits",
    ".global SysTick",
    ".type SysTick,%function",
    ".thumb_func",
    "SysTick:",
    "tst lr, #4",
    "ite eq",
    "mrseq r0, msp",
    "mrsne r0, psp",
    "b {check}",
    check = sym check,
);
