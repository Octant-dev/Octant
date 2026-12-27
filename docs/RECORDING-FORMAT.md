# The Octant recording format

An Octant recording (`.octrec`) holds what a live source delivered: its channels, their labels, units and kinds, every
sample, the reconnects, the counters and the samples that could not be recorded. It is written while the session runs
and is readable after a crash. This document is enough to write a reader in another language. The reference
implementation is `origin/src/ingest/recording.rs` and the files in `origin/src/ingest/recording/`.

Version 1. All integers are little-endian. A *string* is a `u32` byte length and that many bytes of UTF-8.

## File

```
magic    7 bytes   4F 43 54 52 45 43 00      "OCTREC" and a zero
version  1 byte    01                        the major version
frames   ...                                 zero or more, to the end of the file
```

A reader refuses a file whose version is 0 (the first version is 1), a file whose version is greater than the one it knows (its frames may mean something else) and a
file whose first eight bytes are not the magic and a version.

## Frame

```
kind     u8
length   u32       the payload's length in bytes, at most 33 554 432 (32 MiB)
payload  length bytes
crc32    u32       over kind, length and payload (the five bytes before the payload, and the payload)
```

The checksum is CRC-32 as in zip and PNG: polynomial `0xEDB88320` reflected, initial value and final xor
`0xFFFFFFFF`. The check value of the ASCII bytes `123456789` is `0xCBF43926`.

A frame is whole when all its bytes are present and the checksum matches. Frames are only ever appended.

## Frame kinds

A payload is used to its last byte: a frame with bytes left over, or one that runs short, is *malformed*.

| Kind | Name | Payload | Why it is there |
|---|---|---|---|
| 1 | `Source` | `name` string, `description` string, `version` string, `started` i64 | What the recording is of. `description` is the transport in words (`UDP port 5000`). `version` is the Octant version that wrote it. `started` is the wall time recording began, in nanoseconds since 1970-01-01 UTC. |
| 2 | `Connection` | `at` i64 | The wall time of each connect and reconnect (the first connect included), so a gap in the data can be told from a quiet device. |
| 3 | `Layout` | `count` u32, then per channel: `segment` string, `label` string, `unit` flag u8 (`0` none, `1` some), and for `1` a `unit` string | The channels, in order; their position is their index in `Samples`. `segment` is the channel's id segment, kept verbatim so a replay has the ids the live session had. |
| 4 | `Relabel` | `count` u32 (the layout's), then per channel: `label` string, `unit` flag, `unit` string if `1` | A header that arrived after the layout named channels that were named from data; ids do not change. The last `Relabel` wins. |
| 5 | `Samples` | `channel` u32, `count` u32, then `count` times as i64 nanoseconds, then `count` values as f64 (the IEEE 754 bits as u64) | The data. Times and values are stored as they are, so there is no rounding on a round trip. `count` is at most 1 048 576, and the payload is exactly `8 + 16 × count` bytes. Times and values are in separate runs so that a reader can take each as one slice. |
| 6 | `Counters` | `count` u32, then per counter: `name` string, `value` u64 | The live counters, cumulative, written about once a second. By name, so a later version can add counters and a reader shows what it finds (a name it does not know is kept as it is). The last frame wins. Octant's recorder writes these 23: `bytes_in`, `frames_out`, `oversize`, `unknown_ids`, `skipped`, `lines`, `blank`, `bad_lines`, `bad_cells`, `samples`, `time_reversals`, `restarts`, `time_jumps`, `headers`, `header_mismatches`, `bad_checksums`, `short_frames`, `dropped_messages`, `dropped_samples`, `out_of_order`, `foreign_datagrams`, `record_lost` and `smoothing_clamps`. A file written before the last four of the first list (`unknown_ids`, `header_mismatches`, `bad_checksums`, `short_frames`) were added has fewer, and reads the same. |
| 7 | `Loss` | `at` i64, `samples` u64 | The recorder could not take `samples` samples since the previous `Loss`, noticed at wall time `at` (the disk was slower than the device). A recording never loses data without saying so. |
| 8 | `End` | empty | A clean stop. A file without it was cut (a crash, a power loss, a full disk). Nothing is read after it. |
| 9 | `Channels` | `count` u32 (the layout's), then per channel: `kind` u8 (`0` number, `1` on/off, `2` state); for a state, `labels` u16 (1 to 256) and that many strings; `warning` and `alarm`, each a flags u8 (bit 0: a low bound follows, bit 1: a high bound follows; no other bit) and the bounds present as f64 (low first); `range` flag u8 (`0` none, `1` some) and for `1` its min and max as f64 | What each channel is, so a replay shows what the live session showed: a state with its labels, an on/off row, a number with its limits and range. It is written once, right after `Layout`, by a writer whose device file described its channels; a recording of channels that are all plain numbers has no `Channels` frame. The labels are the device file's: labels a state grew live (`#7`) are not written, a reader grows them again from the values by the same rule. An older reader skips this frame as a kind it does not know and shows every channel as numbers. |
| 10 | `Run` | `run_id` 16 bytes, `operator` string, `device` flag u8 (`0` none, `1` some) and for `1` a `name` string and a `text` string (at most 1 048 576 bytes), `before_record` u64 | The run this file records: its id, who ran it, a copy of the device file that described the device (as it was when the connection was made, so the file keeps what decoded it), and how many samples the connection had decoded before Record was pressed (`0` when recording began with the connection). `run_id` is a UUID version 4: the 16 bytes in order, the version nibble `4` in the high half of byte 6 and the two high bits of byte 8 `10`; its text is `8-4-4-4-12` lowercase hex digits. An older reader skips this frame as a kind it does not know. |
| 11 | `Event` | `id` u64, `at` i64, `end` flag u8 (`0` none, `1` some) and for `1` an i64, `label` string, `note` flag u8 (`0` none, `1` some) and for `1` a `note` string | A mark made while recording: a moment (`at`, nanoseconds since 1970-01-01 UTC like every other time in the file) or, with `end`, a span. The label is 1 to 128 characters and not blank, the note at most 4 096, and `end` is not before `at`. `id` is unique within the run. An older reader skips this frame as a kind it does not know. |
| 12 | `Quiet` | `until` i64 | No sample had come by `until` since the last one, in the time of the samples (nanoseconds; for a device with a clock of its own, that clock's time, carried on from its last sample). Octant writes one when none has come for a second, every half second from then on, and when the recording is stopped while that lasts; so a source that stopped sending is known to have been silent, and for how long, where the samples alone just end. The latest `until` counts. An older reader skips this frame as a kind it does not know. |

## Order and meaning

- The first frame is `Source`, and there is exactly one.
- `Layout` comes once, before any `Samples` or `Relabel`.
- `Run` comes at most once, and only as the second frame, right after `Source`. A writer that has no run (a file
  written before the kind existed) writes none. `Event` frames come after `Run`, anywhere among the later frames, in
  the order the marks were made; an event comes after the samples that were taken before it. An `Event` whose `id` an
  earlier `Event` has is left out by the reader and counted (it is not malformed).
- `Channels` comes at most once, after the `Layout` and for exactly its channels. Its values are numbers on the wire
  whatever the kind: a reader turns them into the channel's kind when it opens the file (on/off takes exactly 0 and 1; a
  state takes a whole number from 0 to 255, and a code past the labels grows them as `#3`, `#4`, ...); a value the kind
  does not allow is left out with its time and counted.
- A writer may batch: the samples of a channel may be written as one `Samples` frame for many messages (Octant's recorder writes a channel's samples in frames of up to about 4 096, and also at every flush, before any other frame and at the stop), so frames hold more than one sample. A reader takes the samples of a channel in file order whatever the frames.
- `Quiet` comes anywhere after `Source`. A `Connection` between samples ends what was listened to before it: from the
  last sample, or the last `Quiet` after it, to the first sample of the new connection nothing was expected.
- A `Samples` frame names a channel the layout has. A writer splits a longer batch into several frames; the samples
  of a channel are the frames' samples in file order. A reader does not check that times ascend: whoever builds a
  channel from them must.
- A frame of a kind not in the table is skipped by its length (after its checksum) and counted: a newer writer may
  add kinds without a new major version. A new *meaning* for an existing kind needs a new major version.

## Reading a damaged file

A reader keeps every frame it has read and stops at the first one that

- is cut short (the file ends inside it): `truncated`;
- is whole but fails its checksum: `bad checksum`;
- passes its checksum but does not make sense (a payload over the limit, a string that is not UTF-8, a channel the
  layout lacks, `Samples` before `Layout`, a second `Source` or `Layout`, a `Layout` of more than 4 096 channels, a
  `Relabel` before the `Layout` or whose count is not the layout's, a unit flag that is neither 0 nor 1, a `Channels`
  before the `Layout`, a second `Channels`, one whose count is not the layout's, a kind that is not 0, 1 or 2, a limit
  flags byte with a bit other than the two defined, a NaN bound, or a description a device file would refuse (a state
  with no label, a repeated label, more than 256 labels, a limit on an on/off channel or on a state, a low bound
  above the high, a range that is not ascending), a first frame that is not `Source`, a `Run` that is not the second frame or is a second one, whose id is not a UUID version 4 with the RFC variant, whose text is not UTF-8, whose device text is over 1 MiB or whose flag is neither 0 nor 1, an `Event` before the `Run`, one whose `end` is before its `at`, whose label is blank or over 128 characters, whose note is over 4 096, or whose flags are neither 0 nor 1):
  `malformed`.

It reports where the frame began (its byte offset) and why, and how many bytes from there to the end it did not use
(the *tail*). A file that ends exactly between two frames with no `End` was not closed: there is nothing wrong with
what is in it, and the reader says it did not end cleanly. A reader never allocates from a frame's length before the
bytes are present, and a `Layout` has at most 4 096 channels (`MAX_FIELDS`, the most fields a line may have and so the reader's own cap; a live source holds at most 256, `MAX_LIVE_CHANNELS`), so a hostile file costs
memory in proportion to its size.

## Reading a recording from the future

Opening a recording of a newer major version is refused with a message that names both versions. A file from a newer
writer of the same major version works: frames of kinds the reader does not know are skipped and counted, and the
reader shows what it knows.
