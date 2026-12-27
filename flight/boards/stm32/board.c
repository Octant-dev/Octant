/**
 * @file    board.c
 * @brief   The spaceplane's board: an STM32F401RE Nucleo, 84 MHz.
 *
 * Written straight to the registers named in the reference manual (RM0368),
 * so nothing has to be installed to build it. The serial port is USART2 on
 * PA2 and PA3, which the board's debug probe carries to the PC.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#include "../board.h"

#define REG(address)    (*(volatile uint32_t *)(address))
#define RCC_CR          REG(0x40023800U)
#define RCC_PLLCFGR     REG(0x40023804U)
#define RCC_CFGR        REG(0x40023808U)
#define RCC_AHB1ENR     REG(0x40023830U)
#define RCC_APB1ENR     REG(0x40023840U)
#define FLASH_ACR       REG(0x40023C00U)
#define PWR_CR          REG(0x40007000U)
#define GPIOA_MODER     REG(0x40020000U)
#define GPIOA_PUPDR     REG(0x4002000CU)
#define GPIOA_BSRR      REG(0x40020018U)
#define GPIOA_AFRL      REG(0x40020020U)
#define USART2_SR       REG(0x40004400U)
#define USART2_DR       REG(0x40004404U)
#define USART2_BRR      REG(0x40004408U)
#define USART2_CR1      REG(0x4000440CU)
#define NVIC_ISER1      REG(0xE000E104U)
#define CPACR           REG(0xE000ED88U)
#define DEMCR           REG(0xE000EDFCU)
#define DWT_CTRL        REG(0xE0001000U)
#define DWT_CYCCNT      REG(0xE0001004U)

#define USART2_IRQ      38U

const uint32_t BOARD_CYCLES_PER_US = 84U;

extern uint32_t __STACK_END;
extern void _c_int00(void);

/* The floating-point unit must be on before the C start-up code runs. */
__attribute__((naked, noreturn)) static void Reset(void)
{
    __asm volatile(
        "ldr r0, =0xE000ED88\n"
        "ldr r1, [r0]\n"
        "orr r1, r1, #0x00F00000\n"
        "str r1, [r0]\n"
        "dsb\n"
        "isb\n"
        "ldr r0, =_c_int00\n"
        "bx  r0\n");
}

/* A fault stops the computer: the simulator then counts missing answers. */
static void Stop(void) { for (;;) { } }

static void Receive(void)
{
    const uint32_t flags = USART2_SR;

    if ((flags & 0x2FU) != 0U)      /* a byte, or an error, which reading the data clears */
    {
        const uint8_t byte = (uint8_t)USART2_DR;
        if ((flags & 0x20U) != 0U) { Carrier_Received(byte, ((flags & 0x0FU) != 0U) ? 1U : 0U); }
    }
}

typedef void (*Handler)(void);
__attribute__((section(".intvecs"), used)) static const Handler VECTORS[16U + USART2_IRQ + 1U] =
{
    (Handler)(uintptr_t)&__STACK_END, Reset, Stop, Stop, Stop, Stop, Stop, 0, 0, 0, 0, Stop, Stop, 0, Stop, Stop,
    [16U + USART2_IRQ] = Receive
};

static void Clock(void)
{
    /* The probe's 8 MHz clock, which is a crystal's; the chip's own is only good to 1 %. */
    uint32_t source = (1UL << 22);
    uint32_t divide = 8U;
    uint32_t wait = 0U;

    RCC_APB1ENR |= (1UL << 28);                                 /* power control */
    PWR_CR = (PWR_CR & ~(3UL << 14)) | (2UL << 14);             /* voltage for 84 MHz */
    FLASH_ACR = (1UL << 10) | (1UL << 9) | (1UL << 8) | 2UL;    /* caches, prefetch, 2 wait states */
    RCC_CR |= (1UL << 18);
    RCC_CR |= (1UL << 16);
    while (((RCC_CR & (1UL << 17)) == 0U) && (wait < 200000U)) { wait++; }
    if ((RCC_CR & (1UL << 17)) == 0U)
    {
        source = 0U;
        divide = 16U;
    }
    RCC_PLLCFGR = divide | (336UL << 6) | (1UL << 16) | source | (7UL << 24);   /* 1 MHz x 336 / 4 */
    RCC_CR |= (1UL << 24);
    while ((RCC_CR & (1UL << 25)) == 0U) { }
    RCC_CFGR = (4UL << 10) | 2UL;                               /* APB1 at half speed, run from the PLL */
    while ((RCC_CFGR & 0xCU) != 0x8U) { }
}

void Board_Init(void)
{
    Clock();
    RCC_AHB1ENR |= 1UL;
    RCC_APB1ENR |= (1UL << 17);
    (void)RCC_APB1ENR;
    GPIOA_MODER = (GPIOA_MODER & ~((3UL << 4) | (3UL << 6) | (3UL << 10))) | (2UL << 4) | (2UL << 6) | (1UL << 10);
    GPIOA_PUPDR = (GPIOA_PUPDR & ~(3UL << 6)) | (1UL << 6);
    GPIOA_AFRL = (GPIOA_AFRL & ~(0xFFUL << 8)) | (0x77UL << 8);
    USART2_BRR = 365U;                                          /* 42 MHz / 115200 */
    USART2_CR1 = (1UL << 13) | (1UL << 5) | (1UL << 3) | (1UL << 2);
    DEMCR |= (1UL << 24);
    DWT_CYCCNT = 0U;
    DWT_CTRL |= 1UL;
    NVIC_ISER1 = (1UL << (USART2_IRQ - 32U));
}

uint8_t Board_Send(uint8_t byte)
{
    uint8_t sent = 0U;

    if ((USART2_SR & 0x80U) != 0U)
    {
        USART2_DR = byte;
        sent = 1U;
    }
    return sent;
}

uint32_t Board_Cycles(void) { return DWT_CYCCNT; }
void Board_Light(uint8_t on) { GPIOA_BSRR = (on != 0U) ? (1UL << 5) : (1UL << 21); }
