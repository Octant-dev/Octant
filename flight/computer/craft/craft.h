/**
 * @file    craft.h
 * @brief   What the spaceplane's computer knows about its own body.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#ifndef CRAFT_H
#define CRAFT_H

#define PORTS               26U
#define PORT_FORCE          110.0F      /* N, one thruster, estimated: not published  */
#define CRAFT_ROLL          25000.0F    /* kg m2, spaceplane and module, estimated    */
#define CRAFT_PITCH         190000.0F
#define ALONE_ROLL          14000.0F    /* the same without the module                */
#define ALONE_PITCH         64000.0F
#define ALONE_SHIFT         2.2F        /* m: its centre of mass is that far ahead     */

/** Thruster ports: place from the centre of mass (m) and the push each gives, body axes. */
extern const float PORT_AT[PORTS][3];
extern const float PORT_PUSH[PORTS][3];

#endif /* CRAFT_H */
