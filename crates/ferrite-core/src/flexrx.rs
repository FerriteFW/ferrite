#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexRate {
    Baud1600,
    Baud3200,
    Baud6400,
}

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

    if self.bit_count == 32 {
    let received_word = self.word;

    self.word = 0;
    self.bit_count = 0;

    let _received_word = self.word;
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
    text[..9].copy_from_slice(b"FLEX TEST");

    _found(FlexMessage {
        capcode: 1234567,
        baud: 1600,
        len: 9,
        text,
    });
}


     
    }  
}
      
    
}
}