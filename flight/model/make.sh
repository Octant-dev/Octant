#!/usr/bin/env bash
# Builds flight/octant/stack.glb, the model of the scene file beside it: paints the livery, then gives the
# launch stack its detailed rocket.
# Needs node, Edge or Chrome, and Blender 5. Usage: bash flight/model/make.sh <launch-stack.glb>
#
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
set -euo pipefail
stack=$(cygpath -am "$1"); cd "$(dirname "$0")"; here=$(cygpath -am ../../target/model); mkdir -p "$here"; node livery.js "$here"
for picture in color orm; do
  "${BROWSER:-/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe}" --headless --disable-gpu --hide-scrollbars \
    --window-size=4096,2048 --screenshot="$here/livery-$picture.png" "file:///$here/livery-$picture.svg" 2>/dev/null
done
"${BLENDER:-/c/Program Files/Blender Foundation/Blender 5.3/blender.exe}" -b --factory-startup -P rocket.py -- "$stack" "$here" "$(cygpath -am ../octant)/stack.glb" | grep -E "Error|Finished"
