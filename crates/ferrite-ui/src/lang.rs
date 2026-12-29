//! The UI in another language, by swapping text as it is drawn. The screens stay in English; a language pack on
//! the SPI flash ([`ferrite_core::layout::LANGUAGES`]) maps each English text's hash to its translation, and holds the
//! accented letters' pixels. No pack: every function here says "not translated" after one flag, and nothing changes.
//!
//! **What is a UI text, and what is the user's:** a text's address says. The firmware's own words are literals in the
//! MCU's flash; a channel's name, a message or a callsign is always in RAM. So only a text in flash is looked up, and
//! a channel named "Scan" is never translated ([`ours`]). It also makes a second lookup impossible: a translation is
//! in RAM. Two exceptions, both asked for: a text the app copied to RAM before drawing (a toast's head, the bar's title:
//! [`said`]), and a text built around numbers ("12 channels"), looked up with its numbers as `{}`, only against entries
//! the pack marks as having numbers.
//!
//! **Cost:** a region's drawing runs once, recorded (DISP-29), so a text is looked up once per redraw, not once per
//! band; the recording holds the translation. A lookup is one 32-byte read (a hash bucket), drawing one more for the
//! text; measuring needs only the bucket (it holds the length in characters, and the UI's fonts are monospaced).
//! [`PLACES`] recent buckets' answers are kept, so measure-then-draw reads once.
//!
//! **English is the fallback, always:** for a text the pack lacks or has too long for its place on the radio, for a
//! pack that is damaged, cut or made for the other text size, and while the chip is busy (that screen is drawn again
//! once it isn't: [`again`]).
//!
//! The pack (after a part's 32-byte header, `FLNG`; whichever build it names: texts it doesn't know stay English),
//! made by `tools/langpack.py`:
//!
//! ```text
//! u8 format (3) | u8 the UI's text size (0: 12 px, 1: 16 px) | u16 buckets - 1 | u32 x 4 each text font's glyphs: at | record size << 24
//! | u16 x 40 the glyphs' characters as runs (first, count), 0 after the last
//! | buckets: 4 x { u32 hash (bit 0: has another meaning somewhere), u16 text at / 4, u8 characters, u8 bytes }
//! | texts | glyphs: { 6 bytes as a Glyph4 (its offset unused), pixels }
//! ```

use crate::font4::{Font4, Glyph4};
use crate::fonts::{BODY, BODY_B, LARGE, MENU, TITLE};
use crate::gfx::{Gfx, RleAt};
use crate::panel::Panel;
use ferrite_core::part::Kind;

/// The pack's place and magic.
pub const PART: Kind = Kind { magic: *b"FLNG", file: "lang.bin", slot: ferrite_core::layout::LANGUAGES };
/// The format, and the text size this build draws: a pack of the other size has letters that don't fit.
const FORMAT: [u8; 2] = [3, LARGE as u8];
/// The pack's head, kept in RAM: the fonts' glyphs and the characters' runs.
const HEAD: usize = 4 + 16 + 80;
const RUNS: usize = 20;
const BUCKET: usize = 32;
/// Recent lookups kept (8 bytes each), misses too. 32 would save 5 to 8 of the 20 to 40 reads of a step down a menu
/// (sim/tests/lang.rs `redraw_cost`) for 128 B more RAM.
const PLACES: usize = 16;
/// The longest translation of a text drawn from a literal, in bytes (`tools/langpack.py` refuses a longer one).
pub const MOST: usize = 95;
/// A glyph record's most bytes, and how many different accented letters a line may have.
const GLYPH: usize = if LARGE { 126 } else { 78 };
const LETTERS: usize = 8;

/// Where a translation is.
#[derive(Clone, Copy)]
struct Place {
    hash: u32,
    /// Its bytes in the body, in 4s.
    at: u16,
    chars: u8,
    /// 0: not in the pack.
    len: u8,
}

struct State {
    /// The buckets' count less one (0: no pack).
    mask: u16,
    fonts: [u32; 4],
    runs: [u16; 2 * RUNS],
    places: [Place; PLACES],
    next: u8,
    /// The screen being drawn, or the hint bar, as a hash: which meaning of an English text that has two.
    scene: u32,
    /// Texts whose translation had no room where they are being drawn ([`fits_or_english`]), by address and length:
    /// the last two, forgotten with the next redraw.
    plain: [(usize, usize); 2],
}

const OFF: State = State { mask: 0, fonts: [0; 4], runs: [0; 2 * RUNS], places: [Place { hash: 0, at: 0, chars: 0, len: 0 }; PLACES], next: 0, scene: 0, plain: [(0, 0); 2] };

#[cfg(not(feature = "std"))]
mod held {
    use super::State;
    use core::cell::UnsafeCell;
    use core::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
    struct Cell(UnsafeCell<State>);
    // SAFETY: only `with` reaches it, and it refuses a second borrow.
    unsafe impl Sync for Cell {}
    static STATE: Cell = Cell(UnsafeCell::new(super::OFF));
    static ON: AtomicBool = AtomicBool::new(false);
    static BUSY: AtomicBool = AtomicBool::new(false);

    #[inline(always)]
    pub fn on() -> bool {
        ON.load(Relaxed)
    }
    pub fn set_on(v: bool) {
        ON.store(v, Relaxed);
    }
    /// The state, for one call at a time: drawing is the UI task's alone (thread mode), and a borrow while one is
    /// held (which nothing makes) gets None, so an untranslated text.
    #[inline(always)]
    pub fn with<R>(f: impl FnOnce(&mut State) -> Option<R>) -> Option<R> {
        if BUSY.load(Relaxed) {
            return None;
        }
        BUSY.store(true, Relaxed);
        // SAFETY: BUSY was clear, so no other reference lives (one task on one core; no interrupt draws).
        let r = f(unsafe { &mut *STATE.0.get() });
        BUSY.store(false, Relaxed);
        r
    }
    pub fn read(addr: u32, buf: &mut [u8]) -> bool {
        ferrite_core::part::raw(addr, buf)
    }
    static NOTED: AtomicU8 = AtomicU8::new(0);
    pub fn has_missed() -> bool {
        NOTED.load(Relaxed) & super::MISSED != 0
    }
    static TRIES: AtomicU8 = AtomicU8::new(0);
    pub fn note(bit: u8) {
        NOTED.store(NOTED.load(Relaxed) | bit, Relaxed);
    }
    pub fn noted() -> u8 {
        let was = NOTED.load(Relaxed);
        NOTED.store(0, Relaxed);
        was
    }
    pub fn tries(v: u8) -> u8 {
        let was = TRIES.load(Relaxed);
        TRIES.store(v, Relaxed);
        was
    }
}

/// On the host each thread (a test) has its own language, its pack in memory, and counts its reads.
#[cfg(feature = "std")]
mod held {
    use super::State;
    use core::cell::{Cell, RefCell};
    std::thread_local! {
        static STATE: RefCell<State> = const { RefCell::new(super::OFF) };
        static ON: Cell<bool> = const { Cell::new(false) };
        static CHIP: Cell<&'static [u8]> = const { Cell::new(&[]) };
        static CHIP_BUSY: Cell<bool> = const { Cell::new(false) };
        static NOTED: Cell<u8> = const { Cell::new(0) };
        static TRIES: Cell<u8> = const { Cell::new(0) };
        pub static COUNT: Cell<super::Count> = const { Cell::new(super::Count { lookups: 0, kept: 0, reads: 0, bytes: 0, texts: 0, glyphs: 0 }) };
    }
    pub fn on() -> bool {
        ON.with(|o| o.get())
    }
    pub fn set_on(v: bool) {
        ON.with(|o| o.set(v));
    }
    pub fn with<R>(f: impl FnOnce(&mut State) -> Option<R>) -> Option<R> {
        STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut s| f(&mut s)))
    }
    pub fn insert(pack: &'static [u8]) {
        CHIP.with(|c| c.set(pack));
    }
    pub fn has_missed() -> bool {
        NOTED.with(|m| m.get()) & super::MISSED != 0
    }
    pub fn note(bit: u8) {
        NOTED.with(|m| m.set(m.get() | bit));
    }
    pub fn noted() -> u8 {
        NOTED.with(|m| m.replace(0))
    }
    pub fn tries(v: u8) -> u8 {
        TRIES.with(|t| t.replace(v))
    }
    pub fn busy(v: bool) {
        CHIP_BUSY.with(|b| b.set(v));
    }
    pub fn read(addr: u32, buf: &mut [u8]) -> bool {
        if CHIP_BUSY.with(|b| b.get()) {
            return false;
        }
        count(|c| (c.reads, c.bytes) = (c.reads + 1, c.bytes + buf.len() as u32));
        let at = (addr - super::PART.slot.start) as usize;
        CHIP.with(|c| c.get().get(at..at + buf.len()).map(|s| buf.copy_from_slice(s)).is_some())
    }
    pub fn count(f: impl FnOnce(&mut super::Count)) {
        COUNT.with(|c| {
            let mut v = c.get();
            f(&mut v);
            c.set(v);
        });
    }
}

/// Host only: what the lookups cost since the last [`counted`].
#[cfg(feature = "std")]
#[derive(Clone, Copy, Default, Debug)]
pub struct Count {
    /// Texts looked up, and how many the kept places answered.
    pub lookups: u32,
    pub kept: u32,
    /// Reads of the SPI flash and their bytes, and what they were for (the rest are buckets).
    pub reads: u32,
    pub bytes: u32,
    pub texts: u32,
    pub glyphs: u32,
}

#[cfg(feature = "std")]
pub fn counted() -> Count {
    held::COUNT.with(|c| c.take())
}

/// Host only: this thread's radio with `pack` (a `lang.bin`) on its SPI flash, or none (English).
#[cfg(feature = "std")]
pub fn insert(pack: Option<&'static [u8]>) -> bool {
    held::insert(pack.unwrap_or(&[]));
    mount()
}

/// Host only: this thread's SPI flash is in use (every read refused) until told otherwise.
#[cfg(feature = "std")]
pub fn busy(on: bool) {
    held::busy(on);
}

macro_rules! tally {
    ($c:ident => $e:expr) => {
        #[cfg(feature = "std")]
        held::count(|$c| $e);
    };
}

fn body(off: u32, buf: &mut [u8]) -> bool {
    let ok = held::read(PART.slot.start + ferrite_core::part::HEADER as u32 + off, buf);
    held::note(if ok { READ } else { MISSED });
    ok
}

/// What the reads since the last [`again`] did: one was refused; one went.
const MISSED: u8 = 1;
const READ: u8 = 2;

/// Whether what was just drawn had to stay English because the chip was in use, so it should be drawn again: asked
/// once after each redraw. At most [`TRIES`] in a row, so a chip that never answers costs a few redraws, not all of them.
pub fn again() -> bool {
    const TRIES: u8 = 5;
    let noted = held::noted();
    if noted & MISSED == 0 {
        if noted & READ != 0 {
            held::tries(0); // (not after a frame that read nothing: the redraw may take two, and never end)
        }
        return false;
    }
    let n = held::tries(0);
    held::tries((n + 1).min(TRIES));
    n < TRIES
}

/// Whether the UI is translated.
#[inline(always)]
pub fn on() -> bool {
    held::on()
}

/// Checks the pack on the SPI flash (its header and CRC, once at power-on) and turns it on. No pack: English.
#[inline(never)]
pub fn mount() -> bool {
    let mut h = [0u8; HEAD];
    // (whichever build it names, for the installer: a text this build has changed is only missing from it)
    let mut id = [0u8; 16];
    held::read(PART.slot.start + 8, &mut id);
    let build = id.split(|&c| c == 0).next().and_then(|b| core::str::from_utf8(b).ok()).unwrap_or("");
    let ok = ferrite_core::part::check(&PART, build, &mut |a, b| held::read(a, b)).is_some() && body(0, &mut h) && h[..2] == FORMAT;
    let ok = held::with(|s| {
        *s = OFF;
        if ok {
            s.mask = u16::from_le_bytes([h[2], h[3]]);
            for (f, b) in s.fonts.iter_mut().zip(h[4..20].as_chunks::<4>().0) {
                *f = u32::from_le_bytes(*b);
            }
            for (r, b) in s.runs.iter_mut().zip(h[20..].as_chunks::<2>().0) {
                *r = u16::from_le_bytes(*b);
            }
        }
        Some(ok)
    });
    let ok = ok == Some(true);
    held::noted();
    held::set_on(ok);
    ok
}

/// Bench builds and tests: the pack in use or not, the kept lookups forgotten, so the next redraw costs what a new
/// screen's does. False: there is no pack to turn on.
pub fn bench(on: bool) -> bool {
    let there = held::with(|s| {
        s.places = OFF.places;
        Some(s.mask != 0)
    }) == Some(true);
    held::set_on(on && there);
    there || !on
}

/// English until dropped, then as it was: for what tools read (the readback, LINK-19.5).
pub struct English(bool);

#[must_use]
pub fn english() -> English {
    let was = English(held::on());
    held::set_on(false);
    was
}

impl Drop for English {
    fn drop(&mut self) {
        held::set_on(self.0);
    }
}

/// The pack is about to be written over (an update installs another): English until the restart that ends it.
pub fn gone() {
    held::set_on(false);
}

/// Which text font this is (0 to 3), the only ones translated text draws in.
fn font(f: &Font4) -> Option<usize> {
    [&BODY, &BODY_B, &MENU, &TITLE].iter().position(|&u| core::ptr::eq(u, f))
}

/// Whether a text is the firmware's own: a literal, in the MCU's flash (under the RAM's addresses).
#[inline(always)]
pub fn ours(s: &[u8]) -> bool {
    #[cfg(target_os = "none")]
    return (s.as_ptr() as usize) < 0x2000_0000;
    #[cfg(not(target_os = "none"))]
    image::holds(s.as_ptr() as usize)
}

/// The host's program image: its literals are inside, its stack and heap aren't, as on the radio. Host tests only (the
/// linker names these in a program, not in the library Console is): elsewhere nothing is ours, so the UI is English.
#[cfg(not(target_os = "none"))]
mod image {
    #[cfg(all(target_os = "macos", any(test, feature = "clipcheck")))]
    pub fn holds(p: usize) -> bool {
        unsafe extern "C" {
            static _mh_execute_header: u8;
            fn getsegmentdata(mh: *const u8, name: *const core::ffi::c_char, size: *mut usize) -> *const u8;
        }
        static TEXT: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();
        let (a, n) = *TEXT.get_or_init(|| {
            let mut n = 0;
            // SAFETY: the running program's own Mach-O header and a segment name; `n` is written.
            let p = unsafe { getsegmentdata(&raw const _mh_execute_header, c"__TEXT".as_ptr(), &mut n) };
            (p as usize, n)
        });
        p.wrapping_sub(a) < n
    }
    #[cfg(all(target_os = "linux", any(test, feature = "clipcheck")))]
    pub fn holds(p: usize) -> bool {
        unsafe extern "C" {
            static __executable_start: u8;
            static edata: u8;
        }
        (&raw const __executable_start as usize..&raw const edata as usize).contains(&p)
    }
    #[cfg(not(all(any(target_os = "macos", target_os = "linux"), any(test, feature = "clipcheck"))))]
    pub fn holds(_: usize) -> bool {
        false
    }
}

const SEED: u32 = 0x811C_9DC5;
const PRIME: u32 = 0x0100_0193;

fn mix(h: u32, s: &[u8]) -> u32 {
    s.iter().fold(h, |h, &c| (h ^ c as u32).wrapping_mul(PRIME))
}

/// The scene drawn from now on (a screen's name; the hint bar's is "hint"): it picks the meaning where an English text
/// has more than one (`msgctxt` in the .po files). Gives the one before.
pub fn scene(name: &str) -> u32 {
    if !on() {
        return 0;
    }
    set_scene(mix(SEED, name.as_bytes()))
}

pub fn set_scene(h: u32) -> u32 {
    held::with(|s| {
        s.plain = OFF.plain;
        Some(core::mem::replace(&mut s.scene, h))
    }).unwrap_or(0)
}

impl State {
    /// A hash's place (bit 0 of what it holds: the text has other meanings), from the kept ones or its bucket.
    fn place(&mut self, h: u32) -> Option<Place> {
        tally!(c => c.lookups += 1);
        let h = h & !1;
        if let Some(p) = self.places.iter().find(|p| p.hash & !1 == h && p.hash != 0) {
            tally!(c => c.kept += 1);
            return Some(*p);
        }
        let mut found = Place { hash: h, at: 0, chars: 0, len: 0 };
        let mut n = (h >> 8) as u16 & self.mask;
        loop {
            let mut b = [0u8; BUCKET];
            if !body(HEAD as u32 + n as u32 * BUCKET as u32, &mut b) {
                return None; // the chip is in use: not remembered as missing
            }
            let mut full = true;
            for e in b.as_chunks::<8>().0 {
                let hash = u32::from_le_bytes([e[0], e[1], e[2], e[3]]);
                if hash & !1 == h {
                    found = Place { hash, at: u16::from_le_bytes([e[4], e[5]]), chars: e[6], len: e[7] };
                }
                full &= hash != 0;
            }
            if found.len != 0 || !full {
                break;
            }
            n = (n + 1) & self.mask;
        }
        let i = self.next as usize % PLACES;
        self.places[i] = found;
        self.next = self.next.wrapping_add(1);
        Some(found)
    }

    /// The place of the text with hash `h`, in this scene's meaning if it has one there.
    fn find(&mut self, h: u32) -> Option<Place> {
        let p = self.place(h).filter(|p| p.len != 0)?;
        if p.hash & 1 != 0 {
            let here = self.place(mix(h | 1, &self.scene.to_le_bytes()));
            if let Some(q) = here.filter(|q| q.len != 0) {
                return Some(q);
            }
        }
        Some(p)
    }
}

/// The hash of a text built around numbers: each run of digits as `{}`, and "#" first, so only the pack's own number
/// entries match. None without a digit or without a word (a frequency, a time).
fn numbers(s: &[u8]) -> Option<u32> {
    let (mut h, mut digits, mut letters, mut was) = (mix(SEED, b"#"), false, 0, false);
    for &c in s {
        let d = c.is_ascii_digit();
        if !d {
            h = mix(h, &[c]);
            letters += c.is_ascii_lowercase() as u8;
        } else if !was {
            h = mix(h, b"{}");
            digits = true;
        }
        was = d;
    }
    (digits && letters > 1).then_some(h)
}

fn place_of(s: &[u8], f: &Font4) -> Option<(Place, bool)> {
    font(f)?;
    place_as(s, ours(s))
}

/// A text's place: itself (`own`), or with its numbers as `{}`.
fn place_as(s: &[u8], own: bool) -> Option<(Place, bool)> {
    if s.is_empty() || s.len() > 254 {
        return None;
    }
    let h = if own { mix(SEED, s) } else { numbers(s)? };
    let me = (s.as_ptr() as usize, s.len());
    // (too long for a drawn text's buffer: as if it weren't there, for measuring and drawing alike)
    // (after a refused read the rest of the redraw is English, so nothing is measured in one language and drawn in the
    // other; it is drawn again: [`again`])
    held::with(|st| if st.plain.contains(&me) || held::has_missed() { None } else { st.find(h) }).filter(|p| p.len as usize <= MOST).map(|p| (p, !own))
}

/// For a text about to be cut to `room` pixels: where its translation is too long for it, the text is measured and
/// drawn in English instead (whole, as English has the room), never a piece of either.
#[inline(never)]
pub(crate) fn fits_or_english(s: &[u8], f: &Font4, room: i32) {
    let me = (s.as_ptr() as usize, s.len());
    held::with(|st| {
        st.plain.iter_mut().filter(|p| **p == me).for_each(|p| *p = (0, 0));
        Some(())
    });
    if width(s, f).is_some_and(|w| w > room) {
        held::with(|st| {
            st.plain = [me, st.plain[0]];
            Some(())
        });
    }
}

fn load(p: Place, buf: &mut [u8]) -> Option<usize> {
    let n = p.len as usize;
    tally!(c => c.texts += 1);
    (n <= buf.len() && body(p.at as u32 * 4, &mut buf[..n])).then_some(n)
}

/// A text's translation into `buf`: its length, None where it draws as it is.
#[inline(never)]
fn swap(s: &[u8], f: &Font4, buf: &mut [u8; MOST]) -> Option<usize> {
    font(f)?;
    swap_as(s, ours(s), buf)
}

#[inline(never)]
fn swap_as(s: &[u8], own: bool, buf: &mut [u8; MOST]) -> Option<usize> {
    let (p, num) = place_as(s, own)?;
    if !num {
        return load(p, buf);
    }
    // the numbers back in, in their order
    let mut t = [0u8; MOST];
    let n = load(p, &mut t)?;
    let (mut at, mut i, mut out) = (0, 0, 0);
    while i < n {
        if t[i] == b'{' {
            while s.get(at).is_some_and(|c| !c.is_ascii_digit()) {
                at += 1;
            }
            while let Some(&c) = s.get(at).filter(|c| c.is_ascii_digit()) {
                *buf.get_mut(out)? = c;
                (at, out) = (at + 1, out + 1);
            }
            i += 2;
        } else {
            *buf.get_mut(out)? = t[i];
            (i, out) = (i + 1, out + 1);
        }
    }
    Some(out)
}

/// The width a text draws at, translated; None as it is.
#[inline(never)]
pub(crate) fn width(s: &[u8], f: &Font4) -> Option<i32> {
    let (p, num) = place_of(s, f)?;
    if num {
        let mut b = [0u8; MOST];
        return swap(s, f, &mut b).map(|n| crate::gfx::text4_width(&b[..n], f));
    }
    Some(p.chars as i32 * f.glyph('?' as u32)?.adv())
}

/// [`crate::gfx::text4_ink`] of a text's translation; None as it is.
#[inline(never)]
pub(crate) fn ink(s: &[u8], f: &Font4) -> Option<Option<(i32, i32)>> {
    let mut b = [0u8; MOST];
    let n = swap(s, f, &mut b)?;
    Some(crate::gfx::text4_ink(&b[..n], f))
}

/// The drawn pixels of an accented letter, from its pen: (first, past the last). For [`crate::gfx::text4_ink`].
#[inline(never)]
pub(crate) fn letter_ink(c: u32, f: &Font4) -> Option<(i32, i32)> {
    let mut g = [0u8; 6];
    let at = letter_at(c, font(f)?)?;
    tally!(c => c.glyphs += 1);
    body(at.0, &mut g).then(|| {
        let g = Glyph4::from_bytes(&g);
        (g.x(), g.x() + g.w())
    })
}

/// [`Gfx::text4_rows_raw`] with the text's translation (its buffer in this frame alone, off the drawing path); None
/// where it draws as it is.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
#[cfg_attr(feature = "clipcheck", track_caller)]
pub(crate) fn text<P: Panel + ?Sized>(p: &mut P, x: i32, baseline: i32, s: &[u8], f: &'static Font4, fg: u16, bg: u16, y0: i32, y1: i32, at: &mut RleAt) -> Option<i32> {
    let mut b = [0u8; MOST];
    let n = swap(s, f, &mut b);
    #[cfg(feature = "std")]
    survey::drawn(s, f, n.map(|n| &b[..n]));
    Some(p.text4_rows_raw(x, baseline, &b[..n?], f, fg, bg, y0, y1, at))
}

/// A widget's own copy of a text before it splits it into lines, or of one the app copied to RAM first (`said`: its
/// words are ours whatever the address says): the translation, or the text itself.
pub struct Tr {
    n: u8,
    b: [u8; MOST],
}

impl Tr {
    #[inline(always)]
    pub fn new() -> Tr {
        Tr { n: 0, b: [0; MOST] }
    }

    /// `s`'s translation, kept here, if it is ours; else `s`.
    pub fn of<'a>(&'a mut self, s: &'a [u8], f: &Font4) -> &'a [u8] {
        if !on() {
            return s;
        }
        self.n = swap(s, f, &mut self.b).unwrap_or(0) as u8;
        #[cfg(feature = "std")]
        if ours(s) {
            survey::drawn(s, f, (self.n != 0).then(|| &self.b[..self.n as usize]));
        }
        if self.n == 0 { s } else { &self.b[..self.n as usize] }
    }

    /// The translation of a text the app copied or built in a buffer, when all its words are ours; else as it is.
    pub fn held<'a, const N: usize>(&'a mut self, s: &'a crate::text::Buf<N>) -> &'a [u8] {
        self.said(s.as_bytes(), s.ours())
    }

    /// [`Tr::said`] where the translation fits `room` pixels; else the text itself.
    pub fn fitted<'a>(&'a mut self, s: &'a [u8], ours: bool, f: &Font4, room: i32) -> &'a [u8] {
        self.n = 0;
        if ours && on() && crate::gfx::text4_width_raw(self.said(s, true), f) > room {
            self.n = 0;
        }
        if self.n == 0 { s } else { &self.b[..self.n as usize] }
    }

    /// [`Tr::held`] for bytes, their words ours or not.
    #[inline(never)]
    pub fn said<'a>(&'a mut self, s: &'a [u8], ours: bool) -> &'a [u8] {
        if !on() || s.is_empty() || !ours {
            return s;
        }
        self.n = swap_as(s, true, &mut self.b).or_else(|| swap_as(s, false, &mut self.b)).unwrap_or(0) as u8;
        #[cfg(feature = "std")]
        survey::said(s, (self.n != 0).then(|| &self.b[..self.n as usize]));
        if self.n == 0 { s } else { &self.b[..self.n as usize] }
    }
}

impl Default for Tr {
    fn default() -> Self {
        Tr::new()
    }
}

/// A text just read from the English text pack, `b[..n]`, swapped where it lies for its translation: the new length.
#[inline(never)]
pub fn long(b: &mut [u8; 255], n: usize) -> usize {
    if !on() || n == 0 {
        return n;
    }
    let p = held::with(|st| st.find(mix(SEED, &b[..n])));
    #[cfg(feature = "std")]
    survey::long(&b[..n], p.is_some());
    let Some(p) = p else { return n };
    if load(p, b).is_some() { p.len as usize } else { n }
}

/// Where a letter's record is in the pack, and its size.
fn letter_at(c: u32, font: usize) -> Option<(u32, usize)> {
    held::with(|st| {
        let mut i = 0;
        for &[first, n] in st.runs.as_chunks::<2>().0 {
            let k = c.wrapping_sub(first as u32);
            if k < n as u32 {
                let f = st.fonts[font];
                let size = f >> 24;
                return Some(((f & 0xFF_FFFF) + (i + k) * size, size as usize));
            }
            i += n as u32;
        }
        None
    })
}

/// The accented letters of one line, read from the pack for one band: on the stack of [`crate::gfx`]'s drawing of it.
pub(crate) struct Letters {
    c: [u16; LETTERS],
    b: [[u8; GLYPH]; LETTERS],
}

impl Letters {
    pub(crate) fn read(s: &[u8], f: &Font4) -> Letters {
        let mut l = Letters { c: [0; LETTERS], b: [[0; GLYPH]; LETTERS] };
        let Some(font) = font(f) else { return l };
        let mut n = 0;
        for c in crate::gfx::Chars(s) {
            if c < 0x80 || n == LETTERS || f.index(c).is_some() || l.c[..n].contains(&(c as u16)) {
                continue;
            }
            let Some((at, size)) = letter_at(c, font) else { continue };
            tally!(c => c.glyphs += 1);
            if body(at, &mut l.b[n][..size.min(GLYPH)]) {
                l.c[n] = c as u16;
                n += 1;
            }
        }
        l
    }

    /// A letter's glyph and pixels.
    #[inline]
    pub(crate) fn get(&self, c: u32) -> Option<(Glyph4, &[u8])> {
        let b = &self.b[self.c.iter().position(|&k| k as u32 == c && c != 0)?];
        let g = Glyph4::from_bytes(b.first_chunk()?);
        // (a pack being written over: never past the record)
        (g.pixels().div_ceil(2) <= GLYPH - 6).then_some((g, &b[6..]))
    }
}

/// Host only: every text drawn while a language is on, translated or not, for what isn't translatable yet.
#[cfg(feature = "std")]
mod survey {
    use super::{font, numbers, ours, Drawn};
    use crate::font4::Font4;
    use std::collections::BTreeSet;
    use std::string::{String, ToString};

    std::thread_local!(pub static SEEN: core::cell::RefCell<BTreeSet<Drawn>> = const { core::cell::RefCell::new(BTreeSet::new()) });

    fn note(kind: &'static str, s: &[u8], done: bool) {
        #[cfg(feature = "clipcheck")]
        let place = crate::clipcheck::where_now();
        #[cfg(not(feature = "clipcheck"))]
        let place = String::new();
        SEEN.with(|x| x.borrow_mut().insert(Drawn { kind, text: String::from_utf8_lossy(s).to_string(), done, place }));
    }

    pub fn drawn(s: &[u8], f: &Font4, t: Option<&[u8]>) {
        if font(f).is_some() && s.iter().any(u8::is_ascii_alphabetic) {
            note(if ours(s) { "literal" } else if numbers(s).is_some() { "numbers" } else { "ram" }, s, t.is_some());
        }
    }
    pub fn said(s: &[u8], t: Option<&[u8]>) {
        note("said", s, t.is_some());
    }
    pub fn long(s: &[u8], found: bool) {
        note("long", s, found);
    }
}

/// Host only: a text drawn while a language was on.
#[cfg(feature = "std")]
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Drawn {
    /// `literal`: the firmware's own, where it is; `said`: copied to RAM, all its words ours; `long`: from the text
    /// pack; `numbers`, `ram`: in RAM, with a name or a number, or already translated.
    pub kind: &'static str,
    pub text: std::string::String,
    /// Whether the pack had it.
    pub done: bool,
    /// `clipcheck::context` at the time.
    pub place: std::string::String,
}

/// Host only: this thread's texts drawn since the last call.
#[cfg(feature = "std")]
pub fn surveyed() -> std::vec::Vec<Drawn> {
    survey::SEEN.with(|x| core::mem::take(&mut *x.borrow_mut()).into_iter().collect())
}
