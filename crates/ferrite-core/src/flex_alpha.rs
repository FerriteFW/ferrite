pub struct FlexAlphaMessage {
    pub text: [u8; 256],
    pub len: usize,
}

fn reverse8(x: u8) -> u8 {
    x.reverse_bits()
}

pub fn decode_alpha_words(words: &[u32]) -> FlexAlphaMessage {
    let mut msg = FlexAlphaMessage {
        text: [0u8; 256],
        len: 0,
    };

    for &word in words {
        for byte_idx in 0..3 {
            let b = ((word >> (24 - (7 * byte_idx))) & 0xff) as u8;

            let c = reverse8(b) & 0x7f;

            if c > 0x1f && msg.len < 255 {
                msg.text[msg.len] = c;
                msg.len += 1;
            }
        }
    }

    msg
}