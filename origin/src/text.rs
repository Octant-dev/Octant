//! # Text from Bytes
//!
//! Reads the text that a file or a device wrote, in UTF-8 or in the older
//! encoding of Windows.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/text.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `from_bytes` | fn | the text in some bytes, whichever of the two encodings they are in |
//!
//! ## Design
//!
//! A spreadsheet on Windows saves "CSV" in Windows-1252, and firmware often holds
//! its strings in it, so that the `°` of `temp [°C]` is one byte, which is not
//! UTF-8. Such a byte is read as the character it is there. This is decided for
//! each byte, not for the whole text: a UTF-8 text with one byte damaged on its way
//! keeps all its other characters.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | [`crate::csv`], [`crate::ingest::line_decoder`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::borrow::Cow;

/// The characters of the bytes `0x80` to `0x9F` in Windows-1252, five of which
/// it does not use.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}', 'Ž',
    '\u{FFFD}', '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{FFFD}',
    'ž', 'Ÿ',
];

/// Returns the text in `bytes`: UTF-8, in which each byte that is not is read as
/// Windows-1252.
pub(crate) fn from_bytes(bytes: &[u8]) -> Cow<'_, str> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let mut text = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        text.extend(chunk.invalid().iter().map(|&byte| windows_1252(byte)));
    }
    Cow::Owned(text)
}

/// Returns the character that `byte` is in Windows-1252: that of the same
/// number, but for `0x80` to `0x9F`.
fn windows_1252(byte: u8) -> char {
    match byte {
        0x80..=0x9F => WINDOWS_1252[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_byte_that_is_not_utf_8_is_read_as_windows_1252() {
        assert_eq!(from_bytes(b"temp [\xB0C]"), "temp [°C]");
        assert_eq!(
            from_bytes(b"t [\xB5s],\x80,\x9F,\x81"),
            "t [µs],€,Ÿ,\u{FFFD}"
        );
    }

    #[test]
    fn a_damaged_byte_leaves_the_rest_of_a_utf_8_text_as_it_is() {
        let mut bytes = "a °C, b µs, 開".as_bytes().to_vec();
        bytes[0] = 0xE9;
        assert_eq!(from_bytes(&bytes), "é °C, b µs, 開");
        bytes.pop();
        assert_eq!(
            from_bytes(&bytes),
            "é °C, b µs, é–",
            "a character cut short"
        );
    }

    proptest! {
        /// Text in UTF-8 is that text, and takes no memory.
        #[test]
        fn utf_8_is_itself(text in ".{0,40}") {
            prop_assert!(matches!(from_bytes(text.as_bytes()), Cow::Borrowed(same) if same == text));
        }

        /// Any bytes are some text, never longer than one character a byte.
        #[test]
        fn any_bytes_are_text(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
            prop_assert!(from_bytes(&bytes).chars().count() <= bytes.len());
        }
    }
}
