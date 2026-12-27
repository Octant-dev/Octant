/**
 * @file    rocket.c
 * @brief   The launch vehicle's flight computer: from the pad to orbit, then it lets the spaceplane go.
 *
 * Phases change on what the instruments say (pressures, propellant, speed),
 * not on a clock. The upper stage is steered by powered explicit guidance: it
 * solves for the thrust direction and the time to go once a second.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#include "computer.h"
#include "nav.h"
#include "vehicle.h"
#include <string.h>

typedef enum
{
    PAD = 0, IGNITION, LIFT_OFF, BOOST, CORE, STAGING, UPPER, SETTLE, RELEASED, ABORT
} Phase;

#define FAULT_MAIN_ENGINE   0x0001U     /* a main engine's pressure does not follow its throttle */
#define FAULT_UPPER_ENGINE  0x0002U
#define FAULT_ATTITUDE      0x0010U     /* more than 10 degrees from the wanted attitude         */

#define DEG                 57.29577951308232
#define TARGET_HEIGHT       250000.0    /* m, a circular orbit */
#define TARGET_RADIUS       (EARTH_RADIUS + TARGET_HEIGHT)
#define MOST_LIFT           0.75        /* the most of the upper stage's thrust that may point up or down */
#define KICK                0.22        /* rad, the lean that starts the gravity turn */
#define CORE_END            0.58        /* rad above level, the nose at the end of the core's climb: steep, */
#define CORE_TIME           200.0       /* s, to get there; the upper stage is weak and must be thrown high */
#define TURN_RATE           0.02        /* rad/s, the fastest the wanted direction moves */
#define KICK_SPEED          55.0        /* m/s */
#define FAIRING_HEIGHT      115000.0    /* m */
#define LOAD_LIMIT          36.0        /* m/s2 */
#define BUCKET_PRESSURE     30000.0     /* Pa: above it the main engines throttle down */

typedef struct
{
    Nav           nav;
    EnginesIn     in;
    Phase         phase;
    uint32_t      phase_ms, good_ms, report;
    uint32_t      weak_ms;
    Attached      attached;
    Vec3          nose;                 /* wanted, inertial */
    double        throttle;
    double        steer_a, steer_b, time_to_go;     /* explicit guidance */
    uint32_t      guide_ms;
    double        core_lean;            /* rad above level where the core's own steering began */
    int8_t        jets[3];
    uint16_t      faults;
    uint8_t       go;
    RocketCommand out;
} Rocket;

static Rocket s;

void Computer_Init(void)
{
    (void)memset(&s, 0, sizeof s);
    Nav_Init(&s.nav);
    s.attached.srbs = 1U;
    s.attached.core = 1U;
    s.attached.upper = 1U;
    s.attached.fairing = 1U;
    s.nose = V3(1.0, 0.0, 0.0);
    s.in.core_propellant = (float)CORE_PROPELLANT;
    s.in.upper_propellant = (float)UPPER_PROPELLANT;
}

void Computer_Take(uint8_t id, const uint8_t *frame)
{
    if (id == MSG_SENSE)
    {
        Sense sense;
        Decode_Sense(frame, &sense);
        if (sense.t_ms < s.nav.t_ms) { Computer_Init(); }       /* time went back: a new flight */
        if ((sense.flags & SENSE_LAUNCH) != 0U) { s.go = 1U; }
        (void)Nav_Step(&s.nav, &sense);
    }
    else if (id == MSG_ENGINES_IN)
    {
        Decode_Engines(frame, &s.in);
    }
    else
    {
        /* not for this computer */
    }
}

static double Since(uint32_t then) { return 0.001 * (double)(s.nav.t_ms - then); }
static void Enter(Phase p) { s.phase = p; s.phase_ms = s.nav.t_ms; s.good_ms = s.nav.t_ms; }
static void Do(uint16_t what) { s.out.discretes |= what; }

static double Thrust(void)      /* N, all burning engines, from their chamber pressures */
{
    double sum = 0.0;
    uint32_t i;

    for (i = 0U; i < 2U; i++)
    {
        sum += (s.attached.core != 0U) ? ((MAIN_THRUST_VAC * s.in.main[i].pressure / MAIN_PRESSURE)
                                          - ((s.in.main[i].pressure > 5.0F) ? (MAIN_EXIT_AREA * s.nav.air_pressure) : 0.0)) : 0.0;
        sum += UPPER_THRUST * s.in.upper[i].pressure / UPPER_PRESSURE;
    }
    return sum;
}

/* ---- phases ---- */

static uint8_t MainEnginesGood(double least)
{
    return ((s.in.main[0].pressure > (least * MAIN_PRESSURE)) && (s.in.main[1].pressure > (least * MAIN_PRESSURE))) ? 1U : 0U;
}

static void Sequence(void)
{
    const Vec3 up = V3_Unit(s.nav.r);
    const double height = Nav_Altitude(&s.nav);

    switch (s.phase)
    {
        case PAD:
            s.nose = up;
            s.throttle = 0.0;
            if ((s.go != 0U) && (s.nav.started != 0U)) { Enter(IGNITION); }
            break;
        case IGNITION:
            /* Both main engines must hold their pressure for a second before the solids, which cannot be stopped, are lit. */
            s.throttle = 1.0;
            s.nose = up;
            if (MainEnginesGood(0.9) == 0U) { s.good_ms = s.nav.t_ms; }
            if (Since(s.good_ms) > 1.0)
            {
                Do(DO_SRB_IGNITE | DO_RELEASE);
                s.nav.on_pad = 0U;
                Enter(LIFT_OFF);
            }
            else if (Since(s.phase_ms) > 6.0)
            {
                s.faults |= FAULT_MAIN_ENGINE;
                s.throttle = 0.0;
                Enter(ABORT);
            }
            else
            {
                /* pressure still building */
            }
            break;
        case LIFT_OFF:
            if (V3_Dot(Nav_AirVelocity(&s.nav), up) > KICK_SPEED) { Enter(BOOST); }
            break;
        case BOOST:
        {
            float most = 0.0F;
            uint32_t i;
            for (i = 0U; i < 4U; i++) { most = (s.in.srb_pressure[i] > most) ? s.in.srb_pressure[i] : most; }
            if ((most > 4.0F) || (Since(s.phase_ms) < 20.0)) { s.good_ms = s.nav.t_ms; }
            if (Since(s.good_ms) > 1.5)
            {
                Do(DO_SRB_SEPARATE);
                s.attached.srbs = 0U;
                s.core_lean = asin(Clamp(V3_Dot(V3_Unit(Nav_AirVelocity(&s.nav)), up), 0.0, 1.0));
                Enter(CORE);
            }
            break;
        }
        case CORE:
            if (s.in.core_propellant < (0.004 * CORE_PROPELLANT)) { s.throttle = 0.0; }
            if (Thrust() > 100000.0) { s.good_ms = s.nav.t_ms; }
            if (Since(s.good_ms) > 1.0)
            {
                Do(DO_STAGE_SEPARATE);
                s.attached.core = 0U;
                Enter(STAGING);
            }
            break;
        case STAGING:
            s.throttle = 0.0;
            if (Since(s.phase_ms) > 4.0)
            {
                s.throttle = 1.0;
                s.time_to_go = 900.0;
                s.guide_ms = 0U;
                Enter(UPPER);
            }
            break;
        case UPPER:
        {
            const double level = V3_Dot(s.nav.v, Nav_Downrange(&s.nav));
            if (((level >= sqrt(EARTH_MU / TARGET_RADIUS)) && (s.time_to_go < 20.0)) || (s.in.upper_propellant < 60.0F))
            {
                s.throttle = 0.0;
                s.time_to_go = 0.0;
                Enter(SETTLE);
            }
            break;
        }
        case SETTLE:
            if (Since(s.phase_ms) > 30.0)
            {
                Do(DO_CRAFT_SEPARATE);
                Enter(RELEASED);
            }
            break;
        case ABORT:
            s.throttle = 0.0;
            break;
        case RELEASED:
        default:
            break;
    }

    if ((s.attached.fairing != 0U) && (height > FAIRING_HEIGHT) && ((s.phase == CORE) || (s.phase == UPPER)))
    {
        Do(DO_FAIRING_SEPARATE);
        s.attached.fairing = 0U;
    }

    if ((s.phase == LIFT_OFF) || (s.phase == BOOST) || ((s.phase == CORE) && (s.throttle > 0.0)))
    {
        double want = (s.nav.dynamic_pressure > BUCKET_PRESSURE) ? 0.70 : 1.0;
        if ((s.phase == CORE) && (s.nav.load > LOAD_LIMIT)) { want = s.throttle - 0.004; }
        else if ((s.phase == CORE) && (s.throttle < 1.0) && (s.nav.load > (0.93 * LOAD_LIMIT))) { want = s.throttle; }
        else { /* full, or the bucket */ }
        s.throttle += Clamp(want - s.throttle, -0.006, 0.006);
        s.throttle = Clamp(s.throttle, MAIN_MIN_THROTTLE, 1.0);
    }
}

/* ---- guidance: which way the nose should point ---- */

static void Explicit(void)
{
    const double r = V3_Len(s.nav.r);
    const Vec3 up = V3_Unit(s.nav.r);
    const Vec3 along = Nav_Downrange(&s.nav);
    const double climb = V3_Dot(s.nav.v, up);
    const double level = V3_Dot(s.nav.v, along);
    const double ve = UPPER_EXHAUST;
    const double level_end = sqrt(EARTH_MU / TARGET_RADIUS);
    const MassProps m = Vehicle_Mass(s.attached, 0.0, s.in.upper_propellant, 0.0);
    const double accel = (2.0 * UPPER_THRUST) / m.mass;
    const double tau = ve / accel;
    const double gone = Since(s.guide_ms);
    double lift;
    uint32_t pass;

    if ((s.guide_ms == 0U) || (gone >= 1.0))
    {
        /* The first solution starts from a guess, so it gets more passes. */
        const uint32_t passes = (s.guide_ms == 0U) ? 40U : 3U;
        double t = (s.guide_ms == 0U) ? s.time_to_go : (s.time_to_go - gone);
        s.guide_ms = s.nav.t_ms;
        if (t > 12.0)
        {
            for (pass = 0U; pass < passes; pass++)
            {
                const double b0 = -ve * log(1.0 - (t / tau));
                const double b1 = (b0 * tau) - (ve * t);
                const double c0 = (b0 * t) - b1;
                const double c1 = (c0 * tau) - (0.5 * ve * t * t);
                const double mb0 = -climb;
                const double mb1 = TARGET_RADIUS - r - (climb * t);
                const double det = (b0 * c1) - (b1 * c0);
                const double a = ((mb0 * c1) - (b1 * mb1)) / det;
                const double b = ((b0 * mb1) - (mb0 * c0)) / det;
                const double c = ((EARTH_MU / (r * r)) - (level * level / r)) / accel;
                const double f = Clamp(a + c, -MOST_LIFT, MOST_LIFT);
                const double f_end = Clamp(a + (b * t), -MOST_LIFT, MOST_LIFT);
                const double f_rate = (f_end - f) / t;
                const double g = 1.0 - (0.5 * f * f);
                const double g1 = -f * f_rate;
                const double g2 = -0.5 * f_rate * f_rate;
                const double dh = (TARGET_RADIUS * level_end) - (r * level);
                const double mean = 0.5 * (r + TARGET_RADIUS);
                const double dv = ((dh / mean) + (ve * t * (g1 + (g2 * tau))) + (0.5 * g2 * ve * t * t)) / (g + (g1 * tau) + (g2 * tau * tau));
                /* Half a step at a time: a full one can swing between two answers. */
                t = Clamp(0.5 * (t + (tau * (1.0 - exp(-dv / ve)))), 1.0, 0.95 * tau);
                s.steer_a = a;
                s.steer_b = b;
            }
        }
        s.time_to_go = t;
    }
    lift = s.steer_a + (s.steer_b * Since(s.guide_ms)) + (((EARTH_MU / (r * r)) - (level * level / r)) / accel);
    lift = Clamp(lift, -MOST_LIFT, MOST_LIFT);
    {
        const double off = V3_Dot(s.nav.r, s.nav.normal);
        const double drift = V3_Dot(s.nav.v, s.nav.normal);
        const double side = Clamp(-((off * 0.00004) + (drift * 0.02)) / accel, -0.15, 0.15);
        const double rest = 1.0 - (lift * lift) - (side * side);
        s.nose = V3_Add(V3_Add(V3_Scale(up, lift), V3_Scale(s.nav.normal, side)), V3_Scale(along, sqrt(rest)));
    }
}

/* Moves the wanted direction no faster than the vehicle can follow. */
static void Lead(Vec3 from, double dt)
{
    const Vec3 to = V3_Unit(s.nose);
    const double angle = acos(Clamp(V3_Dot(from, to), -1.0, 1.0));
    const double most = TURN_RATE * dt;

    s.nose = (angle > most) ? V3_Unit(V3_Add(from, V3_Scale(V3_Sub(to, from), most / angle))) : to;
}

static void Guide(void)
{
    const Vec3 before = V3_Unit(s.nose);
    const Vec3 up = V3_Unit(s.nav.r);
    const Vec3 along = Nav_Downrange(&s.nav);
    const Vec3 air = Nav_AirVelocity(&s.nav);

    if ((s.phase == LIFT_OFF) || (s.phase == IGNITION))
    {
        s.nose = up;
    }
    else if (s.phase == BOOST)
    {
        const double lean = atan2(V3_Dot(air, along), V3_Dot(air, up));
        double want = lean;
        if (lean < KICK) { want = Clamp(Since(s.phase_ms) * 0.012, 0.0, KICK * 1.6); }
        s.nose = V3_Add(V3_Scale(up, cos(want)), V3_Scale(along, sin(want)));
    }
    else if (s.phase == CORE)
    {
        /* Out of the air the nose is held up: the upper stage is weak and needs height to work with. */
        const double want = s.core_lean + ((CORE_END - s.core_lean) * Clamp(Since(s.phase_ms) / CORE_TIME, 0.0, 1.0));
        const double side = Clamp(-0.0004 * V3_Dot(s.nav.v, s.nav.normal), -0.1, 0.1);
        s.nose = V3_Add(V3_Add(V3_Scale(up, sin(want)), V3_Scale(along, cos(want))), V3_Scale(s.nav.normal, side));
    }
    else if (s.phase == UPPER)
    {
        Explicit();
    }
    else
    {
        /* hold */
    }
    if (s.phase >= BOOST) { Lead(before, 0.02); }
}

/* ---- control: what the engines and thrusters do about it ---- */

static float Tilt(double v, double limit) { return (float)(Clamp(v, -limit, limit) * DEG); }

static void Control(void)
{
    const Vec3 e = Nav_Error(&s.nav, s.nose, V3_Scale(s.nav.normal, -1.0));
    const double most = (s.attached.core != 0U) ? 0.035 : 0.025;
    const Vec3 want = V3(Clamp(0.4 * e.x, -most, most), Clamp(0.5 * e.y, -most, most), Clamp(0.5 * e.z, -most, most));
    const Vec3 lack = V3_Sub(want, s.nav.rate);
    const double srb_left = (s.phase == BOOST) ? Clamp(1.0 - (Since(s.phase_ms) / 85.0), 0.0, 1.0) : ((s.phase <= LIFT_OFF) ? 1.0 : 0.0);
    const MassProps m = Vehicle_Mass(s.attached, s.in.core_propellant, s.in.upper_propellant, srb_left);
    const double thrust = Thrust();
    const uint8_t core = s.attached.core;
    const double limit = (core != 0U) ? GIMBAL_MAIN : GIMBAL_UPPER;
    const double offset = (core != 0U) ? MAIN_OFFSET : UPPER_OFFSET;
    const double arm = (core != 0U) ? m.cg : (m.cg - 34.0);
    double pitch = 0.0;
    double yaw = 0.0;
    double roll = 0.0;
    uint32_t i;

    if ((V3_Len(e) > 0.175) && (s.phase >= LIFT_OFF) && (s.phase <= UPPER)) { s.faults |= FAULT_ATTITUDE; }
    else { s.faults &= (uint16_t)(0xFFFFU ^ FAULT_ATTITUDE); }

    if ((thrust > 50000.0) && (s.phase >= LIFT_OFF))
    {
        pitch = 1.5 * m.pitch_inertia * lack.y / (arm * thrust);
        yaw = -1.5 * m.pitch_inertia * lack.z / (arm * thrust);
        roll = Clamp(1.2 * m.roll_inertia * lack.x / (offset * thrust), -0.02, 0.02);
    }
    for (i = 0U; i < 2U; i++)
    {
        const double sign = (i == 0U) ? -1.0 : 1.0;
        const float on = (float)(100.0 * s.throttle);
        s.out.main_throttle[i] = (core != 0U) ? on : 0.0F;
        s.out.upper_throttle[i] = ((core == 0U) && (s.phase == UPPER)) ? on : 0.0F;
        s.out.main_pitch[i] = (core != 0U) ? Tilt(pitch + (sign * roll), limit) : 0.0F;
        s.out.main_yaw[i] = (core != 0U) ? Tilt(yaw, limit) : 0.0F;
        s.out.upper_pitch[i] = (core == 0U) ? Tilt(pitch + (sign * roll), limit) : 0.0F;
        s.out.upper_yaw[i] = (core == 0U) ? Tilt(yaw, limit) : 0.0F;
    }

    /* The upper stage's small thrusters steer it while its engines are off. */
    s.out.jets = 0U;
    if ((s.phase == STAGING) || (s.phase == SETTLE) || (s.phase == RELEASED))
    {
        const double v[3] = { lack.x, lack.y, lack.z };
        for (i = 0U; i < 3U; i++)
        {
            const double on = (s.jets[i] != 0) ? 0.0008 : 0.0025;
            s.jets[i] = (v[i] > on) ? 1 : ((v[i] < -on) ? -1 : 0);
            if (s.jets[i] > 0) { s.out.jets |= (uint8_t)(1U << (2U * i)); }
            if (s.jets[i] < 0) { s.out.jets |= (uint8_t)(2U << (2U * i)); }
        }
    }
}

static void Watch(void)
{
    const uint8_t burning = ((s.phase == BOOST) || ((s.phase == CORE) && (s.throttle > 0.0))) ? 1U : 0U;

    if ((burning == 0U) || (MainEnginesGood(0.8 * s.throttle) != 0U)) { s.weak_ms = s.nav.t_ms; }
    if (Since(s.weak_ms) > 0.5) { s.faults |= FAULT_MAIN_ENGINE; }
    if ((s.phase == UPPER) && (Since(s.phase_ms) > 5.0)
        && ((s.in.upper[0].pressure < (0.8 * UPPER_PRESSURE)) || (s.in.upper[1].pressure < (0.8 * UPPER_PRESSURE))))
    {
        s.faults |= FAULT_UPPER_ENGINE;
    }
    if ((s.nav.t_ms - s.nav.gnss_ms) > 1000U) { s.faults |= FAULT_GNSS_LOST; }
    else { s.faults &= (uint16_t)(0xFFFFU ^ FAULT_GNSS_LOST); }
}

static void Report(SendFn send, float step_us, uint16_t bad)
{
    Frame f;
    float q[4];
    uint32_t i;

    Nav_Attitude(&s.nav, q);
    Encode_Rocket(&f, s.nav.t_ms, (uint8_t)s.phase, q, &s.out);
    send(f.bytes, f.length);
    if (((s.report % 5U) == 0U) && (s.nav.started != 0U))
    {
        NavReport n;
        Nav_Report(&s.nav, &n);
        Encode_Nav(&f, &n);
        send(f.bytes, f.length);
    }
    if ((s.report % 5U) == 2U)
    {
        float main_kn[2];
        float upper_kn[2];
        float srb_kn[4];
        for (i = 0U; i < 2U; i++)
        {
            const double back = (s.in.main[i].pressure > 5.0F) ? (MAIN_EXIT_AREA * s.nav.air_pressure) : 0.0;
            main_kn[i] = (float)(((MAIN_THRUST_VAC * s.in.main[i].pressure / MAIN_PRESSURE) - back) * 0.001);
            upper_kn[i] = (float)(UPPER_THRUST * s.in.upper[i].pressure / UPPER_PRESSURE * 0.001);
        }
        for (i = 0U; i < 4U; i++) { srb_kn[i] = (float)(SRB_THRUST_VAC * s.in.srb_pressure[i] / SRB_PRESSURE * 0.001); }
        Encode_Engine(&f, s.nav.t_ms, &s.in, main_kn, srb_kn, upper_kn, (float)(100.0 * s.in.core_propellant / CORE_PROPELLANT),
                      (float)(100.0 * s.in.upper_propellant / UPPER_PROPELLANT));
        send(f.bytes, f.length);
    }
    if ((s.report % 10U) == 4U)
    {
        Encode_Health(&f, s.nav.t_ms, s.faults, (float)s.time_to_go, s.nav.missed, bad, step_us);
        send(f.bytes, f.length);
    }
    s.report++;
}

void Computer_Step(SendFn send, float step_us, uint16_t bad)
{
    if (s.nav.started != 0U)
    {
        Sequence();
        Guide();
        Control();
        Watch();
    }
    Report(send, step_us, bad);
}
