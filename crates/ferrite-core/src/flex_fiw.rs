



#[derive(Debug, Clone, Copy)]
pub struct FlexFiw {
    pub cycle: u8,
    pub frame: u8,
    pub repeat: bool,
    pub traffic: u8,
}

fn reverse8(x: u8) -> u8 {
    x.reverse_bits()
}

pub fn decode_fiw(raw: u32) -> FlexFiw {
    let mut w = raw >> 11;

    let traffic = (w & 0x0f) as u8;

    let repeat = ((w >> 4) & 1) != 0;

    w >>= 5;

    let frame = reverse8(w as u8);

    w >>= 4;

    let cycle = reverse8((w & 0xf0) as u8) & 0x0f;

    FlexFiw {
        cycle,
        frame,
        repeat,
        traffic,
    }
}