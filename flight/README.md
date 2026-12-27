# The demo flight

A rocket and a spaceplane, each flown by its own flight computer, with Octant
showing what both of them see. The computers are plain C and run as PC
programs or on a board; the simulator gives them a flight to fly.

This is a learning exercise in navigation, guidance and flight control: a simulated,
unofficial mission, not flight software for a real vehicle. Published figures are used where there
are any; the rest are estimates, marked so in the source.

The spaceplane is modelled on Dream Chaser from published data. Dream Chaser is a
trademark of Sierra Space. This project is not affiliated with or endorsed by
Sierra Space.

```
              sensors                          telemetry
 flight-sim ───────────▶ rocket computer ───────────────▶ UDP 9001 ─┐
 (the world) ◀────────── engines, staging                           │
      │       commands                                              ├─▶ Octant
      │       sensors                          telemetry            │
      ├────────────────▶ craft computer ────────────────▶ UDP 9002 ─┤
      │ ◀─────────────── thrusters, wings, surfaces                 │
      └────────────────────── the truth ────────────────▶ UDP 9003 ─┘
```

| Folder | What it holds |
|---|---|
| `computer/common` | the messages, and the navigation both computers use, each with its own sensors |
| `computer/rocket` | launch to orbit: engine checks, boosters, fairing, staging, steering, combustion |
| `computer/craft` | the spaceplane: separation, thrusters, wings, solar arrays, control surfaces, the way home and the landing |
| `computer/host` | what turns a computer into a PC program |
| `boards` | what carries a computer on a real board, and the script that builds and writes both |
| `octant` | the device files that name and scale every channel |

## Fly it

Copy the files of `flight/octant` to `Documents/Octant/Devices`, open Octant,
and choose the three devices from the `+` menu. Then:

```bash
cargo run --release -p flight-sim
```

The launch comes 10 seconds later. The whole flight, from the pad to the runway,
takes about 65 minutes.
Keep the speed at 1 while Octant listens: it distrusts a device clock that runs
faster than its data arrives. `--speed 0 --record <folder>` flies the mission in
a few seconds and writes files instead; `--help` lists the rest. The simulator
needs a C compiler, because it builds the two flight computers.

## See it in 3D

Build the model once (it needs Blender and Node.js, and the vehicle meshes,
which are not in this repository), then open
[`octant/launch.scene.toml`](octant/launch.scene.toml) in Octant beside the
three devices:

```bash
bash flight/model/make.sh path/to/launch-stack.glb
```

The attitudes come from the two computers, the fire of each
engine from its chamber pressure, and the wings, arrays, gear and control
surfaces from the angles the spaceplane measures; its nose glows by the
temperature measured there. Where the vehicles and the parts that have left are
comes from the simulator (message `0x41`): no computer on board knows where a
spent booster is, and a satellite receiver is metres wrong, which would make the
pad and the runway tremble.

[`model/places.py`](model/places.py) makes the launch pad and the runway in that
model, and also a satellite and a station's docking port as parts for
other missions. They are simplified and copy no real place.

## Fly it on two boards

The rocket's computer runs on a TMS570LC43x LaunchPad and the spaceplane's on
an STM32F401RE Nucleo: the same C, taking its sensors from the serial port that
each board's debug probe carries over USB. Nothing is wired between them.

```bash
flight/boards/build.sh                  # needs TI's Code Composer Studio, whose compilers build both
flight/boards/build.sh flash tms570     # replaces the program on the board
flight/boards/build.sh flash stm32 D    # the Nucleo's drive letter; replaces its program
cargo run --release -p flight-sim -- --rocket COM5 --craft COM6
```

Either option may be left out: that computer then runs on the PC. Octant
listens to the same three UDP ports as before. A board answers within the
20 ms step or the vehicle keeps its last commands; the simulator counts late
answers and says so at the end.

## The flight

| Time | What happens |
|---|---|
| 10 s | both main engines start; the boosters light only when both hold their pressure for a second |
| 12 s | lift-off |
| 1 min 40 s | the four boosters are burnt out and leave |
| about 3 min 55 s | the fairing leaves, above 115 km |
| 4 min 57 s | the core is empty; the upper stage takes over |
| 21 min 30 s | orbit, 250 km high |
| 22 min | the spaceplane is let go; its own computer takes over |
| 22 min 30 s | wings and solar arrays are open; every control surface is swept through its range |
| 27 min | the module's two engines slow it down for the way home, the tail forward |
| 29 min 28 s | the module is let go; the nose turns forward and up |
| 31 min 50 s | the air is thick enough to steer with; the nose reaches about 1,940 K |
| 60 min | the glide to the runway begins; no engine can help any more |
| 64 min 15 s | the gear comes out, 450 m up |
| 64 min 35 s | touchdown at about 105 m/s, then the nose skid, then the brakes |
| 65 min | it stands on the runway |

The simulator leaves out two waits in orbit in which nothing happens, 46.6 and
0.3 hours in most flights, and moves on the Earth and both vehicles by as much.
It says so a second before (message `0x42`), and the 3D view goes dark and shows
how much is left out while the ground below changes.

## The messages

Every frame is `0xAA 0x55`, an id, the time in milliseconds (`u32`), the
payload and a CRC-16/CCITT-FALSE, with little-endian numbers. The payloads are
in [`computer/common/protocol.h`](computer/common/protocol.h). Each computer sends about 3,800 bytes a second, a third
of what 115,200 baud carries.

| Id | From | Rate | What |
|---|---|---|---|
| `0x20` | rocket | 50 Hz | phase, attitude, throttles, engine tilts, separations |
| `0x22` | rocket | 10 Hz | pressure, temperature, flow, mixture and thrust of every engine; propellant left |
| `0x30` | spaceplane | 50 Hz | phase, attitude, commanded angles, 26 thrusters |
| `0x31` | spaceplane | 25 Hz | measured angles |
| `0x32` | spaceplane | 10 Hz | the way home: Mach number, angles of attack and bank, distance to the runway, pressures, temperatures |
| `0x21` | both | 10 Hz | latitude, longitude, altitude, speed, orbit |
| `0x23` | both | 5 Hz | faults and timing |
| `0x40` | simulator | 10 Hz | what is true: height, speed, orbit, mass |
| `0x42` | simulator | 10 Hz | how many hours are being left out; 0 when none |
| `0x41` | simulator | 25 Hz | place and attitude of every part that has left, and where on the Earth both vehicles are |

## What is simplified

The Earth is round, the air has no weather but wind and gusts, nothing bends
or sloshes, and an engine's temperature and mixture follow its throttle by a
simple rule, not by chemistry. The spaceplane's lift, drag and heating are
estimates from its shape, not measurements.

## Petrel, an uncrewed aircraft

A second flight, of an original aircraft made for Octant: 22 m long, no cockpit,
foreplanes behind the nose, an air intake on its back, one fin, and wingtips
that fold down above Mach 1.2. Its autopilot flies it from runway to runway.

```bash
bash flight/model/aircraft.sh                        # its 3D model, once; needs Blender
cargo run --release -p flight-sim --bin petrel       # the flight, to UDP port 9004
```

Copy [`octant/petrel.toml`](octant/petrel.toml) to `Documents/Octant/Devices`, choose
**Petrel computer** from the `+` menu, and open
[`octant/petrel.scene.toml`](octant/petrel.scene.toml) beside it.

| Time | What happens |
|---|---|
| 10 s | the brakes let go; it lifts off from the same runway the spaceplane lands on |
| about 2 min 15 s | 11.5 km high; it speeds up past the speed of sound and the wingtips fold |
| about 5 min | Mach 2.6; the run through the waypoints at 20 km and Mach 2.8 |
| about 9 min 40 s | it slows down and descends |
| about 31 min | on the slope to the runway, gear out |
| about 36 min | touchdown at about 83 m/s, then the brakes |

The same flight can be seen with another aircraft, also an original design: open
[`octant/nightjar.scene.toml`](octant/nightjar.scene.toml) instead. Nightjar is
one smooth body with a flat, sharp nose, an intake slot on its back, and outer
wings that stand up at low speed and swing down for the fast run. Only the look
differs: how it flies is Petrel's.

It is a rigid body that air, engine and wheels push; the autopilot only moves the
surfaces, the throttle, the gear, the wingtips and the brakes. No such aircraft
exists, so its mass, lift, drag and thrust are estimates from its size, and the
ground under it is flat.

## Kestrel, a small rocket

A third flight, short enough to watch whole: 15 m high, one engine, four fins and
four legs. It climbs to 80 km and lands on its engine, on another pad than the one
it left.

```bash
bash flight/model/aircraft.sh                        # its 3D model, once; needs Blender
cargo run --release -p flight-sim --bin kestrel      # the flight, to UDP port 9005
```

Copy [`octant/kestrel.toml`](octant/kestrel.toml) to `Documents/Octant/Devices`, choose
**Kestrel computer** from the `+` menu, and open
[`octant/kestrel.scene.toml`](octant/kestrel.scene.toml) beside it.

| Time | What happens |
|---|---|
| 8 s | the engine lights, and the pad lets go 2 seconds later |
| about 1 min 26 s | 29 km high at Mach 3.3; the engine is off |
| about 3 min 9 s | the top, 80 km high; it falls engine first |
| about 5 min 30 s | the engine lights again, 1.9 km high at 285 m/s |
| about 5 min 55 s | it stands on its pad, touching down at less than 1 m/s |

It is a rigid body that air, engine, fins, thrusters and legs push. Its computer
feels the wind only by how it is pushed aside. In sixty different winds it came
down within half a metre of the middle of the pad. Its mass, thrust and drag are
estimates from its size.

## The samples that come with Octant

`tools/samples/scenes.sh` flies Kestrel and Petrel and makes a recording of each,
beside its scene, its model and a workspace that opens them together. With them
comes Magpie, a small rover that weaves through cones in a yard, crosses a bridge
and backs into its dock. No computer flies it: `app/src/tests/sample_drive.rs`
works its drive out, `model/magpie.py` makes it and the yard, and
[`octant/magpie.scene.toml`](octant/magpie.scene.toml) places it in metres and
turns it by roll, pitch and yaw. The installer
takes them from `target/samples/scenes`.

With the model of the launch stack the script also makes the orbital mission
above, in `target/samples/mission`: a recording of each computer and of the
simulator, and a workspace of twelve pages, from the launch to the landing. It takes
some 420 MB, so neither this repository nor the installer holds it.
