//! A small, dependency-free MD5 (RFC 1321). Gravatar's URL scheme is hard-wired to the MD5 of the lowercased,
//! trimmed email address, and nothing else in the workspace needs a hash like it.

/// Per-round left-rotation amounts (RFC 1321 section 3.4).
const SHIFT_AMOUNTS: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5,
    9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6,
    10, 15, 21, 6, 10, 15, 21,
];

/// The sine-derived additive constants K[i] = floor(abs(sin(i + 1)) * 2^32), as printed in RFC 1321.
const ADD_CONSTANTS: [u32; 64] = [
    0xd76a_a478,
    0xe8c7_b756,
    0x2420_70db,
    0xc1bd_ceee,
    0xf57c_0faf,
    0x4787_c62a,
    0xa830_4613,
    0xfd46_9501,
    0x6980_98d8,
    0x8b44_f7af,
    0xffff_5bb1,
    0x895c_d7be,
    0x6b90_1122,
    0xfd98_7193,
    0xa679_438e,
    0x49b4_0821,
    0xf61e_2562,
    0xc040_b340,
    0x265e_5a51,
    0xe9b6_c7aa,
    0xd62f_105d,
    0x0244_1453,
    0xd8a1_e681,
    0xe7d3_fbc8,
    0x21e1_cde6,
    0xc337_07d6,
    0xf4d5_0d87,
    0x455a_14ed,
    0xa9e3_e905,
    0xfcef_a3f8,
    0x676f_02d9,
    0x8d2a_4c8a,
    0xfffa_3942,
    0x8771_f681,
    0x6d9d_6122,
    0xfde5_380c,
    0xa4be_ea44,
    0x4bde_cfa9,
    0xf6bb_4b60,
    0xbebf_bc70,
    0x289b_7ec6,
    0xeaa1_27fa,
    0xd4ef_3085,
    0x0488_1d05,
    0xd9d4_d039,
    0xe6db_99e5,
    0x1fa2_7cf8,
    0xc4ac_5665,
    0xf429_2244,
    0x432a_ff97,
    0xab94_23a7,
    0xfc93_a039,
    0x655b_59c3,
    0x8f0c_cc92,
    0xffef_f47d,
    0x8584_5dd1,
    0x6fa8_7e4f,
    0xfe2c_e6e0,
    0xa301_4314,
    0x4e08_11a1,
    0xf753_7e82,
    0xbd3a_f235,
    0x2ad7_d2bb,
    0xeb86_d391,
];

/// UTF-8 encodes `text`, then pads it to a multiple of 64 bytes (a 0x80 byte, zeros, the bit length as 64-bit LE).
fn padded_bytes(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    // 1. The bit length counts the message before padding
    let bit_length = (bytes.len() as u64).wrapping_mul(8);
    // 2. One 0x80 byte, then zeros until 8 bytes short of a full block
    bytes.push(0x80);
    while bytes.len() % 64 != 56 {
        bytes.push(0);
    }
    // 3. The length as a 64-bit little-endian integer
    bytes.extend_from_slice(&bit_length.to_le_bytes());
    bytes
}

/// The MD5 hex digest of `text` (lowercase hex, no prefix), for Gravatar URL hashes.
pub fn md5_hex(text: &str) -> String {
    let bytes = padded_bytes(text);
    let (mut a0, mut b0, mut c0, mut d0) =
        (0x6745_2301_u32, 0xefcd_ab89_u32, 0x98ba_dcfe_u32, 0x1032_5476_u32);
    for block in bytes.chunks_exact(64) {
        // 1. Sixteen little-endian 32-bit words per block
        let mut words = [0_u32; 16];
        for (word, quad) in words.iter_mut().zip(block.chunks_exact(4)) {
            *word = u32::from_le_bytes([quad[0], quad[1], quad[2], quad[3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        // 2. Sixty-four rounds in four groups of sixteen, each with its own mixing function and word order
        for round in 0..64_usize {
            let (f, g) = match round / 16 {
                0 => ((b & c) | (!b & d), round),
                1 => ((d & b) | (!d & c), (5 * round + 1) % 16),
                2 => (b ^ c ^ d, (3 * round + 5) % 16),
                _ => (c ^ (b | !d), (7 * round) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a
                .wrapping_add(f)
                .wrapping_add(ADD_CONSTANTS[round])
                .wrapping_add(words[g]);
            b = b.wrapping_add(sum.rotate_left(SHIFT_AMOUNTS[round]));
            a = temp;
        }
        // 3. Fold the block's result into the running state
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    // 4. The digest is the four state words in little-endian byte order, as hex
    [a0, b0, c0, d0]
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
