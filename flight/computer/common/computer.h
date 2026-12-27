/**
 * @file    computer.h
 * @brief   What a flight computer offers to whatever carries it: a PC process or a board.
 *
 * `rocket/` and `craft/` each implement these three functions; a build holds
 * one of them. Nothing here allocates or waits.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#ifndef COMPUTER_H
#define COMPUTER_H

#include <stdint.h>

typedef void (*SendFn)(const uint8_t *bytes, uint32_t length);

void Computer_Init(void);
/** Takes one whole message, without its checksum's doubt: `frame` came from Receiver_Push. */
void Computer_Take(uint8_t id, const uint8_t *frame);
/** After an inertial message: thinks, then sends. `step_us` and `bad` are what the carrier measured. */
void Computer_Step(SendFn send, float step_us, uint16_t bad);

#endif /* COMPUTER_H */
