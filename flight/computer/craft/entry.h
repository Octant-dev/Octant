/**
 * @file    entry.h
 * @brief   The way home: from the first air to a stop on the runway.
 *
 * Guidance says which angle to the air, bank and speed brake take the
 * spaceplane to the runway; control turns them into turn rates and surfaces.
 * It has no engine: height and speed are all it has to spend.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#ifndef ENTRY_H
#define ENTRY_H

#include "nav.h"

typedef enum { GLIDE = 0, APPROACH, FLARE, ROLLOUT, STOPPED } Leg;

typedef struct
{
    Leg      leg;
    double   attack, bank;              /* commanded, deg                             */
    double   speed_brake;               /* 0 to 1                                     */
    double   range;                     /* to the runway along the path, m            */
    double   aside;                     /* from the runway's middle line, m, right +  */
    double   pitch;                     /* on the wheels, deg                         */
    double   trim, final;               /* deg; length of the last straight, m        */
    double   side, end;                 /* which way it circles and lands, +1 or -1   */
    double   curve;                     /* turn rate its own path needs, rad/s        */
    Vec3     want;                      /* turn rates wanted, body axes, rad/s        */
    float    surface[SURFACES], gear;   /* deg                                        */
    uint8_t  wheel_brake, guided;       /* guided: steps since guidance last thought  */
} Entry;

void Entry_Init(Entry *e);
/** Degrees along the orbit to the point nearest the runway, and how far aside of the orbit it is. */
void Entry_Opportunity(const Nav *n, double *along, double *aside);
/** One control step of `dt` seconds. */
void Entry_Step(Entry *e, const Nav *n, const ActuatorsIn *in, double dt);
/** The body turn (rad) to the attitude with these angles (deg) to the oncoming air `air`. */
Vec3 Entry_Error(const Nav *n, Vec3 air, double attack, double bank);

#endif /* ENTRY_H */
