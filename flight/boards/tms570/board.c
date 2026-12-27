/**
 * @file    board.c
 * @brief   The rocket's board: a TMS570LC43x LaunchPad, 300 MHz.
 *
 * Uses the generated drivers of firmware/reference/halcogen as they are. The
 * serial port is SCI1, which the board's debug probe carries to the PC. Its
 * receive interrupt is VIM channel 13.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#include "../board.h"
#include "HL_gio.h"
#include "HL_reg_sci.h"
#include "HL_sci.h"
#include "HL_sys_core.h"
#include "HL_sys_pmu.h"
#include "HL_sys_vim.h"

#define PORT            sciREG1
#define VIM_SCI1        13U
#define LIGHT_PIN       6U              /* GIOB6, LED A */
#define ERRORS          0x07000000U     /* framing, overrun, parity */

const uint32_t BOARD_CYCLES_PER_US = 300U;

#pragma CODE_STATE(Receive, 32)
#pragma INTERRUPT(Receive, IRQ)
static void Receive(void)
{
    const uint32 flags = PORT->FLR;

    if ((flags & ERRORS) != 0U) { PORT->FLR = ERRORS; }
    if ((flags & (uint32)SCI_RX_INT) != 0U)
    {
        Carrier_Received((uint8_t)(PORT->RD & 0xFFU), ((flags & ERRORS) != 0U) ? 1U : 0U);
    }
}

void Board_Init(void)
{
    gioInit();
    gioSetDirection(gioPORTB, (1U << LIGHT_PIN));
    sciInit();
    _pmuInit_();
    _pmuEnableCountersGlobal_();
    _pmuResetCycleCounter_();
    _pmuStartCounters_(pmuCYCLE_COUNTER);

    vimChannelMap(VIM_SCI1, VIM_SCI1, &Receive);
    vimEnableInterrupt(VIM_SCI1, SYS_IRQ);
    PORT->SETINT = (uint32)SCI_RX_INT;
    _enable_IRQ_interrupt_();
}

uint8_t Board_Send(uint8_t byte)
{
    uint8_t sent = 0U;

    if (sciIsTxReady(PORT) != 0U)
    {
        PORT->TD = byte;
        sent = 1U;
    }
    return sent;
}

uint32_t Board_Cycles(void) { return _pmuGetCycleCount_(); }
void Board_Light(uint8_t on) { gioSetBit(gioPORTB, LIGHT_PIN, on); }
