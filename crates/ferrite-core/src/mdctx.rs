//! MDC1200 transmit packet encoder (1200-baud FFSK 1200/1800 Hz, Post-ID trailing burst).
//!
//! Generates the 48 kHz DAC samples for a continuous-phase burst with a 32-bit leader,
//! a 40-bit sync word, the interleaved data block and a trailing pad byte.

pub use crate::mdcrx::{crc16, OP_PTT_ID, SYNC_DATA};
use crate::mdcrx::{encode_block, Packet, PACKET_BYTES, SYNC_TONES};

/// PTT ID at release. The corresponding argument at key-up is 0x80.
pub const ARG_POST_ID: u8 = 0x00;

/// Encoded TX payload length in bytes (5 sync + 14 data + 1 pad = 20 bytes).
const TX_BYTES: usize = SYNC_TONES.len() + PACKET_BYTES + 1;

/// Default MDC1200 unit ID (`1234`).
pub const DEFAULT_ID: u16 = 0x1234;

fn tone_bytes(op: u8, arg: u8, id: u16) -> [u8; TX_BYTES] {
    let mut wire = [0u8; TX_BYTES];
    wire[..SYNC_TONES.len()].copy_from_slice(&SYNC_TONES);
    wire[SYNC_TONES.len()..TX_BYTES - 1].copy_from_slice(&encode_block(Packet { op, arg, id }));
    wire
}

/// A phase-continuous Post-ID burst for the 48 kHz DAC. The same samples can feed the transmitter or speaker.
pub struct PostIdAudio {
    wire: [u8; TX_BYTES],
    at: u16,
    phase: u32,
    amp: i16,
}

impl PostIdAudio {
    pub fn new(id: u16, amp: i16) -> Self {
        Self { wire: tone_bytes(OP_PTT_ID, ARG_POST_ID, id), at: 0, phase: 0, amp }
    }
}

impl Iterator for PostIdAudio {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        const SAMPLES_PER_BIT: u16 = (crate::audio::DAC_HZ / 1200) as u16;
        const LEADER_BITS: usize = 32;
        const LOW: u32 = udsp::trig::phase_step(1200, crate::audio::DAC_HZ as u64);
        const HIGH: u32 = udsp::trig::phase_step(1800, crate::audio::DAC_HZ as u64);
        let bit = usize::from(self.at / SAMPLES_PER_BIT);
        let high = if let Some(i) = bit.checked_sub(LEADER_BITS) {
            *self.wire.get(i / 8)? & (0x80 >> (i % 8)) != 0
        } else {
            true
        };
        let (_, sine) = udsp::trig::cos_sin_phase(self.phase);
        self.phase = self.phase.wrapping_add(if high { HIGH } else { LOW });
        self.at += 1;
        Some(((sine * i32::from(self.amp)) >> 15) as i16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mdcrx::decode_tones;

    // Independent wire vectors from the MDC1200 framing rules:
    // https://easstation.com/docs/reference/protocols/MDC1200#35-payload--14-bytes
    // Calculated with crc_hqx and bit reflection, polynomial XOR shifts, then
    // matrix transposition and differential encoding. Pin both codec directions.
    const FRAMES: [(Packet, [u8; PACKET_BYTES]); 2] = [
        (Packet { op: 0x01, arg: 0x80, id: 0x265B }, [0x51, 0xCD, 0xB6, 0x2E, 0x0F, 0xD8, 0x2B, 0x0E, 0xA7, 0x22, 0x00, 0xF0, 0x14, 0xD4]),
        (Packet { op: 0x63, arg: 0x00, id: 0x7429 }, [0x58, 0xD3, 0x51, 0xAB, 0x86, 0xCF, 0x1B, 0xB6, 0xB9, 0x2B, 0xC0, 0x77, 0xE8, 0xD8]),
    ];

    #[test]
    fn receive_reference_frames() {
        for (p, payload) in FRAMES {
            assert_eq!(decode_tones(&payload, false), Some(p));
        }
    }

    #[test]
    fn transmit_reference_frames() {
        for (p, payload) in FRAMES {
            let wire = tone_bytes(p.op, p.arg, p.id);
            assert_eq!(&wire[..5], &[0x84, 0x8D, 0xBF, 0x66, 0x58]);
            assert_eq!(&wire[5..19], &payload);
            assert_eq!(wire[19], 0);
        }
    }

    #[test]
    fn post_id_is_end_of_transmission() {
        // PTT release uses op 01, arg 00 (01 80 is key-up). CRC for 01 00 12 34 is 32C2.
        let tx = tone_bytes(OP_PTT_ID, ARG_POST_ID, 0x1234);
        assert_eq!(
            tx,
            [0x84, 0x8D, 0xBF, 0x66, 0x58, 0x4C, 0xC1, 0x8C, 0x0C, 0x03, 0xD6, 0xB5, 0x30, 0x06, 0x14, 0x14, 0xF6, 0x36, 0xF0, 0x00]
        );
    }

    #[test]
    fn software_post_id_round_trips_at_the_receive_sample_rate() {
        let samples: std::vec::Vec<_> = PostIdAudio::new(0x2234, 3900).step_by(2).collect();
        assert_eq!(samples.len(), 3840);
        let mut received = std::vec::Vec::new();
        let mut decoder = crate::mdcaudio::Decoder::new();
        for block in samples.chunks(192) {
            decoder.feed(block, |p| received.push(p));
        }
        assert_eq!(received, [Packet { op: OP_PTT_ID, arg: ARG_POST_ID, id: 0x2234 }]);
    }
}
