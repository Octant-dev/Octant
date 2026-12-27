/**
 * @file    board.h
 * @brief   The little a board must offer to carry a flight computer.
 *
 * carrier.c does the rest: it is the same on every board.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#ifndef BOARD_H
#define BOARD_H

#include <stdint.h>

/** Clocks, the serial port at 115200 baud 8N1, a cycle counter, a light. */
void Board_Init(void);

/** Gives the serial port one byte if it can take it; returns 1 if it did. Never waits. */
uint8_t Board_Send(uint8_t byte);

/** Processor cycles, wrapping. */
uint32_t Board_Cycles(void);
extern const uint32_t BOARD_CYCLES_PER_US;

/** The light shows life: it changes ten times a second while messages come. */
void Board_Light(uint8_t on);

/** The board's receive interrupt calls this for every byte. `broken` is 1 when the port reports an error. */
void Carrier_Received(uint8_t byte, uint8_t broken);

#endif /* BOARD_H */
