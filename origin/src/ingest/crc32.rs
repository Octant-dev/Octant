//! # CRC-32
//!
//! The checksum of the frames of a recording, and of a device whose file says
//! `crc32`: IEEE 802.3, as in zip and PNG.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/crc32.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `crc32` | fn | the checksum of some bytes, going on from that of the bytes before them |
//!
//! ## Design
//!
//! Eight bytes are taken at a time, each from a table of its own (the *slicing*
//! method): reading and writing a recording is mostly this checksum, and a byte at
//! a time took three quarters of the time.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | [`super::recording`], [`super::binary_decoder`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

/// The checksum's polynomial, its bits reversed.
const POLYNOMIAL: u32 = 0xEDB8_8320;

/// `TABLES[n][byte]` is what `byte` adds to a checksum when `n` more bytes
/// follow it.
static TABLES: [[u32; 256]; 8] = tables();

/// Makes [`TABLES`].
const fn tables() -> [[u32; 256]; 8] {
    let mut tables = [[0_u32; 256]; 8];
    let mut byte = 0_u32;
    while byte < 256 {
        let mut value = byte;
        let mut bit = 0;
        while bit < 8 {
            value = (value >> 1) ^ if value & 1 == 1 { POLYNOMIAL } else { 0 };
            bit += 1;
        }
        tables[0][byte as usize] = value;
        byte += 1;
    }
    let mut after = 1;
    while after < 8 {
        let mut byte = 0;
        while byte < 256 {
            let value = tables[after - 1][byte];
            tables[after][byte] = (value >> 8) ^ tables[0][(value & 0xFF) as usize];
            byte += 1;
        }
        after += 1;
    }
    tables
}

/// Returns the CRC-32 (IEEE 802.3, the one of zip and PNG) of `bytes`, with
/// `crc` the checksum of what came before them (`0` for nothing).
pub(crate) fn crc32(crc: u32, bytes: &[u8]) -> u32 {
    let (eights, rest) = bytes.as_chunks::<8>();
    let mut value = !crc;
    for &[a, b, c, d, e, f, g, h] in eights {
        let [a, b, c, d] = (value ^ u32::from_le_bytes([a, b, c, d])).to_le_bytes();
        value = 0;
        for (table, byte) in TABLES.iter().rev().zip([a, b, c, d, e, f, g, h]) {
            value ^= table[usize::from(byte)];
        }
    }
    for &byte in rest {
        let [low, ..] = value.to_le_bytes();
        value = (value >> 8) ^ TABLES[0][usize::from(low ^ byte)];
    }
    !value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_of_the_standard_test_vector() {
        assert_eq!(crc32(0, b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(0, b""), 0);
    }

    #[test]
    fn a_checksum_taken_in_pieces_is_that_of_the_whole() {
        let bytes: Vec<u8> = (0..=255).chain((0..100).rev()).collect();
        // The definition, a bit at a time.
        let slow = !bytes.iter().fold(!0_u32, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                (crc >> 1) ^ if crc & 1 == 1 { POLYNOMIAL } else { 0 }
            })
        });
        for cut in 0..=bytes.len() {
            let (first, second) = bytes.split_at(cut);
            assert_eq!(crc32(crc32(0, first), second), slow, "cut at {cut}");
        }
    }
}
