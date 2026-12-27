# The device file

A device file describes one device: how to find it, how to open it, how its
bytes are cut and read, and what its channels are called. It is a TOML file in
`Documents/Octant/Devices` (the working folder when there is no Documents
folder), one file per device, written by hand or by Octant. It can be copied to
another computer or kept in a repository. The reader is `app/src/devices.rs`; the
model it fills is `octant_origin::ingest::DeviceSpec`, checked by
`DeviceSpec::validate`.

Choose a device file in the Connect form (UDP, TCP and serial): its settings fill
the form and are applied, and the channels it names are fixed before the first
line arrives, so a board that is already running needs no reset to be read with
its names.

## Remembering a device

The menu of a serial, UDP or TCP source's name has **Remember this device**: it
writes a device file from the source. The match is the USB identity of the port
(vendor, product and serial number when the port has one), else the port name;
for UDP the local port and the address of the sender it accepted; for TCP the
device's address. The device is
named after the USB product, else the port; the file after the name by the
naming rule, with `_2`, `_3` if that file exists. The serial settings, framing,
delimiter and time source are the connection's, and the channels are the ones
the source has now (from a header, or from the file it was read as). For a
source that is read as a device file the item is **Update device file**: after a
confirmation that names the file, it rewrites that file with the connection's
settings and the channels as they are now, and keeps the device's name and
match.

A serial port a device file matches is listed in the Connect form by the
device's name, and choosing it connects at once with the file's settings. Of
several files that match a port, the one whose match names a serial number wins
(so two boards of one model are told apart), then the first by file name; the
hover says which others matched. A file that matches a UDP port or a TCP address is an
item of the `+` menu.

## Rules

- **Version.** `octant-device = 1` is required and comes first in meaning: it is
  read before anything else. A larger number is refused as "made by a newer
  Octant", whatever else the file holds.
- **Unknown keys are errors.** A typo is never silently ignored. Every error
  names the line and column of the key at fault.
- **Names.** A channel's id is its `name` made a segment by the one naming rule:
  lowercase, anything outside `a-z 0-9 _ - .` becomes `_` (runs collapse), at
  most 64 characters. Two names that make one id (`Temp`, `temp`) are refused.
  The label is `label`, or the name. A name, label and unit are at most 64
  characters.
- **Names from the file win.** A header line the device sends is compared with
  the file's channels (by the same rule; a `[unit]` suffix is ignored). One that
  agrees is counted and ignored; one that differs keeps the file's names, is
  counted, and shows a Warning once per connection ("<device> sent a header that
  differs from its device file; the file's names are kept"); the terminal shows
  the line as it shows any line. A file with no `channels` keeps the behaviour
  of no file: names from a header, or `ch1`, `ch2`, ... from data.
- **What a channel is.** A channel is a number unless it says otherwise. `kind`
  makes it `"boolean"` (on or off, 0 or 1) or `"state"` (one of the labels of
  `states`, the code being the position in the list); a state names 1 to 256
  labels, each 1 to 64 characters, no two alike and none of the form `#3`. A number may have `limits` and
  a `range`. A device file is refused when:
  - `states` is given on a channel that is not a state, or a state gives none;
  - a label is empty, too long, repeated, or a `#` and digits (`#3` is how a state with no name is shown);
  - a boolean or a state has `limits` or a `range`;
  - an alarm limit lies inside the warning limit on the same side (the alarm
    `low` above the warning `low`, or the alarm `high` below the warning
    `high`);
  - a `range` does not have a min below its max;
  - a bound is infinite or not a number.
- **Bits are on/off.** The channels of a binary field's `bits` are booleans,
  always.
- **Older Octant.** Because an unknown key is an error, an Octant that does not
  know these keys refuses a file that has them, naming the key. The format
  version stays 1: files without the keys read and write as before.

## Keys

| Key | Type | Default | Meaning |
|---|---|---|---|
| `octant-device` | integer | required | the format version, 1 |
| `name` | string | required | the device's name, 1 to 128 characters |
| `host_time` | `"smoothed"` or `"arrival"` | `"smoothed"` | whether the times of host-timed lines are smoothed to the lower envelope of their arrivals (steady intervals despite USB and scheduler jitter) or are the arrivals; device time is never smoothed |
| `[match]` | table | none | how a port or socket is recognised: exactly one of the next four |
| `[match] usb` | `{ vendor, product, serial? }` | | a USB device by its ids (integers, `0x` hex allowed) and, to tell two boards of one model apart, its serial number |
| `[match] port` | string | | a port by name, such as `"COM5"` |
| `[match] udp` | integer, or `{ port, sender? }` | | a UDP source by local port, and the only sender address accepted |
| `[match] tcp` | `{ host, port }` | | a device that listens on a TCP port, by its name or IP address: Octant connects to it |
| `[serial] baud` | integer | 115200 | 1 to 4 000 000 |
| `[serial] data_bits` | integer | 8 | 5 to 8 |
| `[serial] parity` | `"none"`, `"even"`, `"odd"` | `"none"` | |
| `[serial] stop_bits` | 1 or 2 | 1 | |
| `[framing] mode` | `"delimiter"`, `"fixed"`, `"marker"`, `"marker-by-id"` | `"delimiter"` | how the byte stream is cut into frames |
| `[framing] delimiter` | string, or list of bytes | `"\n"` | the end of a frame (delimiter mode) |
| `[framing] length` | integer | | a frame's whole length (fixed and marker modes) |
| `[framing] marker` | string, or list of bytes | | what a frame starts with (marker and marker-by-id modes) |
| `[framing] id_offset` | integer | the marker's length | where the id byte is, counted from the first byte of the frame (marker-by-id mode); not inside the marker |
| `[framing] max_frame` | integer | 65536 | the longest frame; a longer stretch is dropped and counted |
| `[framing] skip_first_partial` | boolean | true (false with a UDP or TCP match) | whether the bytes before the first delimiter are thrown away, for a stream opened in the middle of a line |
| `[lines] delimiter` | one character | `","` | the byte between fields; not part of the frame delimiter |
| `[lines] time` | `"host"` or `{ column = 0, unit }` | `"host"` | where time comes from: the arrival, or the first field of each line in `"s"`, `"ms"`, `"us"` or `"ns"` |
| `[lines] channels` | list of `{ name, label?, unit?, kind?, states?, limits?, range? }` | none | the channels in the order of a line, **not** counting a time column |
| channel `kind` | `"number"`, `"boolean"`, `"state"` | `"number"` | what the channel's values mean |
| channel `states` | list of strings | none | the labels of a state, the code being the position: `["IDLE", "MASKED", "BUSY"]` |
| channel `limits` | `{ warning?, alarm? }`, each `{ low?, high? }` | none | the two limit levels of a number, each bound optional: `{ warning = { high = 5000 }, alarm = { high = 20000 } }` |
| channel `range` | `[min, max]` | none | what a gauge or a bar spans, `min` below `max` |
| `[[message]] fields` | the same, on a value field | | a binary value field takes the same four keys |

## Example: a board that prints lines

```toml
octant-device = 1
name = "Hercules RTI telemetry"

[match]
usb = { vendor = 0x0451, product = 0xBEF3, serial = "L1100ABC" }

[serial]
baud = 115200

[lines]
delimiter = ","
time = { column = 0, unit = "ms" }
channels = [
  { name = "seq" },
  { name = "irq_lat_max", label = "IRQ latency max", unit = "ns" },
]
```

## Example: the reference board

The channels of the reference board (kept, with comments and the serial settings, in `firmware/reference/reference.toml`, which `octant-sim` stands in for): device time, a counter, four on/off
signals, the interrupt latency with limits, a processor load with limits and a
range, a test sine, two counters of what the board lost, and a mode that is one
of three states.

```toml
octant-device = 1
name = "Reference board"

[match]
udp = 5000

[lines]
delimiter = ","
time = { column = 0, unit = "ms" }
channels = [
  { name = "seq" },
  { name = "led_a", kind = "boolean" },
  { name = "led_b", kind = "boolean" },
  { name = "btn_a", kind = "boolean" },
  { name = "btn_b", kind = "boolean" },
  { name = "irq_lat_min_ns", unit = "ns" },
  { name = "irq_lat_max_ns", unit = "ns", limits = { warning = { high = 5000 }, alarm = { high = 50000 } } },
  { name = "isr_cycles_max" },
  { name = "cpu_load_pct", unit = "%", limits = { warning = { high = 80 }, alarm = { high = 95 } }, range = [0, 100] },
  { name = "test_sine" },
  { name = "lines_dropped" },
  { name = "samples_missed" },
  { name = "mode", kind = "state", states = ["IDLE", "MASKED", "BUSY"] },
]
```

## Binary messages

A binary device has one or more `[[message]]` tables instead of `[lines]`. With one
message it is cut by `[framing]` with `mode = "fixed"` or `"marker"` and a
`length` that is the message's length; with several, told apart by an id byte,
by `mode = "marker-by-id"` (below). Offsets count from the
first byte of the frame, **the marker included**: with a two-byte marker the
first field starts at offset 2 (`{ skip = 2 }`).

| Key | Type | Default | Meaning |
|---|---|---|---|
| `endian` | `"little"` or `"big"` | `"little"` | the byte order of every number and of the checksum |
| `length` | integer | the end of the last field (and of an appended checksum) | the frame's length in bytes; the framing's `length` must equal it |
| `time` | `"host"` or `{ field, unit }` | `"host"` | the arrival, or an integer field in `"s"`, `"ms"`, `"us"` or `"ns"` through the device-time rules (restarts, forward jumps, a time outside the range of a timestamp refused as a bad frame); the time field is not a channel, and has no `scale` or `add`: it is read as it is |
| `checksum` | `{ kind, over?, at? }` | none | `kind` is `"sum8"`, `"xor8"`, `"crc16-ccitt"` (CRC-16/CCITT-FALSE), `"crc16-modbus"` or `"crc32"`; `over` is `"frame"` (the bytes before the checksum, the default) or `[start, end]`; `at` is `"end"` (default) or the byte it is stored at |
| `fields` | list | required | the fields in order |
| `id` | integer | none | the id byte that tells this message from the others; required when there are several messages |

A field is one of:

- `{ name, type, offset?, scale?, add?, label?, unit? }`: a channel of
  `raw * scale + add`. `type` is `u8 i8 u16 i16 u32 i32 u64 i64 f32 f64`.
  Without `offset` a field follows the one before it. `scale` is 1 and `add`
  is 0 by default. An integer beyond 2^53 loses its low bits in the `f64` a
  channel is. A value that is not finite (a NaN or infinite float) is left out
  and counted as a bad cell.
- `{ name, type, offset?, bits = { armed = 0, fault = 1 } }`: named bits of an
  integer, each a 0/1 channel (bit 0 is the least significant); the field
  itself is not a channel.
- `{ skip = n }`: `n` bytes of padding.

A frame of another length than the message's is counted as short and a frame
whose checksum does not match is counted as a bad checksum; neither is
decoded. The core refuses fields that overlap or end past the length, a bit
past its integer, a time field that is missing, a float, or has a scale other
than 1 or an added value other than 0, two fields of one name, a checksum that
is outside the frame or shares bytes with a field, a scale that is not finite
and two channels with one id.

## Example: a binary device

```toml
octant-device = 1
name = "IMU"

[framing]
mode = "marker"
marker = [0xAA, 0x55]
length = 11

[[message]]
endian = "little"
time = { field = "t_us", unit = "us" }
checksum = { kind = "crc16-ccitt", over = "frame", at = "end" }
fields = [
  { skip = 2 },
  { name = "t_us", type = "u32" },
  { name = "accel_x", type = "i16", scale = 0.001, unit = "g" },
  { name = "flags", type = "u8", bits = { armed = 0, fault = 1 } },
]
```

The frame is 11 bytes: the marker, a `u32` of device microseconds, an `i16`
acceleration in thousandths of a g, a byte of two flags and a CRC-16 of the
nine bytes before it.

## Several messages by id

A device that sends several kinds of message (a fast one and a slow status
one) uses `mode = "marker-by-id"` with a `marker` and an `id_offset`, and one
`[[message]]` for each kind with its `id`. The framer reads the id byte after
the marker and cuts the frame at that message's length (the table of ids and
lengths is the messages' own, so a file never repeats it). A frame whose id no
message has is counted (`unknown_ids`) and the framer starts again from the
byte after the marker's first, so a marker inside what looked like a frame is
found. Each message has its own time field and its own device clock, so a slow
message never moves the times of a fast one; the channels are every message's
fields in file order, and a channel id may appear in one message only. The
framer holds at most the longest message.

## Binary messages over UDP

A device matched by a UDP port may be binary too. Each datagram holds one or
more whole frames; a frame that a datagram cuts short is dropped and its bytes
counted as skipped. `flight/octant/rocket.toml` is such a device.

## Example: two messages by id

This is the device of the app's binary simulator (the `+` menu's "Simulator
(binary)"), kept in `docs/examples/simulator-binary.toml`:

```toml
# An Octant device file. The format is described in docs/DEVICE-FORMAT.md.
octant-device = 1
name = "Binary simulator"
# Whether the times of host-timed lines are smoothed ("smoothed") or the arrival ("arrival").
host_time = "smoothed"

# How the byte stream is cut into frames.
[framing]
mode = "marker-by-id"
marker = [0xAA, 0x55]
id_offset = 2
max_frame = 65536
skip_first_partial = true

# A fixed-length binary message; offsets count from the first byte of the frame.
[[message]]
id = 1
endian = "little"
time = { field = "t_ms", unit = "ms" }
checksum = { kind = "crc16-ccitt", over = "frame", at = "end" }
fields = [
  { skip = 3 },
  { name = "t_ms", type = "u32" },
  { name = "sine_a", type = "f32", unit = "V" },
  { name = "sine_b", type = "f32", unit = "V" },
  { name = "counter", type = "u16" },
]

# A fixed-length binary message; offsets count from the first byte of the frame.
[[message]]
id = 2
endian = "little"
time = { field = "t_ms", unit = "ms" }
checksum = { kind = "crc16-ccitt", over = "frame", at = "end" }
fields = [
  { skip = 3 },
  { name = "t_ms", type = "u32" },
  { name = "status", type = "u8", bits = { "ready" = 0, "fault" = 1, "charging" = 2 } },
  { name = "temperature", type = "i16", scale = 0.01, unit = "C" },
]
```
