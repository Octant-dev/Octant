# Drawing Large Data

How Octant draws a channel of fifty million samples as quickly as one of a
hundred thousand, without losing a spike, and how it keeps 64 live channels at
60 frames a second. Each part names the file that does it.

## The problem

A plot 1 920 pixels wide has 1 920 columns. A channel sampled at 20 kHz for 40
minutes has 48 million samples, so each column stands for 25 000 of them.

Reading them all, only to find the lowest and highest in each column, takes 0.4 s
for one channel. A frame has 16.7 ms, for every channel. Drawing one sample in
25 000 instead is quick and wrong: a spike of one sample, which may be the reason
for looking, is gone, and others appear and vanish while the view moves.

## What a column needs

Within one column of pixels, all a line through the samples can show is how far down
and up it went, and where it came in and went out. So four numbers a column are
enough: **first, last, lowest, highest**. The plot fills the column from the lowest
to the highest and joins it to the next. A spike of a single sample is the highest
of its column, so it is always there.

When the view holds at most two samples a column, the samples themselves are drawn.

([`lod/points.rs`](../origin/src/lod/points.rs))

## Finding them without reading the samples

First and last are two lookups. Lowest and highest come from a summary made once:

1. The samples are cut into **blocks of 32**, and the lowest and highest of each
   block are kept.
2. Above the blocks lies a **pyramid**: each entry covers two of the level below.
3. Any run of blocks is then answered from a few entries of the pyramid.

The summary takes about a sixteenth of the room of the values. The cost of a column
no longer depends on how many samples it holds, only, slightly, on how many
levels there are.

A column rarely begins exactly where a block does. When columns hold 16 blocks or more,
their edges move to the next start of a block, by less than a sixteenth of a column. When they
hold fewer, the samples at both ends are read one by one.

([`lod/min_max.rs`](../origin/src/lod/min_max.rs), [`pyramid.rs`](../origin/src/pyramid.rs))

The same pyramid over sums gives the mean and the deviation of any range
([`sums.rs`](../origin/src/sums.rs)), and one over sets of states draws on/off and
state channels ([`lod/runs.rs`](../origin/src/lod/runs.rs)).

## Data that is still arriving

Samples are stored in **chunks of 8 192**, each with its own summaries. A chunk that is
full never changes again. So new samples touch only the last chunk, and dropping the oldest
history frees whole chunks and moves nothing
([`column.rs`](../origin/src/column.rs), [`lod/numeric.rs`](../origin/src/lod/numeric.rs)).

A plot that follows live data moves a little every frame. If its columns were counted from
the left edge of the view, all of them would change each time. Octant lays the columns of
live channels on a **fixed grid of time** instead: when the view moves, the columns already
worked out stay as they are, and only the newest few are read
([`kept.rs`](../origin/src/kept.rs)).

## From columns to triangles

Neighboring columns are joined into one strip, four corners a column, with an edge that
fades over a pixel. It covers the same pixels as a line drawn up and down in every
column, with a third of the triangles
([`strip.rs`](../app/src/ui/views/plot/strip.rs)).

64 channels are still about 10 MB of triangles a frame. Three things keep that memory cheap:

- The meshes of earlier frames are used again.
- A plot is cut into meshes below half a megabyte, from which Windows hands out new, empty
  pages for every request.
- On Windows, Octant chooses the segment heap
  ([`octant.manifest`](../app/assets/windows/octant.manifest)). With the default one, the same
  picture took longer the more history was held.

## What must not happen in one frame

At this load the average frame matters less than the worst one. Two rules came from
measuring late frames:

- **Work that is due for every channel at once must be nearly free.** Each channel checks
  now and then whether its sample rate has changed. That took half a millisecond, but 64
  channels fed together are due together: a stop of 30 to 50 ms every few seconds. The
  intervals are now counted as they arrive, while the processor still has them at hand
  ([`channel/gaps.rs`](../origin/src/channel/gaps.rs)).
- **A cost for each gap adds up.** A lossy link leaves thousands of gaps. The statistics
  looked each up in the whole channel; now the search for one starts where the last ended
  ([`compute/statistics.rs`](../origin/src/compute/statistics.rs)).

## Measured

Intel Core i7-10850H laptop, Windows 11, release build, one thread. Medians of repeated calls
on one machine: they show the order of magnitude and are no guarantee.

One channel at 1 920 columns:

| Samples | Reading them all | Octant, whole channel | Octant, 1 % of it | Statistics of all | Summary made once |
|---|---|---|---|---|---|
| 100 000 | 0.5 ms | 0.24 ms | 0.004 ms | 0.6 µs | 1.6 ms |
| 1 000 000 | 3.8 ms | 0.13 ms | 0.06 ms | 0.7 µs | 15 ms |
| 10 000 000 | 73 ms | 0.32 ms | 0.24 ms | 0.7 µs | 0.13 s |
| 50 000 000 | 403 ms | 0.54 ms | 0.34 ms | 0.9 µs | 0.70 s |

100 000 samples take longer than a million because their columns hold too few blocks to
move to a block's start, so the ends of each are read.

A live view of 200 000 samples that moves by a frame at a time costs 0.02 to 0.06 ms on kept
columns, and 0.25 ms when all are worked out again.

The whole application at full load, and the time to open large files, are under
[Performance](../README.md#performance) in the README.

## Limits

- The lowest and highest are exact; how often a value occurred is not shown. A column with
  one spike looks like one with a thousand.
- All samples are held in memory: 17 bytes for each number, its time and its summaries.
- At full load 1 to 2 frames in 100 still come one refresh late.
