# Octant: a short guide

Octant is a personal learning project: a desktop application that displays
recorded and live data.

From installing Octant to a picture of two runs compared, in about ten minutes.
No device is needed: the recordings come with Octant, and it has a simulator. For
the 3D view alone, do steps 1 and 5.

## 1. Install

Run `Octant-<version>-setup.exe`. It installs for you alone and asks for no
administrator.

Octant is not signed, so Windows may say **Windows protected your PC**. If you
built it yourself or trust its source, choose **More info**, then **Run anyway**.

The Start menu then has **Octant**, this guide as **Octant guide**, and the
recordings used below as **Octant samples**.

## 2. Open a recording

Start Octant and choose **Open a recording…**, or press Ctrl O. You can also
drop files on the window. Octant opens CSV files and its own recordings
(`.octrec`).

For this guide, open the **Octant samples** folder from the Start menu, select
`motor_run_a.csv` and `motor_run_b.csv`, and drop both on Octant.

A CSV file needs a first row with the names of its columns, such as
`time_s,speed [rpm],mode`. What is in square brackets is the unit. The times are
the column named as a time (`time`, `Timestamp (ms)`, `t [s]`), else one with
`time` or `date` in its name, else the first one.

You see:

- **Sources**, on the left: each file with its channels. Click the colored
  square of a channel to add it to the active plot, or to take it out.
- **Plots**, in the middle: one for each unit. Drag a tab to move a plot, and
  the line between two plots to resize them.
- **Selection**, on the right: the values and settings of the active plot.
- **Timeline**, at the bottom: all the data, and the part the plots show.

| To | Do this on a plot |
|---|---|
| Zoom in time | Turn the mouse wheel |
| Zoom the values | Hold Shift and turn the wheel |
| Move | Drag |
| See everything again | Double-click |
| Measure | Click to place cursor A, Shift+click to place cursor B |
| Remove the cursors | Press Escape |

Press F1 for all the keys. Press Ctrl K to find a channel, a view, a command or a
setting by its name.

## 3. Compare two runs

The two files are the same motor test, done twice: the motor is switched on, held
at 24 V and switched off. The second time its bearing is worn, and the test
started 1.2 seconds later. (The data is simulated.)

**Mark when each motor starts.** In Sources, right-click `mode` under
`motor_run_a.csv` and choose **Mark transitions…**. Pick `SPIN_UP` and press
**Mark**. Do the same under `motor_run_b.csv`.

**Line the runs up.** Right-click the name `motor_run_b.csv` and choose
**Align…**. Pick `SPIN_UP 1` in the list of its own events and `SPIN_UP 1` of
`motor_run_a.csv` in the other, then press **Align on these events**. The name
now says `-1.2 s`.

**Compare them.** Hold Ctrl and click the name `motor_run_a.csv`, then
`motor_run_b.csv`. Right-click one of them and choose **Compare…**.

![The two runs compared](../app/tests/snapshots/guide_compare.png)

Each plot shows both runs, the second one dashed. The plots whose names end in
`_diff` show the first run minus the second. With the worn bearing the motor
turns about 180 rpm slower, draws more current, vibrates more and gets warmer.

Marks are kept in a small file beside the recording (`.octrun`). The recording
itself is never changed.

## 4. Export a plot

In the corner of a plot, open the **⋯** menu and choose
**Export as a picture…**. Choose PNG for a document or a chat, or SVG for a
picture that stays sharp at any size.

To export the data instead, right-click a source's name and choose
**Export to CSV…**, or **Export the visible range to CSV…** for the part the
plots show.

### Other ways to show the data

**Fill down to zero** in the Selection panel, or in the menu of a right-click on
a plot, fills the area under each line: good for how much of something there was.

To compare channels at one moment, such as the speeds of four motors, open a
panel's **⋯** menu, choose **New bar chart**, and click the colored squares of
the channels in Sources. Channels of one unit share a scale. Point at a plot, and
the bars show that moment.

## 5. Watch it move in 3D

Octant moves a 3D model by its data, whatever it is: something that drives, flies,
swims or stands on a bench. Three samples come with it: a rover, a rocket and an
uncrewed aircraft. All are simulated: the vehicles are made up for Octant, and so
are their numbers.

![Kestrel above its landing pad, with its height, speed, load and engine beside it](pictures/kestrel-landing.png)

**The rover.** In the **Octant samples** folder, open `scenes` and double-click
`Magpie drive.octant`. Press **Play**, or the space bar. Magpie weaves through four
cones, crosses a bridge and backs into its dock, in 75 seconds. See the motors work
on the ramp, at 31 s. The next pages show its way around the yard from above, and its
wheels, battery and camera. **Camera follows** in the Selection panel goes to its camera.

![Magpie on the bridge in its yard, with its speed, steering and motor current beside it](pictures/magpie-bridge.png)

**The rocket.** Open `Kestrel flight.octant` the same way. Kestrel lights its engine
after 8 seconds, climbs to 80 km, falls back engine first and lands on another pad
6 minutes later. Drag along the timeline to go anywhere: the 3D view, the plots
and the values in Sources all show the same moment. The landing begins at 330 s.

- **1x** to **16x** beside **Play** set how fast the time goes.
- Drag in the 3D view to look around, and scroll to come nearer. **Camera follows**
  in the Selection panel goes to the engine or the fins.
- **Whole path**, at the upper right of the 3D view, shows all the way it took.
- The arrows at the top right turn the pages: the engine and the air, the nozzle and
  the fins, and the landing with a map.

**The aircraft.** Open `Petrel flight.octant` the same way. Petrel takes off, folds
its wingtips down past the speed of sound, flies a round of 700 km at up to Mach
2.8 and lands on the runway it left, 36 minutes later. Its other pages have a map
with its track, the engine and the air, and the parts that move.

To do this with your own model, see [the scene file](SCENE-FORMAT.md): it says
which value moves which part. A CSV file is enough; no device is needed.

## 6. Connect a device

Press Ctrl L, or the **+** beside Sources and then **Connect…**.

![The Connect form](../app/tests/snapshots/octant_live_connect.png)

**With no device,** keep **Simulator** and press **Connect**. Four channels start
to move.

**With a board on a USB or serial port,** choose **Serial**, pick its port, set
the baud rate the board uses, and press **Connect**. The simplest thing a board
can send is lines of text, with commas between the values:

```
speed [rpm],temperature [C]
2998.7,35.4
2999.1,35.4
```

The first line names the channels. Without it they are called `ch1`, `ch2` and
so on. If the first column is the board's own time, choose **First column** under
Time.

**Over the network,** choose **UDP** and type the port the device sends to. If
Windows asks, allow Octant on your network. If the device waits for others to
connect to it, choose **TCP** and type its address and port.

If a device sends binary data, or you want its channels, units and limits set
each time, describe it once in a device file in `Documents\Octant\Devices`.
Right-click the name of a connected source and choose **Remember this device** to
have Octant write one.

### See it in 3D

A scene file (`.scene.toml`) joins a 3D model to a device's data. Open it like
a recording, or open a panel's **⋯** menu and choose **New 3D view…**. Drag to
turn the camera, scroll to come nearer, and double-click to put it back. The
Selection panel chooses what the camera follows. [The scene file](SCENE-FORMAT.md)
says how to write one for your own model.

If your data says where it is, as latitude and longitude or in metres, press
**Whole path** at the upper right of the view to see the way it took. Above the
ground the path has a wall under it, green while an engine burned, and amber or red where a limit was passed. Point at it to see that
moment in your plots, and click a red part to go to its alert. **Back to the
vehicle** takes you back. **Path** in the Selection panel hides it.

### Put real ground under it

Octant draws a smooth Earth until it has elevation files, and then the real hills
and mountains. It reads files whose names end in `.hgt`, the format of NASA's
radar survey of the Earth. Each covers one degree by one degree and is named by
its south-west corner: `N36W119.hgt`. Put those you need in
`Documents\Octant\Terrain`, unpacked. The Selection panel names the file that is
missing where you are. Nothing is fetched from a network.

With real ground the path stands on the hills, and a vehicle's label says
how high it is above the ground. Altitudes count from mean sea level. If yours
count from the launch site, say how high that is with `ground` in
[the scene file](SCENE-FORMAT.md). Beside your last file the ground runs down to
the sea; that part is made up, and no height above it is shown.

### See it on a map

If a device or a file has channels named latitude and longitude, open a panel's
**⋯** menu and choose **New map**. Drag to move the map, scroll to come nearer,
and double-click to see all of the way again. Point at a track to see when the
vehicle was there; your plots show the same moment. The Selection panel changes
the look and chooses a vehicle to follow. The map works without a network.

### Know when something is wrong

Give a channel limits, in its device file or under **Limits** in the Selection
panel, and Octant watches it. When a value goes past a limit, the top bar says
how many alerts wait: amber for a warning, red for an alarm. Click there for the
list. Click an alert to see that moment in your plots, or **Acknowledge** once
you have seen it. Alerts also show as a line under the plots and on the
timeline, and on the map where the vehicle was then. A recording gives the same
alerts as the live data did.

Two more things you can ask for under **Limits**. With a **Hold** time, a value
has to be outside for so many seconds before there is an alert, which leaves out
short spikes. For an on/off or state channel, choose which states are a warning
or an alarm: there is an alert each time the channel enters one.

A device that stops sending is an alert too, with nothing to set: **No data**,
from the whole device or from the channels that are missing while others still
come. Octant learns how often each one sends, and says so after two seconds, or
later for one that is slow. A value that still comes but no longer changes is
not one of these.

## 7. Record

Press **Record** beside the name of the connected source, and **Stop** when you
are done. To miss nothing at the start, tick **Record from the first sample**
before you connect.

Press **Mark**, or the M key, when something happens: the mark becomes part of
the recording.

Recordings are in `Documents\Octant\Recordings`. Double-click one, or open it with
Ctrl O, and compare it as in step 3.

## 8. Save your work

Ctrl S saves a workspace: which files are open, the plots and how they are
arranged. Double-click it later to continue where you stopped.

A saved workspace is also a layout for other data. Open the new recording, choose
**Use a layout…** from the **+** beside Sources, and pick the workspace: its
views, pages, colors and limits now show the data you have open. Octant matches
the channels by their names, and says how many it did not find.

To keep one view for later, open its **⋯** menu and choose **Save as a
template…**. With other data open, **New from a template…** in the same menu
adds a view like it. Colors and limits stay those of the data you have open.

## If something is wrong

| What you see | What to do |
|---|---|
| **Waiting for the first data…** | Nothing arrives. Check the port, and that no other program has it open. |
| The source is connected but its values make no sense | The baud rate is probably wrong. |
| Channels called `ch1`, `ch2` | The board sent its line of names before you connected. Reset the board while Octant is connected. |
| **Stale** beside a source | The device stopped sending. |
| A file did not open | The notice at the top right says why. |

To remove Octant, use Windows' list of installed apps. Your recordings,
workspaces and settings stay.
