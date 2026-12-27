/* Copyright (c) 2026 Arturo de los Rios.
   Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE. */
/* STM32F401RE: 512 KB of flash, 96 KB of memory. */
--stack_size=8192
--heap_size=0
--retain="*(.intvecs)"

MEMORY
{
    FLASH (RX) : origin=0x08000000 length=0x00080000
    RAM   (RW) : origin=0x20000000 length=0x00018000
}

SECTIONS
{
    .intvecs : > 0x08000000
    .text    : > FLASH
    .rodata  : > FLASH
    .cinit   : > FLASH
    .ARM.exidx : > FLASH
    .data    : > RAM
    .bss     : > RAM
    .stack   : > RAM (HIGH)
}
