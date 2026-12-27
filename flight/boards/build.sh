#!/usr/bin/env bash
# Builds the flight computers for their boards with the compilers that come with TI's Code Composer Studio.
#
#   flight/boards/build.sh                builds both into target/boards
#   flight/boards/build.sh flash tms570   writes the rocket's computer to the LaunchPad over its debug probe
#   flight/boards/build.sh flash stm32 D  writes the spaceplane's to the Nucleo by copying it to its drive
#
# CCS names the folder that holds Code Composer Studio (default C:/ti/ccs2101/ccs).
#
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
set -eu
cd "$(dirname "$0")/../.."
ccs="${CCS:-C:/ti/ccs2101/ccs}"
r5="$ccs/tools/compiler/ti-cgt-arm_20.2.7.LTS"
m4="$ccs/tools/compiler/ti-cgt-armllvm_5.1.1.LTS"
out=target/boards
hal=firmware/reference/halcogen
code=flight/computer

if [ "${1:-}" = flash ]; then
  case "${2:-}" in
    tms570) "$ccs/ccs_base/DebugServer/bin/DSLite.exe" flash -c firmware/reference/ccs/targetConfigs/TMS570LC43xx.ccxml -f -v -u "$out/rocket.out" ;;
    stm32) drive="${3:?the drive letter of the Nucleo}"; cp "$out/craft.bin" "/${drive,,}/" ;;
    *) echo "flash tms570, or flash stm32 <drive letter>" >&2; exit 2 ;;
  esac
  exit
fi

mkdir -p "$out/r5"
generated=$(ls "$hal"/source/*.c "$hal"/source/*.asm | grep -v HL_sys_main.c)
# shellcheck disable=SC2086
"$r5/bin/armcl" -mv7R5 --code_state=32 --float_support=VFPv3D16 --c99 -O2 --enum_type=packed --diag_suppress=225,880 \
  -I"$r5/include" -I"$hal/include" -I$code/common -I$code/rocket -Iflight/boards --obj_directory="$out/r5" \
  $generated $code/common/*.c $code/rocket/*.c flight/boards/carrier.c flight/boards/tms570/board.c \
  -z --be32 --heap_size=0x800 -i"$r5/lib" -llibc.a -m "$out/rocket.map" -o "$out/rocket.out" "$hal/source/HL_sys_link.cmd"

"$m4/bin/tiarmclang.exe" -mcpu=cortex-m4 -mfloat-abi=hard -mfpu=fpv4-sp-d16 -mlittle-endian -O2 -std=c99 -Wall -Wextra -Werror \
  -Wno-gnu-designator -I$code/common -I$code/craft -Iflight/boards \
  $code/common/*.c $code/craft/*.c flight/boards/carrier.c flight/boards/stm32/board.c \
  -Wl,--rom_model -Wl,-m,"$out/craft.map" -Wl,flight/boards/stm32/link.cmd -o "$out/craft.out"
"$m4/bin/tiarmobjcopy.exe" -O binary "$out/craft.out" "$out/craft.bin"
ls -l "$out"/rocket.out "$out"/craft.bin
