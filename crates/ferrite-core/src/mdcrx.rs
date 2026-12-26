//! MDC1200 heard: 1200-baud FFSK (1200/1800 Hz) signalling, kept for
//! the slot's card where it takes the state word's place ("MDC 1234" or "MDC E 1234"), just as DTMF heard does.
//! Once the carrier is gone the ID stays [`HOLD_MS`], then clears.
//!
//! Frame layout (public MDC1200 specification):
//! - Preamble: alternating 1/0 bits (`0x55`, steady 1800 Hz after XOR precoding).
//! - 40-bit sync word in the data domain: `0x07, 0x09, 0x2A, 0x44, 0x6F` (MSB-first).
//! - After XOR differential precoding, the last 32 bits of sync on air are `0x8D, 0xBF, 0x66, 0x58`
//!   ([`SYNC_WIRE`]).
//! - 112 encoded bits (14 bytes): 7 data bytes (`op, arg, id_hi, id_lo, crc_lo, crc_hi, 0x00`) plus
//!   7 systematic rate-1/2 K=7 convolutional ECC bytes (`1 + D^2 + D^5 + D^6`), column-interleaved over a 16×7 grid
//!   and XOR-precoded.

/// Shown this long after the last packet once the slot's carrier has gone (same as DTMF).
pub const HOLD_MS: u32 = 5000;

/// Standard 40-bit MDC1200 sync word in the data domain (MSB-first).
pub const SYNC_DATA: [u8; 5] = [0x07, 0x09, 0x2A, 0x44, 0x6F];
/// The leading 0x55 ends in a one. Each sync bit is XORed with its preceding data bit.
pub(crate) const SYNC_TONES: [u8; 5] = {
    let mut tones = [0; 5];
    let mut prev = 1;
    let mut i = 0;
    while i < SYNC_DATA.len() {
        let b = SYNC_DATA[i];
        tones[i] = b ^ (b >> 1) ^ (prev << 7);
        prev = b & 1;
        i += 1;
    }
    tones
};
const LAST_SYNC_BIT: u8 = SYNC_DATA[4] & 1;
/// Last 32 bits of the XOR-precoded sync word (1 = 1800 Hz, 0 = 1200 Hz).
pub const SYNC_WIRE: [u8; 4] = [SYNC_TONES[1], SYNC_TONES[2], SYNC_TONES[3], SYNC_TONES[4]];
/// One MDC1200 data block after sync: 112 bits (14 bytes).
pub const PACKET_BYTES: usize = 14;
/// Common MDC1200 opcodes.
pub const OP_EMERGENCY: u8 = 0x00;
pub const OP_PTT_ID: u8 = 0x01;
/// Sentinel opcode used in [`Heard::NONE`] (not a valid MDC1200 opcode).
const OP_NONE: u8 = 0xFF;

/// A decoded single-packet MDC1200 frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Packet {
    pub op: u8,
    pub arg: u8,
    pub id: u16,
}

/// A slot's last heard MDC1200 packet, kept compact (4 bytes) in `SlotLive`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Heard {
    pub id: u16,
    pub op: u8,
    pub arg: u8,
}

impl Default for Heard {
    fn default() -> Self {
        Self::NONE
    }
}

impl Heard {
    pub const NONE: Heard = Heard { id: 0, op: OP_NONE, arg: 0 };

    pub const fn is_empty(&self) -> bool {
        self.op == OP_NONE
    }

    pub const fn from_packet(p: Packet) -> Self {
        Heard { id: p.id, op: p.op, arg: p.arg }
    }

    /// Formats the card label into `out` ("MDC 1234" or "MDC E 1234") and returns its length.
    pub fn format(&self, out: &mut [u8; 16]) -> usize {
        if self.is_empty() {
            return 0;
        }
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let prefix: &[u8] = if self.op == OP_EMERGENCY { b"MDC E " } else { b"MDC " };
        let n = prefix.len();
        out[..n].copy_from_slice(prefix);
        out[n] = HEX[(self.id >> 12 & 0xF) as usize];
        out[n + 1] = HEX[(self.id >> 8 & 0xF) as usize];
        out[n + 2] = HEX[(self.id >> 4 & 0xF) as usize];
        out[n + 3] = HEX[(self.id & 0xF) as usize];
        n + 4
    }
}

/// A slot's heard MDC1200 state and timestamp: the Radio task keeps one per slot and publishes [`Track::heard`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Track {
    pub heard: Heard,
    at: u32,
    frequency: u32,
}

impl Track {
    pub const NEW: Track = Track { heard: Heard::NONE, at: 0, frequency: 0 };

    /// A valid packet decoded at `now` (ms).
    pub fn packet(&mut self, p: Packet, now: u32, frequency: u32) {
        self.heard = Heard::from_packet(p);
        self.at = now;
        self.frequency = frequency;
    }

    /// Clear on retune, or after the hold expires and the carrier drops. True if the display changed.
    pub fn tick(&mut self, now: u32, carrier: bool, frequency: u32) -> bool {
        if self.heard.is_empty() || self.frequency == frequency && (carrier || now.wrapping_sub(self.at) < HOLD_MS) {
            return false;
        }
        self.heard = Heard::NONE;
        true
    }
}

/// MDC1200 CRC-16 (reflected CCITT poly `0x8408`, init `0x0000`, final XOR `0xFFFF`) over `[op, arg, id_hi, id_lo]`.
pub fn crc16(data: &[u8; 4]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= b as u16;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0x8408;
            } else {
                crc >>= 1;
            }
        }
    }
    crc ^ 0xFFFF
}

/// Rate-1/2 K=7 systematic convolutional parity bytes for 7 data bytes (LSB-first per byte, `1 + D^2 + D^5 + D^6`).
fn compute_ecc(data: &[u8; 7]) -> [u8; 7] {
    let mut ecc = [0u8; 7];
    let mut csr: u8 = 0;
    for i in 0..56 {
        let bit = (data[i / 8] >> (i % 8)) & 1;
        csr = ((csr << 1) | bit) & 0x7F;
        // taps 0, 2, 5, 6 -> 0b1100101 = 0x65
        let p = (csr & 0x65).count_ones() as u8 & 1;
        ecc[i / 8] |= p << (i % 8);
    }
    ecc
}

/// Threshold (majority-logic) error correction on the 56 data bits using the 56 convolutional parity bits.
fn ecc_correct(data: &mut [u8; 7], rx_ecc: &[u8; 7]) {
    let expected = compute_ecc(data);
    let mut syn = [0u8; 7];
    for i in 0..7 {
        syn[i] = expected[i] ^ rx_ecc[i];
    }
    let get_syn = |s: &[u8; 7], i: usize| -> u8 { (s[i / 8] >> (i % 8)) & 1 };
    let flip_syn = |s: &mut [u8; 7], i: usize| {
        s[i / 8] ^= 1 << (i % 8);
    };
    for i in 0..56 {
        let taps = [i, i + 2, i + 5, i + 6];
        let mut total = 0u8;
        let mut ones = 0u8;
        for t in taps {
            if t < 56 {
                total += 1;
                ones += get_syn(&syn, t);
            }
        }
        if ones * 2 > total {
            data[i / 8] ^= 1 << (i % 8);
            for t in taps {
                if t < 56 {
                    flip_syn(&mut syn, t);
                }
            }
        }
    }
}

/// Checks CRC-16 and extracts a [`Packet`] from the 7 deinterleaved data bytes.
fn check_packet(data: &[u8; 7]) -> Option<Packet> {
    if data[0] == OP_NONE {
        return None;
    }
    let body = [data[0], data[1], data[2], data[3]];
    let want = u16::from_le_bytes([data[4], data[5]]);
    if crc16(&body) != want {
        return None;
    }
    Some(Packet { op: data[0], arg: data[1], id: u16::from_be_bytes([data[2], data[3]]) })
}

/// The 112 logical bits fill 16 rows of 7 bits each, LSB first in each data byte. On air the columns
/// go out in turn, 16 bits at a time. Both directions use this mapping from air bit to logical bit.
fn logical_bit(k: usize) -> usize {
    (k % 16) * 7 + k / 16
}

/// Attempts to decode 14 wire bytes (MSB-first per byte) with a given tone polarity (`invert`).
pub(crate) fn decode_tones(wire: &[u8; PACKET_BYTES], invert: bool) -> Option<Packet> {
    let mut prev = LAST_SYNC_BIT;
    let mut raw = [0u8; PACKET_BYTES];
    for k in 0..PACKET_BYTES * 8 {
        let mut t = (wire[k / 8] >> (7 - (k % 8))) & 1;
        if invert {
            t ^= 1;
        }
        let d = prev ^ t;
        prev = d;
        let pos = logical_bit(k);
        raw[pos / 8] |= d << (pos % 8);
    }
    let mut data: [u8; 7] = raw[..7].try_into().unwrap();
    let ecc: [u8; 7] = raw[7..14].try_into().unwrap();
    // Fast path: clean packet without bit errors.
    if let Some(p) = check_packet(&data) {
        return Some(p);
    }
    // Retry after threshold ECC correction.
    ecc_correct(&mut data, &ecc);
    check_packet(&data)
}

/// One data and parity block as transmitted after the sync word, including differential precoding.
pub(crate) fn encode_block(p: Packet) -> [u8; PACKET_BYTES] {
    let body = [p.op, p.arg, (p.id >> 8) as u8, p.id as u8];
    let c = crc16(&body).to_le_bytes();
    let data = [body[0], body[1], body[2], body[3], c[0], c[1], 0x00];
    let ecc = compute_ecc(&data);
    let mut raw = [0u8; PACKET_BYTES];
    raw[..7].copy_from_slice(&data);
    raw[7..14].copy_from_slice(&ecc);

    let mut wire = [0u8; PACKET_BYTES];
    let mut prev = LAST_SYNC_BIT;
    for k in 0..PACKET_BYTES * 8 {
        let pos = logical_bit(k);
        let d = (raw[pos / 8] >> (pos % 8)) & 1;
        let t = d ^ prev;
        prev = d;
        wire[k / 8] |= t << (7 - (k % 8));
    }
    wire
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_wire_matches_xor_precoded_sync_data() {
        assert_eq!(SYNC_WIRE, [0x8D, 0xBF, 0x66, 0x58]);
    }

    #[test]
    fn encode_decode_roundtrip_and_polarity() {
        for p in [
            Packet { op: OP_PTT_ID, arg: 0x00, id: 0x1234 },
            Packet { op: OP_PTT_ID, arg: 0x80, id: 0xDE01 },
            Packet { op: OP_EMERGENCY, arg: 0x80, id: 0x0042 },
            Packet { op: 0x20, arg: 0x00, id: 0xABCD },
        ] {
            let wire = encode_block(p);
            assert_eq!(decode_tones(&wire, false), Some(p));
            assert_eq!(decode_tones(&wire.map(|b| !b), true), Some(p));
        }
    }

    #[test]
    fn ecc_corrects_an_isolated_data_bit_error() {
        // After differential decoding, two adjacent tone errors change just one bit. Exercise every
        // header and CRC bit so a parity-only error cannot let the fast path bypass correction.
        let p = Packet { op: OP_PTT_ID, arg: 0x00, id: 0x4567 };
        for i in 0..48 {
            let mut wire = encode_block(p);
            let k = (i % 7) * 16 + i / 7;
            for bit in [k, k + 1] {
                wire[bit / 8] ^= 0x80 >> (bit % 8);
            }
            assert_eq!(decode_tones(&wire, false), Some(p), "logical bit {i}");
        }
    }

    #[test]
    fn rejects_noise() {
        assert_eq!(decode_tones(&[0; PACKET_BYTES], false), None);
        assert_eq!(decode_tones(&[0xAA; PACKET_BYTES], false), None);
    }

    #[test]
    fn retuning_clears_old_id_even_when_new_carrier_is_open() {
        let mut t = Track::NEW;
        t.packet(Packet { op: OP_PTT_ID, arg: 0, id: 0x1234 }, 1000, 43_850_000);
        assert!(t.tick(1010, true, 43_900_000));
        assert!(t.heard.is_empty());
    }

    #[test]
    fn card_format_and_hold() {
        let mut t = Track::NEW;
        assert!(t.heard.is_empty());
        t.packet(Packet { op: OP_PTT_ID, arg: 0, id: 0x1A2B }, 1000, 43_850_000);
        let mut buf = [0u8; 16];
        let n = t.heard.format(&mut buf);
        assert_eq!(&buf[..n], b"MDC 1A2B");

        t.packet(Packet { op: OP_EMERGENCY, arg: 0x80, id: 0x0099 }, 2000, 43_850_000);
        let n = t.heard.format(&mut buf);
        assert_eq!(&buf[..n], b"MDC E 0099");

        assert!(!t.tick(2000 + HOLD_MS + 100, true, 43_850_000), "held while carrier present");
        assert!(!t.tick(2000 + HOLD_MS - 10, false, 43_850_000));
        assert!(t.tick(2000 + HOLD_MS, false, 43_850_000));
        assert!(t.heard.is_empty());
    }
}
