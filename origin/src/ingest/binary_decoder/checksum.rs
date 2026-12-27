//! # Checksums
//!
//! The checksums that small firmware puts on its frames.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/binary_decoder/checksum.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`checksum()`] | fn | a [`ChecksumKind`] of some bytes |
//!
//! ## Design
//!
//! Every algorithm detects a single changed byte (it changes the sum and the
//! exclusive or, and the CRCs detect any burst of 8 bits); `sum8` and `xor8` miss
//! some changes of two bytes, which is all a one-byte checksum can promise.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChecksumKind`] |
//! | Used by | [`super::BinaryDecoder`]; the simulated binary device |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::ingest::crc32::crc32;
use crate::ingest::device::ChecksumKind;

/// Returns the checksum `kind` of `bytes`, as the integer that is stored: the
/// sum or exclusive or of the bytes for `sum8` and `xor8`, CRC-16/CCITT-FALSE
/// (initial value 0xFFFF, polynomial 0x1021), CRC-16/MODBUS (initial value
/// 0xFFFF, reflected polynomial 0xA001) or CRC-32 (IEEE 802.3, as zlib).
#[must_use]
pub fn checksum(kind: ChecksumKind, bytes: &[u8]) -> u32 {
    let each = bytes.iter().copied();
    match kind {
        ChecksumKind::Sum8 => u32::from(each.fold(0_u8, u8::wrapping_add)),
        ChecksumKind::Xor8 => u32::from(each.fold(0_u8, |sum, byte| sum ^ byte)),
        ChecksumKind::Crc16Ccitt => u32::from(each.fold(0xFFFF_u16, |crc, byte| {
            eight_bits(crc ^ (u16::from(byte) << 8), |crc| {
                (crc << 1) ^ if crc & 0x8000 == 0 { 0 } else { 0x1021 }
            })
        })),
        ChecksumKind::Crc16Modbus => u32::from(each.fold(0xFFFF_u16, |crc, byte| {
            eight_bits(crc ^ u16::from(byte), |crc| {
                (crc >> 1) ^ if crc & 1 == 0 { 0 } else { 0xA001 }
            })
        })),
        ChecksumKind::Crc32 => crc32(0, bytes),
    }
}

/// Returns `crc` after the eight bits of a byte, each a `step`.
fn eight_bits<T>(crc: T, step: impl Fn(T) -> T) -> T {
    (0..8).fold(crc, |crc, _| step(crc))
}
