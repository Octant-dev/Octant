//! # Tests of the Framer Settings
//!
//! Settings that can frame nothing are refused, each with its reason.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/framer/tests/config.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | each reason a framer is refused |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Framer`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn a_configuration_that_cannot_frame_is_refused() {
    let refused = |mode, max_frame| {
        Framer::new(&FramerConfig {
            mode,
            max_frame,
            skip_first_partial: false,
        })
        .err()
    };
    assert_eq!(
        refused(FrameMode::Delimiter(Vec::new()), 8),
        Some(FramerError::EmptyDelimiter)
    );
    assert_eq!(
        refused(FrameMode::FixedLength(0), 8),
        Some(FramerError::LengthTooShort)
    );
    assert_eq!(
        refused(FrameMode::FixedLength(9), 8),
        Some(FramerError::LengthAboveMax {
            length: 9,
            max_frame: 8
        })
    );
    assert_eq!(
        refused(
            FrameMode::StartMarker {
                marker: Vec::new(),
                length: 4
            },
            8
        ),
        Some(FramerError::EmptyMarker)
    );
    assert_eq!(
        refused(
            FrameMode::StartMarker {
                marker: vec![1, 2, 3],
                length: 2
            },
            8
        ),
        Some(FramerError::LengthTooShort)
    );
    assert_eq!(
        refused(FrameMode::Delimiter(vec![b'\n']), 0),
        Some(FramerError::ZeroMaxFrame)
    );
    assert!(!FramerError::EmptyMarker.to_string().is_empty());
}

#[test]
fn an_id_table_that_cannot_work_is_refused() {
    let config = |marker: Vec<u8>, id_offset, lengths| FramerConfig {
        mode: FrameMode::MarkerById {
            marker,
            id_offset,
            lengths,
        },
        max_frame: 16,
        skip_first_partial: false,
    };
    let error = |config: &FramerConfig| Framer::new(config).unwrap_err();
    assert_eq!(
        error(&config(vec![], 0, vec![(1, 4)])),
        FramerError::EmptyMarker
    );
    assert_eq!(
        error(&config(vec![1], 1, vec![])),
        FramerError::EmptyIdTable
    );
    assert_eq!(
        error(&config(vec![1, 2], 1, vec![(1, 4)])),
        FramerError::IdOffsetInsideMarker
    );
    assert_eq!(
        error(&config(vec![1], 1, vec![(1, 4), (1, 5)])),
        FramerError::DuplicateId
    );
    assert_eq!(
        error(&config(vec![1], 1, vec![(1, 1)])),
        FramerError::LengthTooShort
    );
    assert_eq!(
        error(&config(vec![1], 1, vec![(1, 17)])),
        FramerError::LengthAboveMax {
            length: 17,
            max_frame: 16
        }
    );
}
