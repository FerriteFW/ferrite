//! Encodage compact des informations Scope.

#[used]
#[unsafe(link_section = ".rodata.scopepack")]
pub static BAR_COUNTS: [u8; 6] = [4, 30, 56, 60, 120, 240];

pub fn pack(index: u16, open: bool, bars: u8) -> Option<u16> {
    if index > 258 {
        return None;
    }

    let b = BAR_COUNTS.iter().position(|&n| n == bars)? as u16;

    Some(index | ((open as u16) << 9) | (b << 10))
}

pub fn tone_index(packed: u16) -> Option<u16> {
    let index = packed & 0x1FF;
    (index <= 258).then_some(index)
}

pub fn open(packed: u16) -> bool {
    packed & (1 << 9) != 0
}

pub fn bars(packed: u16) -> Option<u8> {
    BAR_COUNTS.get(((packed >> 10) & 7) as usize).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        for index in 0..=258 {
            for bars in BAR_COUNTS {
                for open in [false, true] {
                    let p = pack(index, open, bars).unwrap();
                    assert_eq!(tone_index(p), Some(index));
                    assert_eq!(self::open(p), open);
                    assert_eq!(self::bars(p), Some(bars));
                }
            }
        }

        assert_eq!(pack(259, false, 30), None);
        assert_eq!(pack(0, false, 55), None);
        assert_eq!(bars(7 << 10), None);
    }
}
