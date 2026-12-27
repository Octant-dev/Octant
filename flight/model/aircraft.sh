#!/usr/bin/env bash
# Builds flight/octant/petrel.glb, nightjar.glb, kestrel.glb and magpie.glb, the models of the scene files beside them. Needs Blender 5.
# Usage: bash flight/model/aircraft.sh
#
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
set -euo pipefail
cd "$(dirname "$0")"
for name in petrel nightjar kestrel magpie; do
  "${BLENDER:-/c/Program Files/Blender Foundation/Blender 5.3/blender.exe}" -b --factory-startup -P "$name.py" -- "$(cygpath -am ../octant)/$name.glb" | grep -E "Error|faces|Finished" &
done
wait
