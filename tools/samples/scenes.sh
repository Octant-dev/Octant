#!/usr/bin/env bash
# Makes the two flights and the drive that come with Octant, in target/samples/scenes: for each a recording,
# its 3D scene with the model, and a workspace that opens them. With the model of the launch stack
# (flight/model/make.sh) it also makes the orbital mission, in target/samples/mission: some 420 MB, which
# neither the repository nor the installer holds.
#
#   tools/samples/scenes.sh
#
# The simulator flies the two, so it needs a C compiler; the models need Blender, once (flight/model/aircraft.sh).
#
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
set -euo pipefail
cd "$(dirname "$0")/../.."

for vehicle in kestrel petrel; do
  [ -f "flight/octant/$vehicle.glb" ] || bash flight/model/aircraft.sh
  cargo run --release --quiet -p flight-sim --bin "$vehicle" -- --speed 0 --record target/samples
done
[ -f flight/octant/magpie.glb ] || bash flight/model/aircraft.sh
mission=()
if [ -f flight/octant/stack.glb ]; then
  cargo run --release --quiet -p flight-sim --bin flight-sim -- --speed 0 --record target/samples
  mission=(tests::sample_flights::the_sample_mission_is_written)
else
  echo "samples: flight/octant/stack.glb is not there; the orbital mission is left out" >&2
fi
cargo test --quiet -p octant --lib -- --ignored --exact tests::sample_flights::the_sample_flights_are_written \
  tests::sample_drive::the_sample_drive_is_written "${mission[@]}"
ls -l target/samples/scenes
