/**
 * @file    nav.c
 * @brief   The strapdown navigation of nav.h.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#include "nav.h"
#include <string.h>

#define DEG             57.29577951308232
#define FIX_PLACE       0.25            /* the share of a fix's difference taken at once */
#define FIX_SPEED       0.15
#define FIX_STARS       0.2             /* the same for the attitude */
#define LOST            20000.0         /* m: farther off than any error grows */

Quat Q_Step(Quat q, Vec3 turn)
{
    const double angle = V3_Len(turn);
    const double k = (angle > 1e-9) ? (sin(0.5 * angle) / angle) : 0.5;
    Quat d;
    double l;

    d.w = cos(0.5 * angle);
    d.x = turn.x * k;
    d.y = turn.y * k;
    d.z = turn.z * k;
    q = Q_Mul(q, d);
    l = 1.0 / sqrt((q.w * q.w) + (q.x * q.x) + (q.y * q.y) + (q.z * q.z));
    q.w *= l; q.x *= l; q.y *= l; q.z *= l;
    return q;
}

Quat Q_FromAxes(Vec3 x, Vec3 y, Vec3 z)
{
    const double trace = x.x + y.y + z.z;
    Quat q;

    if (trace > 0.0)
    {
        const double s = 2.0 * sqrt(trace + 1.0);
        q.w = 0.25 * s; q.x = (y.z - z.y) / s; q.y = (z.x - x.z) / s; q.z = (x.y - y.x) / s;
    }
    else if ((x.x > y.y) && (x.x > z.z))
    {
        const double s = 2.0 * sqrt(1.0 + x.x - y.y - z.z);
        q.w = (y.z - z.y) / s; q.x = 0.25 * s; q.y = (y.x + x.y) / s; q.z = (z.x + x.z) / s;
    }
    else if (y.y > z.z)
    {
        const double s = 2.0 * sqrt(1.0 + y.y - x.x - z.z);
        q.w = (z.x - x.z) / s; q.x = (y.x + x.y) / s; q.y = 0.25 * s; q.z = (z.y + y.z) / s;
    }
    else
    {
        const double s = 2.0 * sqrt(1.0 + z.z - x.x - y.y);
        q.w = (x.y - y.x) / s; q.x = (z.x + x.z) / s; q.y = (z.y + y.z) / s; q.z = 0.25 * s;
    }
    return q;
}

static Vec3 TurnEarth(Vec3 v, double angle)     /* Earth-fixed to inertial */
{
    const double c = cos(angle);
    const double s = sin(angle);
    return V3((c * v.x) - (s * v.y), (s * v.x) + (c * v.y), v.z);
}

static double Angle(const Nav *n) { return EARTH_TURN * (double)n->t_ms * 0.001; }

void Nav_Init(Nav *n)
{
    (void)memset(n, 0, sizeof *n);
    n->on_pad = 1U;
    n->q.w = 1.0;
}

/* The orbit plane that holds the pad now and climbs to the north-east. */
static Vec3 PlaneThrough(Vec3 up)
{
    const double ci = cos(ORBIT_INCLINATION / DEG);
    const double flat = sqrt((up.x * up.x) + (up.y * up.y));
    const double along = -ci * up.z / flat;                     /* n . up = 0 */
    const double rest = 1.0 - (ci * ci) - (along * along);
    const double across = -sqrt((rest > 0.0) ? rest : 0.0);
    const double ux = up.x / flat;
    const double uy = up.y / flat;
    return V3((along * ux) - (across * uy) , (along * uy) + (across * ux), ci);
}

double Nav_Step(Nav *n, const Sense *s)
{
    double dt = 0.0;
    const uint32_t gap = s->t_ms - n->t_ms;
    const Vec3 dv = V3(s->dv[0], s->dv[1], s->dv[2]);
    const Vec3 turn = V3(s->turn[0], s->turn[1], s->turn[2]);

    if (n->started != 0U)
    {
        dt = 0.001 * (double)gap;
        if (gap > 30U) { n->missed += (uint16_t)((gap / 20U) - 1U); }
        if (dt > 0.0)
        {
            const double d = V3_Len(n->r);
            const Vec3 pull = V3_Scale(n->r, -EARTH_MU / (d * d * d));
            const Vec3 gained = V3_Add(Q_Rotate(Q_Step(n->q, V3_Scale(turn, 0.5)), dv), V3_Scale(pull, dt));
            n->r = V3_Add(n->r, V3_Add(V3_Scale(n->v, dt), V3_Scale(gained, 0.5 * dt)));
            n->v = V3_Add(n->v, gained);
            n->q = Q_Step(n->q, turn);
            n->rate = V3_Scale(turn, 1.0 / dt);
            n->load = V3_Len(dv) / dt;
        }
    }
    n->t_ms = s->t_ms;

    if ((s->flags & SENSE_GNSS) != 0U)
    {
        const Vec3 fixed = V3(0.01 * s->position[0], 0.01 * s->position[1], 0.01 * s->position[2]);
        const Vec3 r = TurnEarth(fixed, Angle(n));
        const Vec3 v = V3_Add(TurnEarth(V3(s->velocity[0], s->velocity[1], s->velocity[2]), Angle(n)),
                              V3_Cross(V3(0.0, 0.0, EARTH_TURN), r));
        if (n->started == 0U)
        {
            const Vec3 up = V3_Unit(r);
            n->r = r;
            n->v = v;
            n->pad = V3_Unit(fixed);
            n->normal = PlaneThrough(up);
            /* The pad's survey gives the first attitude: nose up, right side away from the orbit's normal. */
            n->q = Q_FromAxes(up, V3_Scale(n->normal, -1.0), V3_Cross(up, V3_Scale(n->normal, -1.0)));
            n->started = 1U;
        }
        else
        {
            const uint8_t all = ((n->on_pad != 0U) || (V3_Len(V3_Sub(r, n->r)) > LOST)) ? 1U : 0U;
            const double share = (all != 0U) ? 1.0 : FIX_PLACE;
            n->r = V3_Add(n->r, V3_Scale(V3_Sub(r, n->r), share));
            n->v = V3_Add(n->v, V3_Scale(V3_Sub(v, n->v), (all != 0U) ? 1.0 : FIX_SPEED));
            if (n->on_pad != 0U) { n->normal = PlaneThrough(V3_Unit(n->r)); }
        }
        n->gnss_ms = s->t_ms;
    }

    if ((n->started != 0U) && ((s->flags & SENSE_STARS) != 0U))
    {
        const Quat seen = { s->stars[0], s->stars[1], s->stars[2], s->stars[3] };
        const Quat off = Q_Mul(Q_Conj(n->q), seen);
        const Vec3 turn_to = V3_Scale(V3(off.x, off.y, off.z), (off.w < 0.0) ? -2.0 : 2.0);
        n->q = (V3_Len(turn_to) > 0.02) ? seen : Q_Step(n->q, V3_Scale(turn_to, FIX_STARS));
    }

    if (n->started != 0U)
    {
        const double height = Nav_Altitude(n);
        const double density = 1.225 * exp(-height / 7600.0);
        const Vec3 air = Nav_AirVelocity(n);
        n->air_pressure = 101325.0 * exp(-height / 7200.0);
        n->dynamic_pressure = 0.5 * density * V3_Dot(air, air);
    }
    return dt;
}

void Nav_Radar(Nav *n, double height)
{
    const double d = V3_Len(n->r);
    n->r = V3_Scale(n->r, 1.0 + (0.3 * ((EARTH_RADIUS + height) - d) / d));
}

double Nav_Altitude(const Nav *n) { return V3_Len(n->r) - EARTH_RADIUS; }
Vec3 Nav_AirVelocity(const Nav *n) { return V3_Sub(n->v, V3_Cross(V3(0.0, 0.0, EARTH_TURN), n->r)); }
Vec3 Nav_Fixed(const Nav *n, Vec3 v) { return TurnEarth(v, -Angle(n)); }
Vec3 Nav_Downrange(const Nav *n) { return V3_Unit(V3_Cross(n->normal, n->r)); }

void Nav_Attitude(const Nav *n, float q[4])
{
    const Vec3 up = V3_Unit(n->r);
    const Vec3 east = V3_Unit(V3_Cross(V3(0.0, 0.0, 1.0), up));
    const Quat level = Q_FromAxes(V3_Cross(up, east), east, V3_Scale(up, -1.0));
    const Quat a = Q_Mul(Q_Conj(level), n->q);

    q[0] = (float)a.w; q[1] = (float)a.x; q[2] = (float)a.y; q[3] = (float)a.z;
}

Vec3 Nav_Error(const Nav *n, Vec3 nose, Vec3 right)
{
    const Vec3 x = V3_Unit(nose);
    const Vec3 y = V3_Unit(V3_Sub(right, V3_Scale(x, V3_Dot(right, x))));
    const Quat e = Q_Mul(Q_Conj(n->q), Q_FromAxes(x, y, V3_Cross(x, y)));
    const double sign = (e.w < 0.0) ? -2.0 : 2.0;
    return V3(e.x * sign, e.y * sign, e.z * sign);
}

void Nav_Report(const Nav *n, NavReport *out)
{
    const double d = V3_Len(n->r);
    const Vec3 up = V3_Scale(n->r, 1.0 / d);
    const Vec3 fixed = TurnEarth(up, -Angle(n));
    const Vec3 east = V3_Unit(V3_Cross(V3(0.0, 0.0, 1.0), up));
    const Vec3 north = V3_Cross(up, east);
    const Vec3 nose = Q_Rotate(n->q, V3(1.0, 0.0, 0.0));
    const Vec3 right = Q_Rotate(n->q, V3(0.0, 1.0, 0.0));
    const Vec3 belly = Q_Rotate(n->q, V3(0.0, 0.0, 1.0));
    const Vec3 h = V3_Cross(n->r, n->v);
    const double speed2 = V3_Dot(n->v, n->v);
    const double energy = (0.5 * speed2) - (EARTH_MU / d);
    const double shape = 1.0 + (2.0 * energy * V3_Dot(h, h) / (EARTH_MU * EARTH_MU));
    const double e = sqrt((shape > 0.0) ? shape : 0.0);
    const double p = V3_Dot(h, h) / EARTH_MU;
    double heading = atan2(V3_Dot(nose, east), V3_Dot(nose, north)) * DEG;

    if (heading < 0.0) { heading += 360.0; }
    out->t_ms = n->t_ms;
    out->latitude = asin(Clamp(fixed.z, -1.0, 1.0)) * DEG;
    out->longitude = atan2(fixed.y, fixed.x) * DEG;
    out->altitude = (float)(d - EARTH_RADIUS);
    out->downrange = (float)(EARTH_RADIUS * 0.001 * acos(Clamp(V3_Dot(fixed, n->pad), -1.0, 1.0)));
    out->speed_inertial = (float)sqrt(speed2);
    out->speed_ground = (float)V3_Len(Nav_AirVelocity(n));
    out->climb = (float)V3_Dot(n->v, up);
    out->pitch = (float)(asin(Clamp(V3_Dot(nose, up), -1.0, 1.0)) * DEG);
    out->roll = (float)(atan2(-V3_Dot(right, up), -V3_Dot(belly, up)) * DEG);
    out->heading = (float)heading;
    out->apogee = (float)((e < 1.0) ? (((p / (1.0 - e)) - EARTH_RADIUS) * 0.001) : 0.0);
    out->perigee = (float)(((p / (1.0 + e)) - EARTH_RADIUS) * 0.001);
    out->inclination = (float)(acos(Clamp(h.z / V3_Len(h), -1.0, 1.0)) * DEG);
    out->load = (float)(n->load / 9.80665);
    out->dynamic_pressure = (float)(n->dynamic_pressure * 0.001);
}
