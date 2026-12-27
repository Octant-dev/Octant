//! # The Text of a CSV File
//!
//! From the bytes of a file to its header, its rows and their cells.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/text.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `decode` | fn | the bytes as text, in UTF-8, UTF-16 or Windows-1252 |
//! | `split_header`, `rows` | fn | the header line and the body after it; the lines of the body that hold a row |
//! | `Dialect` | struct | the delimiter: finds it, splits a line at it, and reads a cell, its decimal comma included |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::text`] |
//! | Used by | [`super::import`], `layout.rs`, `parse.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::text::from_bytes;
use std::borrow::Cow;

/// Returns the text of a file: UTF-16 when it starts with a UTF-16 byte-order
/// mark (as spreadsheets save "Unicode text"), otherwise UTF-8 or Windows-1252
/// (as they save "CSV"). A byte-order mark is not part of the text.
pub(super) fn decode(bytes: &[u8]) -> Cow<'_, str> {
    match bytes {
        [0xEF, 0xBB, 0xBF, text @ ..] => from_bytes(text),
        [0xFF, 0xFE, units @ ..] => Cow::Owned(utf16(units, u16::from_le_bytes)),
        [0xFE, 0xFF, units @ ..] => Cow::Owned(utf16(units, u16::from_be_bytes)),
        _ => from_bytes(bytes),
    }
}

/// Returns the text of UTF-16 `bytes`, whose pairs `unit` reads.
fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let (pairs, _) = bytes.as_chunks();
    char::decode_utf16(pairs.iter().map(|pair| unit(*pair)))
        .map(|character| character.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// Splits `text` into its header line and everything after it, skipping the
/// empty and `#` comment lines before the header.
pub(super) fn split_header(text: &str) -> Option<(&str, &str)> {
    let mut rest = text;
    while !rest.is_empty() {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        let content = line.trim();
        if !content.is_empty() && !content.starts_with('#') {
            return Some((line, after));
        }
        rest = after;
    }
    None
}

/// Returns the lines of `body` that hold a row.
pub(super) fn rows(body: &str) -> impl Iterator<Item = &str> {
    body.lines().filter(|line| !line.trim().is_empty())
}

/// How a file writes its rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Dialect {
    /// What stands between two cells: a comma, a semicolon or a tab.
    delimiter: char,
}

impl Dialect {
    /// Returns the dialect of the file with this `header`: the delimiter that
    /// occurs most often in it outside double quotes; on a tie, the first of
    /// `,` `;` tab.
    pub(super) fn of(header: &str) -> Self {
        const CANDIDATES: [char; 3] = [',', ';', '\t'];
        let mut counts = [0_usize; CANDIDATES.len()];
        let mut quoted = false;
        // Whether nothing but spaces and a quoted part came since the last one.
        let mut starts = true;
        for character in header.chars() {
            if character == '"' && (quoted || starts) {
                // `""` inside quotes toggles twice, so it stays quoted.
                quoted = !quoted;
            } else if !quoted {
                starts = CANDIDATES.contains(&character) || (starts && character.is_whitespace());
                for (count, candidate) in counts.iter_mut().zip(CANDIDATES) {
                    *count += usize::from(character == candidate);
                }
            }
        }
        // The last of equals is the most: from the back, that is the first.
        let counted = CANDIDATES.into_iter().zip(counts).rev();
        let most = counted.max_by_key(|(_, count)| *count);
        Self {
            delimiter: most.map_or(',', |(candidate, _)| candidate),
        }
    }

    /// Splits one line into `fields`, honoring double quotes around a field
    /// (`""` escapes a quote). A quote after the start of a field that is not
    /// in quotes is a character as any other: `5" pipe`. `fields` is used again for every line, so that a line costs no
    /// allocation.
    pub(super) fn split<'a>(self, line: &'a str, fields: &mut Vec<Cow<'a, str>>) {
        fields.clear();
        if !line.contains('"') {
            fields.extend(line.split(self.delimiter).map(Cow::Borrowed));
            return;
        }
        let mut field = String::new();
        let mut quoted = false;
        let mut characters = line.chars().peekable();
        while let Some(character) = characters.next() {
            match character {
                '"' if quoted && characters.next_if_eq(&'"').is_some() => field.push('"'),
                '"' if quoted || field.trim().is_empty() => quoted = !quoted,
                c if !quoted && c == self.delimiter => {
                    fields.push(Cow::Owned(std::mem::take(&mut field)));
                }
                c => field.push(c),
            }
        }
        fields.push(Cow::Owned(field));
    }

    /// Returns the cell in `field`: without the spaces around it, and with a
    /// decimal comma read as a point (`-1,25` is `-1.25`).
    ///
    /// Only where another character than a comma stands between two cells, as
    /// spreadsheets write numbers in much of Europe (`1,25;3,5`), and only in a
    /// cell that is a number written that way: text keeps its commas.
    pub(super) fn cell(self, field: &str) -> Cow<'_, str> {
        let cell = field.trim();
        if self.delimiter != ',' && cell.bytes().filter(|&byte| byte == b',').count() == 1 {
            let pointed = cell.replace(',', ".");
            if pointed.parse::<f64>().is_ok() {
                return Cow::Owned(pointed);
            }
        }
        Cow::Borrowed(cell)
    }
}
