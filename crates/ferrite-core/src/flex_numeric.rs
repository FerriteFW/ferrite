pub const NUMERIC_TABLE: &[u8; 16] =
    b"0123456789 U -][";

pub struct FlexNumericMessage {
    pub text: [u8; 64],
    pub len: usize,
}

pub fn decode_numeric_word(mut word: u32) -> FlexNumericMessage {
    let mut msg = FlexNumericMessage {
        text: [0u8; 64],
        len: 0,
    };

    let mut digit = 0u8;
    let mut count = 4;

    for _ in 0..21 {
        digit = (digit >> 1) & 0x0f;

        if (word & 0x8000_0000) != 0 {
            digit ^= 0x08;
        }

        word <<= 1;

        count -= 1;

        if count == 0 {
            count = 4;

            let idx = digit as usize;

            if idx < NUMERIC_TABLE.len() && msg.len < msg.text.len() {
                msg.text[msg.len] = NUMERIC_TABLE[idx];
                msg.len += 1;
            }
        }
    }

    msg
}