/**
 * @file    nav.h
 * @brief   Where the vehicle is: inertial navigation corrected by satellite fixes.
 *
 * In space a star tracker holds the attitude. After an interruption, when the
 * satellites show it far from where it thinks it is, it believes them.
 *
 * Both computers use this file, each with its own instruments, so their
 * answers can be compared.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#ifndef NAV_H
#define NAV_H

#include "protocol.h"
#include "vec.h"

#define EARTH_RADIUS        6371000.0
#define EARTH_MU            3.986004418e14
#define EARTH_TURN          7.2921159e-5        /* rad/s */
#define ORBIT_INCLINATION   51.6                /* deg */

#define FAULT_GNSS_LOST     0x0008U             /* no satellite position for a second */

typedef struct
{
    Vec3     r, v;                      /* m, m/s, inertial */
    Quat     q;                         /* body to inertial */
    Vec3     rate;                      /* rad/s, body */
    double   load;                      /* m/s2 felt */
    double   air_pressure, dynamic_pressure;    /* Pa, from a model of the air */
    Vec3     pad;                       /* unit, Earth-fixed: the first fix */
    Vec3     normal;                    /* unit, of the wanted orbit, inertial */
    uint32_t t_ms, gnss_ms;
    uint16_t missed;                    /* inertial messages that never came */
    uint8_t  started, on_pad;
} Nav;

void Nav_Init(Nav *n);
/** Takes one inertial message; returns the seconds since the last one, 0 before the first fix. */
double Nav_Step(Nav *n, const Sense *s);
double Nav_Altitude(const Nav *n);
/** Takes the height over the ground from a radar, which close to it is better than any satellite. */
void Nav_Radar(Nav *n, double height);
Vec3 Nav_AirVelocity(const Nav *n);     /* relative to still air */
Vec3 Nav_Fixed(const Nav *n, Vec3 v);   /* an inertial vector in axes that turn with the Earth */
Vec3 Nav_Downrange(const Nav *n);       /* unit, level, along the wanted orbit */
void Nav_Report(const Nav *n, NavReport *out);
/** The turn (w, x, y, z) from body axes to north, east and down where the vehicle is. */
void Nav_Attitude(const Nav *n, float q[4]);
/** The small body turn (rad) from the attitude now to the one with these axes. */
Vec3 Nav_Error(const Nav *n, Vec3 nose, Vec3 right);

#endif /* NAV_H */
