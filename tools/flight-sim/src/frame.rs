//! # Frames
//!
//! The simulator's side of the link in `flight/computer/common/protocol.h`: writing sensor frames and cutting the computers' answers.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/frame.rs` | Flight simulator | Arturo de los Rios | 2026-12-22 |
//!
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

/// The CRC-16/CCITT-FALSE of `bytes`.
#[must_use]
pub fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xFFFF, |start, byte| {
        (0..8).fold(start ^ (u16::from(*byte) << 8), |crc, _| {
            if crc & 0x8000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x1021
            }
        })
    })
}

/// A frame being written.
pub struct Writer(Vec<u8>);

impl Writer {
    /// Starts the message `id` at `t_ms`.
    #[must_use]
    pub fn new(id: u8, t_ms: u32) -> Self {
        let mut bytes = vec![0xAA, 0x55, id];
        bytes.extend(t_ms.to_le_bytes());
        Self(bytes)
    }
    /// Adds a 32-bit number.
    #[allow(clippy::cast_possible_truncation)]
    pub fn f32(&mut self, v: f64) -> &mut Self {
        self.0.extend((v as f32).to_le_bytes());
        self
    }
    /// Adds a whole number.
    #[allow(clippy::cast_possible_truncation)]
    pub fn i32(&mut self, v: f64) -> &mut Self {
        self.0.extend((v.round() as i32).to_le_bytes());
        self
    }
    /// Adds bits.
    pub fn bits(&mut self, v: u16) -> &mut Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    /// Adds a positive number in steps of `unit`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn scaled(&mut self, v: f64, unit: f64) -> &mut Self {
        self.0.extend(((v / unit).round() as u16).to_le_bytes());
        self
    }
    /// Adds an angle in hundredths of a degree.
    #[allow(clippy::cast_possible_truncation)]
    pub fn angle(&mut self, degrees: f64) -> &mut Self {
        self.0
            .extend(((degrees * 100.0).round() as i16).to_le_bytes());
        self
    }
    /// Adds a number from -1 to 1.
    #[allow(clippy::cast_possible_truncation)]
    pub fn share(&mut self, v: f64) -> &mut Self {
        self.0.extend(((v * 32_767.0).round() as i16).to_le_bytes());
        self
    }
    /// The whole frame.
    #[must_use]
    pub fn finish(mut self) -> Vec<u8> {
        let crc = crc16(&self.0);
        self.0.extend(crc.to_le_bytes());
        self.0
    }
}

/// Reads the numbers of a frame in order.
pub struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    /// Starts after the marker, id and time.
    #[must_use]
    pub fn new(frame: &'a [u8]) -> Self {
        Self(frame.get(7..).unwrap_or(&[]))
    }
    /// The next `N` bytes; zeros past the end.
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let Some((head, rest)) = self.0.split_first_chunk::<N>() else {
            return [0; N];
        };
        self.0 = rest;
        *head
    }
    /// The next byte.
    pub fn u8(&mut self) -> u8 {
        self.take::<1>()[0]
    }
    /// The next 16 bits.
    pub fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.take())
    }
    /// The next 32 bits.
    pub fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take())
    }
    /// The next whole number.
    pub fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.take())
    }
    /// The next 32-bit number.
    pub fn f32(&mut self) -> f64 {
        f64::from(f32::from_le_bytes(self.take()))
    }
    /// The next signed number in steps of `unit`.
    pub fn signed(&mut self, unit: f64) -> f64 {
        f64::from(i16::from_le_bytes(self.take())) * unit
    }
}

/// The length of a whole frame of each message the computers send.
#[must_use]
pub fn length_of(id: u8) -> Option<usize> {
    let payload = match id {
        0x20 | 0x32 => 40,
        0x21 => 64,
        0x22 => 72,
        0x23 => 16,
        0x30 => 38,
        0x31 => 28,
        _ => return None,
    };
    Some(payload + 5)
}

/// Cuts a byte stream into whole frames.
#[derive(Default)]
pub struct Cutter {
    /// Bytes not yet part of a whole frame.
    held: Vec<u8>,
    /// Frames whose checksum was wrong.
    pub bad: u32,
}

impl Cutter {
    /// Takes more bytes.
    pub fn push(&mut self, bytes: &[u8]) {
        self.held.extend_from_slice(bytes);
    }
    /// The next whole frame, if there is one.
    pub fn next_frame(&mut self) -> Option<Vec<u8>> {
        loop {
            let start = self
                .held
                .windows(2)
                .position(|pair| pair == [0xAA, 0x55])
                .unwrap_or(self.held.len().saturating_sub(1));
            self.held.drain(..start);
            let id = *self.held.get(2)?;
            let Some(length) = length_of(id) else {
                self.held.drain(..1);
                continue;
            };
            if self.held.len() < length {
                return None;
            }
            let (body, sum) = self.held[..length].split_at(length - 2);
            if crc16(body).to_le_bytes() == sum {
                return Some(self.held.drain(..length).collect());
            }
            self.bad += 1;
            self.held.drain(..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A health frame at `t_ms`.
    fn health(t_ms: u32) -> Vec<u8> {
        let mut w = Writer::new(0x23, t_ms);
        w.bits(1).f32(2.0).bits(3).bits(4).bits(5);
        w.finish()
    }

    #[test]
    fn the_checksum_is_the_published_one() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn frames_are_found_between_rubbish_and_a_broken_one_is_counted() {
        let mut broken = health(1);
        broken[8] ^= 1;
        let mut cutter = Cutter::default();
        for byte in [b"\xAAxx".to_vec(), broken, health(2), vec![0xAA], health(3)].concat() {
            cutter.push(&[byte]);
        }
        assert_eq!(cutter.next_frame(), Some(health(2)));
        assert_eq!(cutter.next_frame(), Some(health(3)));
        assert_eq!(cutter.next_frame(), None);
        assert_eq!(cutter.bad, 1);
    }
}
