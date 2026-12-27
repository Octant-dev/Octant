# The scene file

A scene file says how data moves a 3D model: which value turns which part,
which engine burns and how hard, which part has left, and what the camera
follows. The model may be anything that moves: an aircraft, a car, a boat, a
robot arm or a test stand. Octant shows it as a 3D view. The file is TOML, its name ends in
`.scene.toml`, and its model lies in the same folder.

Open one with **Open…**, by dropping it on the window, or from a panel's **⋯**
menu, **New 3D view…**.

## The model

A binary glTF 2.0 file (`.glb`), in metres, with the nose along +z, up along
+y and the right side along −x. Each part that moves is a node of its own, with
its origin on its hinge; a part that hangs on another is its child. A file that
is damaged or uses what Octant does not read is refused, with the reason.

From Blender: **File › Export › glTF 2.0**, format **glTF Binary (.glb)**, with
**+Y Up** on and **Compression** off. Name each moving object as the scene file
will call it. Other programs' files are read too: a part without normals is
drawn with flat faces. Up to three sets of pictures (colour with roughness and
metal) are used; animations, skeletons and see-through surfaces are not read.

A material may name a `finish` in its extras (in Blender, a custom property of
the material), for more detail than its pictures hold:

| `finish` | Looks like |
|---|---|
| `sheet` | thin metal, whose reflections ripple |
| `tiles` | heat tiles, whose dark joints in the picture become grooves |
| `black-tiles` | the same without a picture |
| `ground` | open ground, whose edge fades into the Earth |
| `paved` | concrete or asphalt, whose edge stays sharp |

## Values

A value is written `device/channel`: a short name from `[devices]`, then the
name of the channel. `[devices]` gives each short name the `name` in the
device file that the source is read with, so the same scene works live, in a
replay and on another port. A file read without a device file, such as a CSV, is
known by its own name without the ending: `board = "run 12"` is `run 12.csv`.

A channel's name is that in the data. Angles and lengths are understood in the
unit their channel has, such as `[rad]`, `[ft]` or `[cm]`; without one they are
degrees and metres.

For data that may lack a value, name what stands in for it after `or`:
`altitude = "truth/altitude or board/altitude"` is the first of the two channels
that the source of its device has. When two runs are compared, both are read
from the same one where both have it, so that no difference between them is one
between two instruments.

An on/off value is on at 1. A number is taken between its two samples when
they are less than a second apart. A value holds after its last sample, and
one with no sample yet leaves its part at rest.

When a part does not move, select the view: the Selection panel says which
devices have data, and names the values that never came, such as a misspelt one.

## The file

| Key | Holds |
|---|---|
| `octant-scene` | the format's version: 1 |
| `name` | what the scene is called |
| `model` | the model's file name |
| `[devices]` | short names of the devices |
| `[vehicle]` | the vehicle's attitude and place; `[[vehicle]]` for several |
| `[[site]]` | a part that stands on the Earth, such as a runway |
| `[heat]` | what glows as it comes back through the air |
| `[[turn]]` | a part that turns by a value |
| `[[free]]` | a part that leaves and has a path of its own |
| `[[fire]]` | an engine's fire |
| `[[jet]]` | a small thruster's puff |
| `[[follow]]` | something the camera may follow |
| `[veil]` | what is said while the data jumps |
| `compare` | up to 32 values that two runs are plotted by, one against the other; without it the height and the phase of each vehicle |

A key that is not listed here is refused.

### `[vehicle]`

| Key | Default | Holds |
|---|---|---|
| `attitude` | `rest` | one value: the yaw. Three: roll, pitch and yaw. Four, w, x, y, z: the unit quaternion from the body to the world |
| `axes` | `"north-east-down"` | how the vehicle's numbers count, or `"east-north-up"`: see below |
| `at` | none | where it is, in metres from `place`: two values, or three with the height. For what moves in a room, a yard or a harbour |
| `rest` | `[1, 0, 0, 0]` | the attitude before any data; the default is level, facing north |
| `altitude` | none | a value: the height, m, over mean sea level unless `ground` says otherwise |
| `place` | `[47.0, 2.5]` | where on the Earth: two values, latitude and longitude in degrees (`["nav/latitude", "nav/longitude"]`), or two numbers for a vehicle that stays near one place, or whose `at` is measured from there. Without a place of its own a vehicle has no real ground under it |
| `ground` | 0 | how far that place is above mean sea level when the height is 0, m: for an altitude measured from a launch site 1,400 m up, 1400 |
| `zero` | `[0, 0, 0]` | the point of the model whose place the vehicle's place is |
| `phase` | none | a state: where it changes, its name is written on the path |
| `sun` | `[0.62, 0.55, 0.56]` | the direction of the sun: east, up, south; the first vehicle's counts |

`axes` says which way the numbers of `at` and `attitude` count. Both are common;
flight computers mostly use the first, robots (ROS) the second:

| `axes` | `at` | Yaw | Pitch | Roll | Body |
|---|---|---|---|---|---|
| `"north-east-down"` | north, east, down | from north, to the right | up is above 0 | to the right | nose, right, down |
| `"east-north-up"` | east, north, up | from east, to the left | up is below 0 | to the right | nose, left, up |

A rover that knows where it is from its start, and which way it points:

```toml
[vehicle]
axes = "east-north-up"
at = ["rover/x", "rover/y"]
attitude = ["rover/yaw"]
```

A model may hold several vehicles, each with its own computer: a rocket and what
it carries, an aircraft and its drone. Write `[[vehicle]]` for each. The first
is the whole model. Every other is a part of it, and also has:

| Key | Default | Holds |
|---|---|---|
| `part` | needed | the part that is this vehicle, with what hangs on it |
| `when` | always | an on/off value: it is on its own while this is on, and rides along before |
| `at` | needed | three values: north, east and down from the first vehicle, m, or as its `axes` say. When the first vehicle has an `at` too, both count from the same point |

The picture is worked out around the vehicle that the camera follows, so it is
exact however far apart they are. What is more than 100 km away is not drawn.

### `[[site]]`

| Key | Default | Holds |
|---|---|---|
| `part` | needed | the part |
| `place` | where the vehicle begins | its latitude and longitude, degrees; may be left out when the vehicle's `place` is two numbers or it is placed by `at` |
| `heading` | 0 | the way its nose (+z) points, degrees from north |
| `height` | 0 | how far its origin is above mean sea level, m: the ground around it is drawn level at that height |

A site is as exact as the vehicle's `place`: 0.00001 degrees is 1 m.

### `[[turn]]`

| Key | Default | Holds |
|---|---|---|
| `part` | needed | the part |
| `by` | needed | the value, degrees |
| `axis` | `[1, 0, 0]` | the part's own axis it turns about |
| `scale` | 1 | degrees for each unit of the value |
| `offset` | 0 | degrees at a value of 0 |

### `[[free]]`

| Key | Default | Holds |
|---|---|---|
| `part` | needed | the part; what hangs on it goes with it |
| `of` | the first | the part that is the vehicle it leaves |
| `when` | always | an on/off value: the part has left while it is on |
| `at` | needed | three values: north, east and down from that vehicle, m |
| `attitude` | level | one, three or four values, as the vehicle's |

A part that has left and has no place yet is not drawn.

### `[[fire]]`

| Key | Default | Holds |
|---|---|---|
| `part` | needed | the part the fire leaves; it turns with the part |
| `at` | `[0, 0, 0]` | where on the part |
| `direction` | `[0, 0, -1]` | which way |
| `radius` | needed | the nozzle's radius at its end, m |
| `fuel` | `methane` | `solid`, `methane` or `hydrogen` |
| `power` | needed | the value that says how hard it burns, such as the chamber pressure |
| `full` | needed | that value at full power |

### `[heat]`

| Key | Default | Holds |
|---|---|---|
| `part` | needed | the part with the hottest point |
| `at` | `[0, 0, 0]` | that point |
| `temperature` | needed | the value of the temperature there, K |
| `attack` | none | the value of the angle of attack, degrees: the air comes from that far below the nose |
| `reach` | needed | how far from the point parts glow, m |

Surfaces glow from 700 K, brightest where the air strikes them squarely. From
1,250 K the air around them glows too.

### `[[jet]]`

| Key | Holds |
|---|---|
| `part` | the part it sits on |
| `at`, `direction` | where on the part, and which way it blows |
| `length` | how far, m |
| `on` | an on/off value |

### `[[follow]]`

| Key | Default | Holds |
|---|---|---|
| `name` | needed | what it is called in the list |
| `part` | needed | the part |
| `at` | `[0, 0, 0]` | the point on it |
| `distance` | needed | the camera's distance, m |
| `when` | from the start | an on/off value |

The camera's choice **Automatic** takes the last one whose `when` is on, so it
goes from one to the next as the data does, and glides there. Once the user
has moved the camera, it keeps the distance they gave it.

### `[veil]`

For data that leaves something out, such as hours of waiting in orbit: without
it, the ground below would change from one picture to the next.

| Key | Holds |
|---|---|
| `by` | a value: the picture is dark while it is not 0 |
| `text` | what is said meanwhile, with the value in place of `{}` |

The picture takes 0.4 s to grow dark, so the value must come at least that long
before the jump. In the demo it comes a second before.

## Limits

1 MiB of text, 256 MiB of model, 1,024 values, 16 fires and 64 jets.

## Seeing it without Octant

```bash
cargo run --release -p octant-scene --example picture -- my.scene.toml out.png 1280x720 board/altitude=100
```

draws one picture with the values given, and says how long it took.

## Example

[`examples/glider.scene.toml`](examples/glider.scene.toml):

```toml
# An example of a 3D scene: a small glider with two elevons, a rudder and a motor.
# The format is described in docs/SCENE-FORMAT.md; glider.js writes the model.

octant-scene = 1
name = "Glider"
model = "glider.glb"

# Short names for the devices, by the `name` of their device files.
[devices]
board = "Glider board"

[vehicle]
attitude = ["board/att_w", "board/att_x", "board/att_y", "board/att_z"]
altitude = "board/altitude"

[[turn]]
part = "Elevon_L"
by = "board/elevon_l"

[[turn]]
part = "Elevon_R"
by = "board/elevon_r"

[[turn]]
part = "Rudder"
axis = [0, 1, 0]
by = "board/rudder"

[[fire]]
part = "Nozzle"
at = [0, 0, -0.25]
radius = 0.12
power = "board/throttle"
full = 100

[[jet]]
part = "Body"
at = [0, 0.1, 1.4]
direction = [0, 1, 0]
length = 0.6
on = "board/jet_nose"

[[follow]]
name = "Glider"
part = "Body"
distance = 9

[[follow]]
name = "Tail"
part = "Rudder"
distance = 4
```
