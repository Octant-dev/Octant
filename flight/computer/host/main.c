/**
 * @file    main.c
 * @brief   A flight computer as a PC program: messages come on standard input and leave on standard output.
 *
 * After every inertial message it answers with its messages, so a simulator
 * that waits for the 50 Hz one stays in step with it at any speed.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#include "computer.h"
#include "protocol.h"
#include <stdio.h>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

static void Send(const uint8_t *bytes, uint32_t length) { (void)fwrite(bytes, 1U, length, stdout); }

int main(void)
{
    static Receiver rx;
    int c = 0;

#ifdef _WIN32
    (void)_setmode(_fileno(stdin), _O_BINARY);
    (void)_setmode(_fileno(stdout), _O_BINARY);
#endif
    Computer_Init();
    while ((c = getchar()) != EOF)
    {
        const uint8_t id = Receiver_Push(&rx, (uint8_t)c);
        if (id != 0U)
        {
            Computer_Take(id, rx.bytes);
        }
        if (id == MSG_SENSE)
        {
            Computer_Step(Send, 0.0F, (uint16_t)rx.bad);
            (void)fflush(stdout);
        }
    }
    return 0;
}
