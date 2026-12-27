/**
 * @file    entry.c
 * @brief   Guidance and control of entry.h.
 *
 * High up, the bank angle sets how much of the lift holds the vehicle up, and
 * so how far it glides; the closed formula of an equilibrium glide gives the
 * share that ends at the runway. It banks to the side the runway is on and
 * changes sides when it points too far past it. Lower down it follows a
 * straight descent along a path of three pieces: to a circle, round it until
 * it faces the runway, and straight on.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#include "entry.h"
#include "craft.h"
#include <string.h>

#define RAD             0.017453292519943295
#define DEG             57.29577951308232
#define G0              9.80665

/* The runway, Cape Canaveral: its middle, the way it runs, half its length. */
#define RUNWAY_LAT      28.615
#define RUNWAY_LON      (-80.694)
#define RUNWAY_HEADING  330.0
#define RUNWAY_HALF     2286.0

/* What it believes of itself. */
#define AREA            26.612
#define MASS            11000.0
#define LENGTH          8.608
#define SPAN            4.234
#define ROLL_INERTIA    14000.0
#define PITCH_INERTIA   62000.0
#define YAW_INERTIA     66000.0

#define HOME_TIME       3300.0          /* s from the burn to the runway                     */
#define SLOW_ENOUGH     750.0           /* m/s: the approach takes over                      */
#define APPROACH_RANGE  92000.0         /* m: where that should happen                       */
#define SLOPE           0.335           /* the straight descent, height over distance        */
#define CIRCLE          6000.0          /* m, its radius                                     */
#define AIM             (-250.0)        /* m past the threshold: where the descent points    */
#define GLIDE_PRESSURE  11500.0         /* Pa of moving air it holds on the way down         */
#define FLARE_PULL      2.2             /* m/s2                                              */

static double Smooth(double low, double high, double x)
{
    const double t = Clamp((x - low) / (high - low), 0.0, 1.0);
    return t * t * (3.0 - (2.0 * t));
}

static double Round(double angle)       /* to -180..180 deg */
{
    double a = fmod(angle + 180.0, 360.0);
    if (a < 0.0) { a += 360.0; }
    return a - 180.0;
}

static double Toward(double now, double goal, double step) { return now + Clamp(goal - now, -step, step); }

/* Lift and drag of the shape. */
static double Lift(double attack, double mach, double *drag)
{
    const double f = Smooth(0.9, 5.0, mach);
    const double slow = 0.044 * (attack + 0.5);
    const double s = sin(attack * RAD);
    const double c = cos(attack * RAD);
    const double normal = (2.0 * s * s) + (0.3 * s);

    if (drag != 0)
    {
        const double past = (mach - 1.1) / 0.35;
        const double shock = 0.07 * exp(-past * past);
        *drag = ((1.0 - f) * (0.055 + shock + (0.30 * slow * slow))) + (f * ((normal * s) + (0.06 * c)));
    }
    return ((1.0 - f) * slow) + (f * ((normal * c) - (0.06 * s)));
}

/* The angle of attack that gives the lift coefficient `lift`. */
static double AttackFor(double lift, double mach)
{
    double low = 0.0;
    double high = 20.0;
    uint32_t i;

    for (i = 0U; i < 9U; i++)
    {
        const double middle = 0.5 * (low + high);
        if (Lift(middle, mach, 0) < lift) { low = middle; } else { high = middle; }
    }
    return 0.5 * (low + high);
}

static Vec3 RunwayUp(void)
{
    const double c = cos(RUNWAY_LAT * RAD);
    return V3(c * cos(RUNWAY_LON * RAD), c * sin(RUNWAY_LON * RAD), sin(RUNWAY_LAT * RAD));
}

void Entry_Init(Entry *e)
{
    (void)memset(e, 0, sizeof *e);
    e->attack = 40.0;
    e->final = 10000.0;
}

void Entry_Opportunity(const Nav *n, double *along, double *aside)
{
    /* Where the runway will be when the vehicle gets there, not where it is. */
    const double turn = EARTH_TURN * ((0.001 * (double)n->t_ms) + HOME_TIME);
    const Vec3 fixed = RunwayUp();
    const Vec3 there = V3((cos(turn) * fixed.x) - (sin(turn) * fixed.y), (sin(turn) * fixed.x) + (cos(turn) * fixed.y), fixed.z);
    const Vec3 up = V3_Unit(n->r);
    const Vec3 normal = V3_Unit(V3_Cross(n->r, n->v));
    const double a = atan2(V3_Dot(there, V3_Cross(normal, up)), V3_Dot(there, up)) * DEG;

    *along = (a < 0.0) ? (a + 360.0) : a;
    *aside = asin(Clamp(V3_Dot(there, normal), -1.0, 1.0)) * DEG;
}

Vec3 Entry_Error(const Nav *n, Vec3 air, double attack, double bank)
{
    const Vec3 ahead = V3_Unit(air);
    const Vec3 right = V3_Unit(V3_Cross(ahead, V3_Unit(n->r)));
    const Vec3 above = V3_Cross(right, ahead);
    const Vec3 lift = V3_Add(V3_Scale(above, cos(bank * RAD)), V3_Scale(right, sin(bank * RAD)));
    const Vec3 nose = V3_Add(V3_Scale(ahead, cos(attack * RAD)), V3_Scale(lift, sin(attack * RAD)));
    return Nav_Error(n, nose, V3_Cross(ahead, lift));
}

/* Where it is and how it moves, seen from the runway's middle: along the landing, right of it, up. */
typedef struct { double x, y, h, vh, speed, course; } Seen;

static Seen See(const Nav *n, double end)
{
    const Vec3 up = RunwayUp();
    const Vec3 east = V3_Unit(V3_Cross(V3(0.0, 0.0, 1.0), up));
    const Vec3 north = V3_Cross(up, east);
    const Vec3 along = V3_Add(V3_Scale(north, cos(RUNWAY_HEADING * RAD) * end), V3_Scale(east, sin(RUNWAY_HEADING * RAD) * end));
    const Vec3 right = V3_Cross(along, up);
    const Vec3 r = Nav_Fixed(n, n->r);
    const Vec3 v = Nav_Fixed(n, Nav_AirVelocity(n));
    const double vx = V3_Dot(v, along);
    const double vy = V3_Dot(v, right);
    Seen o;

    o.x = V3_Dot(r, along);
    o.y = V3_Dot(r, right);
    o.h = Nav_Altitude(n);
    o.vh = V3_Dot(n->v, V3_Unit(n->r));
    o.speed = sqrt((vx * vx) + (vy * vy));
    o.course = atan2(vy, vx) * DEG;
    return o;
}

/* ---- from orbital speed down: angle to the air by speed, bank by range ---- */

static void Glide(Entry *e, const Nav *n, double speed, double mach)
{
    const Vec3 up = RunwayUp();
    const Vec3 here = V3_Unit(Nav_Fixed(n, n->r));
    const Vec3 way = Nav_Fixed(n, Nav_AirVelocity(n));
    const Vec3 right = V3_Unit(V3_Cross(way, here));
    const Vec3 ahead = V3_Cross(here, right);
    const double off = atan2(V3_Dot(up, right), V3_Dot(up, ahead)) * DEG;
    const double circular = EARTH_MU / V3_Len(n->r);
    double drag;
    double lift;

    e->range = EARTH_RADIUS * acos(Clamp(V3_Dot(here, up), -1.0, 1.0));
    e->aside = EARTH_RADIUS * asin(Clamp(V3_Dot(up, right), -1.0, 1.0));
    e->attack = Clamp(12.0 + ((mach - 2.5) * 3.5), 12.0, 40.0);
    lift = Lift(e->attack, mach, &drag);
    if (n->dynamic_pressure < 150.0)
    {
        e->bank = 0.0;
    }
    else
    {
        /* The share of the lift that must point up for an equilibrium glide to end where the approach begins. */
        const double left = 1.0 - Clamp(V3_Dot(n->v, n->v) / circular, 0.0, 0.995);
        const double end = 1.0 - (SLOW_ENOUGH * SLOW_ENOUGH / circular);
        const double far = Clamp(e->range - APPROACH_RANGE, 1000.0, 2.0e7);
        const double needs = 2.0 * far / (EARTH_RADIUS * log(Clamp(end / left, 1.0001, 1000.0)));
        const double sinks = -2.0 * 7500.0 * G0 / (speed * Clamp(needs, 0.2, 2.0));
        const double climb = V3_Dot(n->v, V3_Unit(n->r));
        const double share = (needs * drag / lift) + (0.004 * (sinks - climb));
        /* Towards the runway; to the other side once it points too far past it. */
        const double band = Clamp(4.0 + (speed * 0.0016), 5.0, 14.0);

        if (e->side == 0.0) { e->side = (off > 0.0) ? 1.0 : -1.0; }
        if (off > band) { e->side = 1.0; }
        if (off < -band) { e->side = -1.0; }
        e->bank = e->side * acos(Clamp(share, 0.17, 1.0)) * DEG;
    }
}

/* ---- the last hundred kilometres ---- */

typedef struct { double left, heading, away, arc; } Path;   /* m; the way to fly now, deg; m outside the circle; deg to go round it */

/* The path left when it circles on `side` and lands along x. */
static Path PathOf(const Seen *o, double side, double final)
{
    const double cx = -RUNWAY_HALF - final - o->x;
    const double cy = (side * CIRCLE) - o->y;
    const double d = sqrt((cx * cx) + (cy * cy));
    const double lean = (d > CIRCLE) ? (asin(CIRCLE / d) * DEG) : 90.0;
    const double straight = (d > CIRCLE) ? sqrt((d * d) - (CIRCLE * CIRCLE)) : 0.0;
    Path p;

    p.heading = Round((atan2(cy, cx) * DEG) - (side * lean));
    p.arc = -side * p.heading;
    if (p.arc < 0.0) { p.arc += 360.0; }
    p.away = d - CIRCLE;
    p.left = straight + (CIRCLE * p.arc * RAD) + final;
    return p;
}

/* Which end of the runway, and which side of it to circle on: the shortest way, turns counted. */
static void Choose(Entry *e, const Nav *n)
{
    double best = 1.0e9;
    int32_t end;
    int32_t side;

    for (end = -1; end <= 1; end += 2)
    {
        const Seen o = See(n, (double)end);
        for (side = -1; side <= 1; side += 2)
        {
            const Path p = PathOf(&o, (double)side, e->final);
            const double turn = Round(p.heading - o.course);
            const double cost = p.left + (300.0 * ((turn < 0.0) ? -turn : turn));
            if (cost < best) { best = cost; e->end = (double)end; e->side = (double)side; }
        }
    }
}

static double BankFor(double turn_rate, double speed, double most)
{
    return Clamp(atan(turn_rate * speed / G0) * DEG, -most, most);
}

static void Approach(Entry *e, const Nav *n, double pressure, double speed, double mach)
{
    const Seen o = See(n, e->end);
    const Path p = PathOf(&o, e->side, e->final);
    const double to_line = -RUNWAY_HALF - o.x;
    const double most = (o.h < 400.0) ? 15.0 : ((mach > 1.2) ? 35.0 : 45.0);
    double left = p.left;
    double top = (mach > 1.2) ? 13.0 : 14.0;
    double pull;

    if ((o.course < 50.0) && (o.course > -50.0) && (o.y < 3000.0) && (o.y > -3000.0)
        && ((p.arc < 25.0) || (p.arc > 335.0) || (to_line < e->final)))
    {
        /* On the last straight: steer for a point ahead on the middle line. */
        const double ahead = Clamp(8.0 * o.speed, 900.0, 2500.0);
        const double wanted = -atan(o.y / ahead) * DEG;
        left = to_line;
        e->bank = BankFor(0.40 * (wanted - o.course) * RAD, o.speed, most);
    }
    else if (p.away < (1.2 * o.speed))
    {
        /* Round the circle. */
        const double rate = (e->side * o.speed / CIRCLE) + (0.30 * Round(p.heading - o.course) * RAD) + (e->side * 0.00004 * p.away);
        e->bank = BankFor(rate, o.speed, 50.0);
    }
    else
    {
        e->bank = BankFor(0.20 * Round(p.heading - o.course) * RAD, o.speed, most);
        /* Too high: a longer last straight; too low: a shorter one. */
        e->final = Clamp(e->final + (0.004 * ((o.h / SLOPE) - (left - AIM))), 6500.0, 16000.0);
    }
    e->range = left;
    e->aside = o.y;

    if (e->leg == FLARE)
    {
        const double wheels = (o.h > 2.0) ? (o.h - 2.0) : 0.0;
        const double climb = -sqrt((2.0 * FLARE_PULL * wheels) + 0.4);
        pull = ((wheels > 1.0) ? FLARE_PULL : 0.0) + (1.3 * (climb - o.vh));
        e->speed_brake = 0.0;
        top = 18.0;
    }
    else
    {
        const double climb = -(o.speed * SLOPE) + Clamp(0.07 * (((left - AIM) * SLOPE) - o.h), -45.0, 45.0);
        pull = 0.45 * (climb - o.vh);
        e->speed_brake = Clamp(0.35 + ((pressure - GLIDE_PRESSURE) / 5000.0), 0.0, 1.0);
        if (o.h < ((o.vh * o.vh / (2.0 * FLARE_PULL)) + 12.0)) { e->leg = FLARE; }
    }
    if (o.h < 450.0) { e->gear = 125.0F; }
    {
        const double flat = o.speed / speed;            /* the cosine of the path's angle */
        const double lean = cos(e->bank * RAD);
        const double lift = (Clamp(pull, -6.0, 12.0) + (G0 * flat * flat)) / (flat * lean);     /* m/s2 */
        e->attack = Clamp(AttackFor(MASS * lift / (pressure * AREA), mach), 0.0, top);
        /* A path that curves needs the nose to turn with it. */
        e->curve = Clamp((lift - (G0 * flat * lean)) / speed, -0.05, 0.08);
    }
}

/* ---- on the wheels ---- */

static void RollOut(Entry *e, const Nav *n, double speed, double dt)
{
    const Seen o = See(n, e->end);
    const Vec3 up = V3_Unit(n->r);
    const Vec3 nose = Q_Rotate(n->q, V3(1.0, 0.0, 0.0));
    const Vec3 right = V3_Unit(V3_Cross(nose, up));
    const double wanted = Clamp(-0.12 * o.y, -4.0, 4.0);
    const double off = Clamp((wanted - o.course) * RAD, -0.1, 0.1);
    const double pitch = asin(Clamp(V3_Dot(nose, up), -1.0, 1.0)) * DEG;

    /* The nose comes down slowly and is never lifted again, for the elevons soon are too weak to hold it; the wheels brake once it is down, for braking throws it down. */
    e->pitch = Toward(e->pitch, -0.5, 3.0 * dt);
    if (pitch < e->pitch) { e->pitch = (pitch > -0.5) ? pitch : -0.5; }
    e->want = V3_Scale(Nav_Error(n, V3_Add(V3_Cross(up, right), V3_Scale(up, tan(e->pitch * RAD))), right), 1.5);
    e->want.y = Clamp(e->want.y, -0.06, 0.12);
    e->want.z = 1.2 * off;
    e->speed_brake = 1.0;
    e->range = -RUNWAY_HALF - o.x;
    e->aside = o.y;
    e->attack = e->pitch;
    e->bank = 0.0;
    if ((e->pitch <= -0.5) && (V3_Dot(nose, up) < 0.012) && (speed < 95.0)) { e->wheel_brake = 1U; }
    if (speed < 0.4) { e->leg = STOPPED; }
}

/* ---- control ---- */

static void Surfaces(Entry *e, const Nav *n, double pressure, double mach, double dt)
{
    const double force = Clamp(pressure, 300.0, 40000.0) * AREA;
    const double rudder = 0.0010 * (1.0 - (0.8 * Smooth(0.9, 5.0, mach)));
    const Vec3 lack = V3_Sub(e->want, n->rate);
    const double damp = PITCH_INERTIA * 5.0 / (force * LENGTH * 0.0035);
    double pitch;
    double roll;

    e->trim = Clamp(e->trim - (1.2 * dt * damp * lack.y), -25.0, 25.0);
    pitch = Clamp(e->trim - (damp * lack.y), -28.0, 28.0);
    roll = Clamp(ROLL_INERTIA * 4.0 * lack.x / (force * SPAN * 0.0012), -20.0, 20.0);
    e->surface[0] = (float)Clamp(pitch + roll, -30.0, 30.0);
    e->surface[1] = (float)Clamp(pitch - roll, -30.0, 30.0);
    e->surface[2] = (float)(-30.0 * e->speed_brake);
    e->surface[3] = e->surface[2];
    e->surface[4] = (float)(30.0 * e->speed_brake);
    e->surface[5] = e->surface[4];
    e->surface[6] = (float)Clamp(-YAW_INERTIA * 2.0 * lack.z / (force * SPAN * rudder), -30.0, 30.0);
}

void Entry_Step(Entry *e, const Nav *n, const ActuatorsIn *in, double dt)
{
    const uint8_t probes = (in->pressure > 800.0F) ? 1U : 0U;
    const double pressure = (probes != 0U) ? (double)in->pressure : n->dynamic_pressure;
    Vec3 air = Nav_AirVelocity(n);
    const double speed = V3_Len(air);
    const double mach = speed / 300.0;

    if ((e->leg < ROLLOUT) && (in->landed != 0U))
    {
        e->pitch = asin(Clamp(V3_Dot(Q_Rotate(n->q, V3(1.0, 0.0, 0.0)), V3_Unit(n->r)), -1.0, 1.0)) * DEG;
        e->leg = ROLLOUT;
    }
    if (e->leg == STOPPED)
    {
        (void)memset(e->surface, 0, sizeof e->surface);
        e->want = V3(0.0, 0.0, 0.0);
        e->speed_brake = 0.0;
    }
    else if (e->leg == ROLLOUT)
    {
        RollOut(e, n, speed, dt);
        Surfaces(e, n, pressure, mach, dt);
    }
    else
    {
        const double attack = e->attack;
        const double bank = e->bank;
        double gain;
        double most;
        Vec3 off;

        /* Guidance thinks five times a second, and at every step close to the ground. */
        e->guided++;
        if ((e->guided >= 10U) || (Nav_Altitude(n) < 1500.0))
        {
            const double step = dt * (double)e->guided;
            e->guided = 0U;
            if ((e->leg == GLIDE) && (speed < SLOW_ENOUGH) && (n->dynamic_pressure > 500.0))
            {
                e->leg = APPROACH;
                Choose(e, n);
            }
            if (e->leg == GLIDE) { Glide(e, n, speed, mach); }
            else { Approach(e, n, pressure, speed, mach); }
            e->bank = Toward(bank, e->bank, ((e->leg == GLIDE) ? 6.0 : 14.0) * step);
            e->attack = Toward(attack, e->attack, ((e->leg == GLIDE) ? 1.0 : 6.0) * step);
        }
        if (probes != 0U)
        {
            /* The probes feel the wind; navigation does not. */
            const double a = in->attack * RAD;
            const double b = in->slip * RAD;
            air = Q_Rotate(n->q, V3(cos(a) * cos(b), sin(b), sin(a) * cos(b)));
        }
        gain = (e->leg == GLIDE) ? 0.7 : 1.6;
        most = (e->leg == GLIDE) ? 0.12 : 0.45;
        off = Entry_Error(n, air, e->attack, e->bank);
        e->want = V3(Clamp(gain * off.x, -most, most), Clamp((1.4 * gain * off.y) + e->curve, -0.12, 0.12), Clamp(gain * off.z, -0.10, 0.10));
        Surfaces(e, n, pressure, mach, dt);
    }
}
