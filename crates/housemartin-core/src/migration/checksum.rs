//! The checksum of a migration, and the SHA-256 that makes it. SHA-256 is written here and not
//! taken from a crate, because the usual crates ask the operating system what the processor can
//! do, and the core does no input or output.

use core::fmt;

/// The checksum of a migration: the SHA-256 of its text. It is written as 64 lowercase
/// hexadecimal characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Checksum([u8; 32]);

impl Checksum {
    /// The checksum of the text of a migration.
    pub(super) fn of(text: &str) -> Self {
        Self(sha256(text.as_bytes()))
    }

    /// A checksum as the ledger writes it: exactly 64 characters, each `0` to `9` or `a` to `f`.
    pub(crate) fn from_hex(text: &str) -> Option<Self> {
        let characters: &[u8; 64] = text.as_bytes().try_into().ok()?;
        let mut checksum = [0_u8; 32];
        for (byte, [high, low]) in checksum.iter_mut().zip(characters.as_chunks::<2>().0) {
            *byte = hex_digit(*high)? * 16 + hex_digit(*low)?;
        }
        Some(Self(checksum))
    }
}

/// The value of one lowercase hexadecimal character. It is written by hand because the parsers of
/// the standard library also accept uppercase letters, and a `+` before a number.
fn hex_digit(character: u8) -> Option<u8> {
    match character {
        b'0'..=b'9' => Some(character - b'0'),
        b'a'..=b'f' => Some(character - b'a' + 10),
        _ => None,
    }
}

impl fmt::Display for Checksum {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

/// The 64 round constants of FIPS 180-4, section 4.2.2: the first 32 bits of the fractional
/// parts of the cube roots of the first 64 prime numbers.
const ROUND_CONSTANTS: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// The starting hash value of FIPS 180-4, section 5.3.3: the first 32 bits of the fractional
/// parts of the square roots of the first 8 prime numbers.
const INITIAL_HASH: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// The SHA-256 of a message, as FIPS 180-4 defines it.
fn sha256(message: &[u8]) -> [u8; 32] {
    let mut hash = INITIAL_HASH;
    let (whole_blocks, rest) = message.as_chunks::<64>();
    for block in whole_blocks {
        compress(&mut hash, block);
    }

    // FIPS 180-4, section 5.1.1: after the rest of the message come a one bit, zeros, and the
    // length of the message in bits as 8 bytes. The one bit and the length need 9 bytes, so a rest
    // of 56 bytes or more takes a second block.
    let mut padded = [0_u8; 128];
    let (last_blocks, _) = padded.split_at_mut(if rest.len() < 56 { 64 } else { 128 });
    last_blocks[..rest.len()].copy_from_slice(rest);
    last_blocks[rest.len()] = 0x80;
    let length_start = last_blocks.len() - 8;
    last_blocks[length_start..].copy_from_slice(&(message.len() as u64 * 8).to_be_bytes());
    for block in last_blocks.as_chunks::<64>().0 {
        compress(&mut hash, block);
    }

    let mut output = [0_u8; 32];
    for (bytes, word) in output.as_chunks_mut::<4>().0.iter_mut().zip(hash) {
        *bytes = word.to_be_bytes();
    }
    output
}

/// FIPS 180-4, section 6.2.2: mixes one block of 64 bytes into the hash value.
fn compress(hash: &mut [u32; 8], block: &[u8; 64]) {
    let mut schedule = [0_u32; 64];
    for (slot, bytes) in schedule.iter_mut().zip(block.as_chunks::<4>().0) {
        *slot = u32::from_be_bytes(*bytes);
    }
    for round in 16..64 {
        schedule[round] = small_sigma_1(schedule[round - 2])
            .wrapping_add(schedule[round - 7])
            .wrapping_add(small_sigma_0(schedule[round - 15]))
            .wrapping_add(schedule[round - 16]);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *hash;
    for (constant, word) in ROUND_CONSTANTS.into_iter().zip(schedule) {
        let first = h
            .wrapping_add(big_sigma_1(e))
            .wrapping_add(choose(e, f, g))
            .wrapping_add(constant)
            .wrapping_add(word);
        let second = big_sigma_0(a).wrapping_add(majority(a, b, c));
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(first);
        d = c;
        c = b;
        b = a;
        a = first.wrapping_add(second);
    }
    for (state, value) in hash.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *state = state.wrapping_add(value);
    }
}

// Keep the bodies of `choose` and `majority` in exactly this form. In this form, a change of one
// `^` to `|` gives the same value for every input, so the mutation tests skip that change by name.
// In another form, the same skip could hide a real fault.
fn choose(x: u32, y: u32, z: u32) -> u32 {
    (x & y) ^ (!x & z)
}

fn majority(x: u32, y: u32, z: u32) -> u32 {
    (x & y) ^ (x & z) ^ (y & z)
}

fn big_sigma_0(x: u32) -> u32 {
    x.rotate_right(2) ^ x.rotate_right(13) ^ x.rotate_right(22)
}

fn big_sigma_1(x: u32) -> u32 {
    x.rotate_right(6) ^ x.rotate_right(11) ^ x.rotate_right(25)
}

fn small_sigma_0(x: u32) -> u32 {
    x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3)
}

fn small_sigma_1(x: u32) -> u32 {
    x.rotate_right(17) ^ x.rotate_right(19) ^ (x >> 10)
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;
    use alloc::vec::Vec;

    use super::*;

    fn bytes_of_hex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|start| u8::from_str_radix(&hex[start..start + 2], 16).unwrap())
            .collect()
    }

    // The published test vectors of SHA-256. Their sources:
    // - FIPS 180-2, 1 August 2002, appendix B.1, B.2 and B.3. The first two, `abc` and the
    //   two-block message, are also in NIST's example document SHA256.pdf, at
    //   https://csrc.nist.gov/projects/cryptographic-standards-and-guidelines/example-values.
    // - The byte-oriented test vectors of the NIST Cryptographic Algorithm Validation Program:
    //   the file SHA256ShortMsg.rsp (CAVS 11.0, generated 15 March 2011) in
    //   https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/shs/shabytetestvectors.zip.
    //   The lengths 55, 56, 63 and 64 bytes are the ones where the padding changes shape.
    #[test]
    fn sha256_matches_the_published_test_vectors() {
        let vectors: [(Vec<u8>, &str); 9] = [
            (
                b"abc".to_vec(),
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq".to_vec(),
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
            (
                alloc::vec![b'a'; 1_000_000],
                "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
            ),
            (
                Vec::new(),
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                bytes_of_hex("d3"),
                "28969cdfa74a12c82f3bad960b0b000aca2ac329deea5c2328ebc6f2ba9802c1",
            ),
            (
                bytes_of_hex(
                    "3ebfb06db8c38d5ba037f1363e118550aad94606e26835a01af05078533cc25f2f39573c04b632f62f68c294ab31f2a3e2a1a0d8c2be51",
                ),
                "6595a2ef537a69ba8583dfbf7f5bec0ab1f93ce4c8ee1916eff44a93af5749c4",
            ),
            (
                bytes_of_hex(
                    "2d52447d1244d2ebc28650e7b05654bad35b3a68eedc7f8515306b496d75f3e73385dd1b002625024b81a02f2fd6dffb6e6d561cb7d0bd7a",
                ),
                "cfb88d6faf2de3a69d36195acec2e255e2af2b7d933997f348e09f6ce5758360",
            ),
            (
                bytes_of_hex(
                    "e2f76e97606a872e317439f1a03fcd92e632e5bd4e7cbc4e97f1afc19a16fde92d77cbe546416b51640cddb92af996534dfd81edb17c4424cf1ac4d75aceeb",
                ),
                "18041bd4665083001fba8c5411d2d748e8abbfdcdfd9218cb02b68a78e7d4c23",
            ),
            (
                bytes_of_hex(
                    "5a86b737eaea8ee976a0a24da63e7ed7eefad18a101c1211e2b3650c5187c2a8a650547208251f6d4237e661c7bf4c77f335390394c37fa1a9f9be836ac28509",
                ),
                "42e61e174fbb3897d6dd6cef3dd2802fe67b331953b06114a65c772859dfc1aa",
            ),
        ];

        for (message, expected) in vectors {
            assert_eq!(Checksum(sha256(&message)).to_string(), expected);
        }
    }
}
