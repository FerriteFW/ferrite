pub fn recreate_crc(input: u32) -> u32 {
    let mut codeword = input;
    let mut local_codeword = input;
    let mut parity = 0u32;

    for _ in 0..21 {
        if (codeword & 0x8000_0000) != 0 {
            codeword ^= 0xED20_0000;
        }
        codeword <<= 1;
    }

    local_codeword |= codeword >> 21;

    let mut tmp = local_codeword;

    for _ in 0..32 {
        if (tmp & 0x8000_0000) != 0 {
            parity += 1;
        }
        tmp <<= 1;
    }

    if parity & 1 != 0 {
        local_codeword += 1;
    }

    local_codeword
}

pub fn validate_bch(word: u32) -> bool {
    let data = word & 0xFFFF_F800;
    recreate_crc(data) == word
}

pub fn repair_1bit(word: u32) -> Option<u32> {
    for bit in 0..31 {
        let repaired = word ^ (1u32 << bit);

        if validate_bch(repaired) {
            return Some(repaired);
        }
    }

    None
}

pub fn repair_2bit(word: u32) -> Option<u32> {
    for bit1 in 0..31 {
        for bit2 in (bit1 + 1)..31 {
            let repaired =
                word ^ (1u32 << bit1) ^ (1u32 << bit2);

            if validate_bch(repaired) {
                return Some(repaired);
            }
        }
    }

    None
}