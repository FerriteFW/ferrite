use crate::flex_bch::{
    validate_bch,
    repair_1bit,
    repair_2bit,
};

use crate::flex_fiw::decode_fiw;
use crate::flex_biw::decode_biw;
use crate::flex_alpha::decode_alpha_words;
use crate::flex_vector::{
    decode_short_address,
    decode_vector,
};


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexRate {
    Baud1600,
    Baud3200,
    Baud6400,
}
const FLEX_SYNC_MARKER: u32 = 0xA6C6AAAA;

#[derive(Clone, Debug)]
pub struct FlexMessage {
    pub capcode: u32,
    pub baud: u16,
    pub len: u16,
    pub text: [u8; 256],
}

pub struct FlexRx {
    rate: FlexRate,
    synced: bool,
    bit_count: u32,
    sync_word: u32,
    word: u32,
    words: [u32; 16],
    word_pos: usize,
}
impl FlexRx {
    pub fn new(rate: FlexRate) -> Self {
        Self {
            rate,
            synced: false,
            bit_count: 0,
            sync_word: 0,
            word: 0,
            words: [0; 16],
            word_pos: 0,
        }
    }
    pub fn reset(&mut self) {
        self.synced = false;
        self.bit_count = 0;
    }

    pub fn rate(&self) -> FlexRate {
        self.rate
    }

   pub fn push_symbol(
    &mut self,
    sym: i8,
    mut _found: impl FnMut(FlexMessage),
)
 {
    let _ = sym;
    self.sync_word <<= 1;

if sym > 0 {
    self.sync_word |= 1;
}
self.word <<= 1;

if sym > 0 {
    self.word |= 1;
}

self.bit_count += 1;

if self.bit_count != 32 {
    return;
}

let mut word = self.word;

self.word = 0;
self.bit_count = 0;

word = if validate_bch(word) {
    word

} else if let Some(w) = repair_1bit(word) {
    w
} else if let Some(w) = repair_2bit(word) {
    w
} else {
    return;
};



if (word ^ FLEX_SYNC_MARKER).count_ones() <= 4 {
    self.synced = true;
    self.word_pos = 0;
    return;
}

if !self.synced {
    return;
}

self.words[self.word_pos] = word;
self.word_pos = (self.word_pos + 1) % self.words.len();

            if self.word_pos == self.words.len() - 1 {
            let block = &self.words;

            let mut non_zero = 0;

            for word in block {
                if *word != 0 {
                    non_zero += 1;
                }
            }

            if non_zero > 0 {
    let _fiw = decode_fiw(block[0]);
    let _biw = decode_biw(block[1]);

    let capcode = decode_short_address(block[2]);

    let vector = decode_vector(block[3], capcode);

    let start = vector.start as usize;

    let alpha = if start < block.len() {
        decode_alpha_words(&block[start..])
    } else {
        decode_alpha_words(block)
    };

    let mut text = [0u8; 256];


let copy_len = alpha.len.min(255);

text[..copy_len].copy_from_slice(&alpha.text[..copy_len]);

_found(FlexMessage {
    capcode,
    baud: 1600,
    len: copy_len as u16,
    text,
});

    
            }
        }
    }
}
      
    

