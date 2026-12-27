/**
 * @file    craft.c
 * @brief   The spaceplane's flight computer: a passenger to orbit, then in charge.
 *
 * It navigates by itself from the pad on. When its separation switches open
 * it drifts clear, holds its attitude with its thrusters, unfolds wings and
 * arrays and moves every control surface through its range, comparing each
 * measured angle with its command. When its orbit leads past the runway it
 * turns its back to the way it flies, brakes with the module's engines, lets
 * the module go and glides home (entry.h).
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#include "craft.h"
#include "computer.h"
#include "entry.h"
#include "nav.h"
#include <string.h>

typedef enum { RIDING = 0, DRIFT, DEPLOY, SURFACE_CHECK, ORBIT, DEORBIT, FALL, ENTRY } Phase;     /* reported from ENTRY on with the leg of entry.h added */

#define FAULT_SURFACE       0x0004U     /* a surface does not follow its command */
#define FAULT_DEPLOY        0x0020U     /* a wing or array did not reach its place */

#define WING_FOLDED         70.0F       /* deg */
#define ARRAY_OPEN          90.0F
#define SWEEP               4.0         /* s, one surface */
#define AIR_WORKS           250.0       /* Pa: above it the surfaces steer */
#define BURN_ANGLE          192.0       /* deg before the runway, along the orbit */
#define TURN_ANGLE          10.0        /* deg: the turn for the burn begins that much earlier */
#define BURN_PERIGEE        20.0F       /* km: it burns until it would come down to here */

/* deg: elevon L R, upper flap L R, lower flap L R, rudder. Trailing edge down (rudder: left) is positive. */
static const float LOW[SURFACES] = { -30.0F, -30.0F, -30.0F, -30.0F, 0.0F, 0.0F, -30.0F };
static const float HIGH[SURFACES] = { 30.0F, 30.0F, 0.0F, 0.0F, 30.0F, 30.0F, 30.0F };

typedef struct
{
    Nav          nav;
    ActuatorsIn  in;
    Phase        phase;
    uint32_t     phase_ms, still_ms, off_ms, report;
    uint8_t      attached;
    int8_t       demand[3];
    uint32_t     sets[2][3][2];     /* ports to fire: with the module or alone, axis, + or - */
    uint16_t     faults;
    double       off;               /* rad from the attitude wanted */
    CraftCommand out;
    Entry        entry;
    NavReport    now;
} Craft;

static Craft s;

/* How well the ports of `set` turn the vehicle about `axis` alone: what they give it less what they give the others. */
static float Worth(float turns[PORTS][3], uint32_t set, uint32_t axis, float way)
{
    float sum[3] = { 0.0F, 0.0F, 0.0F };
    float worth;
    uint32_t i;
    uint32_t k;

    for (k = 0U; k < PORTS; k++)
    {
        if ((set & (1UL << k)) != 0U) { for (i = 0U; i < 3U; i++) { sum[i] += turns[k][i]; } }
    }
    worth = way * sum[axis];
    for (i = 0U; i < 3U; i++)
    {
        if (i != axis) { worth -= 2.0F * ((sum[i] < 0.0F) ? -sum[i] : sum[i]); }
    }
    return worth;
}

/* A port alone turns the vehicle about more than one axis. For each turn wanted this finds ports that
 * cancel each other's unwanted ones, by adding or dropping pairs for as long as that helps. */
static void ChooseSets(void)
{
    float turns[PORTS][3];
    uint32_t alone;
    uint32_t axis;
    uint32_t minus;
    uint32_t a;
    uint32_t b;

    for (alone = 0U; alone < 2U; alone++)
    {
        const float shift = (alone != 0U) ? -ALONE_SHIFT : 0.0F;
        const float roll = PORT_FORCE / ((alone != 0U) ? ALONE_ROLL : CRAFT_ROLL);
        const float pitch = PORT_FORCE / ((alone != 0U) ? ALONE_PITCH : CRAFT_PITCH);
        for (a = 0U; a < PORTS; a++)
        {
            const float *at = PORT_AT[a];
            const float *push = PORT_PUSH[a];
            turns[a][0] = ((at[1] * push[2]) - (at[2] * push[1])) * roll;
            turns[a][1] = ((at[2] * push[0]) - ((at[0] + shift) * push[2])) * pitch;
            turns[a][2] = (((at[0] + shift) * push[1]) - (at[1] * push[0])) * pitch;
        }
        for (axis = 0U; axis < 3U; axis++)
        {
            for (minus = 0U; minus < 2U; minus++)
            {
                const float way = (minus != 0U) ? -1.0F : 1.0F;
                uint32_t set = 0U;
                float best = 0.0F;
                uint8_t better = 1U;
                while (better != 0U)
                {
                    better = 0U;
                    for (a = 0U; a < PORTS; a++)
                    {
                        for (b = a; b < PORTS; b++)
                        {
                            const uint32_t other = set ^ ((1UL << a) | (1UL << b));
                            const float worth = Worth(turns, other, axis, way);
                            if (worth > (best + 1.0e-6F)) { best = worth; set = other; better = 1U; }
                        }
                    }
                }
                s.sets[alone][axis][minus] = set;
            }
        }
    }
}

void Computer_Init(void)
{
    (void)memset(&s, 0, sizeof s);
    Nav_Init(&s.nav);
    s.attached = 1U;
    ChooseSets();
    s.out.wing = WING_FOLDED;
    Entry_Init(&s.entry);
}

void Computer_Take(uint8_t id, const uint8_t *frame)
{
    if (id == MSG_SENSE)
    {
        Sense sense;
        Decode_Sense(frame, &sense);
        if (sense.t_ms < s.nav.t_ms) { Computer_Init(); }       /* time went back: a new flight */
        (void)Nav_Step(&s.nav, &sense);
        s.attached = ((sense.flags & SENSE_ATTACHED) != 0U) ? 1U : 0U;
        /* It feels the launch: no message from the rocket is needed. */
        if ((s.nav.started != 0U) && (s.nav.load > 11.0)) { s.nav.on_pad = 0U; }
    }
    else if (id == MSG_ACTUATORS_IN)
    {
        Decode_Actuators(frame, &s.in);
        if ((s.phase == ENTRY) && (s.in.height < 1500.0F)) { Nav_Radar(&s.nav, s.in.height); }
    }
    else
    {
        /* not for this computer */
    }
}

static double Since(uint32_t then) { return 0.001 * (double)(s.nav.t_ms - then); }
static void Enter(Phase p) { s.phase = p; s.phase_ms = s.nav.t_ms; }

static uint8_t Near(float a, float b, float within) { const float d = a - b; return ((d < within) && (d > -within)) ? 1U : 0U; }

/* Turned round, it brakes until its path would meet the air, then lets the module go. */
static void Deorbit(void)
{
    double along;
    double aside;

    Entry_Opportunity(&s.nav, &along, &aside);
    if ((s.out.discretes & DO_MODULE_SEPARATE) != 0U)
    {
        if (Since(s.off_ms) > 12.0) { Enter(FALL); }
    }
    else if ((s.out.discretes & DO_BURN) != 0U)
    {
        if (s.now.perigee < BURN_PERIGEE)
        {
            s.out.discretes = 0U;
            s.off_ms = s.nav.t_ms;
        }
    }
    else if (s.now.perigee < (BURN_PERIGEE + 2.0F))
    {
        if (Since(s.off_ms) > 8.0)
        {
            s.out.discretes = DO_MODULE_SEPARATE;
            s.off_ms = s.nav.t_ms;
        }
    }
    else if ((along < BURN_ANGLE) && (s.off < 0.05))
    {
        s.out.discretes = DO_BURN;
    }
    else
    {
        /* still turning, or too early */
    }
}

static void Sequence(void)
{
    uint32_t i;

    switch (s.phase)
    {
        case RIDING:
            if (s.attached != 0U) { s.still_ms = s.nav.t_ms; }
            if (Since(s.still_ms) > 0.1) { Enter(DRIFT); }      /* the switches have been open for five messages */
            break;
        case DRIFT:
            if (Since(s.phase_ms) > 15.0) { Enter(DEPLOY); }
            break;
        case DEPLOY:
            s.out.wing = 0.0F;
            s.out.array = ARRAY_OPEN;
            if ((Near(s.in.wing[0], 0.0F, 0.5F) != 0U) && (Near(s.in.wing[1], 0.0F, 0.5F) != 0U)
                && (Near(s.in.array[0], ARRAY_OPEN, 0.5F) != 0U) && (Near(s.in.array[1], ARRAY_OPEN, 0.5F) != 0U))
            {
                s.off_ms = s.nav.t_ms;
                Enter(SURFACE_CHECK);
            }
            else if (Since(s.phase_ms) > 60.0)
            {
                s.faults |= FAULT_DEPLOY;
                s.off_ms = s.nav.t_ms;
                Enter(SURFACE_CHECK);
            }
            else
            {
                /* still moving */
            }
            break;
        case SURFACE_CHECK:
        {
            const double t = Since(s.phase_ms);
            uint8_t follows = 1U;
            for (i = 0U; i < SURFACES; i++)
            {
                const double x = (t - (SWEEP * i)) / SWEEP;
                const double wave = ((x > 0.0) && (x < 1.0)) ? sin(6.283185307 * x) : 0.0;
                const double both = ((x > 0.0) && (x < 1.0)) ? sin(3.141592654 * x) : 0.0;
                s.out.surface[i] = (LOW[i] < 0.0F) ? ((HIGH[i] > 0.0F) ? (float)(HIGH[i] * wave) : (float)(LOW[i] * both)) : (float)(HIGH[i] * both);
                if (Near(s.in.surface[i], s.out.surface[i], 9.0F) == 0U) { follows = 0U; }
            }
            if (follows != 0U) { s.off_ms = s.nav.t_ms; }
            if (Since(s.off_ms) > 0.5) { s.faults |= FAULT_SURFACE; }
            if (t > ((SWEEP * (double)SURFACES) + 1.0)) { Enter(ORBIT); }
            break;
        }
        case ORBIT:
        {
            double along;
            double aside;
            Entry_Opportunity(&s.nav, &along, &aside);
            if ((along > BURN_ANGLE) && (along < (BURN_ANGLE + TURN_ANGLE)) && (aside < 7.0) && (aside > -7.0) && (Since(s.phase_ms) > 5.0))
            {
                s.out.array = 0.0F;
                Enter(DEORBIT);
            }
            break;
        }
        case DEORBIT:
            Deorbit();
            break;
        case FALL:
            if (Nav_Altitude(&s.nav) < 122000.0) { Enter(ENTRY); }
            break;
        case ENTRY:
        default:
            break;
    }
}

/* The body turn to the attitude of this phase. */
static Vec3 Aim(void)
{
    const Vec3 h = V3_Unit(V3_Cross(s.nav.r, s.nav.v));
    const Vec3 nose = V3_Cross(h, V3_Unit(s.nav.r));
    Vec3 turn;

    if (s.phase == DEORBIT) { turn = Nav_Error(&s.nav, V3_Scale(nose, -1.0), h); }
    else if (s.phase == FALL) { turn = Entry_Error(&s.nav, Nav_AirVelocity(&s.nav), s.entry.attack, 0.0); }
    else { turn = Nav_Error(&s.nav, nose, V3_Scale(h, -1.0)); }     /* along the way it flies, belly to the Earth */
    return turn;
}

/* Fires the ports that give each axis the turn it lacks. */
static void Thrusters(Vec3 lack, double start, double stop)
{
    const uint8_t alone = ((s.out.discretes & DO_MODULE_SEPARATE) != 0U) ? 1U : 0U;
    const double v[3] = { lack.x, lack.y, lack.z };
    uint32_t i;

    s.out.thrusters = 0U;
    for (i = 0U; i < 3U; i++)
    {
        const double on = (s.demand[i] != 0) ? stop : start;
        s.demand[i] = (v[i] > on) ? 1 : ((v[i] < -on) ? -1 : 0);
        if (s.demand[i] != 0) { s.out.thrusters |= s.sets[alone][i][(s.demand[i] < 0) ? 1U : 0U]; }
    }
}

static void Control(double dt)
{
    uint32_t i;

    if (s.phase == ENTRY)
    {
        Entry_Step(&s.entry, &s.nav, &s.in, dt);
        for (i = 0U; i < SURFACES; i++) { s.out.surface[i] = (s.nav.dynamic_pressure > AIR_WORKS) ? s.entry.surface[i] : 0.0F; }
        s.out.gear = s.entry.gear;
        if (s.entry.wheel_brake != 0U) { s.out.discretes |= DO_WHEEL_BRAKE; }
        /* Where the air is thick the surfaces do it alone. */
        if ((s.nav.dynamic_pressure < 4000.0) && (s.entry.leg == GLIDE)) { Thrusters(V3_Sub(s.entry.want, s.nav.rate), 0.006, 0.002); }
        else { s.out.thrusters = 0U; }
    }
    else if (s.phase > DRIFT)
    {
        const double most = (s.phase >= DEORBIT) ? 0.025 : 0.012;
        const Vec3 e = Aim();
        const Vec3 want = V3(Clamp(0.12 * e.x, -most, most), Clamp(0.12 * e.y, -most, most), Clamp(0.12 * e.z, -most, most));
        s.off = V3_Len(e);
        Thrusters(V3_Sub(want, s.nav.rate), 0.0016, 0.0004);
    }
    else
    {
        s.out.thrusters = 0U;
    }
}

static void ReportEntry(SendFn send)
{
    const Vec3 air = Nav_AirVelocity(&s.nav);
    const Vec3 ahead = V3_Unit(air);
    const Vec3 side = Q_Rotate(s.nav.q, V3(0.0, 1.0, 0.0));
    const Vec3 right = V3_Unit(V3_Cross(ahead, V3_Unit(s.nav.r)));
    const Vec3 seen = Q_Rotate(Q_Conj(s.nav.q), ahead);
    Frame f;
    EntryReport r;
    uint32_t i;

    r.mach = (float)(V3_Len(air) / 300.0);
    r.attack_wanted = (float)s.entry.attack;
    r.attack = (float)(atan2(seen.z, seen.x) * 57.29577951);
    r.bank_wanted = (float)s.entry.bank;
    r.bank = (float)(atan2(-V3_Dot(side, V3_Cross(right, ahead)), V3_Dot(side, right)) * 57.29577951);
    r.range = (float)(s.entry.range * 0.001);
    r.aside = (float)s.entry.aside;
    r.pressure = s.in.pressure * 0.001F;
    r.height = s.in.height;
    for (i = 0U; i < 3U; i++) { r.heat[i] = s.in.heat[i]; }
    r.speed_brake = (float)(100.0 * s.entry.speed_brake);
    Encode_Entry(&f, s.nav.t_ms, &r);
    send(f.bytes, f.length);
}

void Computer_Step(SendFn send, float step_us, uint16_t bad)
{
    Frame f;
    float q[4];

    if (s.nav.started != 0U)
    {
        if ((s.report % 5U) == 0U) { Nav_Report(&s.nav, &s.now); }
        Sequence();
        Control(0.02);
        if ((s.nav.t_ms - s.nav.gnss_ms) > 1000U) { s.faults |= FAULT_GNSS_LOST; }
        else { s.faults &= (uint16_t)(0xFFFFU ^ FAULT_GNSS_LOST); }
    }
    Nav_Attitude(&s.nav, q);
    Encode_Craft(&f, s.nav.t_ms, (uint8_t)((uint32_t)s.phase + (uint32_t)s.entry.leg), q, &s.out);
    send(f.bytes, f.length);
    if ((s.report % 2U) == 1U)
    {
        Encode_Actuator(&f, s.nav.t_ms, &s.in);
        send(f.bytes, f.length);
    }
    if (((s.report % 5U) == 0U) && (s.nav.started != 0U))
    {
        Encode_Nav(&f, &s.now);
        send(f.bytes, f.length);
    }
    if (((s.report % 5U) == 2U) && (s.nav.started != 0U)) { ReportEntry(send); }
    if ((s.report % 10U) == 4U)
    {
        Encode_Health(&f, s.nav.t_ms, s.faults, 0.0F, s.nav.missed, bad, step_us);
        send(f.bytes, f.length);
    }
    s.report++;
}
