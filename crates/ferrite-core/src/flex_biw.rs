#[derive(Debug, Clone, Copy)]
pub struct FlexBiw {
    pub priority: u8,
    pub address_start: u8,
    pub vector_start: u8,
    pub carry_on: u8,
    pub collapse: u8,
}

fn reverse8(x: u8) -> u8 {
    x.reverse_bits()
}

pub fn decode_biw(raw: u32) -> FlexBiw {
    let mut w = raw;

    w >>= 6;
    let collapse = reverse8(w as u8) & 0x07;

    w >>= 2;
    let carry_on = reverse8(w as u8) & 0x03;

    w >>= 6;
    let vector_start = reverse8(w as u8) & 0x3f;

    w >>= 2;
    let eob_info = reverse8(w as u8) & 0x03;

    let address_start = eob_info + 1;

    w >>= 4;
    let priority = reverse8(w as u8) & 0x0f;

    FlexBiw {
        priority,
        address_start,
        vector_start,
        carry_on,
        collapse,
    }
}