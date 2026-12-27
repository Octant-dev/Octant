//! # Terminal
//!
//! The model of a live source's terminal: the raw lines the framer cut, as
//! text with the bytes that are not text shown as `\xNN`, the last 10 000 of
//! them, with a pause, a clear, a counter of lines the feed dropped, the state
//! of a capture to a file if one runs, the history of the last 20 sends and the
//! result of the last; and the pure parts of sending: the line ending and the
//! hex text.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/terminal.rs` | State | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Terminal`] | struct | the lines, pause, counters, the capture's state, history and the last result |
//! | [`CaptureStatus`] | struct | the file a capture writes, and how many lines and bytes it has, and how many it could not take |
//! | [`file_line`] | fn | one line as a file holds it: nanoseconds, a tab, `refused` or nothing, a tab, the text; Save and a capture write it |
//! | [`LineEnding`] | enum | none, LF, CR or CR LF, added to a text send |
//! | [`parse_hex`], [`format_hex`], [`HexError`] | fn, enum | `0A 1b ff` to bytes and back; spaces optional, an odd digit or a non-digit refused |
//! | [`escape`] | fn | a line's bytes as text, the bytes that are not text as `\xNN` |
//! | [`KEPT_LINES`], [`HISTORY`] | const | 10 000 lines, 20 sends |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::Timestamp`; [`super::LiveId`], [`super::LiveKind`] |
//! | Used by | [`super::AppState`] (holds it), [`crate::live`] (feeds it), the terminal panel |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{LiveId, LiveKind};
use octant_origin::Timestamp;
use std::collections::VecDeque;
use std::fmt::{self, Write as _};

/// The terminal keeps this many lines: the last ones.
pub(crate) const KEPT_LINES: usize = 10_000;

/// The sends remembered.
pub(crate) const HISTORY: usize = 20;

/// What a capture to a file has done, for the bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CaptureStatus {
    /// The file's name.
    pub(crate) file: String,
    /// Lines written or waiting to be.
    pub(crate) lines: u64,
    /// Bytes of them.
    pub(crate) bytes: u64,
    /// Lines the capture had no room for.
    pub(crate) not_captured: u64,
}

/// Returns one line as a file holds it: the arrival in nanoseconds since 1970,
/// a tab, `refused` or nothing, a tab, the text, and a line end.
pub(crate) fn file_line(time: Timestamp, refused: bool, text: &str) -> String {
    format!(
        "{}\t{}\t{text}\n",
        time.as_nanos(),
        if refused { "refused" } else { "" }
    )
}

/// What a text send ends with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LineEnding {
    /// Nothing.
    None,
    /// A line feed.
    #[default]
    Lf,
    /// A carriage return.
    Cr,
    /// A carriage return and a line feed.
    CrLf,
}

impl LineEnding {
    /// The choices, in the order they are offered.
    pub(crate) const ALL: [Self; 4] = [Self::None, Self::Lf, Self::Cr, Self::CrLf];

    /// Returns the bytes of the ending.
    pub(crate) fn bytes(self) -> &'static [u8] {
        match self {
            Self::None => b"",
            Self::Lf => b"\n",
            Self::Cr => b"\r",
            Self::CrLf => b"\r\n",
        }
    }

    /// Returns the ending in words, for the choice.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::None => "No ending",
            Self::Lf => "LF",
            Self::Cr => "CR",
            Self::CrLf => "CR LF",
        }
    }

    /// Returns `text` as bytes with this ending.
    pub(crate) fn apply(self, text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.extend_from_slice(self.bytes());
        bytes
    }
}

/// Why a hex text is not bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HexError {
    /// A character that is not a hex digit or a space, at this position.
    NotHex(usize),
    /// A byte written with one digit, or a lone digit at the end.
    OddDigits,
    /// Nothing to send.
    Empty,
}

impl fmt::Display for HexError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotHex(at) => write!(formatter, "not a hex digit at character {}", at + 1),
            Self::OddDigits => formatter.write_str("a byte needs two hex digits"),
            Self::Empty => formatter.write_str("nothing to send"),
        }
    }
}

/// Reads `0A 1b ff` (or `0A1bff`, spaces optional anywhere between digits
/// that make a byte) as bytes.
///
/// # Errors
///
/// [`HexError::NotHex`] for another character, [`HexError::OddDigits`] when a
/// space splits a byte or the digits are odd in number, [`HexError::Empty`]
/// for no digit at all.
pub(crate) fn parse_hex(text: &str) -> Result<Vec<u8>, HexError> {
    let mut bytes = Vec::new();
    let mut high: Option<u8> = None;
    for (at, character) in text.chars().enumerate() {
        if character == ' ' || character == '\t' {
            // A space may not split a byte.
            if high.is_some() {
                return Err(HexError::OddDigits);
            }
            continue;
        }
        let digit = character
            .to_digit(16)
            .and_then(|digit| u8::try_from(digit).ok())
            .ok_or(HexError::NotHex(at))?;
        match high.take() {
            Some(high) => bytes.push(high << 4 | digit),
            None => high = Some(digit),
        }
    }
    if high.is_some() {
        return Err(HexError::OddDigits);
    }
    if bytes.is_empty() {
        return Err(HexError::Empty);
    }
    Ok(bytes)
}

/// Writes `bytes` as `0A 1B FF`.
pub(crate) fn format_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Returns a line's bytes as text: what is UTF-8 stays, except control
/// characters other than a tab, and every byte that is not UTF-8 (or is a
/// control character) is `\xNN`.
pub(crate) fn escape(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    let mut rest = bytes;
    while !rest.is_empty() {
        let (valid, after) = match std::str::from_utf8(rest) {
            Ok(valid) => (valid, &rest[rest.len()..]),
            Err(error) => {
                let (valid, after) = rest.split_at(error.valid_up_to());
                (std::str::from_utf8(valid).unwrap_or(""), after)
            }
        };
        for character in valid.chars() {
            if character.is_control() && character != '\t' {
                let mut buffer = [0_u8; 4];
                for byte in character.encode_utf8(&mut buffer).bytes() {
                    let _ = write!(text, "\\x{byte:02X}");
                }
            } else {
                text.push(character);
            }
        }
        // The first byte of what could not be read, if any.
        match after.split_first() {
            Some((byte, tail)) => {
                let _ = write!(text, "\\x{byte:02X}");
                rest = tail;
            }
            None => break,
        }
    }
    text
}

/// One line of the terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TerminalLine {
    /// When it arrived.
    pub(crate) time: Timestamp,
    /// Its text, with `\xNN` for bytes that are not text.
    pub(crate) text: String,
    /// Whether the decoder refused it.
    pub(crate) refused: bool,
}

/// The result of one send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SendResult {
    /// The bytes written.
    pub(crate) bytes: usize,
    /// What went wrong, if something did.
    pub(crate) error: Option<String>,
}

/// A live source's terminal.
#[derive(Clone, Debug)]
pub(crate) struct Terminal {
    /// The name of the source.
    pub(crate) source: String,
    /// Its latest connection.
    pub(crate) connection: LiveId,
    /// The kind of transport: a serial port and a TCP connection can be sent to.
    pub(crate) kind: LiveKind,
    /// Whether the view has stopped scrolling (the buffer still fills).
    pub(crate) paused: bool,
    /// Whether the terminal is in a window of its own, not in the dock. Never
    /// saved.
    pub(crate) popped: bool,
    /// The capture to a file that runs, if one does.
    pub(crate) capture: Option<CaptureStatus>,
    /// Lines the feed had no room for.
    pub(crate) dropped: u64,
    /// The lines, oldest first.
    lines: VecDeque<TerminalLine>,
    /// The bytes of text the lines hold.
    held: usize,
    /// The last [`HISTORY`] sends, as typed, newest last.
    pub(crate) history: VecDeque<String>,
    /// The result of the last send.
    pub(crate) last_result: Option<SendResult>,
}

impl Terminal {
    /// Opens the terminal of `source`.
    pub(crate) fn new(source: String, connection: LiveId, kind: LiveKind) -> Self {
        Self {
            source,
            connection,
            kind,
            paused: false,
            popped: false,
            capture: None,
            dropped: 0,
            lines: VecDeque::new(),
            held: 0,
            history: VecDeque::new(),
            last_result: None,
        }
    }

    /// Returns the lines kept, oldest first.
    pub(crate) fn lines(&self) -> &VecDeque<TerminalLine> {
        &self.lines
    }

    /// Returns the bytes of text held.
    pub(crate) fn held_bytes(&self) -> usize {
        self.held
    }

    /// Adds `lines` (a time, the bytes, whether refused), keeping the last
    /// [`KEPT_LINES`].
    pub(crate) fn push(&mut self, lines: impl IntoIterator<Item = (Timestamp, Vec<u8>, bool)>) {
        for (time, bytes, refused) in lines {
            let text = escape(&bytes);
            self.held += text.len() + 1;
            self.lines.push_back(TerminalLine {
                time,
                text,
                refused,
            });
            while self.lines.len() > KEPT_LINES {
                if let Some(old) = self.lines.pop_front() {
                    self.held -= old.text.len() + 1;
                }
            }
        }
    }

    /// Forgets the lines.
    pub(crate) fn clear(&mut self) {
        self.lines.clear();
        self.held = 0;
    }

    /// Remembers a send as typed (the oldest beyond [`HISTORY`] go; a repeat of
    /// the newest is not added again).
    pub(crate) fn remember(&mut self, typed: String) {
        if self.history.back() != Some(&typed) {
            self.history.push_back(typed);
        }
        while self.history.len() > HISTORY {
            self.history.pop_front();
        }
    }

    /// Returns the lines as the file Save… writes: one line each, with its
    /// arrival time in nanoseconds since 1970 and a mark for a refused one.
    pub(crate) fn as_file_text(&self) -> String {
        let mut text = String::with_capacity(self.held + self.lines.len() * 24);
        for line in &self.lines {
            text.push_str(&file_line(line.time, line.refused, &line.text));
        }
        text
    }
}

#[cfg(test)]
#[allow(clippy::cast_possible_wrap, reason = "test data is small")]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn at(n: i64) -> Timestamp {
        Timestamp::from_nanos(n)
    }

    fn lines(count: usize) -> impl Iterator<Item = (Timestamp, Vec<u8>, bool)> {
        (0..count).map(|n| (at(n as i64), format!("line {n}").into_bytes(), false))
    }

    fn terminal() -> Terminal {
        Terminal::new("sim".to_owned(), LiveId(0), LiveKind::Serial)
    }

    #[test]
    fn hex_is_read_with_or_without_spaces_and_in_any_case() {
        assert_eq!(parse_hex("0A 1b ff").unwrap(), [0x0A, 0x1B, 0xFF]);
        assert_eq!(parse_hex("0a1BfF").unwrap(), [0x0A, 0x1B, 0xFF]);
        assert_eq!(parse_hex("  00   FF ").unwrap(), [0x00, 0xFF]);
        assert_eq!(parse_hex("").unwrap_err(), HexError::Empty);
        assert_eq!(parse_hex("  ").unwrap_err(), HexError::Empty);
        assert_eq!(parse_hex("0G").unwrap_err(), HexError::NotHex(1));
        assert_eq!(
            parse_hex("0 A").unwrap_err(),
            HexError::OddDigits,
            "a space splits a byte"
        );
        assert_eq!(parse_hex("ABC").unwrap_err(), HexError::OddDigits);
        assert_eq!(parse_hex("0x10").unwrap_err(), HexError::NotHex(1));
        assert_eq!(parse_hex("1,2").unwrap_err(), HexError::NotHex(1));
    }

    proptest! {
        #[test]
        fn any_bytes_formatted_as_hex_parse_back_to_the_same_bytes(
            bytes in proptest::collection::vec(any::<u8>(), 1..64),
        ) {
            prop_assert_eq!(parse_hex(&format_hex(&bytes)).unwrap(), bytes.clone());
            let unspaced: String = format_hex(&bytes).split(' ').collect();
            prop_assert_eq!(parse_hex(&unspaced).unwrap(), bytes);
        }

        #[test]
        fn text_that_is_not_hex_is_refused(text in "[^0-9a-fA-F \\t]{1,8}") {
            prop_assert!(parse_hex(&text).is_err());
        }
    }

    #[test]
    fn the_line_ending_is_added_to_a_text_send() {
        assert_eq!(LineEnding::None.apply("AT"), b"AT");
        assert_eq!(LineEnding::Lf.apply("AT"), b"AT\n");
        assert_eq!(LineEnding::Cr.apply("AT"), b"AT\r");
        assert_eq!(LineEnding::CrLf.apply("AT"), b"AT\r\n");
        assert_eq!(LineEnding::ALL.len(), 4);
    }

    #[test]
    fn bytes_that_are_not_text_show_as_hex_escapes() {
        assert_eq!(escape(b"plain, 12.5"), "plain, 12.5");
        assert_eq!(escape(&[b'a', 0xFF, b'b']), "a\\xFFb");
        assert_eq!(escape("température".as_bytes()), "température");
        assert_eq!(escape(&[0x00, 0x1B, b'x']), "\\x00\\x1Bx");
        assert_eq!(escape(&[0xE2, 0x82]), "\\xE2\\x82", "a cut character");
        assert_eq!(escape(b"a\tb"), "a\tb");
    }

    #[test]
    fn the_terminal_keeps_exactly_the_last_10_000_lines() {
        let mut terminal = terminal();
        terminal.push(lines(25_000));
        assert_eq!(terminal.lines().len(), KEPT_LINES);
        assert_eq!(terminal.lines().front().unwrap().text, "line 15000");
        assert_eq!(terminal.lines().back().unwrap().text, "line 24999");
        let held: usize = terminal
            .lines()
            .iter()
            .map(|line| line.text.len() + 1)
            .sum();
        assert_eq!(terminal.held_bytes(), held);
        terminal.clear();
        assert!(terminal.lines().is_empty() && terminal.held_bytes() == 0);
    }

    #[test]
    fn the_history_keeps_the_last_20_and_not_a_repeat() {
        let mut terminal = terminal();
        for n in 0..30 {
            terminal.remember(format!("AT{n}"));
        }
        terminal.remember("AT29".to_owned());
        assert_eq!(terminal.history.len(), HISTORY);
        assert_eq!(terminal.history.front().unwrap(), "AT10");
        assert_eq!(terminal.history.back().unwrap(), "AT29");
    }

    #[test]
    fn the_file_text_has_the_time_a_mark_for_a_refused_line_and_the_text() {
        let mut terminal = terminal();
        terminal.push([
            (at(5), b"1,2".to_vec(), false),
            (at(6), vec![0xFF, b'?'], true),
        ]);
        assert_eq!(terminal.as_file_text(), "5\t\t1,2\n6\trefused\t\\xFF?\n");
    }
}
