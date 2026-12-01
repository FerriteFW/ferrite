//! Themes (0 7 1; manual chapter 31, DISP-9): dark is the token table in [`crate::gfx`] as drawn; daylight and
//! night red change colours where they enter the drawing primitives ([`crate::gfx::Gfx::fill`], `text4_rows`,
//! `mask4`), once per call, never per pixel. Text is blended from the mapped colours, so anti-aliasing stays right.
//!
//! - **Daylight**: the dark tokens swapped for the look-review's daylight palette (HomeADay, MenuQuickDay,
//!   TransmitDay, ScopeDay). A colour that isn't a token passes through (the scope's waterfall stays dark, as drawn).
//! - **Cyberpunk**: the owner's mock-up palette (Oct 15, 2026): deep violet grounds, cyan for the accent and the
//!   frequency, magenta for receive, the meter and the bars' rules, yellow for the battery and slot C. The role
//!   tokens ([`FREQ`], [`KEYS`], [`RULE`], [`BATT`]) take their own colours here and their base token's elsewhere.
//! - **Night red** (DISP-18, strict): red or black only. Grounds, surfaces and card backgrounds are black; text,
//!   digits, lines, outlines and meters full red; a filled highlight (a selected row, the active slot's letter, a
//!   tag) solid red with black text on it ([`ink_on`]). A dim fill (LINE, DIM: an empty meter segment, a track)
//!   is drawn as a red outline, black inside ([`outlined`]). Only colours that aren't tokens (the scope's
//!   spectrum and waterfall gradient) keep red levels, at their own brightness ([`graded`]). Hue can't carry
//!   meaning here; DISP-10 already gives every state a shape and a word.

use crate::gfx::*;

pub const DARK: u8 = 0;
pub const DAYLIGHT: u8 = 1;
/// THM-4 (local build, Nov 23, 2026): Marine, white and bright colours on a mid navy, in night red's place (2):
/// the owner's ask. Night red's palette stays below, no longer in the list (its number moved out of it).
pub const MARINE: u8 = 2;
/// (31: out of the list's numbers, which the local themes took from 6 on.)
pub const NIGHT_RED: u8 = 31;
pub const CYBERPUNK: u8 = 3;
/// THM-1 (local build): Yaesu-like, white and light blue on black (in the place of the first, amber, theme).
pub const YAESU: u8 = 4;
/// THM-2 (local build): white on navy with an amber frequency, after Kenwood's blue displays.
pub const KENWOOD: u8 = 5;
/// THM-5 (local build, the owner, Nov 25, 2026): marked themes that stay readable: yellow on black, orange on
/// black, and two backlit LCDs, black on a yellow-green screen (the IC-706MKIIG's kind) and black on orange (the
/// FT-920's).
pub const YELLOW: u8 = 6;
pub const ORANGE: u8 = 7;
pub const LCD_GREEN: u8 = 8;
pub const LCD_ORANGE: u8 = 9;
/// THM-6 (local build, the owner, Nov 25, 2026): a backlit LCD in sky blue with navy ink (the AOR AR-DV10's look).
pub const LCD_SKY: u8 = 10;
/// THM-7 (local build, the owner, Nov 27, 2026): Graphite and Emerald.
pub const GRAPHITE: u8 = 11;
pub const EMERALD: u8 = 12;

// The radio: one global, set and read by the UI task only (never from interrupts). On the PC, one per thread, so
// parallel tests and simulators can't change each other's theme.
#[cfg(not(any(test, feature = "std")))]
static THEME: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(DARK);
#[cfg(any(test, feature = "std"))]
std::thread_local! {
    static THEME: core::cell::Cell<u8> = const { core::cell::Cell::new(DARK) };
}

// THM-3: the S-meter in Mix colours (0 7 3 4), beside the theme: same storage rules.
#[cfg(not(any(test, feature = "std")))]
static MIX: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(any(test, feature = "std"))]
std::thread_local! {
    static MIX: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// THM-3: the S-meter in green, yellow and red (Mix) or in the theme's colour.
pub fn set_mix(on: bool) {
    #[cfg(not(any(test, feature = "std")))]
    MIX.store(on, core::sync::atomic::Ordering::Relaxed);
    #[cfg(any(test, feature = "std"))]
    MIX.with(|c| c.set(on));
}

pub fn mix() -> bool {
    #[cfg(not(any(test, feature = "std")))]
    return MIX.load(core::sync::atomic::Ordering::Relaxed);
    #[cfg(any(test, feature = "std"))]
    MIX.with(|c| c.get())
}

/// The theme every following draw uses.
pub fn set(t: u8) {
    #[cfg(not(any(test, feature = "std")))]
    THEME.store(t, core::sync::atomic::Ordering::Relaxed);
    #[cfg(any(test, feature = "std"))]
    THEME.with(|c| c.set(t));
}

pub fn get() -> u8 {
    #[cfg(not(any(test, feature = "std")))]
    return THEME.load(core::sync::atomic::Ordering::Relaxed);
    #[cfg(any(test, feature = "std"))]
    THEME.with(|c| c.get())
}

/// A colour as the current theme draws it (an ink: text, lines, a mask, a thin or a highlight fill).
#[inline]
pub fn map(c: u16) -> u16 {
    match get() {
        CYBERPUNK => cyber(c),
        DAYLIGHT => day(base(c)),
        NIGHT_RED => night(base(c)),
        YAESU => yaesu(c),
        MARINE => marine(c),
        KENWOOD => kenwood(c),
        YELLOW => yellow(c),
        ORANGE => orange(c),
        LCD_GREEN => lcd_green(c),
        LCD_ORANGE => lcd_orange(c),
        LCD_SKY => lcd_sky(c),
        GRAPHITE => graphite(c),
        EMERALD => emerald(c),
        _ => base(c),
    }
}

/// A role token as the token it is drawn as outside cyberpunk; other colours as they are.
#[inline]
pub fn base(c: u16) -> u16 {
    match c {
        FREQ | KEYS => TEXT,
        RULE => LINE,
        BATT => GREEN,
        c => c,
    }
}

/// The cyberpunk palette (0 7 1, DISP-18): the owner's mock-up (Oct 15, 2026), colour only, no glows.
pub fn cyber(c: u16) -> u16 {
    const GROUND: u16 = rgb565(0x0A, 0x04, 0x14);
    const CYAN: u16 = rgb565(0x00, 0xF0, 0xFF);
    const MAGENTA: u16 = rgb565(0xFF, 0x2B, 0xD6);
    const YELLOW: u16 = rgb565(0xFF, 0xE6, 0x00);
    match c {
        BG => GROUND,
        SURFACE => rgb565(0x12, 0x08, 0x26),
        LINE => rgb565(0x3A, 0x24, 0x66),
        TEXT => rgb565(0xF2, 0xE9, 0xFF),
        SUB => rgb565(0xB9, 0xA6, 0xD9),
        DIM => rgb565(0x6C, 0x5A, 0x8E),
        BLUE | FREQ | KEYS => CYAN,
        BLUE_FG => GROUND,
        GREEN | RULE | AMBER => MAGENTA,
        VIOLET | BATT => YELLOW,
        RED => rgb565(0xFF, 0x3B, 0x5C),
        FOCUS => rgb565(0x24, 0x10, 0x48),
        TOAST => rgb565(0x1E, 0x0E, 0x3A),
        ALERT_BG => rgb565(0x2A, 0x08, 0x20),
        ALERT_TONE => MAGENTA,
        PASS_FILL => rgb565(0x08, 0x26, 0x2C),
        _ => c,
    }
}

/// THM-1 (local build; stronger, the owner, Nov 27, 2026: "un peu light"): Yaesu-like, pure black, white text,
/// the frequency bright cyan, the accent Yaesu's vivid blue, frames and highlights a deep, saturated navy, amber
/// for the warnings. Contrast: text 21:1, the dimmest text 6:1.
pub fn yaesu(c: u16) -> u16 {
    match if c == FREQ { VIOLET } else { base(c) } {
        BG | BLUE_FG => BLACK,
        SURFACE => rgb565(0x08, 0x16, 0x34),
        LINE => rgb565(0x2A, 0x5C, 0xA8),
        TEXT => WHITE,
        SUB => rgb565(0xC8, 0xD8, 0xF0),
        DIM => rgb565(0x84, 0x98, 0xB8),
        BLUE => rgb565(0x1E, 0xA8, 0xFF),
        GREEN => rgb565(0x48, 0xF0, 0x6C),
        AMBER => rgb565(0xFF, 0x9C, 0x1A),
        RED => rgb565(0xFF, 0x48, 0x48),
        VIOLET => rgb565(0x4C, 0xE4, 0xFF),
        FOCUS => rgb565(0x0C, 0x3A, 0x80),
        TOAST => rgb565(0x0A, 0x28, 0x5A),
        ALERT_BG => rgb565(0x34, 0x08, 0x10),
        ALERT_TONE => rgb565(0xFF, 0x86, 0x86),
        PASS_FILL => rgb565(0x04, 0x2C, 0x1C),
        c => c,
    }
}

/// THM-4: Marine: a mid navy ground (not too light, not black), white text, the frequency light cyan, and colour:
/// yellow for the accent, green, coral and lilac for the states.
pub fn marine(c: u16) -> u16 {
    const GROUND: u16 = rgb565(0x14, 0x2A, 0x52);
    match if c == FREQ { VIOLET } else { base(c) } {
        BG | BLUE_FG => GROUND,
        SURFACE => rgb565(0x1C, 0x38, 0x6A),
        LINE => rgb565(0x4A, 0x6A, 0xA0),
        TEXT => WHITE,
        SUB => rgb565(0xD0, 0xDC, 0xF0),
        DIM => rgb565(0x8C, 0xA2, 0xC8),
        BLUE => rgb565(0xFF, 0xD2, 0x4A),
        GREEN => rgb565(0x6C, 0xF2, 0x8E),
        AMBER => rgb565(0xFF, 0xB0, 0x50),
        RED => rgb565(0xFF, 0x86, 0x86),
        VIOLET => rgb565(0x9C, 0xE8, 0xFF),
        FOCUS => rgb565(0x2A, 0x50, 0x90),
        TOAST => rgb565(0x22, 0x44, 0x7C),
        ALERT_BG => rgb565(0x4A, 0x1C, 0x30),
        ALERT_TONE => rgb565(0xFF, 0xA0, 0xA0),
        PASS_FILL => rgb565(0x14, 0x48, 0x44),
        c => c,
    }
}

/// THM-2: the Kenwood-like palette: navy grounds, white text, the frequency amber, green for receive.
pub fn kenwood(c: u16) -> u16 {
    const GROUND: u16 = rgb565(0x02, 0x0C, 0x22);
    match base_kenwood(c) {
        BG | BLUE_FG => GROUND,
        SURFACE => rgb565(0x06, 0x18, 0x3A),
        LINE => rgb565(0x2A, 0x44, 0x70),
        TEXT => rgb565(0xF4, 0xF7, 0xFF),
        SUB => rgb565(0xB0, 0xC4, 0xE0),
        DIM => rgb565(0x6A, 0x80, 0xA8),
        BLUE => rgb565(0xFF, 0xB0, 0x20),
        GREEN => rgb565(0x6C, 0xF0, 0x8C),
        AMBER => rgb565(0xFF, 0xC8, 0x40),
        RED => rgb565(0xFF, 0x5A, 0x5A),
        VIOLET => rgb565(0x8C, 0xD8, 0xFF),
        FOCUS => rgb565(0x10, 0x2C, 0x5C),
        TOAST => rgb565(0x0C, 0x22, 0x4A),
        ALERT_BG => rgb565(0x2A, 0x0C, 0x1A),
        ALERT_TONE => rgb565(0xFF, 0x8A, 0x8A),
        PASS_FILL => rgb565(0x06, 0x2A, 0x24),
        c => c,
    }
}

/// THM-5 (redone, the owner, Nov 27, 2026: "contraster jaune et noir"): yellow and black, a warning sign's
/// contrast: a black ground, white text, the frequency, the accent and the frames in strong yellow, the figures
/// under them pale yellow. Contrast: text 21:1, the yellows 15:1, the dimmest text 7:1.
pub fn yellow(c: u16) -> u16 {
    if c == FREQ {
        return rgb565(0xFF, 0xDC, 0x00);
    }
    match base(c) {
        BG | BLUE_FG => BLACK,
        SURFACE => rgb565(0x1A, 0x18, 0x10),
        LINE => rgb565(0xC8, 0xA0, 0x00),
        TEXT => WHITE,
        SUB => rgb565(0xFF, 0xE4, 0x6A),
        DIM => rgb565(0xB8, 0xAC, 0x80),
        BLUE => rgb565(0xFF, 0xD0, 0x00),
        GREEN => rgb565(0x7C, 0xF0, 0x4C),
        AMBER => rgb565(0xFF, 0x96, 0x1A),
        RED => rgb565(0xFF, 0x46, 0x36),
        VIOLET => rgb565(0xFF, 0xDC, 0x00),
        FOCUS => rgb565(0x4A, 0x3C, 0x00),
        TOAST => rgb565(0x30, 0x28, 0x00),
        ALERT_BG => rgb565(0x3A, 0x0A, 0x00),
        ALERT_TONE => rgb565(0xFF, 0x7A, 0x5A),
        PASS_FILL => rgb565(0x1C, 0x2C, 0x00),
        c => c,
    }
}

/// THM-5 (redone, the owner, Nov 27, 2026: the old one wasn't pretty): Orange, a warm black ground with cream
/// text, the frequency and the accent glowing orange, the frames a burnt orange, the cards a dark brown. Contrast:
/// text 19:1, the orange 9:1, the dimmest text 6:1.
pub fn orange(c: u16) -> u16 {
    if c == FREQ {
        return rgb565(0xFF, 0x9E, 0x2C);
    }
    match base(c) {
        BG | BLUE_FG => rgb565(0x0C, 0x08, 0x06),
        SURFACE => rgb565(0x22, 0x16, 0x0C),
        LINE => rgb565(0x9A, 0x50, 0x14),
        TEXT => rgb565(0xFF, 0xF4, 0xE6),
        SUB => rgb565(0xFF, 0xC0, 0x80),
        DIM => rgb565(0xC4, 0x92, 0x60),
        BLUE => rgb565(0xFF, 0x84, 0x14),
        GREEN => rgb565(0x8C, 0xEA, 0x5A),
        AMBER => rgb565(0xFF, 0xD4, 0x3C),
        RED => rgb565(0xFF, 0x48, 0x38),
        VIOLET => rgb565(0xFF, 0x9E, 0x2C),
        FOCUS => rgb565(0x52, 0x2A, 0x08),
        TOAST => rgb565(0x34, 0x1C, 0x08),
        ALERT_BG => rgb565(0x3C, 0x08, 0x04),
        ALERT_TONE => rgb565(0xFF, 0x7C, 0x5C),
        PASS_FILL => rgb565(0x1C, 0x26, 0x04),
        c => c,
    }
}

/// THM-7 (local build, the owner, Nov 27, 2026: more themes): Graphite, a high-end transceiver's look: a graphite
/// ground, white text, the frequency white, a red accent, frames a cool grey. Contrast: text 17:1, the dimmest 6:1.
pub fn graphite(c: u16) -> u16 {
    if c == FREQ {
        return WHITE;
    }
    match base(c) {
        BG | BLUE_FG => rgb565(0x16, 0x18, 0x1C),
        SURFACE => rgb565(0x26, 0x29, 0x2E),
        LINE => rgb565(0x5A, 0x60, 0x6A),
        TEXT => WHITE,
        SUB => rgb565(0xCC, 0xD0, 0xD6),
        DIM => rgb565(0x94, 0x9A, 0xA4),
        BLUE => rgb565(0xFF, 0x4A, 0x40),
        GREEN => rgb565(0x5C, 0xE6, 0x84),
        AMBER => rgb565(0xFF, 0xB8, 0x3C),
        RED => rgb565(0xFF, 0x5A, 0x50),
        VIOLET => rgb565(0xB8, 0xD8, 0xFF),
        FOCUS => rgb565(0x44, 0x2A, 0x2C),
        TOAST => rgb565(0x34, 0x37, 0x3E),
        ALERT_BG => rgb565(0x40, 0x10, 0x14),
        ALERT_TONE => rgb565(0xFF, 0x8C, 0x8C),
        PASS_FILL => rgb565(0x12, 0x32, 0x24),
        c => c,
    }
}

/// THM-7: Emerald, a deep green-black ground, white text, the frequency and the accent mint, frames a sea green,
/// gold for the warnings. Contrast: text 18:1, the mint 13:1, the dimmest text 6:1.
pub fn emerald(c: u16) -> u16 {
    if c == FREQ {
        return rgb565(0x6C, 0xFF, 0xC4);
    }
    match base(c) {
        BG | BLUE_FG => rgb565(0x04, 0x14, 0x10),
        SURFACE => rgb565(0x0A, 0x28, 0x20),
        LINE => rgb565(0x2A, 0x7A, 0x62),
        TEXT => WHITE,
        SUB => rgb565(0xC4, 0xEC, 0xDE),
        DIM => rgb565(0x80, 0xB0, 0xA0),
        BLUE => rgb565(0x4C, 0xF0, 0xB4),
        GREEN => rgb565(0x9C, 0xFF, 0x6C),
        AMBER => rgb565(0xFF, 0xC8, 0x40),
        RED => rgb565(0xFF, 0x60, 0x5A),
        VIOLET => rgb565(0x6C, 0xFF, 0xC4),
        FOCUS => rgb565(0x0E, 0x44, 0x34),
        TOAST => rgb565(0x0C, 0x34, 0x2A),
        ALERT_BG => rgb565(0x3A, 0x0C, 0x10),
        ALERT_TONE => rgb565(0xFF, 0x8C, 0x8C),
        PASS_FILL => rgb565(0x08, 0x3A, 0x22),
        c => c,
    }
}

/// THM-5: a backlit LCD, black on yellow-green (the IC-706MKIIG's kind): the grounds the screen's green, text near
/// black; a highlight is a dark band with the screen's green in it, as an LCD's inverted field. Contrast: text
/// 10:1, the states 5:1 and more.
pub fn lcd_green(c: u16) -> u16 {
    const SCREEN: u16 = rgb565(0xA8, 0xCC, 0x84);
    const INK: u16 = rgb565(0x0A, 0x16, 0x06);
    match base(c) {
        BG | BLUE_FG | WHITE => SCREEN,
        SURFACE => rgb565(0x98, 0xBE, 0x74),
        LINE => rgb565(0x6E, 0x8E, 0x52),
        TEXT | VIOLET => INK,
        SUB => rgb565(0x1E, 0x32, 0x14),
        DIM => rgb565(0x3C, 0x5A, 0x2C),
        BLUE => rgb565(0x16, 0x28, 0x0E),
        GREEN => rgb565(0x0A, 0x4A, 0x12),
        AMBER => rgb565(0x5A, 0x3C, 0x00),
        RED => rgb565(0x8A, 0x0A, 0x0A),
        FOCUS => rgb565(0xBE, 0xDC, 0x9E),
        TOAST => rgb565(0xB8, 0xD8, 0x98),
        ALERT_BG => rgb565(0xD8, 0xB8, 0x9C),
        ALERT_TONE => rgb565(0x8A, 0x0A, 0x0A),
        PASS_FILL => rgb565(0xB4, 0xD8, 0x90),
        c => c,
    }
}

/// THM-5: a backlit LCD, black on orange (the FT-920's): as [`lcd_green`] on an orange screen. Contrast: text 9:1,
/// the states 5:1 and more.
pub fn lcd_orange(c: u16) -> u16 {
    const SCREEN: u16 = rgb565(0xFF, 0x9C, 0x30);
    const INK: u16 = rgb565(0x14, 0x08, 0x00);
    match base(c) {
        BG | BLUE_FG | WHITE => SCREEN,
        SURFACE => rgb565(0xF2, 0x8C, 0x22),
        LINE => rgb565(0xB8, 0x62, 0x0E),
        TEXT | VIOLET => INK,
        SUB => rgb565(0x2E, 0x16, 0x04),
        DIM => rgb565(0x6A, 0x34, 0x06),
        BLUE => rgb565(0x2A, 0x14, 0x04),
        GREEN => rgb565(0x0A, 0x42, 0x10),
        AMBER => rgb565(0x4A, 0x24, 0x00),
        RED => rgb565(0x80, 0x00, 0x00),
        FOCUS => rgb565(0xFF, 0xB4, 0x5E),
        TOAST => rgb565(0xFF, 0xB4, 0x5E),
        ALERT_BG => rgb565(0xFF, 0xC8, 0xA0),
        ALERT_TONE => rgb565(0x80, 0x00, 0x00),
        PASS_FILL => rgb565(0xFF, 0xC0, 0x70),
        c => c,
    }
}

/// THM-6: a backlit LCD, navy on sky blue (the AOR AR-DV10's look): navy ink, a highlight a navy band with the
/// screen's blue in it. Contrast: text 13:1, the states 5:1 and more, the screen's blue on navy 10:1.
pub fn lcd_sky(c: u16) -> u16 {
    const SCREEN: u16 = rgb565(0xC8, 0xE2, 0xF4);
    const INK: u16 = rgb565(0x0A, 0x1A, 0x3C);
    match base(c) {
        BG | BLUE_FG | WHITE => SCREEN,
        SURFACE => rgb565(0xB6, 0xD4, 0xEC),
        LINE => rgb565(0x7A, 0x9C, 0xC0),
        TEXT | VIOLET => INK,
        SUB => rgb565(0x1E, 0x34, 0x60),
        DIM => rgb565(0x42, 0x60, 0x8C),
        BLUE => rgb565(0x14, 0x2A, 0x5A),
        GREEN => rgb565(0x0A, 0x5A, 0x2A),
        AMBER => rgb565(0x6A, 0x40, 0x00),
        RED => rgb565(0x9A, 0x0A, 0x14),
        FOCUS => rgb565(0xDC, 0xEE, 0xFA),
        TOAST => rgb565(0xD6, 0xEA, 0xF8),
        ALERT_BG => rgb565(0xF2, 0xD0, 0xD4),
        ALERT_TONE => rgb565(0x9A, 0x0A, 0x14),
        PASS_FILL => rgb565(0xCC, 0xEA, 0xE0),
        c => c,
    }
}

/// A colour that is one of the tokens a theme maps (a role or a palette colour of [`crate::gfx`]).
pub fn is_token(c: u16) -> bool {
    base(c) != c || day(c) != c || cyber(c) != c
}

/// LAY-1: a colour of its own, drawn as it is in every theme: one that happens to be a token's value is moved by
/// one step of green, out of the themes' way (a meter face's shade drawn black in an LCD theme, Nov 25, 2026).
pub fn raw(c: u16) -> u16 {
    if is_token(c) {
        let d = c ^ 0x0020;
        if is_token(d) { c ^ 0x0040 } else { d }
    } else {
        c
    }
}

/// A light-screen theme (an LCD): dark ink on a light ground.
pub fn light() -> bool {
    matches!(get(), DAYLIGHT | LCD_GREEN | LCD_ORANGE | LCD_SKY)
}

/// THM-2: the frequency in Kenwood's amber; the other role tokens as their base token.
fn base_kenwood(c: u16) -> u16 {
    if c == FREQ { AMBER } else { base(c) }
}

/// THM-3 (Mix, 0 7 3 4): the S-meter's lit segment `i` in green to S6, yellow to S9, red above (colours that
/// aren't tokens, so no theme but night red maps them). None with the theme's colour, and in night red (DISP-18:
/// red and black only).
pub fn tricolour(i: u8) -> Option<u16> {
    if !mix() || get() == NIGHT_RED {
        return None;
    }
    // THM-5 (the owner, Nov 25, 2026): a smooth run segment by segment, green to S6, yellow to S9, then orange to
    // red, instead of three flat blocks (and a softer red); on an LCD's light screen, the same run darker.
    let (lo, mid, hi, top): ((u8, u8, u8), (u8, u8, u8), (u8, u8, u8), (u8, u8, u8)) = if light() {
        ((0x0A, 0x6A, 0x1A), (0x5A, 0x7A, 0x00), (0x9A, 0x4A, 0x00), (0x9A, 0x0A, 0x0A))
    } else {
        ((0x2E, 0xD0, 0x5A), (0xE8, 0xE0, 0x30), (0xFF, 0x9A, 0x2E), (0xFF, 0x4A, 0x3C))
    };
    let mixc = |a: (u8, u8, u8), b: (u8, u8, u8), t: u32, n: u32| {
        let m = |x: u8, y: u8| (x as u32 * (n - t) + y as u32 * t).div_ceil(n.max(1)) as u8;
        rgb565(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
    };
    Some(match i {
        0..=10 => mixc(lo, (lo.0 / 2 + mid.0 / 2, lo.1 / 2 + mid.1 / 2, lo.2 / 2 + mid.2 / 2), i as u32, 20),
        11..=16 => mixc(mid, hi, (i - 11) as u32, 10),
        _ => mixc(hi, top, (i - 17).min(3) as u32, 3),
    })
}

/// A colour as the current theme draws it as a ground behind text or a mask, or a band's background: night red
/// puts LINE and DIM grounds to black, as [`outlined`] fills are inside.
#[inline]
pub fn map_bg(c: u16) -> u16 {
    match get() {
        NIGHT_RED if matches!(c, LINE | DIM) => BLACK,
        _ => map(c),
    }
}

/// Night red's full red, the one colour besides black.
pub const NIGHT_INK: u16 = 0xF800;

/// The ink drawn over a ground already themed: black on night red's solid red (a filled highlight's text), else
/// `fg` as it is.
#[inline]
pub fn ink_on(fg: u16, bg: u16) -> u16 {
    if bg == NIGHT_INK && get() == NIGHT_RED {
        BLACK
    } else {
        fg
    }
}

/// Night red draws a fill of this colour, more than 2 px both ways, as a red outline with black inside (an empty
/// meter segment, a bar's track; DISP-18): the dim fills that separate by shade in the other themes.
#[inline]
pub fn outlined(c: u16) -> bool {
    matches!(c, LINE | DIM) && get() == NIGHT_RED
}

/// The alert screen's dark red ground and the crossband "passing" card's dark green fill (screens' own tints).
const ALERT_BG: u16 = rgb565(0x1A, 0x0E, 0x10);
const ALERT_TONE: u16 = rgb565(0xF2, 0x8B, 0x8E);
const PASS_FILL: u16 = rgb565(0x10, 0x22, 0x16);

/// The daylight palette: high contrast for sun, from the daylight boards.
pub fn day(c: u16) -> u16 {
    match c {
        BG => rgb565(0xFF, 0xFF, 0xFF),
        SURFACE => rgb565(0xEE, 0xF1, 0xF4),
        LINE => rgb565(0xB3, 0xBC, 0xC7),
        TEXT => rgb565(0x0B, 0x0D, 0x10),
        SUB => rgb565(0x3D, 0x46, 0x52),
        DIM => rgb565(0x7A, 0x83, 0x8E),
        BLUE => rgb565(0x00, 0x57, 0xC2),
        BLUE_FG => WHITE,
        GREEN => rgb565(0x0E, 0x7A, 0x2A),
        AMBER => rgb565(0x9A, 0x67, 0x00),
        RED => rgb565(0xC2, 0x1A, 0x1F),
        VIOLET => rgb565(0x6A, 0x3F, 0xD1),
        FOCUS => rgb565(0xE1, 0xEC, 0xFA),
        TOAST => rgb565(0xDC, 0xE7, 0xF5),
        ALERT_BG => rgb565(0xFC, 0xEC, 0xEC),
        ALERT_TONE => rgb565(0xC2, 0x1A, 0x1F),
        PASS_FILL => rgb565(0xE6, 0xF4, 0xEA),
        _ => c,
    }
}

/// Night red (DISP-18): the grounds black, every other token full red; a colour that isn't a token (the scope's
/// gradient) red at its own brightness.
pub fn night(c: u16) -> u16 {
    match c {
        BG | SURFACE | TOAST | BLUE_FG | BLACK | ALERT_BG | PASS_FILL => BLACK,
        LINE | TEXT | SUB | DIM | BLUE | GREEN | AMBER | RED | VIOLET | FOCUS | WHITE | ALERT_TONE => NIGHT_INK,
        _ => graded(c),
    }
}

/// Red at the colour's luminance (Rec. 601 weights), scaled so the brightest text reaches full red: the levels
/// night red keeps for colours that aren't tokens (the scope's spectrum and waterfall).
pub fn graded(c: u16) -> u16 {
    let r = ((c >> 11) & 31) as u32 * 255 / 31;
    let g = ((c >> 5) & 63) as u32 * 255 / 63;
    let b = (c & 31) as u32 * 255 / 31;
    let l = (77 * r + 150 * g + 29 * b) >> 8;
    let red = (l * 268 / 255).min(255); // TEXT (luminance 243) -> full red
    ((red as u16) >> 3) << 11
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DISP-18: night red is red or black only: grounds black, every other token full red; only colours that
    /// aren't tokens (the scope's gradient) keep levels, red alone.
    #[test]
    fn night_is_red_or_black() {
        for c in [BG, SURFACE, TOAST, BLUE_FG, BLACK, ALERT_BG, PASS_FILL] {
            assert_eq!(night(c), BLACK, "{c:04x}: a ground is black");
        }
        for c in [LINE, DIM, SUB, TEXT, BLUE, GREEN, AMBER, RED, VIOLET, FOCUS, WHITE, ALERT_TONE] {
            assert_eq!(night(c), NIGHT_INK, "{c:04x}: full red");
        }
        let wf = rgb565(0x1A, 0x55, 0x80); // a waterfall level
        assert_eq!(night(wf) & 0x07FF, 0, "green and blue off");
        assert!(night(wf) > 0 && night(wf) < NIGHT_INK, "the scope's gradient keeps a level");
        set(NIGHT_RED);
        assert_eq!(ink_on(night(TEXT), night(FOCUS)), BLACK, "text on a filled highlight is black");
        assert_eq!(ink_on(night(TEXT), night(SURFACE)), NIGHT_INK);
        assert!(outlined(LINE) && outlined(DIM) && !outlined(SUB));
        assert_eq!(map_bg(LINE), BLACK);
        set(DARK);
        assert!(!outlined(LINE));
        assert_eq!(ink_on(TEXT, NIGHT_INK), TEXT, "only night red blacks it");
    }

    #[test]
    fn daylight_swaps_tokens_and_leaves_the_rest() {
        assert_eq!(day(BG), WHITE);
        assert_eq!(day(TEXT), rgb565(0x0B, 0x0D, 0x10));
        let other = rgb565(0x0F, 0x2A, 0x45); // the scope's waterfall
        assert_eq!(day(other), other);
    }

    /// The role tokens are distinct from every token and draw as their base token outside cyberpunk.
    #[test]
    fn role_tokens() {
        let all = [BG, SURFACE, LINE, TEXT, SUB, BLUE, BLUE_FG, GREEN, AMBER, RED, VIOLET, FOCUS, TOAST, DIM, WHITE, BLACK, ALERT_BG, ALERT_TONE, PASS_FILL];
        for r in [FREQ, KEYS, RULE, BATT] {
            assert!(!all.contains(&r), "{r:04x} is a token's value");
        }
        for (t, f) in [(DARK, (|c| c) as fn(u16) -> u16), (DAYLIGHT, day), (NIGHT_RED, night)] {
            set(t);
            assert_eq!((map(FREQ), map(KEYS), map(RULE), map(BATT)), (f(TEXT), f(TEXT), f(LINE), f(GREEN)), "theme {t}");
        }
        set(CYBERPUNK);
        assert_eq!(map(FREQ), rgb565(0x00, 0xF0, 0xFF));
        assert_eq!(map(RULE), rgb565(0xFF, 0x2B, 0xD6));
        assert_eq!(map(BATT), rgb565(0xFF, 0xE6, 0x00));
        set(DARK);
    }

    #[test]
    fn the_theme_switches_map() {
        set(NIGHT_RED);
        assert_eq!(map(BG), night(BG));
        set(DAYLIGHT);
        assert_eq!(map(BG), WHITE);
        set(DARK);
        assert_eq!(map(BG), BG);
    }

    /// WCAG contrast ratio of two RGB565 colours.
    fn contrast(a: u16, b: u16) -> f32 {
        let lin = |v: u16, bits: u32| {
            let c = v as f32 / ((1u32 << bits) - 1) as f32;
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        let lum = |c: u16| 0.2126 * lin(c >> 11, 5) + 0.7152 * lin((c >> 5) & 0x3F, 6) + 0.0722 * lin(c & 0x1F, 5);
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// DISP-8: text is at least 4.5:1 against its ground in the dark, daylight and cyberpunk themes (main and secondary
    /// text, the state colours, text on the selected row and on a toast), and night red draws all text at full
    /// red on black. Greyed text (DIM, a setting that doesn't apply) is an inactive control, outside the rule.
    #[test]
    fn text_contrast() {
        let pairs = [(TEXT, BG), (SUB, BG), (BLUE, BG), (GREEN, BG), (AMBER, BG), (RED, BG), (TEXT, SURFACE), (TEXT, TOAST), (BLUE_FG, BLUE)];
        for (f, g) in pairs {
            assert!(contrast(f, g) >= 4.5, "dark: {f:04x} on {g:04x} is {:.2}", contrast(f, g));
            assert!(contrast(day(f), day(g)) >= 4.5, "daylight: {f:04x} on {g:04x} is {:.2}", contrast(day(f), day(g)));
            assert!(contrast(cyber(f), cyber(g)) >= 4.5, "cyberpunk: {f:04x} on {g:04x} is {:.2}", contrast(cyber(f), cyber(g)));
        }
        for (name, t) in [("yaesu", yaesu as fn(u16) -> u16), ("kenwood", kenwood), ("marine", marine)] {
            for (f, g) in pairs.iter().copied().chain([(TEXT, FOCUS), (SUB, SURFACE), (FREQ, SURFACE), (TEXT, ALERT_BG), (TEXT, PASS_FILL)]) {
                let (f, g) = (t(f), t(g));
                assert!(contrast(f, g) >= 4.5, "{name}: {f:04x} on {g:04x} is {:.2}", contrast(f, g));
            }
            assert!(contrast(t(ALERT_TONE), t(ALERT_BG)) >= 3.0, "{name}: the alert's tone");
        }
        for (f, g) in [(FREQ, SURFACE), (KEYS, BG), (VIOLET, SURFACE), (TEXT, FOCUS)] {
            assert!(contrast(cyber(f), cyber(g)) >= 4.5, "cyberpunk: {f:04x} on {g:04x} is {:.2}", contrast(cyber(f), cyber(g)));
        }
        assert_eq!(night(TEXT), NIGHT_INK, "night red: text at full red");
        assert_eq!((night(SUB), night(DIM)), (NIGHT_INK, NIGHT_INK), "night red: secondary text too (DISP-18)");
    }

    /// DISP-8 on the screens' own tints: text on the alert screen's ground and on the crossband "passing" card,
    /// and the alert's tone on its ground, stay readable in every theme, and each theme gives the tints colours of
    /// its own; a colour that isn't a token (the scope's waterfall) passes through cyberpunk as drawn.
    #[test]
    fn the_screens_tints_in_every_theme() {
        for (name, f) in [("dark", (|c| c) as fn(u16) -> u16), ("daylight", day), ("cyberpunk", cyber)] {
            for (fg, g) in [(TEXT, ALERT_BG), (TEXT, PASS_FILL), (TEXT, FOCUS), (SUB, SURFACE)] {
                assert!(contrast(f(fg), f(g)) >= 4.5, "{name}: {fg:04x} on {g:04x} is {:.2}", contrast(f(fg), f(g)));
            }
            assert!(contrast(f(ALERT_TONE), f(ALERT_BG)) >= 3.0, "{name}: the alert's tone");
        }
        for f in [day as fn(u16) -> u16, cyber] {
            assert!([ALERT_BG, ALERT_TONE, PASS_FILL, DIM, LINE, TOAST].iter().all(|&c| f(c) != c), "a colour of its own");
        }
        let other = rgb565(0x0F, 0x2A, 0x45);
        assert_eq!(cyber(other), other);
    }

    /// THM-3: Mix's meter goes green, yellow, red in every theme but night red, with colours no theme maps.
    #[test]
    fn mix_meter() {
        let all = [BG, SURFACE, LINE, TEXT, SUB, BLUE, BLUE_FG, GREEN, AMBER, RED, VIOLET, FOCUS, TOAST, DIM, WHITE, BLACK, ALERT_BG, ALERT_TONE, PASS_FILL, FREQ, KEYS, RULE, BATT];
        set_mix(true);
        for t in [DARK, DAYLIGHT, CYBERPUNK, YAESU, KENWOOD, MARINE] {
            set(t);
            let (g, y, r) = (tricolour(0).unwrap(), tricolour(12).unwrap(), tricolour(19).unwrap());
            assert!(g != y && y != r && [g, y, r].iter().all(|c| !all.contains(c) && map(*c) == *c), "theme {t}");
        }
        set(NIGHT_RED);
        assert_eq!(tricolour(0), None, "night red stays red");
        set_mix(false);
        set(DARK);
        assert_eq!(tricolour(0), None, "the theme's colour");
    }
}
