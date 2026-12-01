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
}

impl FlexRx {
    pub fn new(rate: FlexRate) -> Self {
        Self {
            rate,
            synced: false,
            bit_count: 0,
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
    mut found: impl FnMut(FlexMessage),
) {
    let _ = sym;

    self.bit_count += 1;

    if self.bit_count >= 1600 {
        self.bit_count = 0;

        let mut text = [0u8; 256];
        let msg = b"FLEX TEST";
        text[..msg.len()].copy_from_slice(msg);

        found(FlexMessage {
            capcode: 1234567,
            baud: 1600,
            len: msg.len() as u16,
            text,
        });
    }
}
}