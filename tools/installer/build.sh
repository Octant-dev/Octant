#!/usr/bin/env bash
# Builds Octant's Windows installer: target/installer/Octant-<version>-setup.exe.
#
#   tools/installer/build.sh
#
# Needs NSIS 3 (https://nsis.sourceforge.io): `makensis` on the path or named by MAKENSIS, or the copy the
# Tauri tools keep. Builds the release program and the samples with a 3D scene (tools/samples/scenes.sh) first.
# Nothing is signed: Windows warns about an unknown publisher.
#
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
set -euo pipefail
cd "$(dirname "$0")/../.."

target=x86_64-pc-windows-msvc
out=target/installer
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)

makensis=${MAKENSIS:-$(command -v makensis || true)}
[ -n "$makensis" ] || makensis="${LOCALAPPDATA:-}/tauri/NSIS/makensis.exe"
if [ ! -x "$makensis" ]; then
  echo "installer: NSIS was not found; install it or name makensis in MAKENSIS" >&2
  exit 2
fi

# A program carries the names of the folders it was built from. These say `octant` and `cargo` instead of
# where they are on this computer. Added to the flags of .cargo/config.toml, which RUSTFLAGS would replace.
home=$(cygpath -w "$HOME")
cargo_home=$(cygpath -w "${CARGO_HOME:-$HOME/.cargo}")
cargo build --release --locked -p octant --config \
  "target.$target.rustflags=['--remap-path-prefix=$cargo_home=cargo', '--remap-path-prefix=$(cygpath -w "$PWD")=octant']"
exe=target/release/octant.exe
if grep -qaiF "$home" "$exe"; then
  echo "installer: $exe names folders of $home" >&2
  exit 1
fi
# A clean Windows has no Visual C++ runtime (see .cargo/config.toml).
if grep -qai 'vcruntime140' "$exe"; then
  echo "installer: $exe needs the Visual C++ runtime, which a clean Windows does not have" >&2
  exit 1
fi

bash tools/samples/scenes.sh

mkdir -p "$out"
cargo metadata --format-version 1 --locked --filter-platform "$target" \
  | perl tools/installer/notices.pl . > "$out/THIRD-PARTY-NOTICES.txt"

{
  printf 'Octant is licensed under either of the two licenses below, at your option.\n\n'
  cat LICENSE-MIT
  printf '\n%s\n\n' "------------------------------------------------------------------------------"
  cat LICENSE-APACHE
} > "$out/LICENSE.txt"

perl tools/installer/guide.pl docs/GUIDE.md > "$out/guide.html"
perl tools/installer/guide.pl docs/SCENE-FORMAT.md > "$out/scene-format.html"

root=$(cygpath -w "$PWD")
setup="$root\\target\\installer\\Octant-$version-setup.exe"
MSYS2_ARG_CONV_EXCL='*' "$makensis" -V2 -WX -INPUTCHARSET UTF8 \
  "-DVERSION=$version" "-DROOT=$root" "-DEXE=$root\\target\\release\\octant.exe" \
  "-DNOTICES=$root\\target\\installer\\THIRD-PARTY-NOTICES.txt" "-DGUIDE=$root\\target\\installer\\guide.html" \
  "-DOUTPUT=$setup" \
  "$root\\tools\\installer\\octant.nsi"
sha256sum "$out/Octant-$version-setup.exe"
