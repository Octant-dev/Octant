# The reference board

A board that sends its own timing to the host as lines of text, and the files
that go with it: its device file for Octant, and a program, `octant-sim`, that
sends the same lines with no board at all. It is the setup Octant's live path is
shown and tested with.

## What the firmware does

A timer interrupts the processor 1000 times a second. Each time, the interrupt
measures itself: how long after the timer fired it started (the *latency*) and
how many processor cycles it took. The main loop adds the processor's *load*,
the buttons and the LEDs, and 100 times a second sends one line of text over a
serial link.

The two user buttons stress the processor in two different ways:

| Hold | What the main loop does | `mode` | What the telemetry shows |
|---|---|---|---|
| Button A | masks interrupts for 50 us at each tick | `1` MASKED | `irq_lat_max_ns` jumps to about 31 000; the load rises only to about 7 % |
| Button B | 400 us of busy work with interrupts on | `2` BUSY | `cpu_load_pct` rises to about 40 %; the latency stays at a few hundred ns |
| neither | | `0` IDLE | latency a few hundred ns, load about 1 % |

A busy processor and a late one are different things, and the plots show it:
![Button A held: the latency jumps, the load hardly moves](images/telemetry-button-a.png)
![Button B held: the load rises, the latency does not](images/telemetry-button-b.png)

## The line

115200 baud, 8 data bits, no parity, 1 stop bit. A header line after reset, then
a data line every 10 ms. Fields are separated by commas, lines end in CR LF, and
nothing else is ever sent. Any byte sent to the board makes it send the header
again.

| Column | Unit | Meaning |
|---|---|---|
| `t_ms` | ms | device time since reset; Octant's time column |
| `seq` | count | line number; a gap means a line was lost |
| `led_a`, `led_b` | 0/1 | the LEDs: A blinks at 1 Hz, B is lit while a button is held |
| `btn_a`, `btn_b` | 0/1 | 1 while the button is held |
| `irq_lat_min_ns`, `irq_lat_max_ns` | ns | shortest and longest tick latency in the window |
| `isr_cycles_max` | cycles | longest tick handler (300 cycles = 1 us) |
| `cpu_load_pct` | % | busy share of the processor, one decimal |
| `test_sine` | | a 0.5 Hz sine, three decimals |
| `lines_dropped` | count | lines lost to a full transmit buffer |
| `samples_missed` | count | windows the main loop did not take in time |
| `mode` | state | 0 IDLE, 1 MASKED (button A), 2 BUSY (button B) |

`reference.toml` is the device file for this line. `app/telemetry.c` holds the
column table; a test in Octant's repository reads it and the device file and
checks they name the same columns in the same order.

## Try it with no board

`octant-sim` makes the same lines (the same header, columns and decimals, with
buttons A and B held in turn) and sends them over UDP or a serial port:

```
cargo run -p octant-sim -- udp 127.0.0.1:5000
```

In Octant: copy `reference.toml` into `Documents/Octant/Devices`, choose **Connect**
then **UDP**, pick the **Reference board** device file and its port, and connect.
`octant-sim --help` lists the options (`--rate`, `--seed`, `--lines`, a serial
port instead of UDP).

## Toolchain

| Tool | Version |
|---|---|
| The board vendor's HAL generator (opens `halcogen/rti-telemetry.hcg`) | 04.07.01 |
| The board vendor's IDE | 21.0.1 |
| The board vendor's compiler | 20.2.7.LTS |

Board: a development board with a TMS570LC43x microcontroller and its on-board
debug probe. The hardware layer in `halcogen/` is already generated and committed;
the HAL generator is needed only to change the clocks, the timer or the serial
port.

## Build and flash

1. In the IDE choose **Import project** and select the `ccs/` folder. The project
   links `halcogen/source`, `halcogen/include` and `app/` from beside it.
2. Build the project (Debug configuration).
3. Connect the board's USB cable and start a debug session with the target
   configuration in `ccs/targetConfigs/`; the program is written to the board's
   flash.
4. Run. LED A blinks at 1 Hz.

## The serial link

No wiring: the board's on-board debug probe carries the microcontroller's first
serial module (SCI1) to the host as a virtual COM port over the same USB cable.
On Windows it is listed under Ports in the Device Manager as the probe's
application or user UART. If no text arrives, `app/app_config.h` says which
serial module is used and how to change it.

## What to expect in Octant

Copy `reference.toml` into `Documents/Octant/Devices`. Then, once, with the board:

- [ ] Build and flash the firmware (above); LED A blinks.
- [ ] In Octant choose **Connect**, then **Serial**, the board's COM port and the
      **Reference board** device file, and connect.
- [ ] `mode` shows as a **state timeline** with IDLE, MASKED and BUSY.
- [ ] Hold **button A**: `irq_lat_max_ns` turns **amber** and `mode` shows MASKED.
- [ ] Hold **button B**: `mode` shows BUSY and `cpu_load_pct` rises while the
      latency stays low.

This list is checked by hand: no automatic test runs on the board.

## Layout

```
app/          the example's own code: pins and rates, the tick, the serial port, the telemetry
halcogen/     the generated hardware layer and its project; main() is in source/HL_sys_main.c
ccs/          the IDE project
images/       captured plots and the generator's settings
reference.toml  the device file
SOURCE.md     where this copy came from, and what differs
```
