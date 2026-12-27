/**
 * @file    vehicle.h
 * @brief   What the flight computer believes about the vehicle it flies.
 *
 * Published figures where there are any (ULA, Northrop Grumman, Aerojet
 * Rocketdyne), otherwise estimates. The simulator has its own, slightly
 * different vehicle: a flight computer never knows the truth exactly.
 * Stations are metres forward of the engine plane.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#ifndef VEHICLE_H
#define VEHICLE_H

#include "vec.h"
#include <stdint.h>

#define MAIN_THRUST_VAC     2700000.0   /* N, one main engine at full throttle, estimated from 2.45 MN at sea level */
#define MAIN_EXIT_AREA      2.60        /* m2 */
#define MAIN_PRESSURE       134.0       /* bar at full throttle */
#define MAIN_MIN_THROTTLE   0.40
#define MAIN_OFFSET         1.25        /* m, each engine from the axis */
#define SRB_THRUST_VAC      2080000.0   /* N at SRB_PRESSURE */
#define SRB_PRESSURE        90.0        /* bar, estimated */
#define UPPER_THRUST        106000.0    /* N, one upper-stage engine */
#define UPPER_EXHAUST       4442.0      /* m/s */
#define UPPER_PRESSURE      44.0        /* bar */
#define UPPER_OFFSET        0.95
#define GIMBAL_MAIN         0.0873      /* rad, 5 deg */
#define GIMBAL_UPPER        0.0698      /* rad, 4 deg */

#define CORE_PROPELLANT     454000.0
#define UPPER_PROPELLANT    54000.0

typedef struct { uint8_t srbs, core, upper, fairing; } Attached;
typedef struct { double mass, cg, roll_inertia, pitch_inertia; } MassProps;

MassProps Vehicle_Mass(Attached a, double core_propellant, double upper_propellant, double srb_left);

#endif /* VEHICLE_H */
