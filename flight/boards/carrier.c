/**
 * @file    carrier.c
 * @brief   Runs a flight computer on a board: messages come in and leave on the serial port.
 *
 * Bytes are taken by an interrupt, so none is lost while the computer thinks.
 * The computer thinks once per inertial message, in the main loop.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#include "board.h"
#include "computer.h"
#include "protocol.h"

#define IN_SIZE     1024U               /* powers of two */
#define OUT_SIZE    2048U

/* Written by the interrupt only, except s_inTail. */
static volatile uint8_t  s_in[IN_SIZE];
static volatile uint32_t s_inHead = 0U;
static volatile uint32_t s_inTail = 0U;
static volatile uint32_t s_inLost = 0U;

static uint8_t  s_out[OUT_SIZE];
static uint32_t s_outHead = 0U;
static uint32_t s_outTail = 0U;
static uint32_t s_outLost = 0U;

void Carrier_Received(uint8_t byte, uint8_t broken)
{
    if ((broken != 0U) || ((s_inHead - s_inTail) >= IN_SIZE))
    {
        s_inLost++;
    }
    if ((s_inHead - s_inTail) < IN_SIZE)
    {
        s_in[s_inHead & (IN_SIZE - 1U)] = byte;
        s_inHead++;
    }
}

static void Pump(void)
{
    while ((s_outHead != s_outTail) && (Board_Send(s_out[s_outTail & (OUT_SIZE - 1U)]) != 0U))
    {
        s_outTail++;
    }
}

/* A message that does not fit is left out whole. */
static void Queue(const uint8_t *bytes, uint32_t length)
{
    uint32_t i;

    if ((OUT_SIZE - (s_outHead - s_outTail)) < length)
    {
        s_outLost++;
        return;
    }
    for (i = 0U; i < length; i++)
    {
        s_out[(s_outHead + i) & (OUT_SIZE - 1U)] = bytes[i];
    }
    s_outHead += length;
    Pump();
}

int main(void)
{
    static Receiver rx;
    float step_us = 0.0F;
    uint32_t steps = 0U;

    Board_Init();
    Computer_Init();
    for (;;)
    {
        Pump();
        if (s_inHead != s_inTail)
        {
            const uint8_t byte = s_in[s_inTail & (IN_SIZE - 1U)];
            uint8_t id;
            s_inTail++;
            id = Receiver_Push(&rx, byte);
            if (id != 0U)
            {
                const uint32_t start = Board_Cycles();
                Computer_Take(id, rx.bytes);
                if (id == MSG_SENSE)
                {
                    /* The time reported is that of the step before: this one is not over yet. */
                    Computer_Step(Queue, step_us, (uint16_t)(rx.bad + s_inLost + s_outLost));
                    step_us = (float)(Board_Cycles() - start) / (float)BOARD_CYCLES_PER_US;
                    steps++;
                    Board_Light((uint8_t)((steps / 5U) & 1U));
                }
            }
        }
    }
}
