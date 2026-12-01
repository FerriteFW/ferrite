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
}

impl FlexRx {
    pub fn new(rate: FlexRate) -> Self {
        Self { rate }
    }
}
