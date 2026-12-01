#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexRate {
    Baud1600,
    Baud3200,
    Baud6400,
}

/// Motorola FLEX frame sync marker.
const FLEX_SYNC_MARKER: u32 = 0xA6C6AAAA;

#[derive(Clone, Debug)]
pub struct FlexMessage {

    pub capcode: u32,
    pub baud: u16,
    pub len: u16,
    pub text: [u8; 256],   
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Hunt,
    Synced,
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

    if self.bit_count == 32 {
    let received_word = self.word;

    self.word = 0;
    self.bit_count = 0;

   if (received_word ^ FLEX_SYNC_MARKER).count_ones() <= 4 {
    self.synced = true;
    self.word_pos = 0;
    return;
}

if !self.synced {
    return;
}
    ;
    self.word = 0;
    self.bit_count = 0;

    self.words[self.word_pos] = received_word;
    self.word_pos = (self.word_pos + 1) % self.words.len();
      if self.word_pos == self.words.len() - 1 {
        let block = &self.words;
        for word in block {
        let _ = word;
}
        let mut non_zero = 0;

for word in block {
    if *word != 0 {
        non_zero += 1;
    }
}

if non_zero > 0 {
    let mut text = [0u8; 256];
    
text[..7].copy_from_slice(b"SYNC OK");

let n = 7;
    
    _found(FlexMessage {
        capcode: 0,
        baud: match self.rate {
            FlexRate::Baud1600 => 1600,
            FlexRate::Baud3200 => 3200,
            FlexRate::Baud6400 => 6400,
        },
        len: n as u16,
        text,
    });
}


     
    }  
}
      
    
}
}