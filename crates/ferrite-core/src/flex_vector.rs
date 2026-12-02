#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorType {
    Secure,
    Instruction,
    Short,
    Numeric,
    NumericFormat,
    Alpha,
    Hex,
    NumericNo,
    Null,
}

#[derive(Debug, Clone, Copy)]
pub struct FlexVector {
    pub address: u32,
    pub start: u8,
    pub length: u8,
    pub kind: VectorType,
}

pub fn reverse8(x: u8) -> u8 {
    x.reverse_bits()
}

pub fn decode_vector(raw: u32, address: u32) -> FlexVector {
    let kind_raw = reverse8((raw >> 20) as u8) & 0x07;

    let kind = match kind_raw {
        0 => VectorType::Secure,
        1 => VectorType::Instruction,
        2 => VectorType::Short,
        3 => VectorType::Numeric,
        4 => VectorType::NumericFormat,
        5 => VectorType::Alpha,
        6 => VectorType::Hex,
        7 => VectorType::NumericNo,
        _ => VectorType::Null,
    };

    let mut start = 0;
    let mut length = 0;

    if kind == VectorType::Alpha {
        let mut w = raw >> 10;

        length = reverse8(w as u8) & 0x7f;

        w >>= 7;
        start = reverse8(w as u8) & 0x7f;
    }

    FlexVector {
        address,
        start,
        length,
        kind,
    }
}


pub fn decode_short_address(raw: u32) -> u32 {
    let addr = raw.reverse_bits() & 0x1f_ffff;
    short_to_capcode(addr)
}

pub const SHORT_CAPCODE_CONVERSION: u32 = 32768;
pub const LONG_CAPCODE_CONVERSION: u32 = 2_068_480;

pub fn short_to_capcode(address: u32) -> u32 {
    address.saturating_sub(SHORT_CAPCODE_CONVERSION)
}

pub fn long_to_capcode(addr1: u32, addr2: u32) -> u32 {
    (((!addr2) << 15).wrapping_add(LONG_CAPCODE_CONVERSION).wrapping_add(addr1))
        & 0x7fff_ffff
}

pub fn is_long_address(capcode: u32) -> bool {
    capcode >= LONG_CAPCODE_CONVERSION
}