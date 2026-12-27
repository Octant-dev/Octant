/**
 * @file    vehicle.c
 * @brief   Mass and balance of the launch vehicle, stage by stage.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#include "vehicle.h"

typedef struct { double mass, station, length, radius; } Lump;

static void Add(MassProps *m, double *moment, double *square, Lump l)
{
    m->mass += l.mass;
    *moment += l.mass * l.station;
    *square += (l.mass * l.station * l.station) + (l.mass * ((3.0 * l.radius * l.radius) + (l.length * l.length)) / 12.0);
    m->roll_inertia += 0.5 * l.mass * l.radius * l.radius;
}

MassProps Vehicle_Mass(Attached a, double core_propellant, double upper_propellant, double srb_left)
{
    MassProps m = { 0.0, 0.0, 0.0, 0.0 };
    double moment = 0.0;
    double square = 0.0;
    const double core_part = core_propellant / CORE_PROPELLANT;
    const double upper_part = upper_propellant / UPPER_PROPELLANT;
    const Lump craft = { 15500.0, 52.5, 12.0, 1.8 };

    Add(&m, &moment, &square, craft);
    if (a.core != 0U)
    {
        const Lump dry = { 36000.0, 14.0, 33.0, 2.6 };
        const Lump full = { core_propellant, 2.5 + (14.0 * core_part), 28.0 * core_part, 1.0 };
        Add(&m, &moment, &square, dry);
        Add(&m, &moment, &square, full);
    }
    if (a.srbs != 0U)
    {
        const Lump four = { 4.0 * (5200.0 + (47900.0 * srb_left)), 10.5, 20.0, 5.0 };
        Add(&m, &moment, &square, four);
    }
    if (a.upper != 0U)
    {
        const Lump dry = { 5800.0, 40.0, 11.0, 2.6 };
        const Lump full = { upper_propellant, 35.5 + (4.7 * upper_part), 9.4 * upper_part, 1.0 };
        Add(&m, &moment, &square, dry);
        Add(&m, &moment, &square, full);
    }
    if (a.fairing != 0U)
    {
        const Lump shell = { 4000.0, 56.0, 21.0, 2.7 };
        Add(&m, &moment, &square, shell);
    }
    m.cg = moment / m.mass;
    m.pitch_inertia = square - (m.mass * m.cg * m.cg);
    return m;
}
