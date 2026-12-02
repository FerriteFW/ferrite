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